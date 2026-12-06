// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Embeddings, moderation and the model list, and how a tool picks a
//! model when the call names none. Field names follow the manifest's
//! schemas.

use std::collections::BTreeMap;

use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Api, PROVIDER, invalid};

/// The embedding model unless a call names one.
pub const DEFAULT_EMBEDDING_MODEL: &str = "text-embedding-3-small";

/// The moderation model unless a call names one.
pub const DEFAULT_MODERATION_MODEL: &str = "omni-moderation-latest";

/// One text or several, as the API takes them.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Texts {
    /// A single text.
    One(String),
    /// Several texts, answered in order.
    Many(Vec<String>),
}

/// The model a call names, else the `default_model` input, else the newest
/// `gpt-N` model the key can list.
pub fn pick_model(
    api: &Api,
    transport: &mut impl Transport,
    named: Option<String>,
) -> Result<String, Failure> {
    if let Some(model) = named.or_else(|| api.default_model.clone()) {
        return Ok(model);
    }
    let listed: ModelList = fetch(transport, PROVIDER, api.get("/models"))?;
    newest_gpt(&listed.data).ok_or_else(|| {
        invalid("no model given and none named gpt-N is listed: pass model (listModels lists them)")
    })
}

/// The id of the newest `gpt-<major>[.<minor>]` model, by version.
fn newest_gpt(models: &[Model]) -> Option<String> {
    models
        .iter()
        .filter_map(|model| gpt_version(&model.id).map(|version| (version, &model.id)))
        .max_by_key(|(version, _)| *version)
        .map(|(_, id)| id.clone())
}

/// `(major, minor)` of an id such as `gpt-5` or `gpt-5.2`; `None` for any
/// other id, such as `gpt-5-mini` or `gpt-4o`.
pub(crate) fn gpt_version(id: &str) -> Option<(u32, u32)> {
    let version = id.strip_prefix("gpt-")?;
    let (major, minor) = version.split_once('.').unwrap_or((version, "0"));
    let number = |digits: &str| {
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| digits.parse().ok())
            .flatten()
    };
    Some((number(major)?, number(minor)?))
}

// ---- createEmbeddings ----

/// `createEmbeddings`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateEmbeddings {
    input: Texts,
    model: Option<String>,
    dimensions: Option<u32>,
}

#[derive(Debug, Serialize)]
struct EmbeddingRequest<'a> {
    input: &'a Texts,
    model: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    dimensions: Option<u32>,
    encoding_format: &'static str,
}

#[derive(Debug, Deserialize)]
struct EmbeddingBody {
    data: Vec<Embedding>,
    model: String,
    #[serde(default)]
    usage: EmbeddingUsage,
}

#[derive(Debug, Deserialize)]
struct Embedding {
    index: usize,
    embedding: Vec<f64>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct EmbeddingUsage {
    #[serde(alias = "prompt_tokens", default)]
    input_tokens: u64,
}

#[derive(Debug, Serialize)]
struct Embeddings {
    model: String,
    #[expect(clippy::struct_field_names, reason = "the output schema's field name")]
    embeddings: Vec<Vec<f64>>,
    usage: EmbeddingUsage,
}

/// Embeds the texts, answering the vectors in input order.
pub fn create_embeddings(
    api: &Api,
    transport: &mut impl Transport,
    input: &CreateEmbeddings,
) -> Result<ToolResponse, Failure> {
    let body = EmbeddingRequest {
        input: &input.input,
        model: input.model.as_deref().unwrap_or(DEFAULT_EMBEDDING_MODEL),
        dimensions: input.dimensions,
        encoding_format: "float",
    };
    let mut answer: EmbeddingBody = fetch(transport, PROVIDER, api.post("/embeddings", &body))?;
    answer
        .data
        .sort_unstable_by_key(|embedding| embedding.index);
    structured(&Embeddings {
        model: answer.model,
        embeddings: answer.data.into_iter().map(|e| e.embedding).collect(),
        usage: answer.usage,
    })
}

// ---- moderate ----

/// `moderate`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moderate {
    input: Option<Texts>,
    #[serde(default)]
    images: Vec<String>,
    model: Option<String>,
}

#[derive(Debug, Serialize)]
struct ModerationRequest<'a> {
    input: Value,
    model: &'a str,
}

#[derive(Debug, Deserialize)]
struct ModerationBody {
    model: String,
    results: Vec<RawModeration>,
}

#[derive(Debug, Deserialize)]
struct RawModeration {
    flagged: bool,
    #[serde(default)]
    categories: BTreeMap<String, Option<bool>>,
    #[serde(default)]
    category_scores: BTreeMap<String, f64>,
}

#[derive(Debug, Serialize)]
struct Moderation {
    model: String,
    flagged: bool,
    results: Vec<Verdict>,
}

#[derive(Debug, Serialize)]
struct Verdict {
    flagged: bool,
    categories: Vec<String>,
    scores: BTreeMap<String, f64>,
}

impl From<RawModeration> for Verdict {
    fn from(raw: RawModeration) -> Self {
        let categories: Vec<String> = raw
            .categories
            .into_iter()
            .filter_map(|(name, flagged)| (flagged == Some(true)).then_some(name))
            .collect();
        let mut scores = raw.category_scores;
        scores.retain(|name, _| categories.binary_search(name).is_ok());
        Self {
            flagged: raw.flagged,
            categories,
            scores,
        }
    }
}

/// Moderates the texts: each one's verdict and the categories it trips.
pub fn moderate(
    api: &Api,
    transport: &mut impl Transport,
    input: Moderate,
) -> Result<ToolResponse, Failure> {
    let input_value = match (input.input, input.images.is_empty()) {
        (None, true) => return Err(invalid("give input, images or both")),
        (Some(Texts::One(text)), true) => Value::String(text),
        (Some(Texts::Many(texts)), true) => Value::from(texts),
        (texts, false) => {
            // One multimodal input: its texts and images are judged together.
            let texts = match texts {
                Some(Texts::One(text)) => vec![text],
                Some(Texts::Many(texts)) => texts,
                None => Vec::new(),
            };
            let texts = texts
                .into_iter()
                .map(|text| json!({ "type": "text", "text": text }));
            let images = input
                .images
                .iter()
                .map(|url| json!({ "type": "image_url", "image_url": { "url": url } }));
            Value::Array(texts.chain(images).collect())
        }
    };
    let body = ModerationRequest {
        input: input_value,
        model: input.model.as_deref().unwrap_or(DEFAULT_MODERATION_MODEL),
    };
    let answer: ModerationBody = fetch(transport, PROVIDER, api.post("/moderations", &body))?;
    let results: Vec<Verdict> = answer.results.into_iter().map(Verdict::from).collect();
    structured(&Moderation {
        model: answer.model,
        flagged: results.iter().any(|verdict| verdict.flagged),
        results,
    })
}

// ---- listModels ----

/// `listModels`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListModels {
    contains: Option<String>,
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModelList {
    data: Vec<Model>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Model {
    id: String,
    #[serde(default)]
    created: i64,
    #[serde(alias = "owned_by", default)]
    owned_by: String,
}

#[derive(Debug, Serialize)]
struct Models {
    models: Vec<Model>,
}

/// The models the key can use, newest first, optionally filtered.
pub fn list_models(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListModels,
) -> Result<ToolResponse, Failure> {
    if let Some(id) = &input.id {
        let path = format!("/models/{}", encode(id));
        let model: Model = fetch(transport, PROVIDER, api.get(&path))?;
        return structured(&Models {
            models: vec![model],
        });
    }
    let listed: ModelList = fetch(transport, PROVIDER, api.get("/models"))?;
    let needle = input.contains.as_deref().map(str::to_lowercase);
    let mut models: Vec<Model> = listed
        .data
        .into_iter()
        .filter(|model| {
            needle
                .as_deref()
                .is_none_or(|needle| model.id.to_lowercase().contains(needle))
        })
        .collect();
    models.sort_unstable_by(|a, b| b.created.cmp(&a.created).then_with(|| a.id.cmp(&b.id)));
    structured(&Models { models })
}

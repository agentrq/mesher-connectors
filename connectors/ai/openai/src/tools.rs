// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use std::collections::BTreeMap;

use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Api, PROVIDER};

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

// ---- createResponse ----

/// `createResponse`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateResponse {
    prompt: Option<String>,
    input: Option<Vec<Value>>,
    instructions: Option<String>,
    model: Option<String>,
    max_output_tokens: Option<u32>,
    temperature: Option<f64>,
    reasoning_effort: Option<String>,
    json_schema: Option<JsonSchema>,
}

/// The schema a JSON answer must match.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonSchema {
    name: String,
    schema: Value,
    #[serde(default = "strict_by_default")]
    strict: bool,
}

const fn strict_by_default() -> bool {
    true
}

/// The Responses API request body.
#[derive(Debug, Serialize)]
struct ResponseRequest<'a> {
    model: &'a str,
    input: ResponseInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    instructions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_output_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<Reasoning>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<TextFormat>,
    /// Nothing is kept at OpenAI: the tool is read-only.
    store: bool,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum ResponseInput {
    Prompt(String),
    Items(Vec<Value>),
}

#[derive(Debug, Serialize)]
struct Reasoning {
    effort: String,
}

#[derive(Debug, Serialize)]
struct TextFormat {
    format: JsonFormat,
}

#[derive(Debug, Serialize)]
struct JsonFormat {
    #[serde(rename = "type")]
    kind: &'static str,
    name: String,
    schema: Value,
    strict: bool,
}

/// The parts of a Responses API answer the tool reads.
#[derive(Debug, Deserialize)]
struct ResponseBody {
    id: String,
    model: String,
    status: String,
    #[serde(default)]
    output: Vec<OutputItem>,
    incomplete_details: Option<Incomplete>,
    #[serde(default)]
    usage: RawUsage,
}

#[derive(Debug, Deserialize)]
struct OutputItem {
    #[serde(default)]
    content: Vec<ContentPart>,
}

/// A part of a message: `output_text` with `text`, or `refusal`.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ContentPart {
    OutputText {
        text: String,
    },
    Refusal {
        refusal: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
struct Incomplete {
    reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    total_tokens: u64,
    output_tokens_details: Option<OutputDetails>,
}

#[derive(Debug, Deserialize)]
struct OutputDetails {
    #[serde(default)]
    reasoning_tokens: u64,
}

/// `createResponse`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    id: String,
    model: String,
    status: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    refusal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    incomplete_reason: Option<String>,
    usage: Usage,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_field_names,
    reason = "the token counts the API reports, named as it names them"
)]
struct Usage {
    input_tokens: u64,
    output_tokens: u64,
    reasoning_tokens: u64,
    total_tokens: u64,
}

impl From<RawUsage> for Usage {
    fn from(raw: RawUsage) -> Self {
        Self {
            input_tokens: raw.input_tokens,
            output_tokens: raw.output_tokens,
            reasoning_tokens: raw.output_tokens_details.map_or(0, |d| d.reasoning_tokens),
            total_tokens: raw.total_tokens,
        }
    }
}

/// Answers a prompt with the Responses API, after picking the model.
pub fn create_response(
    api: &Api,
    transport: &mut impl Transport,
    input: CreateResponse,
) -> Result<ToolResponse, Failure> {
    let prompt = match (input.prompt, input.input) {
        (Some(prompt), None) => ResponseInput::Prompt(prompt),
        (None, Some(items)) => ResponseInput::Items(items),
        _ => return Err(invalid("give either prompt or input")),
    };
    let wants_json = input.json_schema.is_some();
    let model = pick_model(api, transport, input.model)?;
    let body = ResponseRequest {
        model: &model,
        input: prompt,
        instructions: input.instructions,
        max_output_tokens: input.max_output_tokens,
        temperature: input.temperature,
        reasoning: input.reasoning_effort.map(|effort| Reasoning { effort }),
        text: input.json_schema.map(|schema| TextFormat {
            format: JsonFormat {
                kind: "json_schema",
                name: schema.name,
                schema: schema.schema,
                strict: schema.strict,
            },
        }),
        store: false,
    };
    let answer: ResponseBody = fetch(transport, PROVIDER, api.post("/responses", &body))?;
    structured(&summarise(answer, wants_json))
}

/// The tool's answer from the API's: the text joined, JSON parsed when a
/// schema asked for it.
fn summarise(body: ResponseBody, wants_json: bool) -> Answer {
    let mut text = String::new();
    let mut refusal: Option<String> = None;
    for part in body.output.into_iter().flat_map(|item| item.content) {
        match part {
            ContentPart::OutputText { text: chunk } => text.push_str(&chunk),
            ContentPart::Refusal { refusal: said } => {
                refusal.get_or_insert_with(String::new).push_str(&said);
            }
            ContentPart::Other => {}
        }
    }
    let json = wants_json
        .then(|| serde_json::from_str(&text).ok())
        .flatten();
    Answer {
        id: body.id,
        model: body.model,
        status: body.status,
        text,
        json,
        refusal,
        incomplete_reason: body.incomplete_details.and_then(|d| d.reason),
        usage: body.usage.into(),
    }
}

/// The model a call names, else the `default_model` input, else the newest
/// `gpt-N` model the key can list.
fn pick_model(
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
    input: Texts,
    model: Option<String>,
}

#[derive(Debug, Serialize)]
struct ModerationRequest<'a> {
    input: &'a Texts,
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
    input: &Moderate,
) -> Result<ToolResponse, Failure> {
    let body = ModerationRequest {
        input: &input.input,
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

fn invalid(why: &str) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(why.to_owned()))
}
// probe: CI picks only this connector

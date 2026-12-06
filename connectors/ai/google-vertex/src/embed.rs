// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `embed`: vectors from a Gemini embedding model, through `embedContent`
//! for one text or file and `batchEmbedContents` for several texts.

use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_connectors_vertex::content::FileInput;
use mesher_connectors_vertex::{Model, PROVIDER, invalid};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Vertex;

/// The embedding model unless a call names one.
pub const DEFAULT_EMBEDDING_MODEL: &str = "gemini-embedding-2";

/// The most texts one call embeds.
const MAX_TEXTS: usize = 250;

/// What the embeddings are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    RetrievalQuery,
    RetrievalDocument,
    SemanticSimilarity,
    Classification,
    Clustering,
    QuestionAnswering,
    FactVerification,
    CodeRetrievalQuery,
}

impl TaskType {
    fn api_name(self) -> &'static str {
        match self {
            Self::RetrievalQuery => "RETRIEVAL_QUERY",
            Self::RetrievalDocument => "RETRIEVAL_DOCUMENT",
            Self::SemanticSimilarity => "SEMANTIC_SIMILARITY",
            Self::Classification => "CLASSIFICATION",
            Self::Clustering => "CLUSTERING",
            Self::QuestionAnswering => "QUESTION_ANSWERING",
            Self::FactVerification => "FACT_VERIFICATION",
            Self::CodeRetrievalQuery => "CODE_RETRIEVAL_QUERY",
        }
    }
}

/// `embed`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Embed {
    text: Option<String>,
    #[serde(default)]
    texts: Vec<String>,
    file: Option<FileInput>,
    model: Option<String>,
    task_type: Option<TaskType>,
    title: Option<String>,
    output_dimensionality: Option<u32>,
    auto_truncate: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmbeddingBody {
    #[serde(default)]
    values: Vec<f64>,
    truncated: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OneBody {
    #[serde(default)]
    embedding: EmbeddingBody,
    truncated: Option<bool>,
    #[serde(default)]
    usage_metadata: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchBody {
    #[serde(default)]
    embeddings: Vec<EmbeddingBody>,
    #[serde(default)]
    usage_metadata: Value,
}

/// One input's vector.
#[derive(Debug, Serialize)]
struct Embedding {
    values: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    truncated: Option<bool>,
}

/// `embed`'s answer.
#[expect(clippy::struct_field_names, reason = "the output schema's names")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Embeddings {
    model: String,
    dimensions: usize,
    embeddings: Vec<Embedding>,
    #[serde(skip_serializing_if = "Value::is_null")]
    usage: Value,
}

/// Embeds a text, several texts, or a file.
pub fn embed(
    at: &Vertex,
    transport: &mut impl Transport,
    input: Embed,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model, DEFAULT_EMBEDDING_MODEL)?;
    let mut config = Map::new();
    if let Some(task) = input.task_type {
        config.insert("taskType".into(), json!(task.api_name()));
    }
    if let Some(title) = input.title {
        config.insert("title".into(), json!(title));
    }
    if let Some(size) = input.output_dimensionality {
        config.insert("outputDimensionality".into(), json!(size));
    }
    if let Some(truncate) = input.auto_truncate {
        config.insert("autoTruncate".into(), json!(truncate));
    }
    let request = |part: Value| {
        let mut request = Map::new();
        request.insert("content".into(), json!({ "parts": [part] }));
        if !config.is_empty() {
            request.insert("embedContentConfig".into(), Value::Object(config.clone()));
        }
        request
    };
    let (embeddings, usage) = match (input.text, input.texts.is_empty(), input.file) {
        (Some(text), true, None) => one(at, transport, &model, request(json!({ "text": text })))?,
        (None, true, Some(file)) => one(at, transport, &model, request(file.part("file")?))?,
        (None, false, None) => {
            if input.texts.len() > MAX_TEXTS {
                return Err(invalid(format!("texts: at most {MAX_TEXTS} per call")));
            }
            let requests: Vec<Value> = input
                .texts
                .into_iter()
                .map(|text| Value::Object(request(json!({ "text": text }))))
                .collect();
            let answer: BatchBody = fetch(
                transport,
                PROVIDER,
                at.api.post(
                    &model,
                    "batchEmbedContents",
                    &json!({ "requests": requests }),
                ),
            )?;
            let embeddings = answer
                .embeddings
                .into_iter()
                .map(|embedding| Embedding {
                    values: embedding.values,
                    truncated: embedding.truncated,
                })
                .collect();
            (embeddings, answer.usage_metadata)
        }
        _ => return Err(invalid("give exactly one of text, texts or file")),
    };
    structured(&Embeddings {
        model: model.id,
        dimensions: embeddings.first().map_or(0, |e: &Embedding| e.values.len()),
        embeddings,
        usage,
    })
}

/// One `embedContent` call.
fn one(
    at: &Vertex,
    transport: &mut impl Transport,
    model: &Model,
    request: Map<String, Value>,
) -> Result<(Vec<Embedding>, Value), Failure> {
    let answer: OneBody = fetch(
        transport,
        PROVIDER,
        at.api.post(model, "embedContent", &Value::Object(request)),
    )?;
    Ok((
        vec![Embedding {
            values: answer.embedding.values,
            truncated: answer.truncated.or(answer.embedding.truncated),
        }],
        answer.usage_metadata,
    ))
}

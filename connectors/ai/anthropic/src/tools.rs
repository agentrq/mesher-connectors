// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Api, PROVIDER};

/// Output tokens a message may use unless a call says otherwise.
pub const DEFAULT_MAX_TOKENS: u32 = 4096;

/// The listing of every model, newest first, in one page.
const MODELS_PATH: &str = "/v1/models?limit=1000";

/// The model family picked when a call names no model.
const PREFERRED_LINE: &str = "sonnet";

/// A conversation: one prompt or the turns so far, for whichever model.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
    prompt: Option<String>,
    messages: Option<Vec<Turn>>,
    system: Option<String>,
    model: Option<String>,
}

/// One turn of a conversation.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    role: Role,
    content: Value,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    User,
    Assistant,
}

impl Conversation {
    /// The turns to send and the model to send them to.
    fn into_parts(
        self,
        api: &Api,
        transport: &mut impl Transport,
    ) -> Result<(Vec<Turn>, Option<String>, String), Failure> {
        let messages = match (self.prompt, self.messages) {
            (Some(prompt), None) => vec![Turn {
                role: Role::User,
                content: Value::String(prompt),
            }],
            (None, Some(messages)) => messages,
            _ => {
                return Err(Failure::Connector(ConnectorError::InvalidInput(
                    "give either prompt or messages".into(),
                )));
            }
        };
        let model = pick_model(api, transport, self.model)?;
        Ok((messages, self.system, model))
    }
}

// ---- createMessage ----

/// `createMessage`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateMessage {
    prompt: Option<String>,
    messages: Option<Vec<Turn>>,
    system: Option<String>,
    model: Option<String>,
    max_tokens: Option<u32>,
    temperature: Option<f64>,
    stop_sequences: Option<Vec<String>>,
    effort: Option<String>,
    #[serde(default)]
    thinking: bool,
    json_schema: Option<Value>,
}

/// The Messages API request body.
#[derive(Debug, Serialize)]
struct MessageRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    messages: &'a [Turn],
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_sequences: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thinking: Option<Thinking>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_config: Option<OutputConfig>,
}

#[derive(Debug, Serialize)]
struct Thinking {
    #[serde(rename = "type")]
    kind: &'static str,
}

#[derive(Debug, Serialize)]
struct OutputConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<JsonFormat>,
}

#[derive(Debug, Serialize)]
struct JsonFormat {
    #[serde(rename = "type")]
    kind: &'static str,
    schema: Value,
}

/// The parts of a Messages API answer the tool reads.
#[derive(Debug, Deserialize)]
struct MessageBody {
    id: String,
    model: String,
    #[serde(default)]
    stop_reason: String,
    #[serde(default)]
    content: Vec<Block>,
    #[serde(default)]
    usage: Usage,
}

/// A content block: `text`, or one the tool does not show (thinking, tools).
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Block {
    Text {
        text: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
#[expect(
    clippy::struct_field_names,
    reason = "the token counts the API reports, named as it names them"
)]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
}

/// `createMessage`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    id: String,
    model: String,
    stop_reason: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<Value>,
    usage: Usage,
}

/// Answers a prompt or conversation, after picking the model.
pub fn create_message(
    api: &Api,
    transport: &mut impl Transport,
    input: CreateMessage,
) -> Result<ToolResponse, Failure> {
    let conversation = Conversation {
        prompt: input.prompt,
        messages: input.messages,
        system: input.system,
        model: input.model,
    };
    let (messages, system, model) = conversation.into_parts(api, transport)?;
    let wants_json = input.json_schema.is_some();
    let output_config = (input.effort.is_some() || wants_json).then(|| OutputConfig {
        effort: input.effort,
        format: input.json_schema.map(|schema| JsonFormat {
            kind: "json_schema",
            schema,
        }),
    });
    let body = MessageRequest {
        model: &model,
        max_tokens: input.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
        messages: &messages,
        system: system.as_deref(),
        temperature: input.temperature,
        stop_sequences: input.stop_sequences,
        thinking: input.thinking.then_some(Thinking { kind: "adaptive" }),
        output_config,
    };
    let answer: MessageBody = fetch(transport, PROVIDER, api.post("/v1/messages", &body))?;
    let text: String = answer
        .content
        .into_iter()
        .filter_map(|block| match block {
            Block::Text { text } => Some(text),
            Block::Other => None,
        })
        .collect();
    let json = wants_json
        .then(|| serde_json::from_str(&text).ok())
        .flatten();
    structured(&Answer {
        id: answer.id,
        model: answer.model,
        stop_reason: answer.stop_reason,
        text,
        json,
        usage: answer.usage,
    })
}

// ---- countTokens ----

#[derive(Debug, Serialize)]
struct CountRequest<'a> {
    model: &'a str,
    messages: &'a [Turn],
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
struct CountBody {
    input_tokens: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Count {
    model: String,
    input_tokens: u64,
}

/// Counts a conversation's input tokens for the model.
pub fn count_tokens(
    api: &Api,
    transport: &mut impl Transport,
    input: Conversation,
) -> Result<ToolResponse, Failure> {
    let (messages, system, model) = input.into_parts(api, transport)?;
    let body = CountRequest {
        model: &model,
        messages: &messages,
        system: system.as_deref(),
    };
    let counted: CountBody = fetch(
        transport,
        PROVIDER,
        api.post("/v1/messages/count_tokens", &body),
    )?;
    structured(&Count {
        model,
        input_tokens: counted.input_tokens,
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
#[serde(rename_all(serialize = "camelCase"))]
struct Model {
    id: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u64>,
    #[serde(default, skip_serializing)]
    line: Option<String>,
}

#[derive(Debug, Serialize)]
struct Models {
    models: Vec<Model>,
}

/// Every model the key can use, newest first as the API lists them.
fn models(api: &Api, transport: &mut impl Transport) -> Result<Vec<Model>, Failure> {
    let listed: ModelList = fetch(transport, PROVIDER, api.get(MODELS_PATH))?;
    Ok(listed.data)
}

/// The models the key can use, newest first, optionally filtered.
pub fn list_models(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListModels,
) -> Result<ToolResponse, Failure> {
    let needle = input.contains.as_deref().map(str::to_lowercase);
    let models: Vec<Model> = models(api, transport)?
        .into_iter()
        .filter(|model| {
            needle.as_deref().is_none_or(|needle| {
                model.id.to_lowercase().contains(needle)
                    || model.display_name.to_lowercase().contains(needle)
            })
        })
        .collect();
    structured(&Models { models })
}

/// The model a call names, else the `default_model` input, else the newest
/// Sonnet model (or the newest model when there is none).
fn pick_model(
    api: &Api,
    transport: &mut impl Transport,
    named: Option<String>,
) -> Result<String, Failure> {
    if let Some(model) = named.or_else(|| api.default_model.clone()) {
        return Ok(model);
    }
    let listed = models(api, transport)?;
    let preferred = listed.iter().position(|model| {
        model.line.as_deref() == Some(PREFERRED_LINE) || model.id.contains(PREFERRED_LINE)
    });
    listed
        .into_iter()
        .nth(preferred.unwrap_or(0))
        .map(|model| model.id)
        .ok_or_else(|| {
            Failure::Connector(ConnectorError::InvalidInput(
                "no model given and the key lists none: pass model".into(),
            ))
        })
}

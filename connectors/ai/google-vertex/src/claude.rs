// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createClaudeMessage`: Anthropic's Messages API on Vertex AI, through
//! `publishers/anthropic/models/<model>:rawPredict`. The body is the
//! Messages API's, with `anthropic_version` in it and no `model`.

use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_connectors_vertex::{API_VERSION, Api, PROVIDER, invalid};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{Vertex, partner_model};

/// The `anthropic_version` every Claude request on Vertex AI carries.
pub const CLAUDE_VERSION: &str = "vertex-2023-10-16";

/// The Claude model unless a call or the `claude_model` input names one.
pub const DEFAULT_CLAUDE_MODEL: &str = "claude-opus-5-5";

/// The most tokens Claude writes unless a call says otherwise.
const DEFAULT_MAX_TOKENS: u32 = 16_000;

/// How hard Claude works on an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

/// `createClaudeMessage`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateMessage {
    prompt: Option<String>,
    messages: Option<Vec<Value>>,
    system: Option<Value>,
    model: Option<String>,
    max_tokens: Option<u32>,
    effort: Option<Effort>,
    json_schema: Option<Value>,
    #[serde(default)]
    tools: Vec<Value>,
    tool_choice: Option<Value>,
    #[serde(default)]
    stop_sequences: Vec<String>,
    thinking: Option<Value>,
    extra: Option<Map<String, Value>>,
}

/// The parts of a Messages answer the tool reads.
#[derive(Debug, Deserialize)]
struct MessageBody {
    id: Option<String>,
    model: Option<String>,
    #[serde(default)]
    content: Vec<Value>,
    stop_reason: Option<String>,
    stop_details: Option<Value>,
    #[serde(default = "empty")]
    usage: Value,
}

/// A tool call Claude made, for the caller to run.
#[derive(Debug, Serialize)]
struct ToolUse {
    id: Value,
    name: Value,
    input: Value,
}

/// `createClaudeMessage`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    stop_reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_details: Option<Value>,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tool_uses: Vec<ToolUse>,
    usage: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Vec<Value>>,
}

/// The conversation: `prompt` as one user turn, or `messages` as given.
pub fn prompt_messages(
    prompt: Option<String>,
    messages: Option<Vec<Value>>,
) -> Result<Vec<Value>, Failure> {
    match (prompt, messages) {
        (Some(prompt), None) => Ok(vec![json!({ "role": "user", "content": prompt })]),
        (None, Some(messages)) if !messages.is_empty() => Ok(messages),
        _ => Err(invalid("give either prompt or messages")),
    }
}

/// Asks a Claude model on Vertex AI.
pub fn create_message(
    at: &Vertex,
    transport: &mut impl Transport,
    input: CreateMessage,
) -> Result<ToolResponse, Failure> {
    if input
        .json_schema
        .as_ref()
        .is_some_and(|schema| !schema.is_object())
    {
        return Err(invalid("jsonSchema must be a JSON Schema object"));
    }
    let model = partner_model(input.model, &at.claude_model, "anthropic")?;
    let mut body = Map::new();
    body.insert("anthropic_version".into(), json!(CLAUDE_VERSION));
    body.insert(
        "messages".into(),
        Value::Array(prompt_messages(input.prompt, input.messages)?),
    );
    body.insert(
        "max_tokens".into(),
        json!(input.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS)),
    );
    if let Some(system) = input.system {
        body.insert("system".into(), system);
    }
    let mut output = Map::new();
    if let Some(effort) = input.effort {
        output.insert("effort".into(), json!(effort));
    }
    let wants_json = input.json_schema.is_some();
    if let Some(schema) = input.json_schema {
        output.insert(
            "format".into(),
            json!({ "type": "json_schema", "schema": schema }),
        );
    }
    if !output.is_empty() {
        body.insert("output_config".into(), Value::Object(output));
    }
    if !input.tools.is_empty() {
        body.insert("tools".into(), Value::Array(input.tools));
    }
    if let Some(choice) = input.tool_choice {
        body.insert("tool_choice".into(), choice);
    }
    if !input.stop_sequences.is_empty() {
        body.insert("stop_sequences".into(), json!(input.stop_sequences));
    }
    if let Some(thinking) = input.thinking {
        body.insert("thinking".into(), thinking);
    }
    body.extend(input.extra.unwrap_or_default());

    let url = at.url(API_VERSION, &format!("{}:rawPredict", model.path));
    let answer: MessageBody = fetch(transport, PROVIDER, Api::post_to(url, &Value::Object(body)))?;
    let mut text = String::new();
    let mut tool_uses = Vec::new();
    let mut plain = true;
    for block in &answer.content {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                text.push_str(
                    block
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                );
            }
            Some("thinking") => {}
            Some("tool_use") => {
                plain = false;
                tool_uses.push(ToolUse {
                    id: block.get("id").cloned().unwrap_or_default(),
                    name: block.get("name").cloned().unwrap_or_default(),
                    input: block.get("input").cloned().unwrap_or_else(|| json!({})),
                });
            }
            _ => plain = false,
        }
    }
    let json = wants_json
        .then(|| serde_json::from_str::<Value>(&text).ok())
        .flatten();
    structured(&Message {
        model: answer.model.unwrap_or(model.id),
        id: answer.id,
        stop_reason: answer.stop_reason.unwrap_or_default(),
        stop_details: answer.stop_details.filter(|details| !details.is_null()),
        text,
        json,
        tool_uses,
        usage: answer.usage,
        content: (!plain).then_some(answer.content),
    })
}

/// An empty object, for an answer without usage.
fn empty() -> Value {
    json!({})
}

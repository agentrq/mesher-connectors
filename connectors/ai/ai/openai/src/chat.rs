// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createChatCompletion`, the Chat Completions API (with audio output as
//! an audio block), and `decide`, the Decisions API's classification and
//! scoring questions.

use mesher_connectors_kit::media::{media_block, structured_with};
use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::common::{RawUsage, Usage, decoded_len};
use crate::tools::pick_model;
use crate::{Api, PROVIDER, invalid};

/// The model `decide` uses unless a call names one: the only one the
/// Decisions API takes.
pub const DEFAULT_DECISION_MODEL: &str = "gpt-6-luna";

/// `createChatCompletion`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateChatCompletion {
    prompt: Option<String>,
    messages: Option<Vec<Value>>,
    instructions: Option<String>,
    model: Option<String>,
    max_completion_tokens: Option<u32>,
    temperature: Option<f64>,
    reasoning_effort: Option<String>,
    verbosity: Option<String>,
    json_schema: Option<Value>,
    tools: Option<Vec<Value>>,
    tool_choice: Option<Value>,
    stop: Option<Value>,
    seed: Option<i64>,
    audio: Option<Value>,
    modalities: Option<Vec<String>>,
    web_search_options: Option<Value>,
    store: Option<bool>,
    metadata: Option<Value>,
    service_tier: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Completion {
    id: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    choices: Vec<Choice>,
    #[serde(default)]
    usage: RawUsage,
}

#[derive(Debug, Deserialize)]
struct Choice {
    finish_reason: Option<String>,
    message: Message,
}

#[derive(Debug, Deserialize)]
struct Message {
    content: Option<String>,
    refusal: Option<String>,
    #[serde(default)]
    tool_calls: Vec<Value>,
    #[serde(default)]
    annotations: Vec<Value>,
    audio: Option<Audio>,
}

#[derive(Debug, Deserialize)]
struct Audio {
    id: String,
    data: String,
    #[serde(default)]
    transcript: String,
    expires_at: Option<i64>,
}

/// `createChatCompletion`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatAnswer {
    id: String,
    model: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    refusal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    finish_reason: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tool_calls: Vec<ToolCall>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    citations: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio: Option<AudioSummary>,
    usage: Usage,
}

#[derive(Debug, Serialize)]
struct ToolCall {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioSummary {
    id: String,
    transcript: String,
    mime_type: String,
    bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<i64>,
}

/// Answers messages with the Chat Completions API.
pub fn create_chat_completion(
    api: &Api,
    transport: &mut impl Transport,
    input: CreateChatCompletion,
) -> Result<ToolResponse, Failure> {
    let mut messages = match (input.prompt, input.messages) {
        (Some(prompt), None) => vec![json!({ "role": "user", "content": prompt })],
        (None, Some(messages)) => messages,
        _ => return Err(invalid("give either prompt or messages")),
    };
    if let Some(instructions) = input.instructions {
        messages.insert(0, json!({ "role": "developer", "content": instructions }));
    }
    let wants_json = input.json_schema.is_some();
    let audio_format = input
        .audio
        .as_ref()
        .and_then(|audio| audio.get("format"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let model = pick_model(api, transport, input.model)?;
    let mut body = Map::new();
    body.insert("model".into(), Value::String(model));
    body.insert("messages".into(), Value::Array(messages));
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            body.insert(key.to_owned(), value);
        }
    };
    put(
        "max_completion_tokens",
        input.max_completion_tokens.map(Value::from),
    );
    put("temperature", input.temperature.map(Value::from));
    put(
        "reasoning_effort",
        input.reasoning_effort.map(Value::String),
    );
    put("verbosity", input.verbosity.map(Value::String));
    put(
        "response_format",
        input
            .json_schema
            .map(|schema| json!({ "type": "json_schema", "json_schema": schema })),
    );
    put("tools", input.tools.map(Value::from));
    put("tool_choice", input.tool_choice);
    put("stop", input.stop);
    put("seed", input.seed.map(Value::from));
    put("audio", input.audio);
    put("modalities", input.modalities.map(Value::from));
    put("web_search_options", input.web_search_options);
    put("store", input.store.map(Value::Bool));
    put("metadata", input.metadata);
    put("service_tier", input.service_tier.map(Value::String));
    let answer: Completion = fetch(transport, PROVIDER, api.post("/chat/completions", &body))?;
    let Some(choice) = answer.choices.into_iter().next() else {
        return Err(Failure::Connector(mesher_sdk::ConnectorError::Upstream(
            format!("{PROVIDER} answered with no choice"),
        )));
    };
    let message = choice.message;
    let text = message.content.unwrap_or_default();
    let mut blocks = Vec::new();
    let audio = message.audio.map(|audio| {
        let mime = audio_mime(audio_format.as_deref());
        blocks.push(media_block("", &mime, &audio.data));
        AudioSummary {
            id: audio.id,
            transcript: audio.transcript,
            bytes: decoded_len(&audio.data),
            mime_type: mime,
            expires_at: audio.expires_at,
        }
    });
    let reply = ChatAnswer {
        id: answer.id,
        model: answer.model,
        json: wants_json
            .then(|| serde_json::from_str(&text).ok())
            .flatten(),
        text,
        refusal: message.refusal,
        finish_reason: choice.finish_reason,
        tool_calls: message.tool_calls.iter().map(tool_call).collect(),
        citations: message
            .annotations
            .iter()
            .filter_map(|note| note.get("url_citation"))
            .map(|cite| json!({ "url": cite.get("url"), "title": cite.get("title") }))
            .collect(),
        audio,
        usage: answer.usage.into(),
    };
    structured_with(&reply, blocks)
}

/// A function (or custom) tool call: its id, name and arguments.
fn tool_call(call: &Value) -> ToolCall {
    let text = |pointer: &str| {
        call.pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let (name, arguments) = if call.get("custom").is_some() {
        (text("/custom/name"), text("/custom/input"))
    } else {
        (text("/function/name"), text("/function/arguments"))
    };
    ToolCall {
        id: text("/id"),
        name,
        arguments,
    }
}

/// The media type of chat audio in `format` (`wav` unless named).
fn audio_mime(format: Option<&str>) -> String {
    match format.unwrap_or("wav") {
        "mp3" => "audio/mpeg".to_owned(),
        "pcm16" => "audio/pcm".to_owned(),
        other => format!("audio/{other}"),
    }
}

// ---- decide ----

/// `decide`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Decide {
    input: Value,
    questions: Vec<Value>,
    model: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Decision {
    #[serde(default)]
    model: String,
    #[serde(default)]
    answers: Vec<Value>,
    #[serde(default)]
    usage: RawUsage,
}

#[derive(Debug, Serialize)]
struct Decided {
    model: String,
    answers: Vec<Value>,
    usage: Usage,
}

/// Asks the Decisions API the questions about the input.
pub fn decide(
    api: &Api,
    transport: &mut impl Transport,
    input: &Decide,
) -> Result<ToolResponse, Failure> {
    let body = json!({
        "model": input.model.as_deref().unwrap_or(DEFAULT_DECISION_MODEL),
        "input": &input.input,
        "questions": &input.questions,
    });
    let answer: Decision = fetch(transport, PROVIDER, api.post("/decisions", &body))?;
    structured(&Decided {
        model: answer.model,
        answers: answer.answers,
        usage: answer.usage.into(),
    })
}

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `chatCompletions`: the OpenAI-compatible endpoint
//! (`endpoints/openapi/chat/completions`), which serves Gemini and the
//! partner and open models (Llama, `DeepSeek`, gpt-oss, Mistral, Grok),
//! each named `<publisher>/<model>`.

use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_connectors_vertex::{API_VERSION, Api, PROVIDER, invalid, is_name};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Vertex;

/// `chatCompletions`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChatCompletions {
    prompt: Option<String>,
    messages: Option<Vec<Value>>,
    system: Option<String>,
    model: Option<String>,
    max_tokens: Option<u32>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    json_schema: Option<Value>,
    #[serde(default)]
    tools: Vec<Value>,
    tool_choice: Option<Value>,
    #[serde(default)]
    stop: Vec<String>,
    seed: Option<i64>,
    extra: Option<Map<String, Value>>,
}

#[derive(Debug, Deserialize)]
struct CompletionBody {
    id: Option<String>,
    model: Option<String>,
    #[serde(default)]
    choices: Vec<Choice>,
    #[serde(default = "empty")]
    usage: Value,
}

#[derive(Debug, Deserialize)]
struct Choice {
    #[serde(default)]
    message: Map<String, Value>,
    finish_reason: Option<String>,
}

/// `chatCompletions`' answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Completion {
    model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    finish_reason: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tool_calls: Vec<Value>,
    usage: Value,
}

/// The model as the endpoint names it: `<publisher>/<model>`, such as
/// `meta/llama-4-maverick-17b-128e-instruct-maas`; a bare id is Google's,
/// and `publishers/<publisher>/models/<model>` the same model.
fn chat_model(given: Option<String>, default: &str) -> Result<String, Failure> {
    let given = given.unwrap_or_else(|| default.to_owned());
    let name = match given.strip_prefix("publishers/") {
        Some(rest) => rest.replacen("/models/", "/", 1),
        None if given.contains('/') => given,
        None => format!("google/{given}"),
    };
    match name.split_once('/') {
        Some((publisher, id)) if is_name(publisher) && is_name(id) => Ok(name),
        _ => Err(invalid(format!(
            "model {name}: use <publisher>/<model>, such as google/gemini-3.8-flash"
        ))),
    }
}

/// Asks a model through the OpenAI-compatible Chat Completions endpoint.
pub fn chat_completions(
    at: &Vertex,
    transport: &mut impl Transport,
    input: ChatCompletions,
) -> Result<ToolResponse, Failure> {
    if input
        .json_schema
        .as_ref()
        .is_some_and(|schema| !schema.is_object())
    {
        return Err(invalid("jsonSchema must be a JSON Schema object"));
    }
    let model = chat_model(input.model, &at.api.text_model)?;
    let mut messages = Vec::new();
    if let Some(system) = input.system {
        messages.push(json!({ "role": "system", "content": system }));
    }
    match (input.prompt, input.messages) {
        (Some(prompt), None) => messages.push(json!({ "role": "user", "content": prompt })),
        (None, Some(given)) if !given.is_empty() => messages.extend(given),
        _ => return Err(invalid("give either prompt or messages")),
    }
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("messages".into(), Value::Array(messages));
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            body.insert(key.to_owned(), value);
        }
    };
    put("max_tokens", input.max_tokens.map(Value::from));
    put("temperature", input.temperature.map(Value::from));
    put("top_p", input.top_p.map(Value::from));
    put("seed", input.seed.map(Value::from));
    put("stop", (!input.stop.is_empty()).then(|| json!(input.stop)));
    put(
        "tools",
        (!input.tools.is_empty()).then(|| Value::Array(input.tools)),
    );
    put("tool_choice", input.tool_choice);
    let wants_json = input.json_schema.is_some();
    put(
        "response_format",
        input.json_schema.map(|schema| {
            json!({ "type": "json_schema", "json_schema": { "name": "answer", "schema": schema } })
        }),
    );
    body.extend(input.extra.unwrap_or_default());

    let url = at.url(API_VERSION, "endpoints/openapi/chat/completions");
    let answer: CompletionBody =
        fetch(transport, PROVIDER, Api::post_to(url, &Value::Object(body)))?;
    let choice = answer.choices.into_iter().next();
    let (mut message, finish_reason) = choice.map_or_else(
        || (Map::new(), String::new()),
        |choice| (choice.message, choice.finish_reason.unwrap_or_default()),
    );
    let text = match message.remove("content") {
        Some(Value::String(text)) => text,
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect(),
        _ => String::new(),
    };
    let reasoning = message
        .remove("reasoning_content")
        .and_then(|reasoning| reasoning.as_str().map(str::to_owned));
    let tool_calls = match message.remove("tool_calls") {
        Some(Value::Array(calls)) => calls,
        _ => Vec::new(),
    };
    let json = wants_json
        .then(|| serde_json::from_str::<Value>(&text).ok())
        .flatten();
    structured(&Completion {
        model: answer.model.unwrap_or(model),
        id: answer.id,
        finish_reason,
        text,
        json,
        reasoning,
        tool_calls,
        usage: answer.usage,
    })
}

/// An empty object, for an answer without usage.
fn empty() -> Value {
    json!({})
}

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `countTokens`: a Gemini model's count (`countTokens`, and with
//! `showTokens` the tokens themselves from `computeTokens`), or a Claude
//! model's (`count-tokens:rawPredict`).

use mesher_connectors_kit::media::decode_base64;
use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_connectors_vertex::content::{Ask, FileInput};
use mesher_connectors_vertex::generate::{BuiltInTool, CountBody, tools};
use mesher_connectors_vertex::{API_VERSION, Api, Model, PROVIDER, invalid};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::claude::{CLAUDE_VERSION, prompt_messages};
use crate::{Vertex, is_claude};

/// `countTokens`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountTokens {
    prompt: Option<String>,
    contents: Option<Vec<Map<String, Value>>>,
    messages: Option<Vec<Value>>,
    system_instruction: Option<String>,
    model: Option<String>,
    file: Option<FileInput>,
    #[serde(default)]
    files: Vec<FileInput>,
    #[serde(default)]
    built_in_tools: Vec<BuiltInTool>,
    #[serde(default)]
    functions: Vec<Value>,
    #[serde(default)]
    tools: Vec<Value>,
    #[serde(default)]
    show_tokens: bool,
}

/// `countTokens`' answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Count {
    model: String,
    total_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_billable_characters: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    prompt_tokens_details: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tokens: Option<Vec<Tokens>>,
}

/// One turn's tokens, as `computeTokens` lists them.
#[expect(clippy::struct_field_names, reason = "the output schema's names")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Tokens {
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<String>,
    tokens: Vec<String>,
    token_ids: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ComputeBody {
    #[serde(default)]
    tokens_info: Vec<TokensInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TokensInfo {
    role: Option<String>,
    #[serde(default)]
    tokens: Vec<String>,
    #[serde(default)]
    token_ids: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct ClaudeCount {
    input_tokens: u64,
}

/// Counts a prompt's or conversation's tokens for a Gemini or Claude model.
pub fn count_tokens(
    at: &Vertex,
    transport: &mut impl Transport,
    input: CountTokens,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model.clone(), &at.api.text_model)?;
    if is_claude(&model) {
        return count_claude(at, transport, input, model.id);
    }
    if input.messages.is_some() || !input.tools.is_empty() {
        return Err(invalid(
            "messages and tools are for Claude models; give a Gemini model prompt or contents, functions and builtInTools",
        ));
    }
    let ask = Ask {
        prompt: input.prompt,
        contents: input.contents,
        system_instruction: input.system_instruction,
        file: input.file,
        files: input.files,
        names: None,
    };
    let mut body = ask.body()?;
    let contents = body.get("contents").cloned().unwrap_or_default();
    if let Some(tools) = tools(&input.built_in_tools, &input.functions) {
        body.insert("tools".into(), tools);
    }
    let counted: CountBody = fetch(
        transport,
        PROVIDER,
        at.api.post(&model, "countTokens", &Value::Object(body)),
    )?;
    let tokens = if input.show_tokens {
        let computed: ComputeBody = fetch(
            transport,
            PROVIDER,
            at.api
                .post(&model, "computeTokens", &json!({ "contents": contents })),
        )?;
        Some(
            computed
                .tokens_info
                .into_iter()
                .map(|info| Tokens {
                    role: info.role,
                    tokens: info.tokens.iter().map(|token| readable(token)).collect(),
                    token_ids: info.token_ids,
                })
                .collect(),
        )
    } else {
        None
    };
    structured(&Count {
        model: model.id,
        total_tokens: counted.total_tokens,
        total_billable_characters: counted.total_billable_characters,
        prompt_tokens_details: counted.prompt_tokens_details,
        tokens,
    })
}

/// A token as `computeTokens` sends it, base64 bytes, as text.
fn readable(token: &str) -> String {
    decode_base64("token", token).map_or_else(
        |_| token.to_owned(),
        |bytes| String::from_utf8_lossy(&bytes).into_owned(),
    )
}

/// Counts a Claude conversation through `count-tokens:rawPredict`.
fn count_claude(
    at: &Vertex,
    transport: &mut impl Transport,
    input: CountTokens,
    model: String,
) -> Result<ToolResponse, Failure> {
    if input.contents.is_some()
        || input.file.is_some()
        || !input.files.is_empty()
        || !input.built_in_tools.is_empty()
        || !input.functions.is_empty()
        || input.show_tokens
    {
        return Err(invalid(
            "for a Claude model give prompt or messages, systemInstruction and tools; contents, files, builtInTools, functions and showTokens are for Gemini models",
        ));
    }
    let mut body = Map::new();
    body.insert("anthropic_version".into(), json!(CLAUDE_VERSION));
    body.insert("model".into(), json!(model));
    body.insert(
        "messages".into(),
        Value::Array(prompt_messages(input.prompt, input.messages)?),
    );
    if let Some(system) = input.system_instruction {
        body.insert("system".into(), json!(system));
    }
    if !input.tools.is_empty() {
        body.insert("tools".into(), Value::Array(input.tools));
    }
    let url = at.url(
        API_VERSION,
        "publishers/anthropic/models/count-tokens:rawPredict",
    );
    let counted: ClaudeCount = fetch(transport, PROVIDER, Api::post_to(url, &Value::Object(body)))?;
    structured(&Count {
        model,
        total_tokens: counted.input_tokens,
        total_billable_characters: None,
        prompt_tokens_details: Vec::new(),
        tokens: None,
    })
}

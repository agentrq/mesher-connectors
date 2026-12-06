// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `generateContent` and `countTokens`, and the answer reading
//! `generateImage` shares with them.

use mesher_connectors_kit::media::{media_block, structured_with};
use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::content::{Ask, FileInput};
use crate::{Api, Model, PROVIDER, invalid};

/// A tool Google runs for the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltInTool {
    /// Grounding in Google Search.
    GoogleSearch,
    /// Python the model writes and Google runs.
    CodeExecution,
    /// Reading the URLs in the prompt.
    UrlContext,
    /// Grounding in Google Maps.
    GoogleMaps,
}

impl BuiltInTool {
    /// The tool's entry in the request's `tools`.
    fn definition(self) -> Value {
        let name = match self {
            Self::GoogleSearch => "googleSearch",
            Self::CodeExecution => "codeExecution",
            Self::UrlContext => "urlContext",
            Self::GoogleMaps => "googleMaps",
        };
        json!({ name: {} })
    }
}

/// The request's `tools`: Google's tools, then the caller's functions.
#[must_use]
pub fn tools(built_in: &[BuiltInTool], functions: &[Value]) -> Option<Value> {
    let mut tools: Vec<Value> = built_in.iter().map(|tool| tool.definition()).collect();
    if !functions.is_empty() {
        tools.push(json!({ "functionDeclarations": functions }));
    }
    (!tools.is_empty()).then_some(Value::Array(tools))
}

/// How much the model thinks before it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingLevel {
    /// `MINIMAL`.
    Minimal,
    /// `LOW`.
    Low,
    /// `MEDIUM`.
    Medium,
    /// `HIGH`.
    High,
    /// `XHIGH`.
    Xhigh,
}

impl ThinkingLevel {
    fn api_name(self) -> &'static str {
        match self {
            Self::Minimal => "MINIMAL",
            Self::Low => "LOW",
            Self::Medium => "MEDIUM",
            Self::High => "HIGH",
            Self::Xhigh => "XHIGH",
        }
    }
}

/// How finely the model sees images and video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaResolution {
    /// `MEDIA_RESOLUTION_LOW`.
    Low,
    /// `MEDIA_RESOLUTION_MEDIUM`.
    Medium,
    /// `MEDIA_RESOLUTION_HIGH`.
    High,
}

impl MediaResolution {
    fn api_name(self) -> &'static str {
        match self {
            Self::Low => "MEDIA_RESOLUTION_LOW",
            Self::Medium => "MEDIA_RESOLUTION_MEDIUM",
            Self::High => "MEDIA_RESOLUTION_HIGH",
        }
    }
}

// ---- generateContent ----

/// `generateContent`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerateContent {
    prompt: Option<String>,
    contents: Option<Vec<Map<String, Value>>>,
    system_instruction: Option<String>,
    model: Option<String>,
    file: Option<FileInput>,
    #[serde(default)]
    files: Vec<FileInput>,
    json_schema: Option<Value>,
    #[serde(default)]
    built_in_tools: Vec<BuiltInTool>,
    #[serde(default)]
    functions: Vec<Value>,
    tool_config: Option<Value>,
    thinking_level: Option<ThinkingLevel>,
    thinking_budget: Option<i64>,
    include_thoughts: Option<bool>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    max_output_tokens: Option<u32>,
    #[serde(default)]
    stop_sequences: Vec<String>,
    seed: Option<i64>,
    media_resolution: Option<MediaResolution>,
    safety_settings: Option<Vec<Value>>,
    generation_config: Option<Map<String, Value>>,
    extra: Option<Map<String, Value>>,
}

/// Answers a prompt or a conversation with a Gemini model.
///
/// # Errors
///
/// An invalid input, or the API's refusal as a tool error.
pub fn generate_content(
    api: &Api,
    transport: &mut impl Transport,
    input: GenerateContent,
) -> Result<ToolResponse, Failure> {
    if input
        .json_schema
        .as_ref()
        .is_some_and(|schema| !schema.is_object())
    {
        return Err(invalid("jsonSchema must be a JSON Schema object"));
    }
    let model = Model::pick(input.model, &api.text_model)?;
    let ask = Ask {
        prompt: input.prompt,
        contents: input.contents,
        system_instruction: input.system_instruction,
        file: input.file,
        files: input.files,
        names: None,
    };
    let mut body = ask.body()?;
    if let Some(tools) = tools(&input.built_in_tools, &input.functions) {
        body.insert("tools".into(), tools);
    }
    if let Some(config) = input.tool_config {
        body.insert("toolConfig".into(), config);
    }
    if let Some(settings) = input.safety_settings {
        body.insert("safetySettings".into(), Value::Array(settings));
    }

    let mut config = Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            config.insert(key.to_owned(), value);
        }
    };
    put("temperature", input.temperature.map(Value::from));
    put("topP", input.top_p.map(Value::from));
    put("maxOutputTokens", input.max_output_tokens.map(Value::from));
    put(
        "stopSequences",
        (!input.stop_sequences.is_empty()).then(|| json!(input.stop_sequences)),
    );
    put("seed", input.seed.map(Value::from));
    put(
        "mediaResolution",
        input.media_resolution.map(|r| json!(r.api_name())),
    );
    let wants_json = input.json_schema.is_some();
    if let Some(schema) = input.json_schema {
        put("responseMimeType", Some(json!("application/json")));
        put("responseJsonSchema", Some(schema));
    }
    let mut thinking = Map::new();
    if let Some(level) = input.thinking_level {
        thinking.insert("thinkingLevel".into(), json!(level.api_name()));
    }
    if let Some(budget) = input.thinking_budget {
        thinking.insert("thinkingBudget".into(), json!(budget));
    }
    if let Some(include) = input.include_thoughts {
        thinking.insert("includeThoughts".into(), json!(include));
    }
    if !thinking.is_empty() {
        config.insert("thinkingConfig".into(), Value::Object(thinking));
    }
    config.extend(input.generation_config.unwrap_or_default());
    if !config.is_empty() {
        body.insert("generationConfig".into(), Value::Object(config));
    }
    body.extend(input.extra.unwrap_or_default());

    let answer: GenerateBody = fetch(
        transport,
        PROVIDER,
        api.post(&model, "generateContent", &Value::Object(body)),
    )?;
    let read = Answer::read(model.id, answer, wants_json);
    structured_with(&read.answer, read.blocks)
}

/// The parts of a `generateContent` answer the tools read.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateBody {
    #[serde(default)]
    candidates: Vec<Candidate>,
    prompt_feedback: Option<PromptFeedback>,
    #[serde(default)]
    usage_metadata: UsageBody,
    model_version: Option<String>,
    response_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    #[serde(default)]
    content: Option<Map<String, Value>>,
    finish_reason: Option<String>,
    finish_message: Option<String>,
    grounding_metadata: Option<Value>,
    url_context_metadata: Option<Value>,
    citation_metadata: Option<CitationMetadata>,
}

#[derive(Debug, Default, Deserialize)]
struct CitationMetadata {
    #[serde(default)]
    citations: Vec<Value>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
/// Why the API refused the prompt.
pub struct PromptFeedback {
    block_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    block_reason_message: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_field_names,
    reason = "the token counts the API reports, named as it names them"
)]
struct UsageBody {
    #[serde(default)]
    prompt_token_count: u64,
    #[serde(default)]
    candidates_token_count: u64,
    #[serde(default)]
    thoughts_token_count: u64,
    #[serde(default)]
    cached_content_token_count: u64,
    #[serde(default)]
    tool_use_prompt_token_count: u64,
    #[serde(default)]
    total_token_count: u64,
}

/// The token counts of an answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_field_names,
    reason = "the output schema's names: each count is of tokens"
)]
pub struct Usage {
    prompt_tokens: u64,
    output_tokens: u64,
    thoughts_tokens: u64,
    cached_tokens: u64,
    tool_use_prompt_tokens: u64,
    total_tokens: u64,
}

impl From<UsageBody> for Usage {
    fn from(usage: UsageBody) -> Self {
        Self {
            prompt_tokens: usage.prompt_token_count,
            output_tokens: usage.candidates_token_count,
            thoughts_tokens: usage.thoughts_token_count,
            cached_tokens: usage.cached_content_token_count,
            tool_use_prompt_tokens: usage.tool_use_prompt_token_count,
            total_tokens: usage.total_token_count,
        }
    }
}

/// A call of one of the caller's functions, for it to run.
#[derive(Debug, Serialize)]
struct FunctionCall {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Value>,
    name: Value,
    args: Value,
}

/// A file the model made, whose bytes follow in a content block.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    /// Its media type.
    pub mime_type: String,
    /// Its size in bytes.
    pub bytes: usize,
}

/// `generateContent`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    /// The model asked.
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_id: Option<String>,
    /// Why the model stopped.
    pub finish_reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    finish_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Why the prompt was blocked, when it was.
    pub block_reason: Option<PromptFeedback>,
    /// The text the model wrote, thoughts left out.
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thoughts: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    function_calls: Vec<FunctionCall>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    /// The files the model made.
    pub media: Vec<MediaInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    grounding: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url_context: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    citations: Vec<Value>,
    /// The token counts.
    pub usage: Usage,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Value>,
}

/// An answer read: its structured content and the content blocks of what
/// the model made.
pub struct Read {
    /// The structured content.
    pub answer: Answer,
    /// The content blocks of the files the model made.
    pub blocks: Vec<Value>,
}

impl Answer {
    /// Reads the first candidate of an answer; `json` parses its text as
    /// JSON. Inline data the model made becomes content blocks, and the
    /// raw `content` (inline data elided) comes along only when it holds
    /// more than text and thoughts, such as function calls the caller must
    /// answer with it.
    pub fn read(model: String, body: GenerateBody, json: bool) -> Read {
        let candidate = body.candidates.into_iter().next().unwrap_or_default();
        let mut text = String::new();
        let mut thoughts = Vec::new();
        let mut function_calls = Vec::new();
        let mut media = Vec::new();
        let mut blocks = Vec::new();
        let mut plain = true;
        let parts = candidate
            .content
            .as_ref()
            .and_then(|content| content.get("parts"))
            .and_then(Value::as_array)
            .map_or_default(Vec::as_slice);
        for (index, part) in parts.iter().enumerate() {
            if let Some(said) = part.get("text").and_then(Value::as_str) {
                if part.get("thought").and_then(Value::as_bool) == Some(true) {
                    thoughts.push(said.to_owned());
                } else {
                    text.push_str(said);
                }
            } else if let Some(call) = part.get("functionCall") {
                plain = false;
                function_calls.push(FunctionCall {
                    id: call.get("id").cloned(),
                    name: call.get("name").cloned().unwrap_or_default(),
                    args: call.get("args").cloned().unwrap_or_else(|| json!({})),
                });
            } else if let Some(inline) = part.get("inlineData") {
                plain = false;
                let mime = inline
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .unwrap_or("application/octet-stream");
                let data = inline
                    .get("data")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                media.push(MediaInfo {
                    mime_type: mime.to_owned(),
                    bytes: decoded_len(data),
                });
                blocks.push(media_block(&format!("vertex://parts/{index}"), mime, data));
            } else {
                plain = false;
            }
        }
        let json = json
            .then(|| serde_json::from_str::<Value>(&text).ok())
            .flatten()
            .filter(|value| value.is_object() || value.is_array());
        let content = (!plain)
            .then_some(candidate.content)
            .flatten()
            .map(|content| elide(Value::Object(content)));
        let answer = Self {
            model,
            model_version: body.model_version,
            response_id: body.response_id,
            finish_reason: candidate.finish_reason.unwrap_or_default(),
            finish_message: candidate.finish_message,
            block_reason: body
                .prompt_feedback
                .filter(|feedback| feedback.block_reason.is_some()),
            text,
            json,
            thoughts: (!thoughts.is_empty()).then(|| thoughts.join("\n\n")),
            function_calls,
            media,
            grounding: candidate.grounding_metadata,
            url_context: candidate.url_context_metadata,
            citations: candidate
                .citation_metadata
                .map_or_default(|metadata| metadata.citations),
            usage: body.usage_metadata.into(),
            content,
        };
        Read { answer, blocks }
    }
}

/// The length of the bytes `data`, base64, decodes to.
#[must_use]
pub fn decoded_len(data: &str) -> usize {
    let data = data.trim_end_matches('=');
    data.len() * 3 / 4
}

/// `value` with every `inlineData.data` replaced by a note of its length:
/// structured content carries no bytes, the content blocks do.
fn elide(value: Value) -> Value {
    match value {
        Value::Object(mut object) => {
            for (key, child) in &mut object {
                *child = match std::mem::take(child) {
                    Value::Object(mut inline) if key == "inlineData" => {
                        if let Some(Value::String(data)) = inline.get("data") {
                            let note = format!("(elided: {} base64 characters)", data.len());
                            inline.insert("data".into(), Value::String(note));
                        }
                        Value::Object(inline)
                    }
                    other => elide(other),
                };
            }
            Value::Object(object)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(elide).collect()),
        other => other,
    }
}

// ---- countTokens ----

/// `countTokens`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountTokens {
    prompt: Option<String>,
    contents: Option<Vec<Map<String, Value>>>,
    system_instruction: Option<String>,
    model: Option<String>,
    file: Option<FileInput>,
    #[serde(default)]
    files: Vec<FileInput>,
    #[serde(default)]
    built_in_tools: Vec<BuiltInTool>,
    #[serde(default)]
    functions: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
/// A `countTokens` answer.
pub struct CountBody {
    /// The tokens.
    #[serde(default)]
    pub total_tokens: u64,
    /// The billable characters, for models billed by character.
    pub total_billable_characters: Option<u64>,
    /// The tokens by modality.
    #[serde(default)]
    pub prompt_tokens_details: Vec<Value>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Count {
    model: String,
    total_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_billable_characters: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    prompt_tokens_details: Vec<Value>,
}

/// Counts a prompt's or conversation's tokens for the model.
///
/// # Errors
///
/// An invalid input, or the API's refusal as a tool error.
pub fn count_tokens(
    api: &Api,
    transport: &mut impl Transport,
    input: CountTokens,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model, &api.text_model)?;
    let ask = Ask {
        prompt: input.prompt,
        contents: input.contents,
        system_instruction: input.system_instruction,
        file: input.file,
        files: input.files,
        names: None,
    };
    let mut body = ask.body()?;
    if let Some(tools) = tools(&input.built_in_tools, &input.functions) {
        body.insert("tools".into(), tools);
    }
    let counted: CountBody = fetch(
        transport,
        PROVIDER,
        api.post(&model, "countTokens", &Value::Object(body)),
    )?;
    structured(&Count {
        model: model.id,
        total_tokens: counted.total_tokens,
        total_billable_characters: counted.total_billable_characters,
        prompt_tokens_details: counted.prompt_tokens_details,
    })
}

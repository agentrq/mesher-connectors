// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createResponse`, and the summary of a Responses API answer it shares
//! with the `responses` tool's get and cancel: the text, the JSON, the
//! citations, the tool calls and the images the model made, whose bytes go
//! back as image blocks.

use mesher_connectors_kit::media::{link_block, media_block, structured_with};
use mesher_connectors_kit::{Failure, Transport, fetch};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::common::{
    RawUsage, Usage, data_url_mime, decoded_len, extension_of, image_mime, scrub, to_data_url,
};
use crate::tools::pick_model;
use crate::{Api, PROVIDER, invalid};

/// `createResponse`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateResponse {
    prompt: Option<String>,
    input: Option<Vec<Value>>,
    #[serde(default)]
    images: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
    image: Option<String>,
    file: Option<String>,
    filename: Option<String>,
    instructions: Option<String>,
    model: Option<String>,
    max_output_tokens: Option<u32>,
    temperature: Option<f64>,
    reasoning_effort: Option<String>,
    verbosity: Option<String>,
    json_schema: Option<JsonSchema>,
    tools: Option<Vec<Value>>,
    tool_choice: Option<Value>,
    max_tool_calls: Option<u32>,
    include: Option<Vec<String>>,
    previous_response_id: Option<String>,
    conversation: Option<String>,
    #[serde(default)]
    background: bool,
    store: Option<bool>,
    metadata: Option<Value>,
    service_tier: Option<String>,
    truncation: Option<String>,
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

/// Answers a prompt with the Responses API, after picking the model.
pub fn create_response(
    api: &Api,
    transport: &mut impl Transport,
    input: CreateResponse,
) -> Result<ToolResponse, Failure> {
    let mut images = input.images;
    if let Some(data) = &input.image {
        images.push(to_data_url("image", data, "image/png")?);
    }
    let mut content = parts(&images, &input.files)?;
    if let Some(data) = &input.file {
        let file = to_data_url("file", data, "application/pdf")?;
        let filename = input.filename.unwrap_or_else(|| {
            let mime = data_url_mime(&file).unwrap_or_default();
            format!("file.{}", extension_of(&mime))
        });
        content.push(json!({ "type": "input_file", "filename": filename, "file_data": file }));
    }
    let items = match (input.prompt, input.input) {
        (Some(prompt), None) if content.is_empty() => Value::String(prompt),
        (Some(prompt), None) => {
            let mut all = vec![json!({ "type": "input_text", "text": prompt })];
            all.extend(content);
            json!([{ "role": "user", "content": all }])
        }
        (None, Some(mut items)) => {
            if !content.is_empty() {
                items.push(json!({ "role": "user", "content": content }));
            }
            Value::Array(items)
        }
        _ => return Err(invalid("give either prompt or input")),
    };
    let wants_json = input.json_schema.is_some();
    let model = pick_model(api, transport, input.model)?;
    let mut body = Map::new();
    body.insert("model".into(), Value::String(model));
    body.insert("input".into(), items);
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            body.insert(key.to_owned(), value);
        }
    };
    put("instructions", input.instructions.map(Value::String));
    put(
        "max_output_tokens",
        input.max_output_tokens.map(Value::from),
    );
    put("temperature", input.temperature.map(Value::from));
    put(
        "reasoning",
        input
            .reasoning_effort
            .map(|effort| json!({ "effort": effort })),
    );
    put("text", text_config(input.json_schema, input.verbosity));
    put("tools", input.tools.map(Value::from));
    put("tool_choice", input.tool_choice);
    put("max_tool_calls", input.max_tool_calls.map(Value::from));
    put("include", input.include.map(Value::from));
    put(
        "previous_response_id",
        input.previous_response_id.map(Value::String),
    );
    let stateful = input.background || input.conversation.is_some();
    put("conversation", input.conversation.map(Value::String));
    put("background", input.background.then_some(Value::Bool(true)));
    // Kept at OpenAI only when asked, or when the call needs it.
    put(
        "store",
        input
            .store
            .or_else(|| (!stateful).then_some(false))
            .map(Value::Bool),
    );
    put("metadata", input.metadata);
    put("service_tier", input.service_tier.map(Value::String));
    put("truncation", input.truncation.map(Value::String));
    let answer: Value = fetch(transport, PROVIDER, api.post("/responses", &body))?;
    respond(answer, wants_json)
}

/// The input parts of `images` and `files`: each a URL, a `data:` URL or
/// an OpenAI file id.
fn parts(images: &[String], files: &[String]) -> Result<Vec<Value>, Failure> {
    let mut parts = Vec::with_capacity(images.len() + files.len());
    for image in images {
        parts.push(if is_file_id(image) {
            json!({ "type": "input_image", "file_id": image, "detail": "auto" })
        } else {
            json!({ "type": "input_image", "image_url": image, "detail": "auto" })
        });
    }
    for (n, file) in files.iter().enumerate() {
        parts.push(if is_file_id(file) {
            json!({ "type": "input_file", "file_id": file })
        } else if let Some(mime) = data_url_mime(file) {
            let filename = format!("file{}.{}", n + 1, extension_of(&mime));
            json!({ "type": "input_file", "filename": filename, "file_data": file })
        } else if file.starts_with("https://") || file.starts_with("http://") {
            json!({ "type": "input_file", "file_url": file })
        } else {
            return Err(invalid(format!(
                "files[{n}] is not a URL, a data: URL or a file id (file-…)"
            )));
        });
    }
    Ok(parts)
}

/// Whether `text` is an OpenAI file id.
fn is_file_id(text: &str) -> bool {
    text.starts_with("file-")
}

/// The `text` option: a JSON schema format and the verbosity.
fn text_config(schema: Option<JsonSchema>, verbosity: Option<String>) -> Option<Value> {
    let mut text = Map::new();
    if let Some(schema) = schema {
        text.insert(
            "format".into(),
            json!({ "type": "json_schema", "name": schema.name, "schema": schema.schema, "strict": schema.strict }),
        );
    }
    if let Some(verbosity) = verbosity {
        text.insert("verbosity".into(), Value::String(verbosity));
    }
    (!text.is_empty()).then_some(Value::Object(text))
}

/// The parts of a Responses API answer the summary reads.
#[derive(Debug, Deserialize)]
struct ResponseBody {
    id: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    output: Vec<Value>,
    incomplete_details: Option<Incomplete>,
    error: Option<ApiError>,
    text: Option<Value>,
    #[serde(default)]
    usage: RawUsage,
}

#[derive(Debug, Deserialize)]
struct Incomplete {
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiError {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

/// A response, as the tool answers it.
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
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    citations: Vec<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<Image>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tool_calls: Vec<Value>,
    usage: Usage,
}

/// An image the model made: what it is, its bytes in an image block.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Image {
    id: String,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revised_prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// The tool's answer for a Responses API answer `body`: the summary as
/// structured content, followed by the images the model made and links to
/// the files its code made. The text is parsed as JSON when the call
/// `asked_for_json` or the response says it used a JSON schema.
///
/// # Errors
///
/// [`Failure::Connector`] when `body` is not a response.
pub fn respond(body: Value, asked_for_json: bool) -> Result<ToolResponse, Failure> {
    let body: ResponseBody = serde_json::from_value(body).map_err(|err| {
        Failure::Connector(mesher_sdk::ConnectorError::Upstream(format!(
            "{PROVIDER} sent a response that could not be read: {err}"
        )))
    })?;
    let wants_json = asked_for_json
        || body
            .text
            .as_ref()
            .and_then(|text| text.pointer("/format/type"))
            .and_then(Value::as_str)
            == Some("json_schema");
    let mut answer = Answer {
        id: body.id,
        model: body.model,
        status: body.status,
        text: String::new(),
        json: None,
        refusal: None,
        incomplete_reason: body.incomplete_details.and_then(|d| d.reason),
        error: body.error.map(|e| format!("{}: {}", e.code, e.message)),
        citations: Vec::new(),
        images: Vec::new(),
        tool_calls: Vec::new(),
        usage: body.usage.into(),
    };
    let mut blocks = Vec::new();
    for item in body.output {
        match item.get("type").and_then(Value::as_str).unwrap_or_default() {
            "message" => read_message(&item, &mut answer),
            "reasoning" => {}
            "image_generation_call" => answer.images.push(image(&item, &mut blocks)),
            kind => {
                if kind == "code_interpreter_call" {
                    links(&item, &mut blocks);
                }
                answer.tool_calls.push(scrub(item));
            }
        }
    }
    answer.json = wants_json
        .then(|| serde_json::from_str(&answer.text).ok())
        .flatten();
    structured_with(&answer, blocks)
}

/// Adds a message's text, refusals and citations to `answer`.
fn read_message(item: &Value, answer: &mut Answer) {
    let parts = item.get("content").and_then(Value::as_array);
    for part in parts.into_iter().flatten() {
        match part.get("type").and_then(Value::as_str) {
            Some("output_text") => {
                let text = part.get("text").and_then(Value::as_str).unwrap_or_default();
                answer.text.push_str(text);
                let notes = part.get("annotations").and_then(Value::as_array);
                for note in notes.into_iter().flatten() {
                    let citation = citation(note);
                    if !answer.citations.contains(&citation) {
                        answer.citations.push(citation);
                    }
                }
            }
            Some("refusal") => {
                let said = part
                    .get("refusal")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                answer
                    .refusal
                    .get_or_insert_with(String::new)
                    .push_str(said);
            }
            _ => {}
        }
    }
}

/// A citation without its position in the text: its type and the URL,
/// title, file or container it points at.
fn citation(note: &Value) -> Value {
    let mut out = Map::new();
    for (from, to) in [
        ("type", "type"),
        ("url", "url"),
        ("title", "title"),
        ("file_id", "fileId"),
        ("filename", "filename"),
        ("container_id", "containerId"),
    ] {
        if let Some(value) = note.get(from) {
            out.insert(to.to_owned(), value.clone());
        }
    }
    Value::Object(out)
}

/// The summary of an image generation call; its bytes go in `blocks`.
fn image(item: &Value, blocks: &mut Vec<Value>) -> Image {
    let field = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
    let result = item.get("result").and_then(Value::as_str);
    let mime = result.map(|_| image_mime(item.get("output_format").and_then(Value::as_str)));
    if let (Some(data), Some(mime)) = (result, &mime) {
        blocks.push(media_block("", mime, data));
    }
    Image {
        id: field("id").unwrap_or_default(),
        status: field("status").unwrap_or_default(),
        mime_type: mime,
        bytes: result.map(decoded_len),
        size: field("size"),
        revised_prompt: field("revised_prompt"),
        error: item
            .pointer("/error/message")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}

/// Links to the images a code interpreter call made, at OpenAI.
fn links(item: &Value, blocks: &mut Vec<Value>) {
    let outputs = item.get("outputs").and_then(Value::as_array);
    for output in outputs.into_iter().flatten() {
        if let Some(url) = output.get("url").and_then(Value::as_str) {
            blocks.push(link_block(url, "code interpreter image", None));
        }
    }
}

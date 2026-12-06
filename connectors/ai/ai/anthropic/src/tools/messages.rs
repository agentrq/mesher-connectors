// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createMessage` and `countTokens`, and the request and answer shapes
//! `messageBatches` shares with them.

use mesher_connectors_kit::media::{decode_base64, encode_base64};
use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::files::File;
use super::invalid;
use super::models::ModelPicker;
use crate::{Api, PROVIDER, with_betas};

/// Output tokens a message may use unless a call says otherwise.
pub const DEFAULT_MAX_TOKENS: u32 = 4096;

/// One turn of a conversation.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    role: Role,
    content: Content,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    User,
    Assistant,
    System,
}

/// A turn's content: text, or content blocks as the API takes them.
#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Blocks(Vec<Value>),
}

/// `thinking`: on or off, or the API's own thinking object.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Thinking {
    On(bool),
    Config(Map<String, Value>),
}

impl Thinking {
    fn into_value(self) -> Option<Value> {
        match self {
            Self::On(true) => Some(json!({ "type": "adaptive" })),
            Self::On(false) => None,
            Self::Config(config) => Some(Value::Object(config)),
        }
    }
}

/// A server tool the connector declares at its newest version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerTool {
    WebSearch,
    WebFetch,
    CodeExecution,
    ToolSearchToolRegex,
    ToolSearchToolBm25,
}

impl ServerTool {
    /// The tool's entry in the request's `tools`.
    fn definition(self, citations: bool) -> Value {
        let (kind, name) = match self {
            Self::WebSearch => ("web_search_20260318", "web_search"),
            Self::WebFetch => ("web_fetch_20260318", "web_fetch"),
            Self::CodeExecution => ("code_execution_20260521", "code_execution"),
            Self::ToolSearchToolRegex => {
                ("tool_search_tool_regex_20251119", "tool_search_tool_regex")
            }
            Self::ToolSearchToolBm25 => ("tool_search_tool_bm25_20251119", "tool_search_tool_bm25"),
        };
        let mut tool = json!({ "type": kind, "name": name });
        if citations && self == Self::WebFetch {
            tool["citations"] = json!({ "enabled": true });
        }
        tool
    }
}

/// What a file attached to the prompt is for the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Image,
    Document,
    Container,
}

/// An image or document for the model: a URL the API fetches, base64
/// data, or the id of a file uploaded with `files`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attachment {
    url: Option<String>,
    data: Option<String>,
    file_id: Option<String>,
    mime_type: Option<String>,
    kind: Option<Kind>,
    title: Option<String>,
    context: Option<String>,
}

/// An attachment checked, before anything is sent.
#[derive(Debug)]
enum Plan<'a> {
    /// A block whose source is known.
    Source(Kind, Value, &'a Attachment),
    /// A file, whose kind may need its metadata.
    File(&'a str, Option<Kind>, &'a Attachment),
}

impl Attachment {
    /// Checks the attachment and decodes its data.
    fn plan(&self, at: &str) -> Result<Plan<'_>, Failure> {
        if self.kind == Some(Kind::Container) && self.file_id.is_none() {
            return Err(invalid(format!("{at}: kind container needs a fileId")));
        }
        match (&self.url, &self.data, &self.file_id) {
            (Some(url), None, None) => {
                let kind = self.kind.or_else(|| kind_of_url(url)).ok_or_else(|| {
                    invalid(format!("{at}: say kind (image or document) for {url}"))
                })?;
                Ok(Plan::Source(
                    kind,
                    json!({ "type": "url", "url": url }),
                    self,
                ))
            }
            (None, Some(data), None) => {
                let (kind, source) = self.inline(at, data)?;
                Ok(Plan::Source(kind, source, self))
            }
            (None, None, Some(id)) => Ok(Plan::File(id, self.kind, self)),
            _ => Err(invalid(format!(
                "{at} needs exactly one of url, data or fileId"
            ))),
        }
    }

    /// The source of base64 `data`, by its media type.
    fn inline(&self, at: &str, data: &str) -> Result<(Kind, Value), Failure> {
        let from_url = data
            .strip_prefix("data:")
            .and_then(|rest| rest.split_once(";base64,"))
            .map(|(mime, _)| mime);
        let bytes = decode_base64(&format!("{at}.data"), data)?;
        let mime = self
            .mime_type
            .as_deref()
            .or(from_url)
            .and_then(|mime| mime.split(';').next())
            .or_else(|| sniff(&bytes))
            .ok_or_else(|| invalid(format!("{at} needs mimeType")))?;
        match mime {
            "image/jpeg" | "image/png" | "image/gif" | "image/webp" | "application/pdf" => {
                let kind = if mime == "application/pdf" {
                    Kind::Document
                } else {
                    Kind::Image
                };
                let source =
                    json!({ "type": "base64", "media_type": mime, "data": encode_base64(&bytes) });
                Ok((kind, source))
            }
            "text/plain" => {
                let text = String::from_utf8(bytes)
                    .map_err(|_| invalid(format!("{at}.data is not UTF-8 text")))?;
                let source = json!({ "type": "text", "media_type": mime, "data": text });
                Ok((Kind::Document, source))
            }
            other => Err(invalid(format!(
                "{at}: {other} cannot be sent inline; upload it with files and attach its fileId"
            ))),
        }
    }
}

impl Plan<'_> {
    /// The content block, after looking up a file's kind when needed.
    fn block(
        self,
        api: &Api,
        transport: &mut impl Transport,
        citations: bool,
    ) -> Result<Value, Failure> {
        let (kind, source, attachment) = match self {
            Plan::Source(kind, source, attachment) => (kind, source, attachment),
            Plan::File(id, kind, attachment) => {
                let kind = match kind {
                    Some(kind) => kind,
                    None => kind_of_file(api, transport, id)?,
                };
                (kind, json!({ "type": "file", "file_id": id }), attachment)
            }
        };
        Ok(match kind {
            Kind::Image => json!({ "type": "image", "source": source }),
            Kind::Container => json!({ "type": "container_upload", "file_id": source["file_id"] }),
            Kind::Document => {
                let mut block = json!({ "type": "document", "source": source });
                if let Some(title) = &attachment.title {
                    block["title"] = json!(title);
                }
                if let Some(context) = &attachment.context {
                    block["context"] = json!(context);
                }
                if citations {
                    block["citations"] = json!({ "enabled": true });
                }
                block
            }
        })
    }
}

/// The media type of an image or PDF, from its first bytes.
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF") {
        Some("application/pdf")
    } else if bytes.starts_with(b"\x89PNG") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// The kind a URL's extension names, if it names one.
fn kind_of_url(url: &str) -> Option<Kind> {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    match extension.as_str() {
        "pdf" => Some(Kind::Document),
        "png" | "jpg" | "jpeg" | "gif" | "webp" => Some(Kind::Image),
        _ => None,
    }
}

/// The kind an uploaded file's media type calls for.
fn kind_of_file(api: &Api, transport: &mut impl Transport, id: &str) -> Result<Kind, Failure> {
    let file: File = fetch(
        transport,
        PROVIDER,
        api.get(&format!("/v1/files/{}", encode(id))),
    )?;
    let mime = file.mime_type.unwrap_or_default();
    Ok(if mime.starts_with("image/") {
        Kind::Image
    } else if mime == "application/pdf" || mime == "text/plain" {
        Kind::Document
    } else {
        Kind::Container
    })
}

/// What `createMessage` and `countTokens` share: the conversation, what is
/// attached to it, the tools and the output settings.
#[derive(Debug)]
struct Ask {
    prompt: Option<String>,
    messages: Option<Vec<Turn>>,
    system: Option<String>,
    model: Option<String>,
    attachment: Option<Attachment>,
    attachments: Vec<Attachment>,
    citations: bool,
    thinking: Option<Thinking>,
    effort: Option<String>,
    json_schema: Option<Value>,
    server_tools: Vec<ServerTool>,
    tools: Vec<Value>,
    tool_choice: Option<Value>,
}

impl Ask {
    /// The request body's shared fields, in the API's names, and the model.
    fn body(
        self,
        api: &Api,
        transport: &mut impl Transport,
        picker: &mut ModelPicker,
    ) -> Result<(Map<String, Value>, String), Failure> {
        if self.citations && self.json_schema.is_some() {
            return Err(invalid("citations cannot be combined with jsonSchema"));
        }
        let mut turns = match (self.prompt, self.messages) {
            (Some(prompt), None) => vec![Turn {
                role: Role::User,
                content: Content::Text(prompt),
            }],
            (None, Some(messages)) => messages,
            _ => return Err(invalid("give either prompt or messages")),
        };
        let mut plans = Vec::new();
        if let Some(attachment) = &self.attachment {
            plans.push(attachment.plan("attachment")?);
        }
        for (index, attachment) in self.attachments.iter().enumerate() {
            plans.push(attachment.plan(&format!("attachments[{index}]"))?);
        }
        let last_user = turns.iter().rposition(|turn| turn.role == Role::User);
        if !plans.is_empty() && last_user.is_none() {
            return Err(invalid("attachments need a user turn in messages"));
        }
        let model = picker.pick(api, transport, self.model)?;
        let mut blocks = Vec::with_capacity(plans.len());
        for plan in plans {
            blocks.push(plan.block(api, transport, self.citations)?);
        }
        if let Some(index) = last_user.filter(|_| !blocks.is_empty()) {
            let turn = &mut turns[index];
            match std::mem::replace(&mut turn.content, Content::Blocks(Vec::new())) {
                Content::Text(text) => blocks.push(json!({ "type": "text", "text": text })),
                Content::Blocks(existing) => blocks.extend(existing),
            }
            turn.content = Content::Blocks(blocks);
        }

        let mut body = Map::new();
        body.insert("model".into(), json!(model));
        body.insert("messages".into(), json!(turns));
        if let Some(system) = self.system {
            body.insert("system".into(), json!(system));
        }
        if let Some(thinking) = self.thinking.and_then(Thinking::into_value) {
            body.insert("thinking".into(), thinking);
        }
        let mut output = Map::new();
        if let Some(effort) = self.effort {
            output.insert("effort".into(), json!(effort));
        }
        if let Some(schema) = self.json_schema {
            output.insert(
                "format".into(),
                json!({ "type": "json_schema", "schema": schema }),
            );
        }
        if !output.is_empty() {
            body.insert("output_config".into(), Value::Object(output));
        }
        let mut tools: Vec<Value> = self
            .server_tools
            .iter()
            .map(|tool| tool.definition(self.citations))
            .collect();
        tools.extend(self.tools);
        if !tools.is_empty() {
            body.insert("tools".into(), Value::Array(tools));
        }
        if let Some(choice) = self.tool_choice {
            body.insert("tool_choice".into(), choice);
        }
        Ok((body, model))
    }
}

/// `body` with the `extra` fields written over it.
fn with_extra(mut body: Map<String, Value>, extra: Option<Map<String, Value>>) -> Value {
    body.extend(extra.unwrap_or_default());
    Value::Object(body)
}

// ---- createMessage ----

/// `createMessage`'s input, also one request of a message batch.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateMessage {
    prompt: Option<String>,
    messages: Option<Vec<Turn>>,
    system: Option<String>,
    model: Option<String>,
    attachment: Option<Attachment>,
    #[serde(default)]
    attachments: Vec<Attachment>,
    #[serde(default)]
    citations: bool,
    max_tokens: Option<u32>,
    stop_sequences: Option<Vec<String>>,
    effort: Option<String>,
    thinking: Option<Thinking>,
    json_schema: Option<Value>,
    #[serde(default)]
    server_tools: Vec<ServerTool>,
    #[serde(default)]
    tools: Vec<Value>,
    tool_choice: Option<Value>,
    #[serde(default)]
    skills: Vec<String>,
    container: Option<String>,
    #[serde(default)]
    cache: bool,
    speed: Option<String>,
    #[serde(default)]
    betas: Vec<String>,
    extra: Option<Map<String, Value>>,
}

/// A Messages API request body, the betas it needs and whether it asks
/// for JSON.
pub struct Prepared {
    pub body: Value,
    pub betas: Vec<String>,
    pub wants_json: bool,
}

impl CreateMessage {
    /// The Messages API request this input makes.
    pub fn prepare(
        self,
        api: &Api,
        transport: &mut impl Transport,
        picker: &mut ModelPicker,
    ) -> Result<Prepared, Failure> {
        let wants_json = self.json_schema.is_some();
        let mut server_tools = self.server_tools;
        let has_code_execution = server_tools.contains(&ServerTool::CodeExecution)
            || self.tools.iter().any(|tool| {
                tool["type"]
                    .as_str()
                    .is_some_and(|kind| kind.starts_with("code_execution"))
            });
        if !self.skills.is_empty() && !has_code_execution {
            server_tools.push(ServerTool::CodeExecution);
        }
        let ask = Ask {
            prompt: self.prompt,
            messages: self.messages,
            system: self.system,
            model: self.model,
            attachment: self.attachment,
            attachments: self.attachments,
            citations: self.citations,
            thinking: self.thinking,
            effort: self.effort,
            json_schema: self.json_schema,
            server_tools,
            tools: self.tools,
            tool_choice: self.tool_choice,
        };
        let (mut body, _) = ask.body(api, transport, picker)?;
        body.insert(
            "max_tokens".into(),
            json!(self.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS)),
        );
        if let Some(stops) = self.stop_sequences {
            body.insert("stop_sequences".into(), json!(stops));
        }
        if !self.skills.is_empty() {
            let skills: Vec<Value> = self.skills.iter().map(|id| skill_reference(id)).collect();
            let mut container = json!({ "skills": skills });
            if let Some(id) = self.container {
                container["id"] = json!(id);
            }
            body.insert("container".into(), container);
        } else if let Some(id) = self.container {
            body.insert("container".into(), json!(id));
        }
        if self.cache {
            body.insert("cache_control".into(), json!({ "type": "ephemeral" }));
        }
        if let Some(speed) = self.speed {
            body.insert("speed".into(), json!(speed));
        }
        Ok(Prepared {
            body: with_extra(body, self.extra),
            betas: self.betas,
            wants_json,
        })
    }
}

/// A container's reference to a skill: custom skills have `skill_` ids,
/// Anthropic's have names such as `pptx`.
fn skill_reference(id: &str) -> Value {
    let kind = if id.starts_with("skill_") {
        "custom"
    } else {
        "anthropic"
    };
    json!({ "type": kind, "skill_id": id, "version": "latest" })
}

/// The parts of a Messages API answer the tools read.
#[derive(Debug, Deserialize)]
pub struct MessageBody {
    id: String,
    model: String,
    #[serde(default)]
    stop_reason: Option<String>,
    #[serde(default)]
    stop_details: Option<Value>,
    #[serde(default)]
    content: Vec<Value>,
    #[serde(default)]
    usage: Usage,
    #[serde(default)]
    container: Option<ContainerBody>,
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

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct ContainerBody {
    id: String,
    #[serde(default)]
    expires_at: Option<String>,
}

/// A call of one of the caller's own tools, for it to run.
#[derive(Debug, Serialize)]
struct ToolUse {
    id: Value,
    name: Value,
    input: Value,
}

/// A message's answer, as `createMessage` and batch results give it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    id: String,
    model: String,
    stop_reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_details: Option<Value>,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thinking: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tool_uses: Vec<ToolUse>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    citations: Vec<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    files: Vec<File>,
    #[serde(skip_serializing_if = "Option::is_none")]
    container: Option<ContainerBody>,
    usage: Usage,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Vec<Value>>,
}

impl Answer {
    /// Reads a Messages API answer; `json` parses its text as JSON. The
    /// raw `content` comes along only when it holds more than text and
    /// thinking, such as tool calls the caller must answer.
    pub fn read(message: MessageBody, json: bool) -> Self {
        let mut text = String::new();
        let mut thinking = Vec::new();
        let mut tool_uses = Vec::new();
        let mut citations = Vec::new();
        let mut files = Vec::new();
        let mut plain = true;
        for block in &message.content {
            match block["type"].as_str().unwrap_or_default() {
                "text" => {
                    text.push_str(block["text"].as_str().unwrap_or_default());
                    if let Some(cited) = block["citations"].as_array() {
                        citations.extend(cited.iter().cloned());
                    }
                }
                "thinking" => thinking.extend(
                    block["thinking"]
                        .as_str()
                        .filter(|thought| !thought.is_empty())
                        .map(str::to_owned),
                ),
                "redacted_thinking" => {}
                "tool_use" => {
                    plain = false;
                    tool_uses.push(ToolUse {
                        id: block["id"].clone(),
                        name: block["name"].clone(),
                        input: block["input"].clone(),
                    });
                }
                _ => plain = false,
            }
            collect_files(block, &mut files);
        }
        let json = json
            .then(|| serde_json::from_str::<Value>(&text).ok())
            .flatten()
            .filter(|value| value.is_object() || value.is_array());
        let content = (!plain).then(|| message.content.into_iter().map(elide).collect());
        Self {
            id: message.id,
            model: message.model,
            stop_reason: message.stop_reason.unwrap_or_default(),
            stop_details: message.stop_details.filter(|details| !details.is_null()),
            text,
            json,
            thinking: (!thinking.is_empty()).then(|| thinking.join("\n\n")),
            tool_uses,
            citations,
            files,
            container: message.container,
            usage: message.usage,
            content,
        }
    }
}

/// Adds the files code execution made, found anywhere in `value`.
fn collect_files(value: &Value, files: &mut Vec<File>) {
    match value {
        Value::Object(object) => {
            let output = matches!(
                object.get("type").and_then(Value::as_str),
                Some("bash_code_execution_output" | "code_execution_output")
            );
            match object.get("file_id").and_then(Value::as_str) {
                Some(id) if output && !files.iter().any(|file| file.id == id) => {
                    files.push(File::bare(id));
                }
                _ => {}
            }
            for child in object.values() {
                collect_files(child, files);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_files(item, files);
            }
        }
        _ => {}
    }
}

/// `value` with every base64 payload replaced by a note of its length:
/// structured content carries no bytes.
fn elide(value: Value) -> Value {
    match value {
        Value::Object(mut object) => {
            let base64 = object.get("type").and_then(Value::as_str) == Some("base64");
            for (key, child) in &mut object {
                *child = match std::mem::take(child) {
                    Value::String(data) if base64 && key == "data" => {
                        Value::String(format!("(elided: {} base64 characters)", data.len()))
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

/// Answers a prompt or conversation, after picking the model, and
/// describes the files code execution made.
pub fn create_message(
    api: &Api,
    transport: &mut impl Transport,
    input: CreateMessage,
) -> Result<ToolResponse, Failure> {
    let prepared = input.prepare(api, transport, &mut ModelPicker::default())?;
    let request = with_betas(api.post("/v1/messages", &prepared.body), &prepared.betas);
    let message: MessageBody = fetch(transport, PROVIDER, request)?;
    let mut answer = Answer::read(message, prepared.wants_json);
    for file in &mut answer.files {
        let path = format!("/v1/files/{}", encode(&file.id));
        // The message is paid for: a file whose metadata cannot be read
        // keeps its id alone rather than failing the call.
        if let Ok(described) = fetch::<File>(transport, PROVIDER, api.get(&path)) {
            *file = described;
        }
    }
    structured(&answer)
}

// ---- countTokens ----

/// `countTokens`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountTokens {
    prompt: Option<String>,
    messages: Option<Vec<Turn>>,
    system: Option<String>,
    model: Option<String>,
    attachment: Option<Attachment>,
    #[serde(default)]
    attachments: Vec<Attachment>,
    #[serde(default)]
    citations: bool,
    effort: Option<String>,
    thinking: Option<Thinking>,
    json_schema: Option<Value>,
    #[serde(default)]
    server_tools: Vec<ServerTool>,
    #[serde(default)]
    tools: Vec<Value>,
    tool_choice: Option<Value>,
    #[serde(default)]
    betas: Vec<String>,
    extra: Option<Map<String, Value>>,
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
    input: CountTokens,
) -> Result<ToolResponse, Failure> {
    let ask = Ask {
        prompt: input.prompt,
        messages: input.messages,
        system: input.system,
        model: input.model,
        attachment: input.attachment,
        attachments: input.attachments,
        citations: input.citations,
        thinking: input.thinking,
        effort: input.effort,
        json_schema: input.json_schema,
        server_tools: input.server_tools,
        tools: input.tools,
        tool_choice: input.tool_choice,
    };
    let (body, model) = ask.body(api, transport, &mut ModelPicker::default())?;
    let request = with_betas(
        api.post("/v1/messages/count_tokens", &with_extra(body, input.extra)),
        &input.betas,
    );
    let counted: CountBody = fetch(transport, PROVIDER, request)?;
    structured(&Count {
        model,
        input_tokens: counted.input_tokens,
    })
}

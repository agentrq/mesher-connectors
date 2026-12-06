// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The resource tools, one per OpenAI resource, each with an `action`
//! field: responses, conversations, stored chat completions, files, vector
//! stores, batches, fine-tuning and containers.
//!
//! Each action is a row of a table: its method, its path (whose `{field}`s
//! are filled from the input), the fields it sends as query and as JSON
//! body (`camelCase` in the input, `snake_case` to the API) and the fields it
//! needs. The input is checked against the row before anything is sent.
//! Most actions answer with the API's own object, base64 removed; a few
//! (uploads, downloads, a response's summary) have their own handling.

use mesher_connectors_kit::media::{
    Multipart, encode_base64, fetch_bytes, media_block, structured_with,
};
use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde_json::{Map, Value, json};

use crate::audio::form_field;
use crate::common::{Upload, is_text, scrub};
use crate::{Api, PROVIDER, Tool, invalid, responses, with_json};

/// How an action answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The API's JSON, base64 removed.
    Json,
    /// A response, summarised as `createResponse` answers.
    Response,
    /// A file upload to `/files`, as multipart.
    FileUpload,
    /// A file into a container: by file id, or uploaded from base64.
    ContainerFile,
    /// A file's bytes: text in structured content, else a resource block.
    Content,
}

/// One action of a resource tool.
#[derive(Debug, Clone, Copy)]
struct Spec {
    action: &'static str,
    method: Method,
    path: &'static str,
    query: &'static [&'static str],
    body: &'static [&'static str],
    required: &'static [&'static str],
    defaults: &'static [(&'static str, &'static str)],
    kind: Kind,
}

impl Spec {
    fn new(action: &'static str, method: Method, path: &'static str) -> Self {
        Self {
            action,
            method,
            path,
            query: &[],
            body: &[],
            required: &[],
            defaults: &[],
            kind: Kind::Json,
        }
    }

    fn get(action: &'static str, path: &'static str) -> Self {
        Self::new(action, Method::Get, path)
    }

    fn post(action: &'static str, path: &'static str) -> Self {
        Self::new(action, Method::Post, path)
    }

    fn delete(action: &'static str, path: &'static str) -> Self {
        Self::new(action, Method::Delete, path)
    }

    fn query(mut self, fields: &'static [&'static str]) -> Self {
        self.query = fields;
        self
    }

    fn body(mut self, fields: &'static [&'static str]) -> Self {
        self.body = fields;
        self
    }

    fn required(mut self, fields: &'static [&'static str]) -> Self {
        self.required = fields;
        self
    }

    fn defaults(mut self, pairs: &'static [(&'static str, &'static str)]) -> Self {
        self.defaults = pairs;
        self
    }

    fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }
}

const PAGE: &[&str] = &["after", "limit", "order"];
const PAGE_BOTH_WAYS: &[&str] = &["after", "before", "limit", "order", "filter"];

fn responses() -> Vec<Spec> {
    vec![
        Spec::get("get", "/responses/{responseId}")
            .query(&["include"])
            .kind(Kind::Response),
        Spec::post("cancel", "/responses/{responseId}/cancel").kind(Kind::Response),
        Spec::delete("delete", "/responses/{responseId}"),
        Spec::get("inputItems", "/responses/{responseId}/input_items")
            .query(&["after", "limit", "order", "include"]),
        Spec::post("compact", "/responses/compact")
            .body(&["model", "input", "previousResponseId", "instructions"])
            .required(&["model"]),
        Spec::post("inputTokens", "/responses/input_tokens").body(&[
            "model",
            "input",
            "instructions",
            "previousResponseId",
            "conversation",
            "tools",
            "toolChoice",
            "text",
            "reasoning",
            "truncation",
        ]),
    ]
}

fn conversations() -> Vec<Spec> {
    vec![
        Spec::post("create", "/conversations").body(&["items", "metadata"]),
        Spec::get("get", "/conversations/{conversationId}"),
        Spec::post("update", "/conversations/{conversationId}")
            .body(&["metadata"])
            .required(&["metadata"]),
        Spec::delete("delete", "/conversations/{conversationId}"),
        Spec::post("addItems", "/conversations/{conversationId}/items")
            .query(&["include"])
            .body(&["items"])
            .required(&["items"]),
        Spec::get("listItems", "/conversations/{conversationId}/items")
            .query(&["after", "limit", "order", "include"]),
        Spec::get("getItem", "/conversations/{conversationId}/items/{itemId}").query(&["include"]),
        Spec::delete(
            "deleteItem",
            "/conversations/{conversationId}/items/{itemId}",
        ),
    ]
}

fn chat_completions() -> Vec<Spec> {
    vec![
        Spec::get("list", "/chat/completions")
            .query(&["after", "limit", "order", "model", "metadata"]),
        Spec::get("get", "/chat/completions/{completionId}"),
        Spec::post("update", "/chat/completions/{completionId}")
            .body(&["metadata"])
            .required(&["metadata"]),
        Spec::delete("delete", "/chat/completions/{completionId}"),
        Spec::get("messages", "/chat/completions/{completionId}/messages").query(PAGE),
    ]
}

fn files() -> Vec<Spec> {
    vec![
        Spec::post("upload", "/files")
            .body(&["data", "filename", "purpose", "expiresAfterSeconds"])
            .required(&["data", "purpose"])
            .kind(Kind::FileUpload),
        Spec::get("list", "/files").query(&["after", "limit", "order", "purpose"]),
        Spec::get("get", "/files/{fileId}"),
        Spec::delete("delete", "/files/{fileId}"),
        Spec::get("content", "/files/{fileId}/content").kind(Kind::Content),
    ]
}

fn vector_stores() -> Vec<Spec> {
    vec![
        Spec::post("create", "/vector_stores").body(&[
            "name",
            "description",
            "fileIds",
            "expiresAfter",
            "chunkingStrategy",
            "metadata",
        ]),
        Spec::get("list", "/vector_stores").query(&["after", "before", "limit", "order"]),
        Spec::get("get", "/vector_stores/{vectorStoreId}"),
        Spec::post("update", "/vector_stores/{vectorStoreId}").body(&[
            "name",
            "expiresAfter",
            "metadata",
        ]),
        Spec::delete("delete", "/vector_stores/{vectorStoreId}"),
        Spec::post("search", "/vector_stores/{vectorStoreId}/search")
            .body(&[
                "query",
                "filters",
                "maxNumResults",
                "rankingOptions",
                "rewriteQuery",
            ])
            .required(&["query"]),
        Spec::post("addFile", "/vector_stores/{vectorStoreId}/files")
            .body(&["fileId", "attributes", "chunkingStrategy"])
            .required(&["fileId"]),
        Spec::get("listFiles", "/vector_stores/{vectorStoreId}/files").query(PAGE_BOTH_WAYS),
        Spec::get("getFile", "/vector_stores/{vectorStoreId}/files/{fileId}"),
        Spec::post(
            "updateFile",
            "/vector_stores/{vectorStoreId}/files/{fileId}",
        )
        .body(&["attributes"])
        .required(&["attributes"]),
        Spec::delete(
            "deleteFile",
            "/vector_stores/{vectorStoreId}/files/{fileId}",
        ),
        Spec::get(
            "fileContent",
            "/vector_stores/{vectorStoreId}/files/{fileId}/content",
        ),
        Spec::post("addFiles", "/vector_stores/{vectorStoreId}/file_batches").body(&[
            "fileIds",
            "files",
            "attributes",
            "chunkingStrategy",
        ]),
        Spec::get(
            "getBatch",
            "/vector_stores/{vectorStoreId}/file_batches/{batchId}",
        ),
        Spec::post(
            "cancelBatch",
            "/vector_stores/{vectorStoreId}/file_batches/{batchId}/cancel",
        ),
        Spec::get(
            "listBatchFiles",
            "/vector_stores/{vectorStoreId}/file_batches/{batchId}/files",
        )
        .query(PAGE_BOTH_WAYS),
    ]
}

fn batches() -> Vec<Spec> {
    vec![
        Spec::post("create", "/batches")
            .body(&[
                "inputFileId",
                "endpoint",
                "completionWindow",
                "metadata",
                "outputExpiresAfter",
            ])
            .required(&["inputFileId", "endpoint"])
            .defaults(&[("completion_window", "24h")]),
        Spec::get("list", "/batches").query(&["after", "limit"]),
        Spec::get("get", "/batches/{batchId}"),
        Spec::post("cancel", "/batches/{batchId}/cancel"),
    ]
}

fn fine_tuning() -> Vec<Spec> {
    vec![
        Spec::post("create", "/fine_tuning/jobs")
            .body(&[
                "model",
                "trainingFile",
                "validationFile",
                "method",
                "suffix",
                "seed",
                "metadata",
                "hyperparameters",
                "integrations",
            ])
            .required(&["model", "trainingFile"]),
        Spec::get("list", "/fine_tuning/jobs").query(&["after", "limit", "metadata"]),
        Spec::get("get", "/fine_tuning/jobs/{jobId}"),
        Spec::post("cancel", "/fine_tuning/jobs/{jobId}/cancel"),
        Spec::post("pause", "/fine_tuning/jobs/{jobId}/pause"),
        Spec::post("resume", "/fine_tuning/jobs/{jobId}/resume"),
        Spec::get("events", "/fine_tuning/jobs/{jobId}/events").query(&["after", "limit"]),
        Spec::get("checkpoints", "/fine_tuning/jobs/{jobId}/checkpoints")
            .query(&["after", "limit"]),
        Spec::post("runGrader", "/fine_tuning/alpha/graders/run")
            .body(&["grader", "modelSample", "item"])
            .required(&["grader", "modelSample"]),
        Spec::post("validateGrader", "/fine_tuning/alpha/graders/validate")
            .body(&["grader"])
            .required(&["grader"]),
        Spec::delete("deleteModel", "/models/{model}"),
    ]
}

fn containers() -> Vec<Spec> {
    vec![
        Spec::post("create", "/containers")
            .body(&[
                "name",
                "expiresAfter",
                "fileIds",
                "memoryLimit",
                "networkPolicy",
                "skills",
            ])
            .required(&["name"]),
        Spec::get("list", "/containers").query(&["after", "limit", "order", "name"]),
        Spec::get("get", "/containers/{containerId}"),
        Spec::delete("delete", "/containers/{containerId}"),
        Spec::post("addFile", "/containers/{containerId}/files")
            .body(&["fileId", "data", "filename"])
            .kind(Kind::ContainerFile),
        Spec::get("listFiles", "/containers/{containerId}/files").query(PAGE),
        Spec::get("getFile", "/containers/{containerId}/files/{fileId}"),
        Spec::delete("deleteFile", "/containers/{containerId}/files/{fileId}"),
        Spec::get(
            "fileContent",
            "/containers/{containerId}/files/{fileId}/content",
        )
        .kind(Kind::Content),
    ]
}

/// The resource tool `tool`'s name and actions.
fn table(tool: Tool) -> (&'static str, Vec<Spec>) {
    match tool {
        Tool::Responses => ("responses", responses()),
        Tool::Conversations => ("conversations", conversations()),
        Tool::ChatCompletions => ("chatCompletions", chat_completions()),
        Tool::Files => ("files", files()),
        Tool::VectorStores => ("vectorStores", vector_stores()),
        Tool::Batches => ("batches", batches()),
        Tool::FineTuning => ("fineTuning", fine_tuning()),
        _ => ("containers", containers()),
    }
}

/// Runs the action `input` names on the resource tool `tool`.
pub fn run(
    tool: Tool,
    api: &Api,
    transport: &mut impl Transport,
    input: Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let (name, specs) = table(tool);
    let (spec, args) = parse(name, &specs, input)?;
    let path = fill(spec.path, &args)?;
    let url_path = with_query(&path, spec.query, &args);
    match spec.kind {
        Kind::Json => {
            let answer: Value = fetch(
                transport,
                PROVIDER,
                json_request(api, &spec, &url_path, &args),
            )?;
            structured(&scrub(answer))
        }
        Kind::Response => {
            let answer: Value = fetch(
                transport,
                PROVIDER,
                json_request(api, &spec, &url_path, &args),
            )?;
            responses::respond(answer, false)
        }
        Kind::FileUpload => upload_file(api, transport, &path, &args),
        Kind::ContainerFile => container_file(api, transport, &path, &args),
        Kind::Content => content(api, transport, &path),
    }
}

/// The action `input` names and its fields, checked against its row.
fn parse(
    tool: &str,
    specs: &[Spec],
    mut input: Map<String, Value>,
) -> Result<(Spec, Map<String, Value>), Failure> {
    let actions = || {
        specs
            .iter()
            .map(|spec| spec.action)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let Some(Value::String(action)) = input.remove("action") else {
        return Err(invalid(format!("give action, one of: {}", actions())));
    };
    let Some(spec) = specs.iter().find(|spec| spec.action == action) else {
        return Err(invalid(format!(
            "{tool} has no action {action}; use one of: {}",
            actions()
        )));
    };
    let ids = placeholders(spec.path);
    let takes =
        |key: &str| ids.contains(&key) || spec.query.contains(&key) || spec.body.contains(&key);
    if let Some(key) = input.keys().find(|key| !takes(key)) {
        let mut accepted: Vec<&str> = ids.clone();
        accepted.extend(spec.query.iter().chain(spec.body));
        return Err(invalid(format!(
            "{action} takes no {key}; it takes: {}",
            accepted.join(", ")
        )));
    }
    if let Some(missing) = ids
        .iter()
        .chain(spec.required)
        .find(|key| input.get(**key).is_none_or(Value::is_null))
    {
        return Err(invalid(format!("{action} needs {missing}")));
    }
    Ok((*spec, input))
}

/// The `{field}` names in `path`.
fn placeholders(path: &str) -> Vec<&str> {
    path.split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
        .collect()
}

/// `path` with each `{field}` replaced by that input, percent-encoded.
fn fill(path: &str, args: &Map<String, Value>) -> Result<String, Failure> {
    let mut out = path.to_owned();
    for name in placeholders(path) {
        let value = text(args, name)?;
        out = out.replace(&format!("{{{name}}}"), &encode(value));
    }
    Ok(out)
}

/// The input `key` as text.
fn text<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str, Failure> {
    match args.get(key) {
        Some(Value::String(value)) if !value.is_empty() => Ok(value),
        _ => Err(invalid(format!("{key} must be a non-empty string"))),
    }
}

/// `path` with a query string of the `fields` given: a list as `key[]`
/// pairs and an object as `key[name]` pairs, as the SDK sends them.
fn with_query(path: &str, fields: &[&str], args: &Map<String, Value>) -> String {
    let mut pairs = Vec::new();
    for field in fields {
        if let Some(value) = args.get(*field) {
            flatten(&snake(field), value, &mut pairs);
        }
    }
    if pairs.is_empty() {
        return path.to_owned();
    }
    let query: Vec<String> = pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect();
    format!("{path}?{}", query.join("&"))
}

fn flatten(key: &str, value: &Value, pairs: &mut Vec<(String, String)>) {
    match value {
        Value::Null => {}
        Value::String(text) => pairs.push((key.to_owned(), text.clone())),
        Value::Array(items) => {
            for item in items {
                flatten(&format!("{key}[]"), item, pairs);
            }
        }
        Value::Object(map) => {
            for (name, item) in map {
                flatten(&format!("{key}[{name}]"), item, pairs);
            }
        }
        other => pairs.push((key.to_owned(), other.to_string())),
    }
}

/// `camelCase` as `snake_case`.
fn snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The request of a JSON action: a POST that takes body fields sends them
/// (`snake_case`, with the row's defaults) as a JSON object.
fn json_request(api: &Api, spec: &Spec, path: &str, args: &Map<String, Value>) -> Request {
    let request = api.request(spec.method, path);
    if spec.body.is_empty() {
        return request;
    }
    let mut body = Map::new();
    for field in spec.body {
        if let Some(value) = args.get(*field) {
            body.insert(snake(field), value.clone());
        }
    }
    for (key, value) in spec.defaults {
        body.entry(*key).or_insert_with(|| json!(value));
    }
    with_json(request, &body)
}

/// Uploads base64 `data` as a file with a `purpose`.
fn upload_file(
    api: &Api,
    transport: &mut impl Transport,
    path: &str,
    args: &Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let file = decode_upload(args)?;
    let mut form = Multipart::new()
        .text("purpose", text(args, "purpose")?)
        .file("file", &file.filename, &file.mime, &file.bytes);
    if let Some(seconds) = args.get("expiresAfterSeconds") {
        form = form_field(
            form,
            "expires_after",
            &json!({ "anchor": "created_at", "seconds": seconds }),
        );
    }
    let request = form.into_request(api.request(Method::Post, path));
    let answer: Value = fetch(transport, PROVIDER, request)?;
    structured(&answer)
}

/// The file in the inputs `data` (base64) and `filename`.
fn decode_upload(args: &Map<String, Value>) -> Result<Upload, Failure> {
    let filename = match args.get("filename") {
        None => None,
        Some(_) => Some(text(args, "filename")?),
    };
    Upload::decode("data", text(args, "data")?, filename, "file")
}

/// Adds a file to a container: an OpenAI file by `fileId`, or base64
/// `data` uploaded as multipart.
fn container_file(
    api: &Api,
    transport: &mut impl Transport,
    path: &str,
    args: &Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let request = match (args.get("fileId"), args.get("data")) {
        (Some(_), None) => with_json(
            api.request(Method::Post, path),
            &json!({ "file_id": text(args, "fileId")? }),
        ),
        (None, Some(_)) => {
            let file = decode_upload(args)?;
            Multipart::new()
                .file("file", &file.filename, &file.mime, &file.bytes)
                .into_request(api.request(Method::Post, path))
        }
        _ => return Err(invalid("addFile needs fileId or data, not both")),
    };
    let answer: Value = fetch(transport, PROVIDER, request)?;
    structured(&answer)
}

/// A file's bytes: text (JSONL, CSV…) in `text`, anything else as a
/// resource block addressed by its API URL.
fn content(api: &Api, transport: &mut impl Transport, path: &str) -> Result<ToolResponse, Failure> {
    let request = api.request_accepting(Method::Get, path, "*/*");
    let file = match fetch_bytes(transport, PROVIDER, request, "application/octet-stream") {
        Err(Failure::Connector(ConnectorError::Upstream(why))) if why.contains("response body") => {
            return Ok(ToolResponse::error(format!(
                "{PROVIDER}'s file could not be read whole, most likely because it is larger \
                 than the host lets a connector receive (16 MiB by default); download it \
                 outside mesher ({why})"
            )));
        }
        other => other?,
    };
    let mut summary = json!({ "mimeType": file.mime, "bytes": file.body.len() });
    if is_text(&file.mime) {
        summary["text"] = json!(String::from_utf8_lossy(&file.body));
        return structured(&summary);
    }
    let block = media_block(&api.url(path), &file.mime, &encode_base64(&file.body));
    structured_with(&summary, vec![block])
}

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `messageBatches`: many `createMessage` requests at half price, answered
//! within 24 hours.

use mesher_connectors_kit::media::fetch_bytes;
use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured, with_query};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::messages::{Answer, CreateMessage, MessageBody};
use super::models::ModelPicker;
use super::{Deleted, invalid, required};
use crate::{Api, PROVIDER, with_betas};

/// What `messageBatches` does.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Create,
    Get,
    List,
    Cancel,
    Delete,
    Results,
}

/// `messageBatches`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageBatches {
    action: Action,
    batch_id: Option<String>,
    requests: Option<Vec<BatchRequest>>,
    #[serde(default)]
    betas: Vec<String>,
    limit: Option<u32>,
    after_id: Option<String>,
    before_id: Option<String>,
    custom_ids: Option<Vec<String>>,
}

/// One request of a batch: its id and a `createMessage` input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BatchRequest {
    custom_id: String,
    params: CreateMessage,
}

/// A batch as the API describes it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Batch {
    id: String,
    processing_status: String,
    #[serde(default)]
    request_counts: Counts,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ended_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cancel_initiated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    archived_at: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
struct Counts {
    #[serde(default)]
    processing: u64,
    #[serde(default)]
    succeeded: u64,
    #[serde(default)]
    errored: u64,
    #[serde(default)]
    canceled: u64,
    #[serde(default)]
    expired: u64,
}

#[derive(Debug, Serialize)]
struct One {
    batch: Batch,
}

#[derive(Debug, Deserialize)]
struct BatchList {
    data: Vec<Batch>,
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    first_id: Option<String>,
    #[serde(default)]
    last_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    batches: Vec<Batch>,
    has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeletedBody {
    id: String,
}

/// One line of a batch's results.
#[derive(Debug, Deserialize)]
struct ResultLine {
    custom_id: String,
    result: ResultBody,
}

#[derive(Debug, Deserialize)]
struct ResultBody {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    message: Option<MessageBody>,
    #[serde(default)]
    error: Option<Value>,
}

/// One request's result: the answer as `createMessage` gives it, or why
/// there is none.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchResult {
    custom_id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    answer: Option<Answer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Results {
    batch_id: String,
    results: Vec<BatchResult>,
}

/// Runs the `messageBatches` action the input names.
pub fn message_batches(
    api: &Api,
    transport: &mut impl Transport,
    input: MessageBatches,
) -> Result<ToolResponse, Failure> {
    let batch_path = |action: &str| -> Result<String, Failure> {
        let id = required(input.batch_id.as_deref(), "batchId", action)?;
        Ok(format!("/v1/messages/batches/{}", encode(id)))
    };
    match input.action {
        Action::Create => {
            let requests = required(input.requests, "requests", "create")?;
            create(api, transport, requests, input.betas)
        }
        Action::Get => {
            let batch: Batch = fetch(transport, PROVIDER, api.get(&batch_path("get")?))?;
            structured(&One { batch })
        }
        Action::List => {
            let url = with_query(
                "/v1/messages/batches",
                [
                    ("limit", input.limit.map(|limit| limit.to_string())),
                    ("after_id", input.after_id),
                    ("before_id", input.before_id),
                ],
            );
            let listed: BatchList = fetch(transport, PROVIDER, api.get(&url))?;
            structured(&Listed {
                batches: listed.data,
                has_more: listed.has_more,
                first_id: listed.first_id,
                last_id: listed.last_id,
            })
        }
        Action::Cancel => {
            let path = format!("{}/cancel", batch_path("cancel")?);
            let batch: Batch = fetch(transport, PROVIDER, api.post_empty(&path))?;
            structured(&One { batch })
        }
        Action::Delete => {
            let gone: DeletedBody = fetch(transport, PROVIDER, api.delete(&batch_path("delete")?))?;
            structured(&Deleted { deleted: gone.id })
        }
        Action::Results => {
            let path = batch_path("results")?;
            results(api, transport, &path, input.custom_ids.as_deref())
        }
    }
}

/// Whether `id` is a custom id the API takes: 1 to 64 letters, digits,
/// `-` and `_`.
fn valid_custom_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Sends the batch, each request built as `createMessage` builds it.
fn create(
    api: &Api,
    transport: &mut impl Transport,
    requests: Vec<BatchRequest>,
    mut betas: Vec<String>,
) -> Result<ToolResponse, Failure> {
    if requests.is_empty() {
        return Err(invalid("requests needs at least one request"));
    }
    if let Some(bad) = requests
        .iter()
        .find(|request| !valid_custom_id(&request.custom_id))
    {
        return Err(invalid(format!(
            "customId {:?} must be 1 to 64 letters, digits, - or _",
            bad.custom_id
        )));
    }
    let mut picker = ModelPicker::default();
    let mut bodies = Vec::with_capacity(requests.len());
    for request in requests {
        let prepared = request.params.prepare(api, transport, &mut picker)?;
        for beta in prepared.betas {
            if !betas.contains(&beta) {
                betas.push(beta);
            }
        }
        bodies.push(json!({ "custom_id": request.custom_id, "params": prepared.body }));
    }
    let request = with_betas(
        api.post("/v1/messages/batches", &json!({ "requests": bodies })),
        &betas,
    );
    let batch: Batch = fetch(transport, PROVIDER, request)?;
    structured(&One { batch })
}

/// An ended batch's results, optionally only those of `custom_ids`.
fn results(
    api: &Api,
    transport: &mut impl Transport,
    path: &str,
    custom_ids: Option<&[String]>,
) -> Result<ToolResponse, Failure> {
    let batch: Batch = fetch(transport, PROVIDER, api.get(path))?;
    if batch.processing_status != "ended" {
        return Err(Failure::Api(ToolResponse::error(format!(
            "batch {} is {}: its results come once it has ended; check again with action get",
            batch.id, batch.processing_status
        ))));
    }
    let lines = fetch_bytes(
        transport,
        PROVIDER,
        api.get_bytes(&format!("{path}/results")),
        "application/x-jsonl",
    )?;
    let text = String::from_utf8_lossy(&lines.body);
    let mut results = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let parsed: ResultLine = serde_json::from_str(line).map_err(|err| {
            Failure::Connector(ConnectorError::Upstream(format!(
                "{PROVIDER} sent a batch result that could not be read: {err}"
            )))
        })?;
        if custom_ids.is_some_and(|ids| !ids.contains(&parsed.custom_id)) {
            continue;
        }
        results.push(BatchResult {
            custom_id: parsed.custom_id,
            kind: parsed.result.kind,
            answer: parsed
                .result
                .message
                .map(|message| Answer::read(message, true)),
            error: parsed.result.error.as_ref().map(error_text),
        });
    }
    structured(&Results {
        batch_id: batch.id,
        results,
    })
}

/// The message of a result's error: `{"error": {"message"}}` as the API
/// nests it, else its own `message`, else the whole object.
fn error_text(error: &Value) -> String {
    error["error"]["message"]
        .as_str()
        .or_else(|| error["message"].as_str())
        .map_or_else(|| error.to_string(), str::to_owned)
}

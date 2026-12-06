// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `messageBatches`: create, get, list, cancel, delete and results.

use mesher_connectors_kit::fake::{FakeTransport, binary, response};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{MODELS, call, structured_of};
use crate::ConnectorError;

const RUNNING: &str = r#"{"id":"msgbatch_1","type":"message_batch","processing_status":"in_progress",
  "request_counts":{"processing":2,"succeeded":0,"errored":0,"canceled":0,"expired":0},
  "created_at":"2026-12-06T10:00:00Z","expires_at":"2026-12-07T10:00:00Z","ended_at":null,"cancel_initiated_at":null,"archived_at":null,"results_url":null}"#;
const ENDED: &str = r#"{"id":"msgbatch_1","type":"message_batch","processing_status":"ended",
  "request_counts":{"processing":0,"succeeded":1,"errored":2,"canceled":0,"expired":1},
  "created_at":"2026-12-06T10:00:00Z","expires_at":"2026-12-07T10:00:00Z","ended_at":"2026-12-06T10:05:00Z",
  "results_url":"https://api.anthropic.com/v1/messages/batches/msgbatch_1/results"}"#;

fn batches(body: &Value, transport: &mut FakeTransport) -> Value {
    structured_of(&call("messageBatches", body, transport).unwrap())
}

#[test]
fn create_builds_each_request_as_create_message_does() {
    let mut transport = FakeTransport::answering([(200, MODELS), (200, RUNNING)]);
    let created = batches(
        &json!({
            "action": "create",
            "betas": ["a-1"],
            "requests": [
                { "customId": "q1", "params": { "prompt": "One?", "maxTokens": 10, "betas": ["a-1", "b-2"] } },
                { "customId": "q-2_B", "params": { "prompt": "Two?", "jsonSchema": { "type": "object" } } }
            ]
        }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 2, "the models are listed once");
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/messages/batches"
    );
    assert_eq!(transport.header(1, "anthropic-beta"), Some("a-1,b-2"));
    assert_eq!(
        transport.body(1),
        json!({ "requests": [
            { "custom_id": "q1", "params": { "model": "claude-sonnet-5-5", "messages": [{ "role": "user", "content": "One?" }], "max_tokens": 10 } },
            { "custom_id": "q-2_B", "params": { "model": "claude-sonnet-5-5", "messages": [{ "role": "user", "content": "Two?" }],
              "output_config": { "format": { "type": "json_schema", "schema": { "type": "object" } } }, "max_tokens": 4096 } }
        ] })
    );
    assert_eq!(
        created,
        json!({ "batch": { "id": "msgbatch_1", "processingStatus": "in_progress",
            "requestCounts": { "processing": 2, "succeeded": 0, "errored": 0, "canceled": 0, "expired": 0 },
            "createdAt": "2026-12-06T10:00:00Z", "expiresAt": "2026-12-07T10:00:00Z" } })
    );
}

#[test]
fn get_list_cancel_and_delete() {
    let page = format!(
        r#"{{"data":[{RUNNING}],"has_more":true,"first_id":"msgbatch_1","last_id":"msgbatch_1"}}"#
    );
    let mut transport = FakeTransport::answering([
        (200, ENDED),
        (200, page.as_str()),
        (200, r#"{"data":[]}"#),
        (
            200,
            r#"{"id":"msgbatch_1","processing_status":"canceling","cancel_initiated_at":"2026-12-06T10:01:00Z"}"#,
        ),
        (200, r#"{"id":"msgbatch_1","type":"message_batch_deleted"}"#),
    ]);
    let got = batches(
        &json!({ "action": "get", "batchId": "msgbatch_1" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        "https://api.anthropic.com/v1/messages/batches/msgbatch_1"
    );
    assert_eq!(got["batch"]["endedAt"], "2026-12-06T10:05:00Z");

    let listed = batches(
        &json!({ "action": "list", "limit": 1, "afterId": "msgbatch_0", "beforeId": "msgbatch_9" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/messages/batches?limit=1&after_id=msgbatch_0&before_id=msgbatch_9"
    );
    assert_eq!(listed["hasMore"], true);
    assert_eq!(listed["lastId"], "msgbatch_1");
    assert_eq!(
        batches(&json!({ "action": "list" }), &mut transport),
        json!({ "batches": [], "hasMore": false })
    );

    let canceled = batches(
        &json!({ "action": "cancel", "batchId": "msgbatch_1" }),
        &mut transport,
    );
    assert_eq!(transport.sent[3].method, Method::Post);
    assert_eq!(
        transport.sent[3].url,
        "https://api.anthropic.com/v1/messages/batches/msgbatch_1/cancel"
    );
    assert_eq!(transport.sent[3].body, b"");
    assert_eq!(
        canceled["batch"]["cancelInitiatedAt"],
        "2026-12-06T10:01:00Z"
    );
    assert_eq!(
        canceled["batch"]["requestCounts"],
        json!({ "processing": 0, "succeeded": 0, "errored": 0, "canceled": 0, "expired": 0 })
    );

    let gone = batches(
        &json!({ "action": "delete", "batchId": "msgbatch_1" }),
        &mut transport,
    );
    assert_eq!(transport.sent[4].method, Method::Delete);
    assert_eq!(gone, json!({ "deleted": "msgbatch_1" }));
}

const RESULTS: &str = concat!(
    r#"{"custom_id":"q1","result":{"type":"succeeded","message":{"id":"msg_1","model":"m","stop_reason":"end_turn","content":[{"type":"text","text":"{\"a\":1}"}],"usage":{"input_tokens":3,"output_tokens":4}}}}"#,
    "\n\n",
    r#"{"custom_id":"q2","result":{"type":"errored","error":{"type":"error","error":{"type":"invalid_request_error","message":"max_tokens: Field required"}}}}"#,
    "\n",
    r#"{"custom_id":"q3","result":{"type":"errored","error":{"message":"flat"}}}"#,
    "\n",
    r#"{"custom_id":"q4","result":{"type":"errored","error":{"code":7}}}"#,
    "\n",
    r#"{"custom_id":"q5","result":{"type":"expired"}}"#,
    "\n"
);

#[test]
fn results_read_every_line_once_the_batch_has_ended() {
    let mut transport = FakeTransport::new([
        Ok(response(200, ENDED)),
        Ok(binary(200, "application/binary", RESULTS.as_bytes())),
        Ok(response(200, ENDED)),
        Ok(binary(200, "application/binary", RESULTS.as_bytes())),
    ]);
    let all = batches(
        &json!({ "action": "results", "batchId": "msgbatch_1" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/messages/batches/msgbatch_1/results"
    );
    assert_eq!(transport.header(1, "accept"), Some("application/binary"));
    assert_eq!(
        all,
        json!({ "batchId": "msgbatch_1", "results": [
            { "customId": "q1", "type": "succeeded", "id": "msg_1", "model": "m", "stopReason": "end_turn", "text": "{\"a\":1}", "json": { "a": 1 },
              "usage": { "inputTokens": 3, "outputTokens": 4, "cacheReadInputTokens": 0, "cacheCreationInputTokens": 0 } },
            { "customId": "q2", "type": "errored", "error": "max_tokens: Field required" },
            { "customId": "q3", "type": "errored", "error": "flat" },
            { "customId": "q4", "type": "errored", "error": "{\"code\":7}" },
            { "customId": "q5", "type": "expired" }
        ] })
    );
    let some = batches(
        &json!({ "action": "results", "batchId": "msgbatch_1", "customIds": ["q5"] }),
        &mut transport,
    );
    assert_eq!(
        some["results"],
        json!([{ "customId": "q5", "type": "expired" }])
    );
}

#[test]
fn results_wait_for_the_batch_to_end_and_need_readable_lines() {
    let mut transport = FakeTransport::new([
        Ok(response(200, RUNNING)),
        Ok(response(200, ENDED)),
        Ok(binary(200, "application/binary", b"not json\n")),
    ]);
    let body = json!({ "action": "results", "batchId": "msgbatch_1" });
    assert_eq!(
        call("messageBatches", &body, &mut transport),
        Ok(ToolResponse::error(
            "batch msgbatch_1 is in_progress: its results come once it has ended; check again with action get"
        ))
    );
    let unreadable = call("messageBatches", &body, &mut transport);
    assert!(
        matches!(&unreadable, Err(ConnectorError::Upstream(m)) if m.starts_with("Anthropic sent a batch result that could not be read")),
        "{unreadable:?}"
    );
}

#[test]
fn missing_or_bad_input_is_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    let long = "x".repeat(65);
    for (body, message) in [
        (
            json!({ "action": "create" }),
            "action create needs requests".to_owned(),
        ),
        (
            json!({ "action": "create", "requests": [] }),
            "requests needs at least one request".to_owned(),
        ),
        (
            json!({ "action": "create", "requests": [{ "customId": "a b", "params": { "prompt": "a" } }] }),
            "customId \"a b\" must be 1 to 64 letters, digits, - or _".to_owned(),
        ),
        (
            json!({ "action": "create", "requests": [{ "customId": long, "params": { "prompt": "a" } }] }),
            format!("customId \"{long}\" must be 1 to 64 letters, digits, - or _"),
        ),
        (
            json!({ "action": "create", "requests": [{ "customId": "a", "params": {} }] }),
            "give either prompt or messages".to_owned(),
        ),
        (
            json!({ "action": "get" }),
            "action get needs batchId".to_owned(),
        ),
        (
            json!({ "action": "cancel" }),
            "action cancel needs batchId".to_owned(),
        ),
        (
            json!({ "action": "delete" }),
            "action delete needs batchId".to_owned(),
        ),
        (
            json!({ "action": "results" }),
            "action results needs batchId".to_owned(),
        ),
    ] {
        assert_eq!(
            call("messageBatches", &body, &mut transport),
            Err(ConnectorError::InvalidInput(message)),
            "{body}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

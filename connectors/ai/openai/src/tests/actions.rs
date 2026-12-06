// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The resource tools: every action's request, input checks, uploads and
//! downloads.

use mesher_connectors_kit::fake::{FakeTransport, binary};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::{blocks_of, call, structured_of, text_body};
use crate::{ConnectorError, ToolResponse};

const BASE: &str = "https://api.openai.com/v1";

/// Every JSON action: the tool, its input, the method and path sent and
/// the JSON body (`null` for none).
#[expect(clippy::too_many_lines, reason = "one row per action")]
fn cases() -> Vec<(&'static str, Value, Method, &'static str, Value)> {
    use Method::{Delete, Get, Post};
    vec![
        (
            "responses",
            json!({ "action": "delete", "responseId": "resp_1" }),
            Delete,
            "/responses/resp_1",
            Value::Null,
        ),
        (
            "responses",
            json!({ "action": "compact", "model": "gpt-5", "previousResponseId": "resp_1", "instructions": "x" }),
            Post,
            "/responses/compact",
            json!({ "model": "gpt-5", "previous_response_id": "resp_1", "instructions": "x" }),
        ),
        (
            "responses",
            json!({ "action": "inputTokens", "model": "gpt-5", "input": "Hi", "toolChoice": "auto" }),
            Post,
            "/responses/input_tokens",
            json!({ "model": "gpt-5", "input": "Hi", "tool_choice": "auto" }),
        ),
        (
            "conversations",
            json!({ "action": "create" }),
            Post,
            "/conversations",
            json!({}),
        ),
        (
            "conversations",
            json!({ "action": "get", "conversationId": "conv_1" }),
            Get,
            "/conversations/conv_1",
            Value::Null,
        ),
        (
            "conversations",
            json!({ "action": "update", "conversationId": "conv_1", "metadata": { "k": "v" } }),
            Post,
            "/conversations/conv_1",
            json!({ "metadata": { "k": "v" } }),
        ),
        (
            "conversations",
            json!({ "action": "delete", "conversationId": "conv_1" }),
            Delete,
            "/conversations/conv_1",
            Value::Null,
        ),
        (
            "conversations",
            json!({ "action": "addItems", "conversationId": "conv_1", "items": [{ "type": "message" }], "include": ["x"] }),
            Post,
            "/conversations/conv_1/items?include%5B%5D=x",
            json!({ "items": [{ "type": "message" }] }),
        ),
        (
            "conversations",
            json!({ "action": "listItems", "conversationId": "conv_1", "after": "msg_1", "limit": 2 }),
            Get,
            "/conversations/conv_1/items?after=msg_1&limit=2",
            Value::Null,
        ),
        (
            "conversations",
            json!({ "action": "getItem", "conversationId": "conv_1", "itemId": "msg_1" }),
            Get,
            "/conversations/conv_1/items/msg_1",
            Value::Null,
        ),
        (
            "conversations",
            json!({ "action": "deleteItem", "conversationId": "conv_1", "itemId": "msg_1" }),
            Delete,
            "/conversations/conv_1/items/msg_1",
            Value::Null,
        ),
        (
            "chatCompletions",
            json!({ "action": "list", "model": "gpt-5", "metadata": { "run": "7" }, "limit": 10 }),
            Get,
            "/chat/completions?limit=10&model=gpt-5&metadata%5Brun%5D=7",
            Value::Null,
        ),
        (
            "chatCompletions",
            json!({ "action": "get", "completionId": "c_1" }),
            Get,
            "/chat/completions/c_1",
            Value::Null,
        ),
        (
            "chatCompletions",
            json!({ "action": "update", "completionId": "c_1", "metadata": {} }),
            Post,
            "/chat/completions/c_1",
            json!({ "metadata": {} }),
        ),
        (
            "chatCompletions",
            json!({ "action": "delete", "completionId": "c_1" }),
            Delete,
            "/chat/completions/c_1",
            Value::Null,
        ),
        (
            "chatCompletions",
            json!({ "action": "messages", "completionId": "c_1", "order": "asc" }),
            Get,
            "/chat/completions/c_1/messages?order=asc",
            Value::Null,
        ),
        (
            "files",
            json!({ "action": "list", "purpose": "batch" }),
            Get,
            "/files?purpose=batch",
            Value::Null,
        ),
        (
            "files",
            json!({ "action": "get", "fileId": "file-1" }),
            Get,
            "/files/file-1",
            Value::Null,
        ),
        (
            "files",
            json!({ "action": "delete", "fileId": "file-1" }),
            Delete,
            "/files/file-1",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "create", "name": "docs", "fileIds": ["file-1"], "expiresAfter": { "anchor": "last_active_at", "days": 7 } }),
            Post,
            "/vector_stores",
            json!({ "name": "docs", "file_ids": ["file-1"], "expires_after": { "anchor": "last_active_at", "days": 7 } }),
        ),
        (
            "vectorStores",
            json!({ "action": "list", "before": "vs_9" }),
            Get,
            "/vector_stores?before=vs_9",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "get", "vectorStoreId": "vs_1" }),
            Get,
            "/vector_stores/vs_1",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "update", "vectorStoreId": "vs_1", "name": "n" }),
            Post,
            "/vector_stores/vs_1",
            json!({ "name": "n" }),
        ),
        (
            "vectorStores",
            json!({ "action": "delete", "vectorStoreId": "vs_1" }),
            Delete,
            "/vector_stores/vs_1",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "search", "vectorStoreId": "vs_1", "query": "refunds", "maxNumResults": 3, "rewriteQuery": true }),
            Post,
            "/vector_stores/vs_1/search",
            json!({ "query": "refunds", "max_num_results": 3, "rewrite_query": true }),
        ),
        (
            "vectorStores",
            json!({ "action": "addFile", "vectorStoreId": "vs_1", "fileId": "file-1", "attributes": { "lang": "en" } }),
            Post,
            "/vector_stores/vs_1/files",
            json!({ "file_id": "file-1", "attributes": { "lang": "en" } }),
        ),
        (
            "vectorStores",
            json!({ "action": "listFiles", "vectorStoreId": "vs_1", "filter": "failed" }),
            Get,
            "/vector_stores/vs_1/files?filter=failed",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "getFile", "vectorStoreId": "vs_1", "fileId": "file-1" }),
            Get,
            "/vector_stores/vs_1/files/file-1",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "updateFile", "vectorStoreId": "vs_1", "fileId": "file-1", "attributes": {} }),
            Post,
            "/vector_stores/vs_1/files/file-1",
            json!({ "attributes": {} }),
        ),
        (
            "vectorStores",
            json!({ "action": "deleteFile", "vectorStoreId": "vs_1", "fileId": "file-1" }),
            Delete,
            "/vector_stores/vs_1/files/file-1",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "fileContent", "vectorStoreId": "vs_1", "fileId": "file-1" }),
            Get,
            "/vector_stores/vs_1/files/file-1/content",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "addFiles", "vectorStoreId": "vs_1", "fileIds": ["file-1", "file-2"] }),
            Post,
            "/vector_stores/vs_1/file_batches",
            json!({ "file_ids": ["file-1", "file-2"] }),
        ),
        (
            "vectorStores",
            json!({ "action": "getBatch", "vectorStoreId": "vs_1", "batchId": "vsfb_1" }),
            Get,
            "/vector_stores/vs_1/file_batches/vsfb_1",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "cancelBatch", "vectorStoreId": "vs_1", "batchId": "vsfb_1" }),
            Post,
            "/vector_stores/vs_1/file_batches/vsfb_1/cancel",
            Value::Null,
        ),
        (
            "vectorStores",
            json!({ "action": "listBatchFiles", "vectorStoreId": "vs_1", "batchId": "vsfb_1", "limit": 1 }),
            Get,
            "/vector_stores/vs_1/file_batches/vsfb_1/files?limit=1",
            Value::Null,
        ),
        (
            "batches",
            json!({ "action": "create", "inputFileId": "file-1", "endpoint": "/v1/responses" }),
            Post,
            "/batches",
            json!({ "input_file_id": "file-1", "endpoint": "/v1/responses", "completion_window": "24h" }),
        ),
        (
            "batches",
            json!({ "action": "create", "inputFileId": "file-1", "endpoint": "/v1/embeddings", "completionWindow": "2h", "metadata": { "k": "v" } }),
            Post,
            "/batches",
            json!({ "input_file_id": "file-1", "endpoint": "/v1/embeddings", "completion_window": "2h", "metadata": { "k": "v" } }),
        ),
        (
            "batches",
            json!({ "action": "list", "after": "batch_1", "limit": 5 }),
            Get,
            "/batches?after=batch_1&limit=5",
            Value::Null,
        ),
        (
            "batches",
            json!({ "action": "get", "batchId": "batch_1" }),
            Get,
            "/batches/batch_1",
            Value::Null,
        ),
        (
            "batches",
            json!({ "action": "cancel", "batchId": "batch_1" }),
            Post,
            "/batches/batch_1/cancel",
            Value::Null,
        ),
        (
            "fineTuning",
            json!({ "action": "create", "model": "gpt-4.1-mini-2025-04-14", "trainingFile": "file-1", "suffix": "acme" }),
            Post,
            "/fine_tuning/jobs",
            json!({ "model": "gpt-4.1-mini-2025-04-14", "training_file": "file-1", "suffix": "acme" }),
        ),
        (
            "fineTuning",
            json!({ "action": "list", "metadata": null }),
            Get,
            "/fine_tuning/jobs",
            Value::Null,
        ),
        (
            "fineTuning",
            json!({ "action": "get", "jobId": "ftjob_1" }),
            Get,
            "/fine_tuning/jobs/ftjob_1",
            Value::Null,
        ),
        (
            "fineTuning",
            json!({ "action": "cancel", "jobId": "ftjob_1" }),
            Post,
            "/fine_tuning/jobs/ftjob_1/cancel",
            Value::Null,
        ),
        (
            "fineTuning",
            json!({ "action": "pause", "jobId": "ftjob_1" }),
            Post,
            "/fine_tuning/jobs/ftjob_1/pause",
            Value::Null,
        ),
        (
            "fineTuning",
            json!({ "action": "resume", "jobId": "ftjob_1" }),
            Post,
            "/fine_tuning/jobs/ftjob_1/resume",
            Value::Null,
        ),
        (
            "fineTuning",
            json!({ "action": "events", "jobId": "ftjob_1", "limit": 3 }),
            Get,
            "/fine_tuning/jobs/ftjob_1/events?limit=3",
            Value::Null,
        ),
        (
            "fineTuning",
            json!({ "action": "checkpoints", "jobId": "ftjob_1" }),
            Get,
            "/fine_tuning/jobs/ftjob_1/checkpoints",
            Value::Null,
        ),
        (
            "fineTuning",
            json!({ "action": "runGrader", "grader": { "type": "string_check" }, "modelSample": "yes", "item": {} }),
            Post,
            "/fine_tuning/alpha/graders/run",
            json!({ "grader": { "type": "string_check" }, "model_sample": "yes", "item": {} }),
        ),
        (
            "fineTuning",
            json!({ "action": "validateGrader", "grader": { "type": "string_check" } }),
            Post,
            "/fine_tuning/alpha/graders/validate",
            json!({ "grader": { "type": "string_check" } }),
        ),
        (
            "fineTuning",
            json!({ "action": "deleteModel", "model": "ft:gpt-5:acme:1" }),
            Delete,
            "/models/ft%3Agpt-5%3Aacme%3A1",
            Value::Null,
        ),
        (
            "containers",
            json!({ "action": "create", "name": "work", "memoryLimit": "4g" }),
            Post,
            "/containers",
            json!({ "name": "work", "memory_limit": "4g" }),
        ),
        (
            "containers",
            json!({ "action": "list", "name": "work", "limit": 2 }),
            Get,
            "/containers?limit=2&name=work",
            Value::Null,
        ),
        (
            "containers",
            json!({ "action": "get", "containerId": "cntr_1" }),
            Get,
            "/containers/cntr_1",
            Value::Null,
        ),
        (
            "containers",
            json!({ "action": "delete", "containerId": "cntr_1" }),
            Delete,
            "/containers/cntr_1",
            Value::Null,
        ),
        (
            "containers",
            json!({ "action": "listFiles", "containerId": "cntr_1" }),
            Get,
            "/containers/cntr_1/files",
            Value::Null,
        ),
        (
            "containers",
            json!({ "action": "getFile", "containerId": "cntr_1", "fileId": "cfile_1" }),
            Get,
            "/containers/cntr_1/files/cfile_1",
            Value::Null,
        ),
        (
            "containers",
            json!({ "action": "deleteFile", "containerId": "cntr_1", "fileId": "cfile_1" }),
            Delete,
            "/containers/cntr_1/files/cfile_1",
            Value::Null,
        ),
    ]
}

#[test]
fn every_action_sends_its_request_and_returns_the_api_object() {
    for (tool, input, method, path, body) in cases() {
        let mut transport = FakeTransport::answering([(200, r#"{"id":"x","object":"thing"}"#)]);
        let answer = call(tool, &input, &mut transport).unwrap();
        let sent = &transport.sent[0];
        assert_eq!(
            (sent.method, sent.url.as_str()),
            (method, format!("{BASE}{path}").as_str()),
            "{input}"
        );
        if body.is_null() {
            assert_eq!(sent.body.len(), 0, "{input}: no body");
        } else {
            assert_eq!(transport.body(0), body, "{input}");
        }
        assert_eq!(
            structured_of(&answer),
            json!({ "id": "x", "object": "thing" }),
            "{input}"
        );
    }
}

#[test]
fn actions_check_their_input_before_sending() {
    let mut transport = FakeTransport::default();
    for (tool, input, why) in [
        (
            "files",
            json!({}),
            "give action, one of: upload, list, get, delete, content",
        ),
        (
            "batches",
            json!({ "action": 1 }),
            "give action, one of: create, list, get, cancel",
        ),
        (
            "batches",
            json!({ "action": "retry" }),
            "batches has no action retry; use one of: create, list, get, cancel",
        ),
        (
            "files",
            json!({ "action": "get", "fileId": "file-1", "limit": 2 }),
            "get takes no limit; it takes: fileId",
        ),
        ("files", json!({ "action": "get" }), "get needs fileId"),
        (
            "files",
            json!({ "action": "get", "fileId": null }),
            "get needs fileId",
        ),
        (
            "vectorStores",
            json!({ "action": "search", "vectorStoreId": "vs_1" }),
            "search needs query",
        ),
        (
            "files",
            json!({ "action": "get", "fileId": 7 }),
            "fileId must be a non-empty string",
        ),
        (
            "files",
            json!({ "action": "get", "fileId": "" }),
            "fileId must be a non-empty string",
        ),
        (
            "containers",
            json!({ "action": "addFile", "containerId": "c" }),
            "addFile needs fileId or data, not both",
        ),
        (
            "containers",
            json!({ "action": "addFile", "containerId": "c", "fileId": "file-1", "data": "aGk=" }),
            "addFile needs fileId or data, not both",
        ),
        (
            "files",
            json!({ "action": "upload", "data": "aGk=", "purpose": "batch", "filename": 1 }),
            "filename must be a non-empty string",
        ),
        (
            "files",
            json!({ "action": "upload", "data": "aGk=", "purpose": 1 }),
            "purpose must be a non-empty string",
        ),
        (
            "files",
            json!({ "action": "upload", "data": "%", "purpose": "batch" }),
            "data is not base64",
        ),
        (
            "conversations",
            json!({ "action": "update", "conversationId": "c" }),
            "update needs metadata",
        ),
    ] {
        let answer = call(tool, &input, &mut transport);
        assert!(
            matches!(&answer, Err(ConnectorError::InvalidInput(m)) if m.starts_with(why)),
            "{input}: {answer:?}"
        );
    }
    let not_an_object = call("files", &json!(["list"]), &mut transport);
    assert!(matches!(
        not_an_object,
        Err(ConnectorError::InvalidInput(_))
    ));
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn files_upload_sends_a_form() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"id":"file-1","object":"file","bytes":3,"filename":"rows.jsonl","purpose":"batch"}"#,
        ),
        (200, r#"{"id":"file-2"}"#),
    ]);
    let input = json!({
        "action": "upload", "data": "e30K", "filename": "rows.jsonl", "purpose": "batch", "expiresAfterSeconds": 3600
    });
    let answer = call("files", &input, &mut transport).unwrap();
    assert_eq!(transport.sent[0].url, format!("{BASE}/files"));
    let sent = text_body(&transport, 0);
    for part in [
        "name=\"purpose\"\r\n\r\nbatch\r\n",
        "name=\"file\"; filename=\"rows.jsonl\"\r\ncontent-type: application/jsonl\r\n\r\n{}\n\r\n",
        "name=\"expires_after[anchor]\"\r\n\r\ncreated_at\r\n",
        "name=\"expires_after[seconds]\"\r\n\r\n3600\r\n",
    ] {
        assert!(sent.contains(part), "{part:?} in {sent}");
    }
    assert_eq!(structured_of(&answer)["id"], "file-1");

    call(
        "files",
        &json!({ "action": "upload", "data": "JVBERi0=", "purpose": "user_data" }),
        &mut transport,
    )
    .unwrap();
    let sent = text_body(&transport, 1);
    assert!(
        sent.contains("filename=\"file.pdf\"\r\ncontent-type: application/pdf"),
        "{sent}"
    );
    assert!(!sent.contains("expires_after"));
}

#[test]
fn container_files_come_by_id_or_as_base64() {
    let mut transport =
        FakeTransport::answering([(200, r#"{"id":"cfile_1"}"#), (200, r#"{"id":"cfile_2"}"#)]);
    let by_id = json!({ "action": "addFile", "containerId": "cntr_1", "fileId": "file-1" });
    call("containers", &by_id, &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{BASE}/containers/cntr_1/files")
    );
    assert_eq!(transport.body(0), json!({ "file_id": "file-1" }));

    let upload = json!({ "action": "addFile", "containerId": "cntr_1", "data": "YSxi", "filename": "data.csv" });
    let answer = call("containers", &upload, &mut transport).unwrap();
    assert!(
        text_body(&transport, 1)
            .contains("filename=\"data.csv\"\r\ncontent-type: text/csv\r\n\r\na,b\r\n")
    );
    assert_eq!(structured_of(&answer), json!({ "id": "cfile_2" }));
}

#[test]
fn file_content_is_text_or_a_resource_block() {
    let mut transport = FakeTransport::new([
        Ok(binary(200, "application/jsonl", b"{\"id\":1}\n")),
        Ok(binary(200, "image/png", b"\x89PNG")),
    ]);
    let answer = call(
        "files",
        &json!({ "action": "content", "fileId": "file-1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{BASE}/files/file-1/content")
    );
    assert_eq!(transport.header(0, "accept"), Some("*/*"));
    assert_eq!(
        structured_of(&answer),
        json!({ "mimeType": "application/jsonl", "bytes": 9, "text": "{\"id\":1}\n" })
    );
    assert_eq!(blocks_of(&answer).len(), 1);

    let input = json!({ "action": "fileContent", "containerId": "cntr_1", "fileId": "cfile_1" });
    let answer = call("containers", &input, &mut transport).unwrap();
    assert_eq!(
        structured_of(&answer),
        json!({ "mimeType": "image/png", "bytes": 4 })
    );
    assert_eq!(
        blocks_of(&answer)[1],
        json!({ "type": "image", "data": "iVBORw==", "mimeType": "image/png" })
    );
}

#[test]
fn a_file_too_large_to_receive_is_a_tool_error() {
    let mut transport = FakeTransport::new([
        Err(HttpError::Transport(
            "response body: LastOperationFailed".into(),
        )),
        Err(HttpError::Transport("send: refused".into())),
    ]);
    let answer = call(
        "files",
        &json!({ "action": "content", "fileId": "file-1" }),
        &mut transport,
    )
    .unwrap();
    assert!(answer.is_error);
    assert!(
        answer
            .content
            .contains("larger than the host lets a connector receive"),
        "{}",
        answer.content
    );
    let other = call(
        "files",
        &json!({ "action": "content", "fileId": "file-1" }),
        &mut transport,
    );
    assert!(matches!(other, Err(ConnectorError::Upstream(m)) if m.contains("refused")));
}

#[test]
fn resource_tools_report_the_api_refusing() {
    let refused = r#"{"error":{"message":"No such File object: file-9"}}"#;
    for (tool, input) in [
        ("files", json!({ "action": "get", "fileId": "file-9" })),
        (
            "files",
            json!({ "action": "upload", "data": "aGk=", "purpose": "batch" }),
        ),
        ("files", json!({ "action": "content", "fileId": "file-9" })),
        (
            "containers",
            json!({ "action": "addFile", "containerId": "c", "fileId": "file-9" }),
        ),
        (
            "responses",
            json!({ "action": "get", "responseId": "resp_9" }),
        ),
    ] {
        let mut transport = FakeTransport::answering([(404, refused)]);
        assert_eq!(
            call(tool, &input, &mut transport),
            Ok(ToolResponse::error(
                "OpenAI answered 404: No such File object: file-9"
            )),
            "{input}"
        );
    }
}

#[test]
fn uploads_check_their_fields() {
    let mut transport = FakeTransport::default();
    for (tool, input, why) in [
        (
            "files",
            json!({ "action": "upload", "data": 5, "purpose": "batch" }),
            "data must be a non-empty string",
        ),
        (
            "containers",
            json!({ "action": "addFile", "containerId": "c", "fileId": 5 }),
            "fileId must be a non-empty string",
        ),
        (
            "containers",
            json!({ "action": "addFile", "containerId": "c", "data": "%" }),
            "data is not base64",
        ),
    ] {
        let answer = call(tool, &input, &mut transport);
        assert!(
            matches!(&answer, Err(ConnectorError::InvalidInput(m)) if m.starts_with(why)),
            "{input}: {answer:?}"
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

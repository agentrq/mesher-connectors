// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `files`: upload, list, get, delete and download.

use mesher_connectors_kit::fake::{FakeTransport, binary, response};
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{call, structured_of};
use crate::ConnectorError;

const PDF: &str = r#"{"id":"file_1","type":"file","filename":"report.pdf","mime_type":"application/pdf","size_bytes":5,"created_at":"2026-12-06T10:00:00Z","downloadable":false,"expires_at":null}"#;
const CHART: &str = r#"{"id":"file_2","type":"file","filename":"chart.png","mime_type":"image/png","size_bytes":3,"created_at":"2026-12-06T10:00:00Z","downloadable":true,"expires_at":"2026-12-07T10:00:00Z"}"#;

fn files(body: &Value, transport: &mut FakeTransport) -> Result<Value, ConnectorError> {
    call("files", body, transport).map(|answer| structured_of(&answer))
}

fn body_text(transport: &FakeTransport, n: usize) -> String {
    String::from_utf8_lossy(&transport.sent[n].body).into_owned()
}

#[test]
fn upload_sends_the_bytes_as_multipart() {
    let mut transport = FakeTransport::answering([(200, PDF), (200, PDF), (200, PDF)]);
    let answer = files(
        &json!({ "action": "upload", "data": "JVBERi0=", "filename": "report.pdf", "expiresInSeconds": 3600 }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(transport.sent[0].url, "https://api.anthropic.com/v1/files");
    assert!(
        transport
            .header(0, "content-type")
            .unwrap()
            .starts_with("multipart/form-data; boundary=")
    );
    let sent = body_text(&transport, 0);
    assert!(
        sent.contains("name=\"file\"; filename=\"report.pdf\"\r\ncontent-type: application/pdf\r\n\r\n%PDF-\r\n"),
        "{sent}"
    );
    assert!(
        sent.contains("name=\"expires_in_seconds\"\r\n\r\n3600\r\n"),
        "{sent}"
    );
    assert_eq!(
        answer,
        json!({ "file": { "id": "file_1", "filename": "report.pdf", "mimeType": "application/pdf", "sizeBytes": 5, "createdAt": "2026-12-06T10:00:00Z", "downloadable": false } })
    );

    files(
        &json!({ "action": "upload", "data": "data:text/csv;base64,YSxi", "filename": "t" }),
        &mut transport,
    )
    .unwrap();
    assert!(body_text(&transport, 1).contains("content-type: text/csv\r\n"));
    assert!(!body_text(&transport, 1).contains("expires_in_seconds"));
    files(
        &json!({ "action": "upload", "data": "YSxi", "filename": "notes.md", "mimeType": "text/plain" }),
        &mut transport,
    )
    .unwrap();
    assert!(body_text(&transport, 2).contains("content-type: text/plain\r\n"));
}

#[test]
fn list_pages_or_names_files() {
    let page = format!(r#"{{"data":[{PDF},{CHART}],"next_page":"page_2"}}"#);
    let one = format!(r#"{{"data":[{PDF}],"next_page":null}}"#);
    let mut transport = FakeTransport::answering([
        (200, page.as_str()),
        (200, one.as_str()),
        (200, one.as_str()),
    ]);
    let listed = files(
        &json!({ "action": "list", "limit": 2, "page": "page_1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.anthropic.com/v1/files?limit=2&page=page_1"
    );
    assert_eq!(listed["files"][1]["expiresAt"], "2026-12-07T10:00:00Z");
    assert_eq!(listed["nextPage"], "page_2");

    let named = files(
        &json!({ "action": "list", "ids": ["file_1", "file 2"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/files?ids%5B%5D=file_1&ids%5B%5D=file%202"
    );
    assert!(named.get("nextPage").is_none());
    files(&json!({ "action": "list" }), &mut transport).unwrap();
    assert_eq!(transport.sent[2].url, "https://api.anthropic.com/v1/files");
}

#[test]
fn get_and_delete_name_the_file() {
    let mut transport = FakeTransport::answering([
        (200, PDF),
        (200, r#"{"id":"file_1","type":"file_deleted"}"#),
    ]);
    let got = files(
        &json!({ "action": "get", "fileId": "file_1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(got["file"]["id"], "file_1");
    let gone = files(
        &json!({ "action": "delete", "fileId": "file_1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[1].method, Method::Delete);
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/files/file_1"
    );
    assert_eq!(gone, json!({ "deleted": "file_1" }));
}

#[test]
fn download_returns_the_bytes_as_a_content_block() {
    let mut transport = FakeTransport::new([
        Ok(response(200, CHART)),
        Ok(binary(200, "application/octet-stream", b"PNG")),
        Ok(response(200, r#"{"id":"file_3","downloadable":true}"#)),
        Ok(binary(200, "text/csv; charset=utf-8", b"a,b")),
    ]);
    let answer = call(
        "files",
        &json!({ "action": "download", "fileId": "file_2" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/files/file_2/content"
    );
    assert_eq!(transport.header(1, "accept"), Some("application/binary"));
    assert_eq!(structured_of(&answer)["file"]["filename"], "chart.png");
    let content: Value = serde_json::from_str(&answer.content).unwrap();
    assert_eq!(
        content[1],
        json!({ "type": "image", "data": "UE5H", "mimeType": "image/png" })
    );

    let csv = call(
        "files",
        &json!({ "action": "download", "fileId": "file_3" }),
        &mut transport,
    )
    .unwrap();
    let content: Value = serde_json::from_str(&csv.content).unwrap();
    assert_eq!(
        content[1],
        json!({ "type": "resource", "resource": { "uri": "https://api.anthropic.com/v1/files/file_3/content", "mimeType": "text/csv", "blob": "YSxi" } })
    );
}

#[test]
fn an_uploaded_file_is_not_downloaded() {
    let mut transport = FakeTransport::answering([(200, PDF)]);
    let answer = call(
        "files",
        &json!({ "action": "download", "fileId": "file_1" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        Err(ConnectorError::InvalidInput(
            "file_1 is not downloadable: only files made by code execution or skills are".into()
        ))
    );
    assert_eq!(transport.sent.len(), 1, "only the metadata is read");
}

#[test]
fn missing_or_bad_input_is_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (json!({ "action": "get" }), "action get needs fileId"),
        (json!({ "action": "delete" }), "action delete needs fileId"),
        (
            json!({ "action": "download" }),
            "action download needs fileId",
        ),
        (
            json!({ "action": "upload", "filename": "a" }),
            "action upload needs data",
        ),
        (
            json!({ "action": "upload", "data": "YQ==" }),
            "action upload needs filename",
        ),
        (
            json!({ "action": "upload", "data": "YQ==", "filename": "a", "expiresInSeconds": 60 }),
            "expiresInSeconds must be between 3600 (an hour) and 7776000 (90 days)",
        ),
        (
            json!({ "action": "upload", "data": "!", "filename": "a" }),
            "data is not base64: Invalid symbol 33, offset 0.",
        ),
        (
            json!({ "action": "list", "ids": ["a"], "limit": 1 }),
            "ids cannot be combined with limit or page",
        ),
        (
            json!({ "action": "list", "ids": ["a"], "page": "p" }),
            "ids cannot be combined with limit or page",
        ),
    ] {
        assert_eq!(
            call("files", &body, &mut transport),
            Err(ConnectorError::InvalidInput(message.into())),
            "{body}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

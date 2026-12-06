// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createMessage` and `countTokens` beyond plain text: attachments, server
//! tools, skills, tool use, citations and the files code execution makes.

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{call, structured_of};
use crate::ConnectorError;

/// A minimal answer.
const OK: &str =
    r#"{"id":"m1","model":"m","stop_reason":"end_turn","content":[{"type":"text","text":"ok"}]}"#;

/// A PNG's first bytes, as base64.
const PNG: &str = "iVBORw0KGgo=";

fn invalid(message: &str) -> Result<mesher_sdk::ToolResponse, ConnectorError> {
    Err(ConnectorError::InvalidInput(message.into()))
}

/// The content of the first turn createMessage sent for `body`.
fn sent_content(body: &Value) -> Value {
    let mut transport = FakeTransport::answering([(200, OK)]);
    call("createMessage", body, &mut transport).unwrap();
    transport.body(0)["messages"][0]["content"].clone()
}

#[test]
fn attachments_come_before_the_prompt_by_url_data_or_file() {
    let content = sent_content(&json!({
        "prompt": "Compare them.",
        "model": "m",
        "citations": true,
        "attachment": { "url": "https://x.test/a.PDF?dl=1", "title": "A", "context": "Draft" },
        "attachments": [
            { "url": "https://x.test/chart.png" },
            { "url": "https://x.test/page", "kind": "document" },
            { "data": format!("data:image/png;base64,{PNG}") },
            { "data": PNG },
            { "data": "JVBERi0=" },
            { "data": "aGVsbG8=", "mimeType": "text/plain; charset=utf-8" },
            { "data": "R0lGODlh" },
            { "data": "/9j/4A==" },
            { "data": "UklGRgAAAABXRUJQ", "mimeType": "image/webp" },
            { "fileId": "file_img", "kind": "image" },
            { "fileId": "file_csv", "kind": "container" },
            { "fileId": "file_doc", "kind": "document" }
        ]
    }));
    assert_eq!(
        content,
        json!([
            { "type": "document", "source": { "type": "url", "url": "https://x.test/a.PDF?dl=1" }, "title": "A", "context": "Draft", "citations": { "enabled": true } },
            { "type": "image", "source": { "type": "url", "url": "https://x.test/chart.png" } },
            { "type": "document", "source": { "type": "url", "url": "https://x.test/page" }, "citations": { "enabled": true } },
            { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": PNG } },
            { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": PNG } },
            { "type": "document", "source": { "type": "base64", "media_type": "application/pdf", "data": "JVBERi0=" }, "citations": { "enabled": true } },
            { "type": "document", "source": { "type": "text", "media_type": "text/plain", "data": "hello" }, "citations": { "enabled": true } },
            { "type": "image", "source": { "type": "base64", "media_type": "image/gif", "data": "R0lGODlh" } },
            { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": "/9j/4A==" } },
            { "type": "image", "source": { "type": "base64", "media_type": "image/webp", "data": "UklGRgAAAABXRUJQ" } },
            { "type": "image", "source": { "type": "file", "file_id": "file_img" } },
            { "type": "container_upload", "file_id": "file_csv" },
            { "type": "document", "source": { "type": "file", "file_id": "file_doc" }, "citations": { "enabled": true } },
            { "type": "text", "text": "Compare them." }
        ])
    );
}

#[test]
fn webp_is_sniffed_from_its_bytes() {
    let content = sent_content(&json!({
        "prompt": "a", "model": "m", "attachment": { "data": "UklGRgAAAABXRUJQ" }
    }));
    assert_eq!(content[0]["source"]["media_type"], "image/webp");
}

#[test]
fn a_file_without_a_kind_is_looked_up() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"f1","mime_type":"image/png"}"#),
        (200, r#"{"id":"f2","mime_type":"text/plain"}"#),
        (200, r#"{"id":"f3","mime_type":"text/csv"}"#),
        (200, r#"{"id":"f4"}"#),
        (200, OK),
    ]);
    let body = json!({
        "messages": [
            { "role": "user", "content": "first" },
            { "role": "assistant", "content": "ok" },
            { "role": "user", "content": [{ "type": "text", "text": "Look." }] }
        ],
        "model": "m",
        "attachments": [{ "fileId": "f1" }, { "fileId": "f2" }, { "fileId": "f3" }, { "fileId": "f 4" }]
    });
    call("createMessage", &body, &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.anthropic.com/v1/files/f1"
    );
    assert_eq!(
        transport.sent[3].url,
        "https://api.anthropic.com/v1/files/f%204"
    );
    let sent = transport.body(4);
    assert_eq!(sent["messages"][0]["content"], "first");
    assert_eq!(
        sent["messages"][2]["content"],
        json!([
            { "type": "image", "source": { "type": "file", "file_id": "f1" } },
            { "type": "document", "source": { "type": "file", "file_id": "f2" } },
            { "type": "container_upload", "file_id": "f3" },
            { "type": "container_upload", "file_id": "f 4" },
            { "type": "text", "text": "Look." }
        ])
    );
}

#[test]
fn a_file_lookup_the_api_refuses_stops_the_call() {
    let mut transport = FakeTransport::answering([(
        404,
        r#"{"error":{"type":"not_found_error","message":"File not found"}}"#,
    )]);
    let body = json!({ "prompt": "a", "model": "m", "attachment": { "fileId": "nope" } });
    assert_eq!(
        call("createMessage", &body, &mut transport),
        Ok(mesher_sdk::ToolResponse::error(
            "Anthropic answered 404: File not found"
        ))
    );
}

#[test]
fn bad_attachments_are_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    let cases = [
        (
            json!({ "url": "https://x.test/a.pdf", "kind": "container" }),
            "attachment: kind container needs a fileId",
        ),
        (
            json!({ "url": "https://x.test/page" }),
            "attachment: say kind (image or document) for https://x.test/page",
        ),
        (
            json!({ "url": "https://localhost/page" }),
            "attachment: say kind (image or document) for https://localhost/page",
        ),
        (
            json!({ "url": "https://x.test/a.pdf", "fileId": "f" }),
            "attachment needs exactly one of url, data or fileId",
        ),
        (
            json!({}),
            "attachment needs exactly one of url, data or fileId",
        ),
        (json!({ "data": "aGVsbG8=" }), "attachment needs mimeType"),
        (
            json!({ "data": "%%%" }),
            "attachment.data is not base64: Invalid symbol 37, offset 0.",
        ),
        (
            json!({ "data": "/w==", "mimeType": "text/plain" }),
            "attachment.data is not UTF-8 text",
        ),
        (
            json!({ "data": "UEsDBA==", "mimeType": "application/zip" }),
            "attachment: application/zip cannot be sent inline; upload it with files and attach its fileId",
        ),
    ];
    for (attachment, message) in cases {
        let body = json!({ "prompt": "a", "model": "m", "attachment": attachment });
        assert_eq!(
            call("createMessage", &body, &mut transport),
            invalid(message)
        );
    }
    let indexed = json!({ "prompt": "a", "model": "m", "attachments": [{ "url": "https://x.test/a.png" }, {}] });
    assert_eq!(
        call("countTokens", &indexed, &mut transport),
        invalid("attachments[1] needs exactly one of url, data or fileId")
    );
    let no_user = json!({
        "messages": [{ "role": "assistant", "content": "a" }],
        "model": "m",
        "attachment": { "url": "https://x.test/a.png" }
    });
    assert_eq!(
        call("createMessage", &no_user, &mut transport),
        invalid("attachments need a user turn in messages")
    );
    let cited_json = json!({ "prompt": "a", "citations": true, "jsonSchema": {} });
    assert_eq!(
        call("createMessage", &cited_json, &mut transport),
        invalid("citations cannot be combined with jsonSchema")
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn server_tools_skills_and_options_reach_the_request() {
    let mut transport = FakeTransport::answering([(200, OK)]);
    let body = json!({
        "prompt": "Find it.",
        "model": "m",
        "citations": true,
        "serverTools": ["web_search", "web_fetch", "tool_search_tool_regex", "tool_search_tool_bm25"],
        "tools": [{ "name": "lookup", "input_schema": { "type": "object" } }],
        "toolChoice": { "type": "auto" },
        "skills": ["xlsx", "skill_01Mine"],
        "container": "container_1",
        "cache": true,
        "speed": "fast",
        "thinking": { "type": "adaptive", "display": "summarized" },
        "betas": ["one-2026", "two\n-2026"],
        "extra": { "inference_geo": "us", "max_tokens": 9 }
    });
    call("createMessage", &body, &mut transport).unwrap();
    assert_eq!(
        transport.header(0, "anthropic-beta"),
        Some("one-2026,two-2026")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "model": "m",
            "messages": [{ "role": "user", "content": "Find it." }],
            "thinking": { "type": "adaptive", "display": "summarized" },
            "tools": [
                { "type": "web_search_20260318", "name": "web_search" },
                { "type": "web_fetch_20260318", "name": "web_fetch", "citations": { "enabled": true } },
                { "type": "tool_search_tool_regex_20251119", "name": "tool_search_tool_regex" },
                { "type": "tool_search_tool_bm25_20251119", "name": "tool_search_tool_bm25" },
                { "type": "code_execution_20260521", "name": "code_execution" },
                { "name": "lookup", "input_schema": { "type": "object" } }
            ],
            "tool_choice": { "type": "auto" },
            "max_tokens": 9,
            "container": {
                "skills": [
                    { "type": "anthropic", "skill_id": "xlsx", "version": "latest" },
                    { "type": "custom", "skill_id": "skill_01Mine", "version": "latest" }
                ],
                "id": "container_1"
            },
            "cache_control": { "type": "ephemeral" },
            "speed": "fast",
            "inference_geo": "us"
        })
    );
}

#[test]
fn skills_reuse_a_code_execution_tool_already_given() {
    let mut transport = FakeTransport::answering([(200, OK), (200, OK), (200, OK)]);
    let listed = json!({ "prompt": "a", "model": "m", "skills": ["pptx"], "serverTools": ["code_execution"] });
    let raw = json!({ "prompt": "a", "model": "m", "skills": ["pptx"], "tools": [{ "name": "x" }, { "type": "code_execution_20250825", "name": "code_execution" }] });
    let container_only =
        json!({ "prompt": "a", "model": "m", "container": "c1", "thinking": false });
    for body in [&listed, &raw, &container_only] {
        call("createMessage", body, &mut transport).unwrap();
    }
    assert_eq!(
        transport.body(0)["tools"],
        json!([{ "type": "code_execution_20260521", "name": "code_execution" }])
    );
    assert_eq!(transport.body(1)["tools"].as_array().unwrap().len(), 2);
    assert_eq!(
        transport.body(1)["container"],
        json!({ "skills": [{ "type": "anthropic", "skill_id": "pptx", "version": "latest" }] })
    );
    assert_eq!(transport.body(2)["container"], "c1");
    assert!(transport.body(2).get("thinking").is_none());
    assert!(transport.header(2, "anthropic-beta").is_none());
}

/// An answer that ran code, cited a document and called a tool.
const RICH: &str = r#"{"id":"msg_9","model":"claude-opus-5-5","stop_reason":"tool_use","stop_details":null,
  "container":{"id":"container_9","expires_at":"2026-12-06T11:00:00Z"},
  "content":[
    {"type":"thinking","thinking":"","signature":"s0"},
    {"type":"thinking","thinking":"Plan the chart.","signature":"s1"},
    {"type":"redacted_thinking","data":"r"},
    {"type":"server_tool_use","id":"srv_1","name":"bash_code_execution","input":{"command":"python a.py"}},
    {"type":"bash_code_execution_tool_result","tool_use_id":"srv_1","content":{"type":"bash_code_execution_result","stdout":"","stderr":"","return_code":0,
      "content":[{"type":"bash_code_execution_output","file_id":"file_a"},{"type":"bash_code_execution_output","file_id":"file_a"}]}},
    {"type":"code_execution_tool_result","tool_use_id":"srv_2","content":{"type":"code_execution_result","content":[{"type":"code_execution_output","file_id":"file_b"}]}},
    {"type":"web_fetch_tool_result","tool_use_id":"srv_3","content":{"type":"web_fetch_result","url":"https://x.test/a.pdf",
      "content":{"type":"document","source":{"type":"base64","media_type":"application/pdf","data":"JVBERi0x"}},"retrieved_at":null}},
    {"type":"text","text":"Sales rose ","citations":[{"type":"page_location","cited_text":"up 4%","document_index":0,"file_id":"file_doc"}]},
    {"type":"text","text":"4%."},
    {"type":"tool_use","id":"toolu_1","name":"lookup","input":{"q":"x"}}],
  "usage":{"input_tokens":10,"output_tokens":20}}"#;

#[test]
fn a_rich_answer_reports_tool_calls_citations_files_and_its_content() {
    let mut transport = FakeTransport::answering([
        (200, RICH),
        (
            200,
            r#"{"id":"file_a","type":"file","filename":"chart.png","mime_type":"image/png","size_bytes":42,"created_at":"2026-12-06T10:00:00Z","downloadable":true,"expires_at":null}"#,
        ),
        (500, r#"{"error":{"message":"boom"}}"#),
    ]);
    let answer = call(
        "createMessage",
        &json!({ "prompt": "Chart it.", "model": "claude-opus-5-5", "serverTools": ["code_execution"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/files/file_a"
    );
    let value = structured_of(&answer);
    assert_eq!(value["stopReason"], "tool_use");
    assert!(value.get("stopDetails").is_none());
    assert_eq!(value["text"], "Sales rose 4%.");
    assert!(value.get("json").is_none());
    assert_eq!(value["thinking"], "Plan the chart.");
    assert_eq!(
        value["toolUses"],
        json!([{ "id": "toolu_1", "name": "lookup", "input": { "q": "x" } }])
    );
    assert_eq!(value["citations"][0]["cited_text"], "up 4%");
    assert_eq!(
        value["files"],
        json!([
            { "id": "file_a", "filename": "chart.png", "mimeType": "image/png", "sizeBytes": 42, "createdAt": "2026-12-06T10:00:00Z", "downloadable": true },
            { "id": "file_b" }
        ])
    );
    assert_eq!(
        value["container"],
        json!({ "id": "container_9", "expiresAt": "2026-12-06T11:00:00Z" })
    );
    let content = value["content"].as_array().unwrap();
    assert_eq!(content.len(), 10);
    assert_eq!(
        content[6]["content"]["content"]["source"]["data"],
        "(elided: 8 base64 characters)"
    );
    assert_eq!(
        content[6]["content"]["content"]["source"]["media_type"],
        "application/pdf"
    );
}

#[test]
fn a_refusal_carries_its_details_and_json_must_be_an_object_or_array() {
    let refused = r#"{"id":"m","model":"m","stop_reason":"refusal","stop_details":{"type":"refusal","category":"cyber"},"content":[{"type":"text","text":"42"}]}"#;
    let mut transport = FakeTransport::answering([(200, refused)]);
    let answer = call(
        "createMessage",
        &json!({ "prompt": "a", "model": "m", "jsonSchema": {} }),
        &mut transport,
    )
    .unwrap();
    let value = structured_of(&answer);
    assert_eq!(value["stopDetails"]["category"], "cyber");
    assert!(value.get("json").is_none(), "{value}");
    assert!(value.get("content").is_none(), "{value}");
}

#[test]
fn count_tokens_counts_attachments_tools_and_settings() {
    let mut transport = FakeTransport::answering([(200, r#"{"input_tokens":1500}"#)]);
    let body = json!({
        "prompt": "Summarise.",
        "model": "m",
        "attachment": { "url": "https://x.test/a.pdf" },
        "effort": "low",
        "thinking": true,
        "jsonSchema": { "type": "object" },
        "serverTools": ["web_search"],
        "tools": [{ "name": "t" }],
        "toolChoice": { "type": "none" },
        "betas": ["b-1"],
        "extra": { "speed": "fast" }
    });
    let answer = call("countTokens", &body, &mut transport).unwrap();
    assert_eq!(transport.header(0, "anthropic-beta"), Some("b-1"));
    assert_eq!(
        transport.body(0),
        json!({
            "model": "m",
            "messages": [{ "role": "user", "content": [
                { "type": "document", "source": { "type": "url", "url": "https://x.test/a.pdf" } },
                { "type": "text", "text": "Summarise." }
            ] }],
            "thinking": { "type": "adaptive" },
            "output_config": { "effort": "low", "format": { "type": "json_schema", "schema": { "type": "object" } } },
            "tools": [{ "type": "web_search_20260318", "name": "web_search" }, { "name": "t" }],
            "tool_choice": { "type": "none" },
            "speed": "fast"
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "m", "inputTokens": 1500 })
    );
}

#[test]
fn a_mid_conversation_system_turn_is_sent_as_is() {
    let mut transport = FakeTransport::answering([(200, OK)]);
    let body = json!({ "model": "m", "messages": [
        { "role": "user", "content": "a" },
        { "role": "system", "content": "Answer in French." }
    ] });
    call("createMessage", &body, &mut transport).unwrap();
    assert_eq!(transport.body(0)["messages"][1]["role"], "system");
}

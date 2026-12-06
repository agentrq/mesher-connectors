// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::*;

mod batches;
mod files;
mod messages;
mod skills;

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(
        &request(tool, body),
        transport,
        &FakeSettings::default(),
    ))
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

pub(crate) const MODELS: &str = r#"{"data":[
    {"type":"model","id":"claude-haiku-5-5","display_name":"Claude Haiku 5.5","created_at":"2026-10-15T00:00:00Z","line":"haiku","lifecycle":"active","max_input_tokens":200000,"max_tokens":64000},
    {"type":"model","id":"claude-sonnet-5-5","display_name":"Claude Sonnet 5.5","created_at":"2026-09-30T00:00:00Z","line":"sonnet"},
    {"type":"model","id":"claude-opus-5-5","display_name":"Claude Opus 5.5","created_at":"2026-09-01T00:00:00Z","line":"opus"}],
    "has_more":false}"#;

pub(crate) const MESSAGE: &str = r#"{"id":"msg_1","type":"message","role":"assistant","model":"claude-sonnet-5-5",
    "content":[{"type":"thinking","thinking":"...","signature":"x"},
               {"type":"text","text":"{\"parties\":"},{"type":"text","text":"[\"Acme\"]}"}],
    "stop_reason":"end_turn",
    "usage":{"input_tokens":52,"output_tokens":14,"cache_read_input_tokens":3,"cache_creation_input_tokens":0}}"#;

#[test]
fn create_message_picks_the_newest_sonnet_and_returns_the_text() {
    let mut transport = FakeTransport::answering([(200, MODELS), (200, MESSAGE)]);
    let answer = call("createMessage", &json!({ "prompt": "Hi" }), &mut transport).unwrap();

    assert_eq!(
        transport.sent[0].url,
        "https://api.anthropic.com/v1/models?limit=1000"
    );
    assert_eq!(transport.header(0, "anthropic-version"), Some(API_VERSION));
    assert_eq!(transport.sent[1].method, Method::Post);
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/messages"
    );
    assert_eq!(transport.header(1, "accept"), Some("application/json"));
    assert_eq!(
        transport.body(1),
        json!({ "model": "claude-sonnet-5-5", "max_tokens": 4096, "messages": [{ "role": "user", "content": "Hi" }] })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "id": "msg_1", "model": "claude-sonnet-5-5", "stopReason": "end_turn",
            "text": "{\"parties\":[\"Acme\"]}",
            "thinking": "...",
            "usage": { "inputTokens": 52, "outputTokens": 14, "cacheReadInputTokens": 3, "cacheCreationInputTokens": 0 }
        })
    );
}

#[test]
fn create_message_sends_every_option_and_parses_json() {
    let settings = FakeSettings::new([
        ("default_model", "claude-opus-5-5"),
        ("base_url", "https://proxy.test/"),
    ]);
    let mut transport = FakeTransport::answering([(200, MESSAGE)]);
    let schema = json!({ "type": "object" });
    let body = json!({
        "messages": [{ "role": "user", "content": "Who?" }, { "role": "assistant", "content": [{ "type": "text", "text": "Acme" }] }],
        "system": "Be terse.",
        "maxTokens": 100,
        "stopSequences": ["END"],
        "effort": "low",
        "thinking": true,
        "jsonSchema": schema
    });
    let answer = finish(run(
        &request("createMessage", &body),
        &mut transport,
        &settings,
    ))
    .unwrap();

    assert_eq!(transport.sent[0].url, "https://proxy.test/v1/messages");
    assert_eq!(
        transport.body(0),
        json!({
            "model": "claude-opus-5-5",
            "max_tokens": 100,
            "messages": [{ "role": "user", "content": "Who?" }, { "role": "assistant", "content": [{ "type": "text", "text": "Acme" }] }],
            "system": "Be terse.",
            "stop_sequences": ["END"],
            "thinking": { "type": "adaptive" },
            "output_config": { "effort": "low", "format": { "type": "json_schema", "schema": { "type": "object" } } }
        })
    );
    assert_eq!(
        structured_of(&answer)["json"],
        json!({ "parties": ["Acme"] })
    );
}

#[test]
fn effort_alone_or_a_schema_alone_sets_the_output_config() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"a","model":"m"}"#),
        (
            200,
            r#"{"id":"b","model":"m","content":[{"type":"text","text":"not json"}]}"#,
        ),
    ]);
    call(
        "createMessage",
        &json!({ "prompt": "a", "model": "m", "effort": "max" }),
        &mut transport,
    )
    .unwrap();
    let answer = call(
        "createMessage",
        &json!({ "prompt": "a", "model": "m", "jsonSchema": {} }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(
        transport.body(0)["output_config"],
        json!({ "effort": "max" })
    );
    assert_eq!(
        transport.body(1)["output_config"],
        json!({ "format": { "type": "json_schema", "schema": {} } })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "id": "b", "model": "m", "stopReason": "", "text": "not json",
            "usage": { "inputTokens": 0, "outputTokens": 0, "cacheReadInputTokens": 0, "cacheCreationInputTokens": 0 }
        })
    );
}

#[test]
fn without_a_sonnet_the_newest_model_is_picked() {
    let models = r#"{"data":[{"id":"claude-mythos-5"},{"id":"claude-opus-5"}]}"#;
    let mut transport = FakeTransport::answering([(200, models), (200, r#"{"input_tokens":3}"#)]);
    call("countTokens", &json!({ "prompt": "a" }), &mut transport).unwrap();
    assert_eq!(transport.body(1)["model"], "claude-mythos-5");
}

#[test]
fn a_key_that_lists_no_models_needs_one_named() {
    let mut transport = FakeTransport::answering([(200, r#"{"data":[]}"#)]);
    let answer = call("createMessage", &json!({ "prompt": "a" }), &mut transport);
    assert_eq!(
        answer,
        Err(ConnectorError::InvalidInput(
            "no model given and the key lists none: pass model".into()
        ))
    );
}

#[test]
fn a_conversation_needs_exactly_one_of_prompt_and_messages() {
    let mut transport = FakeTransport::default();
    let both = json!({ "prompt": "a", "messages": [{ "role": "user", "content": "b" }] });
    for tool in ["createMessage", "countTokens"] {
        for body in [json!({}), both.clone()] {
            assert_eq!(
                call(tool, &body, &mut transport),
                Err(ConnectorError::InvalidInput(
                    "give either prompt or messages".into()
                )),
                "{tool}"
            );
        }
    }
    let bad_role = call(
        "createMessage",
        &json!({ "messages": [{ "role": "tool", "content": "a" }] }),
        &mut transport,
    );
    assert!(
        matches!(bad_role, Err(ConnectorError::InvalidInput(_))),
        "{bad_role:?}"
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn bad_input_is_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    for tool in [
        "createMessage",
        "countTokens",
        "listModels",
        "getModel",
        "messageBatches",
        "files",
        "skills",
    ] {
        let answer = call(tool, &json!({ "unknown": 1 }), &mut transport);
        assert!(
            matches!(answer, Err(ConnectorError::InvalidInput(_))),
            "{tool}: {answer:?}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn count_tokens_counts_with_the_system_prompt() {
    let mut transport = FakeTransport::answering([(200, r#"{"input_tokens":18}"#)]);
    let body = json!({ "prompt": "How long?", "system": "Be brief.", "model": "claude-haiku-5-5" });
    let answer = call("countTokens", &body, &mut transport).unwrap();

    assert_eq!(
        transport.sent[0].url,
        "https://api.anthropic.com/v1/messages/count_tokens"
    );
    assert_eq!(
        transport.body(0),
        json!({ "model": "claude-haiku-5-5", "messages": [{ "role": "user", "content": "How long?" }], "system": "Be brief." })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "claude-haiku-5-5", "inputTokens": 18 })
    );
}

#[test]
fn list_models_keeps_the_api_order_and_filters_by_id_or_name() {
    let mut transport = FakeTransport::answering([(200, MODELS), (200, MODELS), (200, MODELS)]);
    let all = structured_of(&call("listModels", &json!({}), &mut transport).unwrap());
    assert_eq!(
        all["models"][0],
        json!({ "id": "claude-haiku-5-5", "displayName": "Claude Haiku 5.5", "createdAt": "2026-10-15T00:00:00Z", "maxInputTokens": 200_000, "maxTokens": 64_000, "lifecycle": "active" })
    );
    assert_eq!(all["models"].as_array().unwrap().len(), 3);

    let by_id =
        structured_of(&call("listModels", &json!({ "contains": "OPUS" }), &mut transport).unwrap());
    assert_eq!(by_id["models"][0]["id"], "claude-opus-5-5");
    let by_name = structured_of(
        &call(
            "listModels",
            &json!({ "contains": "sonnet 5.5" }),
            &mut transport,
        )
        .unwrap(),
    );
    assert_eq!(by_name["models"][0]["id"], "claude-sonnet-5-5");
}

#[test]
fn every_tool_reports_the_api_refusing() {
    let refused = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
    let error = Ok(ToolResponse::error("Anthropic answered 529: Overloaded"));
    for (tool, body) in [
        ("createMessage", json!({ "prompt": "a" })),
        ("createMessage", json!({ "prompt": "a", "model": "m" })),
        ("countTokens", json!({ "prompt": "a", "model": "m" })),
        ("listModels", json!({})),
        ("getModel", json!({ "model": "m" })),
        ("messageBatches", json!({ "action": "get", "batchId": "b" })),
        ("files", json!({ "action": "get", "fileId": "f" })),
        ("skills", json!({ "action": "get", "skillId": "s" })),
    ] {
        let mut transport = FakeTransport::answering([(529, refused)]);
        assert_eq!(call(tool, &body, &mut transport), error, "{tool}");
    }
}

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Anthropic::call_tool(request("listModels", &json!({})));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(
        manifest["permissions"]["http"]["allow"][0],
        DEFAULT_BASE_URL
    );
    assert_eq!(
        manifest["auth"]["schemes"][0],
        json!({ "type": "header", "name": "x-api-key" })
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://anthropic/claude-messages/SKILL.md"));
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(
            tool["inputSchema"]["examples"].is_array(),
            "{name} has examples"
        );
        assert!(
            tool["outputSchema"]["examples"].is_array(),
            "{name} has an output example"
        );
    }
    let skill = Anthropic::skills()
        .read("skill://claude-messages/SKILL.md")
        .expect("the skill");
    assert!(skill.contains("createMessage"), "{skill}");
}

#[test]
fn get_model_describes_one_model() {
    let info = r#"{"type":"model","id":"claude-opus-5-5","display_name":"Claude Opus 5.5","created_at":"2026-11-12T00:00:00Z",
        "lifecycle":"active","line":"opus","max_input_tokens":1000000,"max_tokens":128000,"deprecated_at":null,"retires_at":null,
        "capabilities":{"pdf_input":{"supported":true}}}"#;
    let mut transport = FakeTransport::answering([(200, info)]);
    let answer = call(
        "getModel",
        &json!({ "model": "claude-opus-5-5" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.anthropic.com/v1/models/claude-opus-5-5"
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "id": "claude-opus-5-5", "displayName": "Claude Opus 5.5", "createdAt": "2026-11-12T00:00:00Z",
            "lifecycle": "active", "line": "opus", "maxInputTokens": 1_000_000, "maxTokens": 128_000,
            "capabilities": { "pdf_input": { "supported": true } }
        })
    );
}

#[test]
fn uploads_name_their_media_type_by_extension() {
    for (name, mime) in [
        ("a.PDF", "application/pdf"),
        ("a.txt", "text/plain"),
        ("a.md", "text/markdown"),
        ("a.csv", "text/csv"),
        ("a.json", "application/json"),
        ("a.py", "text/x-python"),
        ("a.html", "text/html"),
        ("a.png", "image/png"),
        ("a.jpeg", "image/jpeg"),
        ("a.gif", "image/gif"),
        ("a.webp", "image/webp"),
        ("a.zip", "application/zip"),
        (
            "a.xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "a.docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ),
        (
            "a.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        ("a.bin", "application/octet-stream"),
        ("README", "application/octet-stream"),
    ] {
        assert_eq!(tools::mime_of(name), mime, "{name}");
    }
}

#[test]
fn every_tool_has_all_four_annotations() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    for tool in manifest["tools"].as_array().unwrap() {
        for hint in [
            "readOnlyHint",
            "destructiveHint",
            "idempotentHint",
            "openWorldHint",
        ] {
            assert!(
                tool["annotations"][hint].is_boolean(),
                "{} {hint}",
                tool["name"]
            );
        }
    }
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn every_action_reports_the_api_refusing() {
    let refused = r#"{"type":"error","error":{"type":"not_found_error","message":"Not found"}}"#;
    let error = Ok(ToolResponse::error("Anthropic answered 404: Not found"));
    let one = || vec![(404, refused)];
    let after_ok = |ok: &'static str| vec![(200, ok), (404, refused)];
    let ended = r#"{"id":"b","processing_status":"ended"}"#;
    let downloadable = r#"{"id":"f","downloadable":true}"#;
    for (tool, body, answers) in [
        (
            "messageBatches",
            json!({ "action": "create", "requests": [{ "customId": "a", "params": { "prompt": "a", "model": "m" } }] }),
            one(),
        ),
        ("messageBatches", json!({ "action": "list" }), one()),
        (
            "messageBatches",
            json!({ "action": "cancel", "batchId": "b" }),
            one(),
        ),
        (
            "messageBatches",
            json!({ "action": "delete", "batchId": "b" }),
            one(),
        ),
        (
            "messageBatches",
            json!({ "action": "results", "batchId": "b" }),
            one(),
        ),
        (
            "messageBatches",
            json!({ "action": "results", "batchId": "b" }),
            after_ok(ended),
        ),
        ("files", json!({ "action": "delete", "fileId": "f" }), one()),
        (
            "files",
            json!({ "action": "upload", "data": "YQ==", "filename": "a" }),
            one(),
        ),
        ("files", json!({ "action": "list" }), one()),
        (
            "files",
            json!({ "action": "download", "fileId": "f" }),
            one(),
        ),
        (
            "files",
            json!({ "action": "download", "fileId": "f" }),
            after_ok(downloadable),
        ),
        (
            "skills",
            json!({ "action": "create", "archive": "YQ==" }),
            one(),
        ),
        ("skills", json!({ "action": "list" }), one()),
        (
            "skills",
            json!({ "action": "delete", "skillId": "s" }),
            one(),
        ),
        (
            "skills",
            json!({ "action": "createVersion", "skillId": "s", "archive": "YQ==" }),
            one(),
        ),
        (
            "skills",
            json!({ "action": "listVersions", "skillId": "s" }),
            one(),
        ),
        (
            "skills",
            json!({ "action": "getVersion", "skillId": "s", "version": "v" }),
            one(),
        ),
        (
            "skills",
            json!({ "action": "deleteVersion", "skillId": "s", "version": "v" }),
            one(),
        ),
    ] {
        let mut transport = FakeTransport::answering(answers);
        assert_eq!(call(tool, &body, &mut transport), error, "{tool} {body}");
    }
    let mut transport = FakeTransport::default();
    assert_eq!(
        call(
            "skills",
            &json!({ "action": "createVersion", "skillId": "s" }),
            &mut transport
        ),
        Err(ConnectorError::InvalidInput(
            "give archive (a zip of the skill's folder) or files".into()
        ))
    );
}

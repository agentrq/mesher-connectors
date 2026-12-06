// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{G, call, invalid_input, structured_of};

#[test]
fn create_message_sends_every_option_and_reads_tool_uses() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"id":"msg_1","type":"message","role":"assistant","model":"claude-opus-5-5",
            "content":[{"type":"thinking","thinking":""},{"type":"text","text":"{\"ok\":"},{"type":"text","text":"true}"},
                       {"type":"tool_use","id":"tu_1","name":"lookup","input":{"q":"x"}},
                       {"type":"tool_use","id":"tu_2","name":"bare"},
                       {"type":"server_tool_use","id":"s1"}],
            "stop_reason":"tool_use","stop_details":null,"usage":{"input_tokens":10,"output_tokens":5}}"#,
    )]);
    let answer = call(
        "createClaudeMessage",
        &json!({
            "prompt": "Hi",
            "system": "Be brief.",
            "maxTokens": 500,
            "effort": "high",
            "jsonSchema": { "type": "object" },
            "tools": [{ "name": "lookup", "input_schema": { "type": "object" } }],
            "toolChoice": { "type": "auto" },
            "stopSequences": ["END"],
            "thinking": { "type": "adaptive" },
            "extra": { "metadata": { "user_id": "u" } }
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/anthropic/models/claude-opus-5-5:rawPredict")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "anthropic_version": "vertex-2023-10-16",
            "messages": [{ "role": "user", "content": "Hi" }],
            "max_tokens": 500,
            "system": "Be brief.",
            "output_config": { "effort": "high", "format": { "type": "json_schema", "schema": { "type": "object" } } },
            "tools": [{ "name": "lookup", "input_schema": { "type": "object" } }],
            "tool_choice": { "type": "auto" },
            "stop_sequences": ["END"],
            "thinking": { "type": "adaptive" },
            "metadata": { "user_id": "u" }
        })
    );
    let out = structured_of(&answer);
    assert_eq!(out["model"], "claude-opus-5-5");
    assert_eq!(out["id"], "msg_1");
    assert_eq!(out["stopReason"], "tool_use");
    assert!(out.get("stopDetails").is_none());
    assert_eq!(out["text"], "{\"ok\":true}");
    assert_eq!(out["json"], json!({ "ok": true }));
    assert_eq!(
        out["toolUses"],
        json!([{ "id": "tu_1", "name": "lookup", "input": { "q": "x" } },
               { "id": "tu_2", "name": "bare", "input": {} }])
    );
    assert_eq!(out["content"].as_array().unwrap().len(), 6);
    assert_eq!(out["usage"]["input_tokens"], 10);
}

#[test]
fn a_bare_prompt_uses_the_defaults_and_a_refusal_reads() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"content":[{"type":"text","text":"no"}],"stop_reason":"refusal","stop_details":{"type":"refusal","category":"cyber"}}"#,
    )]);
    let answer = call(
        "createClaudeMessage",
        &json!({ "messages": [{ "role": "user", "content": "Hi" }], "model": "publishers/anthropic/models/claude-haiku-5-5", "jsonSchema": { "type": "object" } }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/anthropic/models/claude-haiku-5-5:rawPredict")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "anthropic_version": "vertex-2023-10-16",
            "messages": [{ "role": "user", "content": "Hi" }],
            "max_tokens": 16000,
            "output_config": { "format": { "type": "json_schema", "schema": { "type": "object" } } }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "claude-haiku-5-5", "stopReason": "refusal",
            "stopDetails": { "type": "refusal", "category": "cyber" },
            "text": "no", "usage": {}
        })
    );
}

#[test]
fn a_plain_prompt_sends_no_output_config() {
    let mut transport =
        FakeTransport::answering([(200, r#"{"content":[{"type":"text","text":"Hi"}]}"#)]);
    let answer = call(
        "createClaudeMessage",
        &json!({ "prompt": "Hi" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0),
        json!({ "anthropic_version": "vertex-2023-10-16", "messages": [{ "role": "user", "content": "Hi" }], "max_tokens": 16000 })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "claude-opus-5-5", "stopReason": "", "text": "Hi", "usage": {} })
    );
}

#[test]
fn bad_input_is_refused() {
    let schema = invalid_input(call(
        "createClaudeMessage",
        &json!({ "prompt": "Hi", "jsonSchema": "x" }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(schema, "jsonSchema must be a JSON Schema object");
    for body in [
        json!({}),
        json!({ "messages": [] }),
        json!({ "prompt": "a", "messages": [{}] }),
    ] {
        let message = invalid_input(call(
            "createClaudeMessage",
            &body,
            &mut FakeTransport::default(),
        ));
        assert_eq!(message, "give either prompt or messages", "{body}");
    }
    let model = invalid_input(call(
        "createClaudeMessage",
        &json!({ "prompt": "Hi", "model": "bad model" }),
        &mut FakeTransport::default(),
    ));
    assert!(model.starts_with("model bad model"), "{model}");
}

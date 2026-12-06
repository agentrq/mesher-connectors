// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::json;

use super::{G, call, call_with, invalid_input, structured_of};

#[test]
fn chat_completions_sends_every_option() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"id":"c1","model":"meta/llama-4-maverick-17b-128e-instruct-maas","choices":[{"message":{"role":"assistant",
            "content":"{\"a\":1}","reasoning_content":"thinking","tool_calls":[{"id":"t1","type":"function","function":{"name":"f","arguments":"{}"}}]},
            "finish_reason":"tool_calls"}],"usage":{"prompt_tokens":3,"completion_tokens":4,"total_tokens":7}}"#,
    )]);
    let answer = call(
        "chatCompletions",
        &json!({
            "prompt": "Hi",
            "system": "Be brief.",
            "model": "meta/llama-4-maverick-17b-128e-instruct-maas",
            "maxTokens": 100,
            "temperature": 0.2,
            "topP": 0.9,
            "seed": 3,
            "stop": ["END"],
            "tools": [{ "type": "function", "function": { "name": "f" } }],
            "toolChoice": "auto",
            "jsonSchema": { "type": "object" },
            "extra": { "n": 1 }
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}endpoints/openapi/chat/completions")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "model": "meta/llama-4-maverick-17b-128e-instruct-maas",
            "messages": [{ "role": "system", "content": "Be brief." }, { "role": "user", "content": "Hi" }],
            "max_tokens": 100, "temperature": 0.2, "top_p": 0.9, "seed": 3, "stop": ["END"],
            "tools": [{ "type": "function", "function": { "name": "f" } }],
            "tool_choice": "auto",
            "response_format": { "type": "json_schema", "json_schema": { "name": "answer", "schema": { "type": "object" } } },
            "n": 1
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "meta/llama-4-maverick-17b-128e-instruct-maas", "id": "c1", "finishReason": "tool_calls",
            "text": "{\"a\":1}", "json": { "a": 1 }, "reasoning": "thinking",
            "toolCalls": [{ "id": "t1", "type": "function", "function": { "name": "f", "arguments": "{}" } }],
            "usage": { "prompt_tokens": 3, "completion_tokens": 4, "total_tokens": 7 }
        })
    );
}

#[test]
fn bare_ids_are_google_models_and_parts_join() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"choices":[{"message":{"content":[{"type":"text","text":"a"},{"type":"text","text":"b"},{"type":"image"}]}}]}"#,
        ),
        (200, r#"{"choices":[]}"#),
    ]);
    let answer = call(
        "chatCompletions",
        &json!({ "messages": [{ "role": "user", "content": "Hi" }], "model": "gemini-3.5-flash" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.body(0)["model"], "google/gemini-3.5-flash");
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "google/gemini-3.5-flash", "finishReason": "", "text": "ab", "usage": {} })
    );
    let answer = call(
        "chatCompletions",
        &json!({ "prompt": "Hi" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.body(1)["model"], "google/gemini-3.8-flash");
    let settings = FakeSettings::new([
        ("project", "p"),
        ("default_model", "publishers/google/models/gemini-3.5-flash"),
    ]);
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call_with(
        "chatCompletions",
        &json!({ "prompt": "Hi" }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert_eq!(transport.body(0)["model"], "google/gemini-3.5-flash");
    assert_eq!(structured_of(&answer)["text"], "");
}

#[test]
fn bad_input_is_refused() {
    let schema = invalid_input(call(
        "chatCompletions",
        &json!({ "prompt": "Hi", "jsonSchema": [] }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(schema, "jsonSchema must be a JSON Schema object");
    for model in ["a/b/c", "/x", "bad model"] {
        let message = invalid_input(call(
            "chatCompletions",
            &json!({ "prompt": "Hi", "model": model }),
            &mut FakeTransport::default(),
        ));
        assert!(message.starts_with("model "), "{model}: {message}");
    }
    let message = invalid_input(call(
        "chatCompletions",
        &json!({}),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "give either prompt or messages");
}

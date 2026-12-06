// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::json;

use super::{G, call, call_with, invalid_input, structured_of};

#[test]
fn gemini_counts_and_lists_the_tokens() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"totalTokens":3,"totalBillableCharacters":11,"promptTokensDetails":[{"modality":"TEXT","tokenCount":3}]}"#,
        ),
        (
            200,
            r#"{"tokensInfo":[{"role":"user","tokens":["SGVs","bG8=","!!"],"tokenIds":["9906","1917","0"]}]}"#,
        ),
    ]);
    let answer = call(
        "countTokens",
        &json!({
            "prompt": "Hello",
            "systemInstruction": "Be brief.",
            "builtInTools": ["google_search"],
            "functions": [{ "name": "f" }],
            "showTokens": true
        }),
        &mut transport,
    )
    .unwrap();
    let model = format!("{G}publishers/google/models/gemini-3.8-flash");
    assert_eq!(transport.sent[0].url, format!("{model}:countTokens"));
    assert_eq!(
        transport.body(0),
        json!({
            "contents": [{ "role": "user", "parts": [{ "text": "Hello" }] }],
            "systemInstruction": { "parts": [{ "text": "Be brief." }] },
            "tools": [{ "googleSearch": {} }, { "functionDeclarations": [{ "name": "f" }] }]
        })
    );
    assert_eq!(transport.sent[1].url, format!("{model}:computeTokens"));
    assert_eq!(
        transport.body(1),
        json!({ "contents": [{ "role": "user", "parts": [{ "text": "Hello" }] }] })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "gemini-3.8-flash", "totalTokens": 3, "totalBillableCharacters": 11,
            "promptTokensDetails": [{ "modality": "TEXT", "tokenCount": 3 }],
            "tokens": [{ "role": "user", "tokens": ["Hel", "lo", "!!"], "tokenIds": ["9906", "1917", "0"] }]
        })
    );
}

#[test]
fn gemini_refuses_claude_fields_and_reports_refusals() {
    let message = invalid_input(call(
        "countTokens",
        &json!({ "prompt": "Hi", "messages": [] }),
        &mut FakeTransport::default(),
    ));
    assert!(
        message.starts_with("messages and tools are for Claude"),
        "{message}"
    );
    let message = invalid_input(call(
        "countTokens",
        &json!({ "prompt": "Hi", "tools": [{}] }),
        &mut FakeTransport::default(),
    ));
    assert!(message.starts_with("messages and tools"), "{message}");
    let mut transport =
        FakeTransport::answering([(200, "{}"), (403, r#"{"error":{"message":"denied"}}"#)]);
    let answer = call(
        "countTokens",
        &json!({ "prompt": "Hi", "showTokens": true }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(super::tool_error(&answer), "Vertex AI answered 403: denied");
    let empty = invalid_input(call(
        "countTokens",
        &json!({}),
        &mut FakeTransport::default(),
    ));
    assert_eq!(empty, "give either prompt or contents");
}

#[test]
fn claude_counts_through_raw_predict() {
    let mut transport = FakeTransport::answering([(200, r#"{"input_tokens":21}"#)]);
    let answer = call(
        "countTokens",
        &json!({
            "model": "claude-opus-5-5",
            "prompt": "Hello",
            "systemInstruction": "Be brief.",
            "tools": [{ "name": "f", "input_schema": { "type": "object" } }]
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/anthropic/models/count-tokens:rawPredict")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "anthropic_version": "vertex-2023-10-16",
            "model": "claude-opus-5-5",
            "messages": [{ "role": "user", "content": "Hello" }],
            "system": "Be brief.",
            "tools": [{ "name": "f", "input_schema": { "type": "object" } }]
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "claude-opus-5-5", "totalTokens": 21 })
    );

    let settings = FakeSettings::new([
        ("project", "p"),
        (
            "default_model",
            "publishers/anthropic/models/claude-haiku-5-5",
        ),
    ]);
    let mut transport = FakeTransport::answering([(200, r#"{"input_tokens":4}"#)]);
    call_with(
        "countTokens",
        &json!({ "messages": [{ "role": "user", "content": "Hi" }] }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert_eq!(transport.body(0)["model"], "claude-haiku-5-5");
    assert_eq!(
        transport.body(0)["messages"],
        json!([{ "role": "user", "content": "Hi" }])
    );
}

#[test]
fn claude_refuses_gemini_fields() {
    for extra in [
        json!({ "contents": [] }),
        json!({ "file": { "uri": "gs://b/a.pdf" } }),
        json!({ "files": [{ "uri": "gs://b/a.pdf" }] }),
        json!({ "builtInTools": ["url_context"] }),
        json!({ "functions": [{}] }),
        json!({ "showTokens": true }),
    ] {
        let mut body = json!({ "model": "claude-opus-5-5", "prompt": "Hi" });
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let message = invalid_input(call("countTokens", &body, &mut FakeTransport::default()));
        assert!(
            message.starts_with("for a Claude model"),
            "{extra}: {message}"
        );
    }
    let message = invalid_input(call(
        "countTokens",
        &json!({ "model": "claude-opus-5-5" }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "give either prompt or messages");
}

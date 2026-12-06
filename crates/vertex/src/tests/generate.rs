// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::{URL, blocks_of, call, invalid_input, structured_of};
use crate::generate::decoded_len;

const ANSWER: &str = r#"{
  "candidates": [{
    "content": { "role": "model", "parts": [
      { "text": "Weighing it up.", "thought": true },
      { "text": "{\"parties\":" },
      { "text": "[\"Acme\"]}" }
    ]},
    "finishReason": "STOP",
    "groundingMetadata": { "webSearchQueries": ["acme contract"] },
    "urlContextMetadata": { "urlMetadata": [] },
    "citationMetadata": { "citations": [{ "startIndex": 0, "uri": "https://example.com" }] }
  }],
  "usageMetadata": { "promptTokenCount": 52, "candidatesTokenCount": 14, "thoughtsTokenCount": 30,
    "cachedContentTokenCount": 2, "toolUsePromptTokenCount": 5, "totalTokenCount": 96 },
  "modelVersion": "gemini-3.8-flash-001",
  "responseId": "r1"
}"#;

#[test]
fn generate_content_sends_every_option_and_parses_json() {
    let mut transport = FakeTransport::answering([(200, ANSWER)]);
    let answer = call(
        "generateContent",
        &json!({
            "prompt": "Who are the parties?",
            "systemInstruction": "You are a careful lawyer.",
            "jsonSchema": { "type": "object" },
            "builtInTools": ["google_search", "code_execution", "url_context", "google_maps"],
            "functions": [{ "name": "lookup", "parameters": { "type": "object" } }],
            "toolConfig": { "functionCallingConfig": { "mode": "AUTO" } },
            "thinkingLevel": "high",
            "thinkingBudget": 1024,
            "includeThoughts": true,
            "temperature": 0.5,
            "topP": 0.9,
            "maxOutputTokens": 800,
            "stopSequences": ["END"],
            "seed": 7,
            "mediaResolution": "low",
            "safetySettings": [{ "category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "BLOCK_ONLY_HIGH" }],
            "generationConfig": { "candidateCount": 1 },
            "extra": { "labels": { "team": "legal" } }
        }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(transport.sent[0].url, format!("{URL}:generateContent"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(
        transport.body(0),
        json!({
            "contents": [{ "role": "user", "parts": [{ "text": "Who are the parties?" }] }],
            "systemInstruction": { "parts": [{ "text": "You are a careful lawyer." }] },
            "tools": [
                { "googleSearch": {} }, { "codeExecution": {} }, { "urlContext": {} }, { "googleMaps": {} },
                { "functionDeclarations": [{ "name": "lookup", "parameters": { "type": "object" } }] }
            ],
            "toolConfig": { "functionCallingConfig": { "mode": "AUTO" } },
            "safetySettings": [{ "category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "BLOCK_ONLY_HIGH" }],
            "generationConfig": {
                "temperature": 0.5, "topP": 0.9, "maxOutputTokens": 800, "stopSequences": ["END"], "seed": 7,
                "mediaResolution": "MEDIA_RESOLUTION_LOW",
                "responseMimeType": "application/json", "responseJsonSchema": { "type": "object" },
                "thinkingConfig": { "thinkingLevel": "HIGH", "thinkingBudget": 1024, "includeThoughts": true },
                "candidateCount": 1
            },
            "labels": { "team": "legal" }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "gemini-3.8-flash", "modelVersion": "gemini-3.8-flash-001", "responseId": "r1",
            "finishReason": "STOP",
            "text": "{\"parties\":[\"Acme\"]}",
            "json": { "parties": ["Acme"] },
            "thoughts": "Weighing it up.",
            "grounding": { "webSearchQueries": ["acme contract"] },
            "urlContext": { "urlMetadata": [] },
            "citations": [{ "startIndex": 0, "uri": "https://example.com" }],
            "usage": { "promptTokens": 52, "outputTokens": 14, "thoughtsTokens": 30, "cachedTokens": 2,
                       "toolUsePromptTokens": 5, "totalTokens": 96 }
        })
    );
    assert_eq!(blocks_of(&answer), Vec::<serde_json::Value>::new());
}

#[test]
fn every_thinking_level_and_resolution_has_its_api_name() {
    for (level, name) in [
        ("minimal", "MINIMAL"),
        ("low", "LOW"),
        ("medium", "MEDIUM"),
        ("xhigh", "XHIGH"),
    ] {
        let mut transport = FakeTransport::answering([(200, "{}")]);
        call(
            "generateContent",
            &json!({ "prompt": "x", "thinkingLevel": level }),
            &mut transport,
        )
        .unwrap();
        assert_eq!(
            transport.body(0)["generationConfig"],
            json!({ "thinkingConfig": { "thinkingLevel": name } })
        );
    }
    for (resolution, name) in [
        ("medium", "MEDIA_RESOLUTION_MEDIUM"),
        ("high", "MEDIA_RESOLUTION_HIGH"),
    ] {
        let mut transport = FakeTransport::answering([(200, "{}")]);
        call(
            "generateContent",
            &json!({ "prompt": "x", "mediaResolution": resolution }),
            &mut transport,
        )
        .unwrap();
        assert_eq!(
            transport.body(0)["generationConfig"],
            json!({ "mediaResolution": name })
        );
    }
}

#[test]
fn a_bare_prompt_sends_no_config_and_an_empty_answer_reads() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let answer = call(
        "generateContent",
        &json!({ "prompt": "Hi", "model": "gemini-4-argon" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-4-argon:generateContent"
    );
    assert_eq!(
        transport.body(0),
        json!({ "contents": [{ "role": "user", "parts": [{ "text": "Hi" }] }] })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "gemini-4-argon", "finishReason": "", "text": "",
            "usage": { "promptTokens": 0, "outputTokens": 0, "thoughtsTokens": 0, "cachedTokens": 0,
                       "toolUsePromptTokens": 0, "totalTokens": 0 }
        })
    );
}

#[test]
fn function_calls_media_and_code_come_back_with_the_content() {
    let body = r#"{"candidates":[{"content":{"role":"model","parts":[
        {"functionCall":{"name":"lookup","args":{"q":"acme"}},"thoughtSignature":"c2ln"},
        {"functionCall":{"id":"call_2","name":"ping"}},
        {"executableCode":{"language":"PYTHON","code":"print(1)"}},
        {"inlineData":{"mimeType":"image/png","data":"iVBORw0KGgo="}},
        {"inlineData":{}}
      ]},"finishReason":"STOP","finishMessage":"done"}],
      "promptFeedback":{}}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let answer = call(
        "generateContent",
        &json!({ "prompt": "Look up Acme", "jsonSchema": { "type": "object" } }),
        &mut transport,
    )
    .unwrap();
    let out = structured_of(&answer);
    assert_eq!(out["finishMessage"], "done");
    assert!(out.get("json").is_none(), "no JSON text came back");
    assert!(
        out.get("blockReason").is_none(),
        "an empty feedback blocks nothing"
    );
    assert_eq!(
        out["functionCalls"],
        json!([
            { "name": "lookup", "args": { "q": "acme" } },
            { "id": "call_2", "name": "ping", "args": {} }
        ])
    );
    assert_eq!(
        out["media"],
        json!([
            { "mimeType": "image/png", "bytes": 8 },
            { "mimeType": "application/octet-stream", "bytes": 0 }
        ])
    );
    assert_eq!(
        out["content"]["parts"][0],
        json!({ "functionCall": { "name": "lookup", "args": { "q": "acme" } }, "thoughtSignature": "c2ln" })
    );
    assert_eq!(
        out["content"]["parts"][3],
        json!({ "inlineData": { "mimeType": "image/png", "data": "(elided: 12 base64 characters)" } })
    );
    assert_eq!(out["content"]["parts"][4], json!({ "inlineData": {} }));
    assert_eq!(
        blocks_of(&answer),
        vec![
            json!({ "type": "image", "data": "iVBORw0KGgo=", "mimeType": "image/png" }),
            json!({ "type": "resource", "resource": { "uri": "vertex://parts/4", "mimeType": "application/octet-stream", "blob": "" } }),
        ]
    );
}

#[test]
fn a_blocked_prompt_says_why() {
    let body = r#"{"promptFeedback":{"blockReason":"SAFETY","blockReasonMessage":"unsafe"},
                   "usageMetadata":{"promptTokenCount":3,"totalTokenCount":3}}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let answer = call("generateContent", &json!({ "prompt": "x" }), &mut transport).unwrap();
    let out = structured_of(&answer);
    assert_eq!(
        out["blockReason"],
        json!({ "blockReason": "SAFETY", "blockReasonMessage": "unsafe" })
    );
    assert_eq!(out["usage"]["promptTokens"], 3);
}

#[test]
fn a_json_schema_must_be_an_object() {
    let message = invalid_input(call(
        "generateContent",
        &json!({ "prompt": "x", "jsonSchema": "object" }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "jsonSchema must be a JSON Schema object");
}

#[test]
fn refusals_quote_google() {
    let body = r#"{"error":{"code":401,"message":"API keys are not supported by this API. Expected OAuth2 access token or other authentication credentials that assert a principal.","status":"UNAUTHENTICATED"}}"#;
    let mut transport = FakeTransport::answering([(401, body)]);
    let answer = call("generateContent", &json!({ "prompt": "x" }), &mut transport).unwrap();
    assert!(answer.is_error);
    assert!(
        answer
            .content
            .contains("Vertex AI answered 401: API keys are not supported by this API."),
        "{}",
        answer.content
    );
}

#[test]
fn count_tokens_sends_the_conversation_and_tools() {
    let body = r#"{"totalTokens":31,"totalBillableCharacters":120,
                   "promptTokensDetails":[{"modality":"TEXT","tokenCount":31}]}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let answer = call(
        "countTokens",
        &json!({
            "prompt": "How long is this?",
            "systemInstruction": "Be brief.",
            "model": "gemini-3-flash-preview",
            "builtInTools": ["google_search"],
            "functions": [{ "name": "lookup" }]
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-3-flash-preview:countTokens"
    );
    assert_eq!(
        transport.body(0),
        json!({
            "contents": [{ "role": "user", "parts": [{ "text": "How long is this?" }] }],
            "systemInstruction": { "parts": [{ "text": "Be brief." }] },
            "tools": [{ "googleSearch": {} }, { "functionDeclarations": [{ "name": "lookup" }] }]
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "gemini-3-flash-preview", "totalTokens": 31, "totalBillableCharacters": 120,
            "promptTokensDetails": [{ "modality": "TEXT", "tokenCount": 31 }]
        })
    );

    let mut transport = FakeTransport::answering([(200, "{}")]);
    let bare = call("countTokens", &json!({ "prompt": "x" }), &mut transport).unwrap();
    assert_eq!(transport.body(0).get("tools"), None);
    assert_eq!(
        structured_of(&bare),
        json!({ "model": "gemini-3.8-flash", "totalTokens": 0 })
    );
}

#[test]
fn decoded_lengths_ignore_padding() {
    assert_eq!(decoded_len(""), 0);
    assert_eq!(decoded_len("AA=="), 1);
    assert_eq!(decoded_len("AAA="), 2);
    assert_eq!(decoded_len("AAAA"), 3);
}

#[test]
fn only_json_objects_and_arrays_count_as_json() {
    for (text, json) in [("[1]", Some(json!([1]))), ("3", None), ("not json", None)] {
        let body =
            json!({ "candidates": [{ "content": { "parts": [{ "text": text }] } }] }).to_string();
        let mut transport = FakeTransport::answering([(200, body.as_str())]);
        let answer = call(
            "generateContent",
            &json!({ "prompt": "x", "jsonSchema": { "type": "array" } }),
            &mut transport,
        )
        .unwrap();
        assert_eq!(structured_of(&answer).get("json").cloned(), json, "{text}");
    }
}

#[test]
fn a_conversation_is_checked_before_generating() {
    let message = invalid_input(call(
        "generateContent",
        &json!({}),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "give either prompt or contents");
}

#[test]
fn count_tokens_quotes_a_refusal() {
    let mut transport = FakeTransport::answering([(400, r#"{"error":{"message":"bad"}}"#)]);
    let answer = call("countTokens", &json!({ "prompt": "Hi" }), &mut transport).unwrap();
    assert!(answer.is_error);
    assert!(answer.content.contains("Vertex AI answered 400: bad"));
}

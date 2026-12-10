// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use std::io::Write as _;

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_connectors_kit::media::encode_base64;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::*;

fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings))
}

fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &FakeSettings::default())
}

fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// An API answer holding `answers`.
fn decided(answers: &Value) -> String {
    json!({
        "model": "gpt-6-luna",
        "answers": answers,
        "usage": {
            "input_tokens": 42,
            "input_tokens_details": { "cached_tokens": 8, "cache_write_tokens": 2 },
            "output_tokens": 0,
            "output_tokens_details": { "reasoning_tokens": 0 },
            "total_tokens": 42
        }
    })
    .to_string()
}

fn usage() -> Value {
    json!({
        "inputTokens": 42, "cachedTokens": 8, "cacheWriteTokens": 2,
        "outputTokens": 0, "reasoningTokens": 0, "totalTokens": 42
    })
}

/// Calls `tool` with `body`, expecting it refused before anything is sent,
/// and returns the refusal's message.
fn refused(tool: &str, body: &Value) -> String {
    let mut transport = FakeTransport::default();
    let err = call(tool, body, &mut transport).unwrap_err();
    assert!(transport.sent.is_empty(), "{tool} sent {body}");
    match err {
        ConnectorError::InvalidInput(message) => message,
        other => panic!("{other:?}"),
    }
}

/// The body `check` sends for `fields` (with a question), answered.
fn sent_input(fields: &Value) -> Value {
    let answer = decided(&json!([{ "type": "predicate", "name": null, "probability": 0.5 }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let mut body = json!({ "question": "Damaged?" });
    body.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    call("check", &body, &mut transport).unwrap();
    transport.body(0)["input"].clone()
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

// ---- the connector ----

#[test]
fn an_unknown_tool_is_not_found() {
    let mut transport = FakeTransport::default();
    assert_eq!(
        call("decide", &json!({}), &mut transport).unwrap_err(),
        ConnectorError::NotFound("no tool decide".into())
    );
}

#[test]
fn check_asks_one_predicate_of_gpt_6_luna() {
    let answer = decided(&json!([{ "type": "predicate", "name": null, "probability": 0.95 }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let result = call(
        "check",
        &json!({
            "input": "The package arrived with a broken screen.",
            "question": "Does the customer report a damaged item?"
        }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(transport.sent[0].url, "https://api.openai.com/v1/decisions");
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(transport.header(0, "openai-organization"), None);
    assert_eq!(
        transport.body(0),
        json!({
            "model": "gpt-6-luna",
            "input": "The package arrived with a broken screen.",
            "questions": [{
                "type": "predicate",
                "instructions": "Does the customer report a damaged item?"
            }]
        })
    );
    assert_eq!(
        structured_of(&result),
        json!({ "probability": 0.95, "refused": false, "model": "gpt-6-luna", "usage": usage() })
    );
}

#[test]
fn the_inputs_set_the_url_headers_and_default_model() {
    let answer = decided(&json!([{ "type": "predicate", "probability": 0.1 }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str()), (200, answer.as_str())]);
    let settings = FakeSettings::new([
        ("base_url", "https://gateway.test/v1/"),
        ("organization", "org-123"),
        ("project", "proj_abc"),
        ("default_model", "gpt-6-luna-preview"),
    ]);
    let body = json!({ "input": "x", "question": "y" });
    call_with("check", &body, &mut transport, &settings).unwrap();
    let mut named = body;
    named["model"] = json!("gpt-6-luna-2026-10-01");
    call_with("check", &named, &mut transport, &settings).unwrap();

    assert_eq!(transport.sent[0].url, "https://gateway.test/v1/decisions");
    assert_eq!(transport.header(0, "openai-organization"), Some("org-123"));
    assert_eq!(transport.header(0, "openai-project"), Some("proj_abc"));
    assert_eq!(transport.body(0)["model"], "gpt-6-luna-preview");
    assert_eq!(transport.body(1)["model"], "gpt-6-luna-2026-10-01");
}

#[test]
fn an_api_refusal_is_a_tool_error_quoting_openai() {
    let error = r#"{"error":{"message":"Invalid model: only gpt-6-luna is supported","type":"invalid_request_error"}}"#;
    for tool in ["check", "ask"] {
        let mut transport = FakeTransport::answering([(400, error)]);
        let body = json!({
            "input": "x", "question": "y",
            "questions": [{ "type": "predicate", "instructions": "y" }]
        });
        let mut body = body.as_object().unwrap().clone();
        body.remove(if tool == "check" {
            "questions"
        } else {
            "question"
        });
        let result = call(tool, &Value::Object(body), &mut transport).unwrap();
        assert_eq!(
            result,
            ToolResponse::error("OpenAI answered 400: Invalid model: only gpt-6-luna is supported")
        );
    }
}

// ---- evidence ----

#[test]
fn input_items_go_as_they_are() {
    let items = json!([
        { "role": "user", "content": "Cancel my plan." },
        { "type": "function_call", "call_id": "c1", "name": "cancel", "arguments": "{}" },
        { "type": "function_call_output", "call_id": "c1", "output": "done" }
    ]);
    assert_eq!(sent_input(&json!({ "input": items })), items);
}

#[test]
fn json_and_images_go_in_a_user_message_after_the_text() {
    let png = encode_base64(PNG);
    let input = sent_input(&json!({
        "input": "Evaluate the ticket.",
        "json": { "order": { "charges": [49, 49] } },
        "image": png,
        "imageUrls": ["https://example.com/a.jpg", "data:image/png;base64,AAAA"],
        "detail": "high"
    }));
    assert_eq!(
        input,
        json!([{ "role": "user", "content": [
            { "type": "input_text", "text": "Evaluate the ticket." },
            { "type": "input_json", "data": { "order": { "charges": [49, 49] } } },
            { "type": "input_image", "image_url": format!("data:image/png;base64,{png}"), "detail": "high" },
            { "type": "input_image", "image_url": "https://example.com/a.jpg", "detail": "high" },
            { "type": "input_image", "image_url": "data:image/png;base64,AAAA", "detail": "high" }
        ] }])
    );
}

#[test]
fn json_alone_or_after_items_is_a_new_user_message() {
    let data = json!([{ "id": 1 }, { "id": 2 }]);
    let part = json!({ "type": "input_json", "data": data });
    assert_eq!(
        sent_input(&json!({ "json": data })),
        json!([{ "role": "user", "content": [part] }])
    );
    let first = json!({ "role": "developer", "content": "Judge the records." });
    assert_eq!(
        sent_input(&json!({ "input": [first], "json": data })),
        json!([first, { "role": "user", "content": [part] }])
    );
}

#[test]
fn each_image_type_becomes_its_data_url() {
    let webp = b"RIFF\x10\0\0\0WEBPVP8 ";
    for (bytes, mime) in [
        (PNG, "image/png"),
        (&[0xFF, 0xD8, 0xFF, 0xE0][..], "image/jpeg"),
        (b"GIF87a\x01\0", "image/gif"),
        (b"GIF89a\x01\0", "image/gif"),
        (webp, "image/webp"),
    ] {
        let data = encode_base64(bytes);
        // A data URL given as image is read for its bytes.
        for image in [
            data.clone(),
            format!("data:application/octet-stream;base64,{data}"),
        ] {
            let input = sent_input(&json!({ "image": image }));
            assert_eq!(
                input[0]["content"][0],
                json!({ "type": "input_image", "image_url": format!("data:{mime};base64,{data}") })
            );
        }
    }
}

#[test]
fn evidence_the_api_would_refuse_is_refused() {
    let png = encode_base64(PNG);
    let big = "x".repeat(evidence::MAX_JSON_BYTES);
    for (fields, message) in [
        (json!({}), "give input, json, image or imageUrls"),
        (
            json!({ "input": 7 }),
            "input must be text or an array of input items",
        ),
        (
            json!({ "input": [{ "role": "user", "content": "a" }, "b"] }),
            "input[1] must be an object: a message, a tool call or its output",
        ),
        (
            json!({ "json": 1 }),
            "json must be an object or an array of objects",
        ),
        (
            json!({ "json": [{}, 2] }),
            "json must be an object or an array of objects",
        ),
        (
            json!({ "json": { "text": big } }),
            "json may have 262144 bytes as compact JSON; it has 262155",
        ),
        (
            json!({ "image": "!!" }),
            "image is not base64: Invalid symbol 33, offset 0.",
        ),
        (
            json!({ "image": "AAAA" }),
            "image: give a PNG, JPEG, WEBP or GIF image",
        ),
        (
            json!({ "image": encode_base64(b"RIFF") }),
            "image: give a PNG, JPEG, WEBP or GIF image",
        ),
        (
            json!({ "imageUrls": ["https://ok.test/a.png", "file-abc"] }),
            "imageUrls[1]: give an http(s) URL or a base64 data URL (file ids are not taken)",
        ),
        (
            json!({ "input": "x", "detail": "low" }),
            "detail applies to image and imageUrls: give one",
        ),
        (
            json!({ "json": {}, "detail": "low" }),
            "detail applies to image and imageUrls: give one",
        ),
    ] {
        let mut body = json!({ "question": "q" });
        body.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        assert_eq!(refused("check", &body), message, "{fields}");
    }
    // An image without detail sends none.
    let input = sent_input(&json!({ "image": png }));
    assert_eq!(input[0]["content"][0].get("detail"), None);
}

#[test]
fn the_json_size_counter_flushes() {
    let mut count = evidence::Count(0);
    count.write_all(b"abc").unwrap();
    count.flush().unwrap();
    assert_eq!(count.0, 3);
}

// ---- check ----

#[test]
fn check_takes_instructions_as_parts_and_reports_a_refusal() {
    let answer = decided(&json!([{ "type": "refusal", "name": null }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let question = json!([
        { "type": "input_text", "text": "Is this the same product as the reference?" },
        { "type": "input_image", "image_url": "https://example.com/candidate.jpg" },
        { "type": "input_json", "data": { "sku": "A-1" } }
    ]);
    let result = call(
        "check",
        &json!({
            "input": "x", "question": question,
            "promptCacheKey": "k", "safetyIdentifier": "user-1"
        }),
        &mut transport,
    )
    .unwrap();

    let body = transport.body(0);
    assert_eq!(body["questions"][0]["instructions"], question);
    assert_eq!(body["prompt_cache_key"], "k");
    assert_eq!(body["safety_identifier"], "user-1");
    assert_eq!(body.get("prompt_cache_options"), None);
    assert_eq!(
        structured_of(&result),
        json!({ "probability": null, "refused": true, "model": "gpt-6-luna", "usage": usage() })
    );
}

#[test]
fn a_wrong_or_missing_answer_is_an_upstream_error() {
    let predicate = json!({ "type": "predicate", "probability": 0.5 });
    let choice = json!({ "type": "choice", "choice": "a", "confidence": 1.0, "probabilities": [] });
    let score = json!({ "type": "score", "score": 1.0, "confidence": 1.0, "probabilities": [] });
    let refusal = json!({ "type": "refusal" });
    let check = json!({ "input": "x", "question": "q" });
    let classify = json!({ "input": "x", "question": "q", "choices": ["a", "b"] });
    let rate = json!({ "input": "x", "question": "q", "levels": ["lo", "hi"] });
    for (tool, body, answers, message) in [
        (
            "check",
            &check,
            json!([choice]),
            "OpenAI sent a choice answer to a predicate question",
        ),
        (
            "classify",
            &classify,
            json!([score]),
            "OpenAI sent a score answer to a choice question",
        ),
        (
            "score",
            &rate,
            json!([predicate]),
            "OpenAI sent a predicate answer to a score question",
        ),
        (
            "check",
            &check,
            json!([]),
            "OpenAI sent 0 answers to one question",
        ),
        (
            "check",
            &check,
            json!([predicate, refusal]),
            "OpenAI sent 2 answers to one question",
        ),
    ] {
        let api_answer = decided(&answers);
        let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
        assert_eq!(
            call(tool, body, &mut transport).unwrap_err(),
            ConnectorError::Upstream(message.into())
        );
    }
}

#[test]
fn the_kind_of_every_answer_is_named() {
    let kinds = [
        (r#"{"type":"predicate","probability":0}"#, "predicate"),
        (
            r#"{"type":"choice","choice":true,"confidence":0,"probabilities":[]}"#,
            "choice",
        ),
        (
            r#"{"type":"score","score":0,"confidence":0,"probabilities":[]}"#,
            "score",
        ),
        (r#"{"type":"refusal","name":"x"}"#, "refusal"),
    ];
    for (text, kind) in kinds {
        let answer: tools::Answer = serde_json::from_str(text).unwrap();
        assert_eq!(answer.kind(), kind);
    }
}

#[test]
fn ids_too_long_for_the_api_are_refused() {
    let long_key = "k".repeat(tools::MAX_CACHE_KEY + 1);
    let long_id = "é".repeat(tools::MAX_SAFETY_IDENTIFIER + 1);
    for tool in ["check", "ask"] {
        let base = if tool == "check" {
            json!({ "input": "x", "question": "q" })
        } else {
            json!({ "input": "x", "questions": [{ "type": "predicate", "instructions": "q" }] })
        };
        let mut body = base.clone();
        body["promptCacheKey"] = json!(long_key);
        assert_eq!(
            refused(tool, &body),
            "promptCacheKey may have 64 characters"
        );
        let mut body = base;
        body["safetyIdentifier"] = json!(long_id);
        assert_eq!(
            refused(tool, &body),
            "safetyIdentifier may have 128 characters"
        );
    }
    // At the limit, in characters rather than bytes, both are sent.
    let answer = decided(&json!([{ "type": "predicate", "probability": 0.5 }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let edge = json!({
        "input": "x", "question": "q",
        "promptCacheKey": "k".repeat(64), "safetyIdentifier": "é".repeat(128)
    });
    call("check", &edge, &mut transport).unwrap();
}

// ---- classify ----

#[test]
fn classify_sends_bare_and_described_choices_and_returns_the_pick() {
    let answer = decided(&json!([{
        "type": "choice", "name": null, "choice": "billing", "confidence": 0.97,
        "probabilities": [
            { "value": "billing", "probability": 0.97 },
            { "value": true, "probability": 0.02 },
            { "value": "true", "probability": 0.01 }
        ]
    }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let result = call(
        "classify",
        &json!({
            "input": "I was charged twice for my order.",
            "question": "Which department should handle this complaint?",
            "choices": [
                { "value": "billing", "description": "Payments, invoices, and refunds." },
                true,
                "true"
            ]
        }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(
        transport.body(0)["questions"],
        json!([{
            "type": "choice",
            "instructions": "Which department should handle this complaint?",
            "choices": [
                { "value": "billing", "description": "Payments, invoices, and refunds." },
                { "value": true },
                { "value": "true" }
            ]
        }])
    );
    assert_eq!(
        structured_of(&result),
        json!({
            "choice": "billing", "confidence": 0.97,
            "probabilities": [
                { "value": "billing", "probability": 0.97 },
                { "value": true, "probability": 0.02 },
                { "value": "true", "probability": 0.01 }
            ],
            "refused": false, "model": "gpt-6-luna", "usage": usage()
        })
    );
}

#[test]
fn classify_reports_a_refusal() {
    let answer = decided(&json!([{ "type": "refusal", "name": null }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let result = call(
        "classify",
        &json!({ "input": "x", "question": "q", "choices": ["a", "b"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        structured_of(&result),
        json!({
            "choice": null, "confidence": null, "probabilities": [],
            "refused": true, "model": "gpt-6-luna", "usage": usage()
        })
    );
}

#[test]
fn choices_the_api_would_refuse_are_refused() {
    let many: Vec<String> = (0..256).map(|n| format!("c{n}")).collect();
    for (choices, message) in [
        (json!(["only"]), "choices: give 2 to 255 choices"),
        (json!(many), "choices: give 2 to 255 choices"),
        (
            json!(["billing", { "value": "billing", "description": "again" }]),
            "choices: \"billing\" is given twice",
        ),
        (json!([true, "a", true]), "choices: true is given twice"),
    ] {
        let body = json!({ "input": "x", "question": "q", "choices": choices });
        assert_eq!(refused("classify", &body), message);
    }
    let body = json!({ "input": "x", "question": 3, "choices": ["a", "b"] });
    assert_eq!(
        refused("classify", &body),
        "question must be text or an array of input_text, input_image and input_json parts"
    );
}

// ---- score ----

#[test]
fn score_sends_bare_and_described_levels_and_returns_the_grade() {
    let answer = decided(&json!([{
        "type": "score", "name": null, "score": 1.1, "confidence": 0.7,
        "probabilities": [
            { "label": "cosmetic", "value": 0, "probability": 0.1 },
            { "label": "workaround", "value": 1, "probability": 0.7 },
            { "label": "blocked", "value": 2, "probability": 0.2 }
        ]
    }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let result = call(
        "score",
        &json!({
            "input": "Export fails in Safari but works in Chrome.",
            "question": "How severe is this issue?",
            "levels": [
                "cosmetic",
                { "label": "workaround", "description": "The task fails, but a workaround exists." },
                { "label": "blocked" }
            ]
        }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(
        transport.body(0)["questions"],
        json!([{
            "type": "score",
            "instructions": "How severe is this issue?",
            "levels": [
                { "label": "cosmetic" },
                { "label": "workaround", "description": "The task fails, but a workaround exists." },
                { "label": "blocked" }
            ]
        }])
    );
    assert_eq!(
        structured_of(&result),
        json!({
            "score": 1.1, "confidence": 0.7,
            "probabilities": [
                { "label": "cosmetic", "value": 0, "probability": 0.1 },
                { "label": "workaround", "value": 1, "probability": 0.7 },
                { "label": "blocked", "value": 2, "probability": 0.2 }
            ],
            "refused": false, "model": "gpt-6-luna", "usage": usage()
        })
    );
}

#[test]
fn score_reports_a_refusal() {
    let answer = decided(&json!([{ "type": "refusal", "name": null }]));
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let result = call(
        "score",
        &json!({ "input": "x", "question": "q", "levels": ["lo", "hi"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        structured_of(&result),
        json!({
            "score": null, "confidence": null, "probabilities": [],
            "refused": true, "model": "gpt-6-luna", "usage": usage()
        })
    );
}

#[test]
fn levels_the_api_would_refuse_are_refused() {
    let eleven: Vec<String> = (0..11).map(|n| format!("l{n}")).collect();
    for levels in [json!(["one"]), json!(eleven)] {
        let body = json!({ "input": "x", "question": "q", "levels": levels });
        assert_eq!(refused("score", &body), "levels: give 2 to 10 levels");
    }
    let body = json!({ "input": "x", "question": [], "levels": ["a", "b"] });
    assert_eq!(refused("score", &body), "question: give 1 to 16384 parts");
}

// ---- ask ----

#[test]
fn ask_sends_every_question_and_returns_the_answers_in_order() {
    let answers = json!([
        { "type": "predicate", "name": "damaged", "probability": 0.98 },
        { "type": "refusal", "name": "department" },
        { "type": "score", "name": null, "score": 1.4, "confidence": 0.55, "probabilities": [] }
    ]);
    let answer = decided(&answers);
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let questions = json!([
        { "type": "predicate", "name": "damaged", "instructions": "Does the customer report a damaged item?" },
        {
            "type": "choice", "name": "department", "instructions": "Which department?",
            "choices": [{ "value": "billing" }, { "value": false, "description": "None" }]
        },
        { "type": "score", "instructions": "How urgent?", "levels": [{ "label": "low" }, { "label": "high" }] }
    ]);
    let result = call(
        "ask",
        &json!({
            "input": [{ "role": "user", "content": [
                { "type": "input_text", "text": "Long policy…", "prompt_cache_breakpoint": { "mode": "explicit" } }
            ] }],
            "questions": questions,
            "promptCacheKey": "policy-v3",
            "promptCacheMode": "explicit"
        }),
        &mut transport,
    )
    .unwrap();

    let body = transport.body(0);
    assert_eq!(body["questions"], questions);
    assert_eq!(body["prompt_cache_options"], json!({ "mode": "explicit" }));
    assert_eq!(body["prompt_cache_key"], "policy-v3");
    assert_eq!(
        structured_of(&result),
        json!({ "answers": answers, "model": "gpt-6-luna", "usage": usage() })
    );
}

#[test]
fn ask_reads_an_answer_without_usage_as_zero_tokens() {
    let answer = r#"{"model":"gpt-6-luna","answers":[{"type":"predicate","probability":1}]}"#;
    let mut transport = FakeTransport::answering([(200, answer)]);
    let result = call(
        "ask",
        &json!({
            "input": "x",
            "questions": [{ "type": "predicate", "instructions": "q" }],
            "promptCacheMode": "implicit"
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0)["prompt_cache_options"],
        json!({ "mode": "implicit" })
    );
    assert_eq!(
        structured_of(&result)["usage"],
        json!({
            "inputTokens": 0, "cachedTokens": 0, "cacheWriteTokens": 0,
            "outputTokens": 0, "reasoningTokens": 0, "totalTokens": 0
        })
    );
}

#[test]
fn questions_the_api_would_refuse_are_refused() {
    let predicate = json!({ "type": "predicate", "instructions": "q" });
    let too_many = vec![predicate.clone(); questions::MAX_QUESTIONS + 1];
    let too_many_parts =
        vec![json!({ "type": "input_text", "text": "t" }); questions::MAX_PARTS + 1];
    let image = |url: &str| json!({ "type": "input_image", "image_url": url });
    for (questions, message) in [
        (json!([]), "questions: give 1 to 400".to_owned()),
        (json!(too_many), "questions: give 1 to 400".to_owned()),
        (
            json!([predicate, { "type": "predicate", "instructions": { "text": "q" } }]),
            "questions[1].instructions must be text or an array of input_text, input_image and input_json parts".to_owned(),
        ),
        (
            json!([{ "type": "predicate", "instructions": too_many_parts }]),
            "questions[0].instructions: give 1 to 16384 parts".to_owned(),
        ),
        (
            json!([{ "type": "predicate", "instructions": [{ "type": "input_audio" }] }]),
            "questions[0].instructions[0]: a part's type is input_text, input_image or input_json".to_owned(),
        ),
        (
            json!([{ "type": "predicate", "instructions": [{ "text": "no type" }] }]),
            "questions[0].instructions[0]: a part's type is input_text, input_image or input_json".to_owned(),
        ),
        (
            json!([{ "type": "predicate", "instructions": [{ "type": "input_image" }] }]),
            "questions[0].instructions[0]: an input_image needs image_url".to_owned(),
        ),
        (
            json!([{ "type": "predicate", "instructions": [image("https://ok.test/a.png"), image("file-123")] }]),
            "questions[0].instructions[1].image_url: give an http(s) URL or a base64 data URL (file ids are not taken)".to_owned(),
        ),
        (
            json!([{ "type": "choice", "instructions": 1, "choices": [{ "value": "a" }, { "value": "b" }] }]),
            "questions[0].instructions must be text or an array of input_text, input_image and input_json parts".to_owned(),
        ),
        (
            json!([{ "type": "choice", "instructions": "q", "choices": [{ "value": "a" }] }]),
            "questions[0].choices: give 2 to 255 choices".to_owned(),
        ),
        (
            json!([{ "type": "score", "instructions": 1, "levels": [{ "label": "a" }, { "label": "b" }] }]),
            "questions[0].instructions must be text or an array of input_text, input_image and input_json parts".to_owned(),
        ),
        (
            json!([{ "type": "score", "instructions": "q", "levels": [{ "label": "a" }] }]),
            "questions[0].levels: give 2 to 10 levels".to_owned(),
        ),
    ] {
        let body = json!({ "input": "x", "questions": questions });
        assert_eq!(refused("ask", &body), message);
    }
    // Evidence is checked for ask too.
    let body = json!({ "questions": [{ "type": "predicate", "instructions": "q" }] });
    assert_eq!(
        refused("ask", &body),
        "give input, json, image or imageUrls"
    );
}

#[test]
fn unknown_fields_are_refused() {
    let mut transport = FakeTransport::default();
    let err = call(
        "ask",
        &json!({ "input": "x", "questions": [{ "type": "predicate", "instructions": "q", "weight": 2 }] }),
        &mut transport,
    )
    .unwrap_err();
    assert!(matches!(err, ConnectorError::InvalidInput(m) if m.contains("weight")));
}

// ---- every tool ----

#[test]
fn every_tool_sends_the_prompt_cache_mode() {
    let predicate = json!({ "type": "predicate", "name": null, "probability": 0.5 });
    let choice = json!({ "type": "choice", "name": null, "choice": "a", "confidence": 0.5, "probabilities": [] });
    let score = json!({ "type": "score", "name": null, "score": 0.5, "confidence": 0.5, "probabilities": [] });
    let input = json!([{ "role": "user", "content": [
        { "type": "input_text", "text": "Long policy…", "prompt_cache_breakpoint": { "mode": "explicit" } }
    ] }]);
    for (tool, base, answer) in [
        ("check", json!({ "question": "q" }), &predicate),
        (
            "classify",
            json!({ "question": "q", "choices": ["a", "b"] }),
            &choice,
        ),
        (
            "score",
            json!({ "question": "q", "levels": ["lo", "hi"] }),
            &score,
        ),
        (
            "ask",
            json!({ "questions": [{ "type": "predicate", "instructions": "q" }] }),
            &predicate,
        ),
    ] {
        for mode in ["implicit", "explicit"] {
            let mut body = base.clone();
            body["input"] = input.clone();
            body["promptCacheMode"] = json!(mode);
            let api_answer = decided(&json!([answer]));
            let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
            call(tool, &body, &mut transport).unwrap();
            let sent = transport.body(0);
            assert_eq!(
                sent["prompt_cache_options"],
                json!({ "mode": mode }),
                "{tool}"
            );
            assert_eq!(sent["input"], input, "{tool}");
        }
    }
}

/// The API answer that `tool` turns into `output` (an answer, not a
/// refusal): the answers as OpenAI sends them, and the usage nested again.
fn api_answer_for(tool: &str, output: &Value) -> String {
    let answers = if tool == "ask" {
        output["answers"].clone()
    } else {
        let mut answer = output.as_object().unwrap().clone();
        for field in ["refused", "model", "usage"] {
            answer.remove(field);
        }
        let kind = match tool {
            "check" => "predicate",
            "classify" => "choice",
            _ => "score",
        };
        answer.insert("type".into(), json!(kind));
        answer.insert("name".into(), Value::Null);
        json!([answer])
    };
    let usage = &output["usage"];
    json!({
        "model": output["model"],
        "answers": answers,
        "usage": {
            "input_tokens": usage["inputTokens"],
            "input_tokens_details": {
                "cached_tokens": usage["cachedTokens"],
                "cache_write_tokens": usage["cacheWriteTokens"]
            },
            "output_tokens": usage["outputTokens"],
            "output_tokens_details": { "reasoning_tokens": usage["reasoningTokens"] },
            "total_tokens": usage["totalTokens"]
        }
    })
    .to_string()
}

/// Calls `tool` with `request`, OpenAI answering what makes `output`, and
/// checks the tool returns exactly `output`.
fn returns(tool: &str, request: &Value, output: &Value) {
    let api_answer = api_answer_for(tool, output);
    let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
    let result = call(tool, request, &mut transport).unwrap();
    assert_eq!(structured_of(&result), *output, "{tool}: {request}");
}

/// The manifest entry of `tool`.
fn manifest_tool(tool: &str) -> Value {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == tool)
        .unwrap()
        .clone()
}

/// The JSON blocks of the skill's `## <tool>` section: the request, then
/// the response.
fn skill_examples(tool: &str) -> Vec<Value> {
    let contents: Value = serde_json::from_str(
        &OpenAiDecisions::skills()
            .read("skill://openai-decisions/SKILL.md")
            .expect("the skill"),
    )
    .unwrap();
    let skill = contents[0]["text"].as_str().unwrap();
    let section = skill
        .split("\n## ")
        .find(|section| section.starts_with(&format!("{tool}\n")))
        .unwrap();
    section
        .split("```json\n")
        .skip(1)
        .map(|block| serde_json::from_str(block.split("```").next().unwrap()).unwrap())
        .collect()
}

#[test]
fn the_skill_and_manifest_examples_are_what_the_tools_take_and_give() {
    for tool in ["check", "classify", "score", "ask"] {
        let entry = manifest_tool(tool);
        returns(
            tool,
            &entry["inputSchema"]["examples"][0],
            &entry["outputSchema"]["examples"][0],
        );
        let [request, response] = skill_examples(tool).try_into().unwrap();
        returns(tool, &request, &response);
    }
}

/// OpenAI's Decisions guide answers the classify ("I was charged twice for
/// my order.") and score ("Export fails in Safari but works in Chrome.")
/// requests the examples use with these numbers; `confidence` is its own
/// field, not the top probability.
#[test]
fn the_classify_and_score_examples_are_openais_documented_answers() {
    let classify = json!({
        "choice": "billing", "confidence": 0.93,
        "probabilities": [
            { "value": "billing", "probability": 0.95 },
            { "value": "technical", "probability": 0.02 },
            { "value": "shipping", "probability": 0.01 },
            { "value": "other", "probability": 0.02 }
        ]
    });
    let score = json!({
        "score": 1.1, "confidence": 0.55,
        "probabilities": [
            { "label": "Cosmetic", "value": 0, "probability": 0.1 },
            { "label": "Workaround available", "value": 1, "probability": 0.7 },
            { "label": "Fully blocked", "value": 2, "probability": 0.2 }
        ]
    });
    for (tool, documented) in [("classify", classify), ("score", score)] {
        let manifest = manifest_tool(tool)["outputSchema"]["examples"][0].clone();
        let skill = skill_examples(tool)[1].clone();
        for example in [manifest, skill] {
            for (field, value) in documented.as_object().unwrap() {
                assert_eq!(&example[field], value, "{tool}.{field}");
            }
        }
    }
}

#[test]
fn a_body_that_does_not_fit_is_refused() {
    for tool in ["check", "classify", "score", "ask"] {
        let message = refused(tool, &json!({ "input": "x", "extra": 1 }));
        assert!(message.starts_with("body: "), "{tool}: {message}");
    }
    assert_eq!(
        refused("check", &json!({ "input": "x", "question": 5 })),
        "question must be text or an array of input_text, input_image and input_json parts"
    );
}

#[test]
fn every_one_question_tool_quotes_an_api_refusal() {
    let error = r#"{"error":{"message":"Rate limit reached"}}"#;
    for (tool, body) in [
        (
            "classify",
            json!({ "input": "x", "question": "q", "choices": ["a", "b"] }),
        ),
        (
            "score",
            json!({ "input": "x", "question": "q", "levels": ["lo", "hi"] }),
        ),
    ] {
        let mut transport = FakeTransport::answering([(429, error)]);
        assert_eq!(
            call(tool, &body, &mut transport).unwrap(),
            ToolResponse::error("OpenAI answered 429: Rate limit reached")
        );
    }
}

#[test]
fn every_input_example_is_sent() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut body = example.clone();
            // The example's image is cut short; send a whole one.
            if body.get("image").is_some() {
                body["image"] = json!(encode_base64(PNG));
            }
            let mut transport = FakeTransport::answering([(500, "{}")]);
            call(name, &body, &mut transport).unwrap();
            assert_eq!(transport.sent.len(), 1, "{name}: {example}");
        }
    }
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent =
        OpenAiDecisions::call_tool(request("check", &json!({ "input": "x", "question": "q" })));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["name"], env!("CARGO_PKG_NAME"));
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert!(
        DEFAULT_BASE_URL.starts_with(
            manifest["permissions"]["http"]["allow"][0]
                .as_str()
                .unwrap()
        )
    );
    assert_eq!(manifest["auth"]["schemes"][0], json!({ "type": "bearer" }));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://openai-decisions/openai-decisions/SKILL.md"));
    let skill = OpenAiDecisions::skills()
        .read("skill://openai-decisions/SKILL.md")
        .expect("the skill");
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(tool["outputSchema"]["examples"].is_array(), "{name}");
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
        assert_eq!(
            tool["inputSchema"]["properties"]["promptCacheMode"]["enum"],
            json!(["implicit", "explicit"]),
            "{name}"
        );
        assert!(skill.contains(&format!("## {name}")), "{name}");
    }
}

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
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

fn invalid(message: &str) -> Result<ToolResponse, ConnectorError> {
    Err(ConnectorError::InvalidInput(message.into()))
}

/// An API answer to the one-question tools' question.
fn answered(answer: &Value) -> String {
    json!({
        "model": "jev-1.14.0",
        "answers": { "answer": answer },
        "usage": { "input_tokens": 31, "output_tokens": 1 }
    })
    .to_string()
}

#[test]
fn check_asks_a_noul_question_of_jev_latest() {
    let api_answer = answered(&json!({ "type": "noul", "noul": 0.98 }));
    let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
    let answer = call(
        "check",
        &json!({ "state": "Charged twice", "question": "About billing?" }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        "https://api.typesafe.ai/v1/systemone"
    );
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(
        transport.body(0),
        json!({
            "model": "jev-latest",
            "state": "Charged twice",
            "questions": { "answer": { "type": "noul", "instructions": "About billing?" } }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "probability": 0.98,
            "model": "jev-1.14.0",
            "usage": { "inputTokens": 31, "outputTokens": 1 }
        })
    );
}

#[test]
fn check_sends_what_counts_as_yes_and_no_and_honours_the_inputs() {
    let api_answer = answered(&json!({ "type": "noul", "noul": 0.1 }));
    let mut transport =
        FakeTransport::answering([(200, api_answer.as_str()), (200, api_answer.as_str())]);
    let settings = FakeSettings::new([
        ("base_url", "https://jev.test/"),
        ("default_model", "jev-preview"),
    ]);
    let state = json!({ "subject": "Invoice 2291" });
    call_with(
        "check",
        &json!({
            "state": state, "question": "Refund?",
            "whenTrue": "Asks for money back", "whenFalse": "Anything else"
        }),
        &mut transport,
        &settings,
    )
    .unwrap();
    call_with(
        "check",
        &json!({ "state": [1, 2], "question": "Refund?", "model": "jev-1.13.0" }),
        &mut transport,
        &settings,
    )
    .unwrap();

    assert_eq!(transport.sent[0].url, "https://jev.test/v1/systemone");
    assert_eq!(
        transport.body(0),
        json!({
            "model": "jev-preview",
            "state": state,
            "questions": { "answer": {
                "type": "noul", "instructions": "Refund?",
                "criteria": { "true": "Asks for money back", "false": "Anything else" }
            } }
        })
    );
    assert_eq!(transport.body(1)["model"], "jev-1.13.0");
}

#[test]
fn check_needs_both_or_neither_definition() {
    let mut transport = FakeTransport::default();
    for half in [json!({ "whenTrue": "yes" }), json!({ "whenFalse": "no" })] {
        let mut body = json!({ "state": "x", "question": "q?" });
        body.as_object_mut()
            .unwrap()
            .extend(half.as_object().unwrap().clone());
        assert_eq!(
            call("check", &body, &mut transport),
            invalid("give whenTrue and whenFalse together")
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn classify_takes_names_or_described_options_in_order() {
    let api_answer = answered(&json!({
        "type": "choice", "choice": "shipping", "confidence": 0.91,
        "probabilities": { "shipping": 0.93, "billing": 0.07 }
    }));
    let mut transport =
        FakeTransport::answering([(200, api_answer.as_str()), (200, api_answer.as_str())]);
    let answer = call(
        "classify",
        &json!({ "state": "Where is my order?", "options": ["shipping", "billing"], "instructions": "Team?" }),
        &mut transport,
    )
    .unwrap();
    call(
        "classify",
        &json!({ "state": "x", "options": { "z": "Last letter", "a": "First letter" } }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(
        transport.body(0)["questions"]["answer"],
        json!({
            "type": "choice", "instructions": "Team?",
            "criteria": { "shipping": "shipping", "billing": "billing" }
        })
    );
    let criteria = &transport.body(1)["questions"]["answer"]["criteria"];
    assert_eq!(
        serde_json::to_string(criteria).unwrap(),
        r#"{"z":"Last letter","a":"First letter"}"#,
        "options keep their order"
    );
    assert_eq!(
        serde_json::to_string(&structured_of(&answer)).unwrap(),
        r#"{"choice":"shipping","confidence":0.91,"probabilities":{"shipping":0.93,"billing":0.07},"model":"jev-1.14.0","usage":{"inputTokens":31,"outputTokens":1}}"#
    );
}

#[test]
fn score_grades_on_the_rubric() {
    let api_answer = answered(&json!({
        "type": "score", "score": 2.9, "confidence": 0.88,
        "probabilities": { "0": 0.01, "1": 0.01, "2": 0.07, "3": 0.91 },
        "legend": { "0": "Can wait", "1": "This week", "2": "Today", "3": "Right now" }
    }));
    let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
    let levels = json!(["Can wait", "This week", "Today", "Right now"]);
    let answer = call(
        "score",
        &json!({ "state": "Prod is down", "levels": levels, "instructions": "How urgent?" }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(
        transport.body(0)["questions"]["answer"],
        json!({ "type": "score", "instructions": "How urgent?", "criteria": levels })
    );
    let answer = structured_of(&answer);
    assert_eq!(answer["score"], 2.9);
    assert_eq!(answer["legend"]["3"], "Right now");
    assert_eq!(answer["probabilities"]["3"], 0.91);
}

#[test]
fn ask_sends_every_question_and_returns_every_answer() {
    let api_answer = json!({
        "model": "jev-1.14.0",
        "answers": {
            "billing": { "type": "noul", "noul": 0.99 },
            "tone": { "type": "choice", "choice": "angry", "confidence": 0.86,
                      "probabilities": { "angry": 0.93, "calm": 0.07 } }
        },
        "usage": { "input_tokens": 96, "output_tokens": 2 }
    })
    .to_string();
    let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
    let questions = json!({
        "billing": { "type": "noul" },
        "tone": { "type": "choice", "instructions": "Tone?", "criteria": { "angry": "Upset", "calm": "Neutral" } },
        "urgency": { "type": "score", "criteria": ["Low", "High"] }
    });
    let answer = call(
        "ask",
        &json!({ "state": "Fix it today or I cancel", "questions": questions }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(transport.body(0)["questions"], questions);
    assert_eq!(
        structured_of(&answer),
        json!({
            "answers": {
                "billing": { "type": "noul", "noul": 0.99 },
                "tone": { "type": "choice", "choice": "angry", "confidence": 0.86,
                          "probabilities": { "angry": 0.93, "calm": 0.07 } }
            },
            "model": "jev-1.14.0",
            "usage": { "inputTokens": 96, "outputTokens": 2 }
        })
    );
}

#[test]
fn questions_the_api_would_refuse_are_refused_before_sending() {
    let mut transport = FakeTransport::default();
    let too_many: Vec<String> = (0..=tools::MAX_OPTIONS).map(|n| format!("o{n}")).collect();
    let cases = [
        (
            "classify",
            json!({ "state": "x", "options": too_many }),
            "answer: give 1 to 255 options",
        ),
        (
            "classify",
            json!({ "state": "x", "options": {} }),
            "answer: give 1 to 255 options",
        ),
        (
            "score",
            json!({ "state": "x", "levels": (0..=tools::MAX_LEVELS).collect::<Vec<_>>().iter().map(ToString::to_string).collect::<Vec<_>>() }),
            "answer: give 1 to 10 levels",
        ),
        (
            "ask",
            json!({ "state": "x", "questions": { "s": { "type": "score", "criteria": [] } } }),
            "s: give 1 to 10 levels",
        ),
        (
            "ask",
            json!({ "state": "x", "questions": {} }),
            "give at least one question",
        ),
        (
            "check",
            json!({ "state": 42, "question": "q?" }),
            "state must be text, an object or an array",
        ),
    ];
    for (tool, body, message) in cases {
        assert_eq!(
            call(tool, &body, &mut transport),
            invalid(message),
            "{body}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn bad_input_is_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    for (tool, body) in [
        ("check", json!({ "state": "x" })),
        ("classify", json!({ "state": "x", "options": 3 })),
        (
            "score",
            json!({ "state": "x", "levels": ["a"], "extra": 1 }),
        ),
        (
            "ask",
            json!({ "state": "x", "questions": { "b": { "type": "box" } } }),
        ),
        (
            "ask",
            json!({ "state": "x", "questions": { "n": { "type": "noul", "criteria": { "true": "y" } } } }),
        ),
        ("listModels", json!({ "contains": "jev" })),
    ] {
        let answer = call(tool, &body, &mut transport);
        assert!(
            matches!(&answer, Err(ConnectorError::InvalidInput(m)) if m.starts_with("body:")),
            "{tool} {body}: {answer:?}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn an_answer_without_the_question_is_an_upstream_failure() {
    let api_answer = json!({ "model": "jev-1.14.0", "answers": {} }).to_string();
    for (tool, body) in [
        ("check", json!({ "state": "x", "question": "q?" })),
        ("classify", json!({ "state": "x", "options": ["a"] })),
        ("score", json!({ "state": "x", "levels": ["a"] })),
    ] {
        let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
        assert_eq!(
            call(tool, &body, &mut transport),
            Err(ConnectorError::Upstream(
                "TypeSafe sent no answer to the question".into()
            )),
            "{tool}"
        );
    }
}

#[test]
fn list_models_returns_the_models() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"models":[{"name":"jev-latest","description":"The newest Jev","release_date":"2026-10-14"},{"name":"jev-preview"}]}"#,
    )]);
    let answer = call("listModels", &json!({}), &mut transport).unwrap();
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(transport.sent[0].url, "https://api.typesafe.ai/v1/models");
    assert_eq!(
        structured_of(&answer),
        json!({ "models": [
            { "name": "jev-latest", "description": "The newest Jev", "releaseDate": "2026-10-14" },
            { "name": "jev-preview", "description": "", "releaseDate": "" }
        ] })
    );
}

#[test]
fn every_tool_reports_the_api_refusing() {
    let refusal =
        r#"{"detail":[{"loc":["body","state"],"msg":"Field required","type":"missing"}]}"#;
    for (tool, body) in [
        ("check", json!({ "state": "x", "question": "q?" })),
        ("classify", json!({ "state": "x", "options": ["a"] })),
        ("score", json!({ "state": "x", "levels": ["a"] })),
        (
            "ask",
            json!({ "state": "x", "questions": { "n": { "type": "noul" } } }),
        ),
        ("listModels", json!({})),
    ] {
        let mut transport = FakeTransport::answering([(422, refusal)]);
        let answer = call(tool, &body, &mut transport).unwrap();
        assert!(answer.is_error, "{tool}");
        assert_eq!(
            answer.content,
            ToolResponse::error(r#"TypeSafe answered 422: ["body","state"] Field required"#)
                .content,
            "{tool}"
        );
    }
}

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = TypeSafeJev::call_tool(request("listModels", &json!({})));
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
    assert_eq!(
        manifest["permissions"]["http"]["allow"][0],
        DEFAULT_BASE_URL
    );
    assert_eq!(manifest["auth"]["schemes"][0], json!({ "type": "bearer" }));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://typesafe-jev/jev-questions/SKILL.md"));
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
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    let skill = TypeSafeJev::skills()
        .read("skill://jev-questions/SKILL.md")
        .expect("the skill");
    for tool in ["check", "classify", "score", "ask", "listModels"] {
        assert!(skill.contains(&format!("## {tool}")), "{tool}");
    }
}

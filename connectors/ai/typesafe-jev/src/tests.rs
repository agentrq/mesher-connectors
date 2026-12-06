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
            json!({ "state": "x", "questions": { "v": { "type": "video" } } }),
        ),
        (
            "ask",
            json!({ "state": "x", "questions": { "b": { "type": "box", "criteria": ["a"] } } }),
        ),
        (
            "check",
            json!({ "state": "x", "question": "q?", "images": { "a": 1 } }),
        ),
        ("locate", json!({ "target": "a mug" })),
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
        ("locate", json!({ "image": PNG, "target": "a mug" })),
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
    for tool in ["check", "classify", "score", "locate", "ask", "listModels"] {
        assert!(skill.contains(&format!("## {tool}")), "{tool}");
    }
}

/// A white 280 × 280 PNG, the smallest size the API takes.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAARgAAAEYCAAAAACi5bZQAAABXElEQVR42u3QAQ0AAAwCIPuX1gJP8EEEUk5RIEaMGDFixIgRI0aMGMSIESNGjBgxYsSIEYMYMWLEiBEjRowYMWIQI0aMGDFixIgRI0YMYsSIESNGjBgxYsSIEYMYMWLEiBEjRowYMWIQI0aMGDFixIgRI0YMYsSIESNGjBgxYsSIQYwYMWLEiBEjRowYMYgRI0aMGDFixIgRI0YMYsSIESNGjBgxYsSIQYwYMWLEiBEjRowYMYgRI0aMGDFixIgRIwYxYsSIESNGjBgxYsSIQYwYMWLEiBEjRowYMYgRI0aMGDFixIgRIwYxYsSIESNGjBgxYsQgRowYMWLEiBEjRowYxIgRI0aMGDFixIgRIwYxYsSIESNGjBgxYsQgRowYMWLEiBEjRowYxIgRI0aMGDFixIgRgxgxYsSIESNGjBgxYsQoECNGjBgxYsSIESNGDGLEiBEjRowYMWK+G5X/H6AJTpTJAAAAAElFTkSuQmCC";

fn png_asset() -> Value {
    json!({ "type": "image", "format": "png", "data_base64": PNG })
}

#[test]
fn pictures_go_as_assets_with_the_images_header() {
    let api_answer = answered(&json!({ "type": "noul", "noul": 0.9 }));
    let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
    // A data: URL with line breaks, as an agent may paste it.
    let pasted = format!("data:image/png;base64,{}\n{}", &PNG[..100], &PNG[100..]);
    let answer = call(
        "check",
        &json!({
            "state": { "door": "7c1e-door" },
            "question": { "ask": "Is there a person at `door`?", "like": "9a21-badge" },
            "images": { "7c1e-door": pasted, "9a21-badge": PNG },
            "longContext": true
        }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(
        transport.header(0, "TypeSafe-Danger-Zone-Images"),
        Some("true")
    );
    assert_eq!(
        transport.header(0, "TypeSafe-Danger-Zone-Long-Context"),
        Some("true")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "model": "jev-latest",
            "state": { "door": "7c1e-door" },
            "questions": { "answer": {
                "type": "noul",
                "instructions": { "ask": "Is there a person at `door`?", "like": "9a21-badge" }
            } },
            "assets": { "7c1e-door": png_asset(), "9a21-badge": png_asset() }
        })
    );
    assert_eq!(structured_of(&answer)["probability"], 0.9);
}

#[test]
fn without_pictures_or_long_context_no_danger_zone_header_is_sent() {
    let api_answer = answered(&json!({ "type": "noul", "noul": 0.9 }));
    let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
    call(
        "check",
        &json!({ "state": "x", "question": "q?", "images": {}, "longContext": false }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.header(0, "TypeSafe-Danger-Zone-Images"), None);
    assert_eq!(
        transport.header(0, "TypeSafe-Danger-Zone-Long-Context"),
        None
    );
    assert!(transport.body(0).get("assets").is_none());
}

#[test]
fn pictures_may_define_options_and_levels_and_jpeg_is_read_as_jpg() {
    let jpeg = mesher_connectors_kit::media::encode_base64(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 16]);
    let choice = answered(&json!({
        "type": "choice", "choice": "fist", "confidence": 0.8,
        "probabilities": { "thumbs_up": 0.1, "fist": 0.9 }
    }));
    let grade = answered(&json!({
        "type": "score", "score": 1.0, "confidence": 0.7,
        "probabilities": { "0": 0.1, "1": 0.9 }, "legend": { "0": "closed", "1": "e1-open" }
    }));
    let mut transport = FakeTransport::answering([(200, choice.as_str()), (200, grade.as_str())]);
    let options = json!({
        "thumbs_up": "b2-thumb",
        "fist": { "description": "A closed hand", "examples": ["b3-fist"] },
        "none": null
    });
    call(
        "classify",
        &json!({
            "state": "b1-cam", "options": options,
            "images": { "b1-cam": jpeg, "b2-thumb": PNG, "b3-fist": PNG }
        }),
        &mut transport,
    )
    .unwrap();
    let levels = json!(["closed", { "open": "e1-open" }]);
    call(
        "score",
        &json!({ "state": "b1-cam", "levels": levels, "images": { "b1-cam": PNG, "e1-open": PNG } }),
        &mut transport,
    )
    .unwrap();

    let sent = transport.body(0);
    assert_eq!(sent["questions"]["answer"]["criteria"], options);
    assert_eq!(sent["assets"]["b1-cam"]["format"], "jpg");
    assert_eq!(sent["assets"]["b1-cam"]["data_base64"], jpeg);
    assert_eq!(transport.body(1)["questions"]["answer"]["criteria"], levels);
}

#[test]
fn pictures_the_api_would_refuse_are_refused_before_sending() {
    let mut transport = FakeTransport::default();
    let gif = mesher_connectors_kit::media::encode_base64(b"GIF89a....");
    let mut huge = b"\x89PNG\r\n\x1a\n".to_vec();
    huge.resize(images::MAX_IMAGE_BYTES + 1, 0);
    let huge = mesher_connectors_kit::media::encode_base64(&huge);
    let long = "r".repeat(images::MAX_REFERENCE_BYTES + 1);
    let many: serde_json::Map<String, Value> = (0..65)
        .map(|n| (format!("{n:0>1024}"), json!(PNG)))
        .collect();
    let check =
        |state: Value, images: Value| json!({ "state": state, "question": "q?", "images": images });
    let cases = [
        (
            check(json!("x"), json!({ " ": PNG })),
            "images: a reference cannot be blank",
        ),
        (
            check(json!(long.clone()), json!({ long: PNG })),
            "images: a reference may have 1024 bytes",
        ),
        (
            check(json!("x"), Value::Object(many)),
            "images: references may have 65536 bytes together",
        ),
        (
            check(json!({ "ref": "nowhere", "n": 1 }), json!({ "ref": PNG })),
            "images.ref: write the reference in the state, a question or its criteria",
        ),
        (
            check(json!("p1"), json!({ "p1": "not base64!" })),
            "images.p1 is not base64: Invalid symbol 33, offset 9.",
        ),
        (
            check(json!(["p1"]), json!({ "p1": gif })),
            "images.p1: give a PNG or JPEG image",
        ),
        (
            check(json!("p1"), json!({ "p1": huge })),
            "images.p1: an image may have 16 MiB",
        ),
        (
            json!({ "state": "x", "questions": { "b": { "type": "box", "instructions": "a mug" } } }),
            "a box question needs a picture: give images",
        ),
    ];
    for (body, message) in cases {
        let tool = if body.get("questions").is_some() {
            "ask"
        } else {
            "check"
        };
        assert_eq!(call(tool, &body, &mut transport), invalid(message));
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn references_count_in_noul_criteria_and_box_instructions() {
    let api_answer = json!({
        "model": "jev-1.14.0",
        "answers": {
            "ok": { "type": "noul", "noul": 0.2 },
            "where": { "type": "box", "box": { "top": 0.1, "bottom": 0.5, "left": 0.2, "right": 0.6 }, "confidence": null }
        },
        "usage": { "input_tokens": 300, "output_tokens": 2 }
    })
    .to_string();
    let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
    let questions = json!({
        "ok": { "type": "noul", "instructions": "Assembled right?",
                "criteria": { "true": { "examples": ["c1-good"] } } },
        "where": { "type": "box", "instructions": "the part like c2-part" }
    });
    let answer = call(
        "ask",
        &json!({
            "state": "c0-photo", "questions": questions,
            "images": { "c0-photo": PNG, "c1-good": PNG, "c2-part": PNG }
        }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(transport.body(0)["questions"], questions);
    assert_eq!(
        transport.header(0, "TypeSafe-Danger-Zone-Images"),
        Some("true")
    );
    assert_eq!(
        structured_of(&answer)["answers"]["where"],
        json!({ "type": "box", "box": { "top": 0.1, "bottom": 0.5, "left": 0.2, "right": 0.6 }, "confidence": null })
    );
}

fn located(confidence: &Value) -> String {
    json!({
        "model": "jev-1.14.0",
        "answers": {
            "box": { "type": "box", "box": { "top": 0.25, "bottom": 0.82, "left": 0.44, "right": 0.84 }, "confidence": confidence },
            "present": { "type": "noul", "noul": 0.97 }
        },
        "usage": { "input_tokens": 290, "output_tokens": 2 }
    })
    .to_string()
}

#[test]
fn locate_boxes_the_target_and_asks_whether_it_is_there() {
    let first = located(&json!(0.92));
    let second = located(&Value::Null);
    let mut transport = FakeTransport::answering([(200, first.as_str()), (200, second.as_str())]);
    let answer = call(
        "locate",
        &json!({ "image": PNG, "target": "the coffee mug" }),
        &mut transport,
    )
    .unwrap();
    let with_picture = call(
        "locate",
        &json!({
            "image": PNG, "target": "the person who matches f1-badge",
            "images": { "f1-badge": PNG }, "model": "jev-1.14.0"
        }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(
        transport.header(0, "TypeSafe-Danger-Zone-Images"),
        Some("true")
    );
    let reference = "e0c5a7f2-mesher-locate-image";
    assert_eq!(
        transport.body(0),
        json!({
            "model": "jev-latest",
            "state": reference,
            "questions": {
                "box": { "type": "box", "instructions": "the coffee mug" },
                "present": { "type": "noul", "instructions": {
                    "question": "Is this in the image?", "target": "the coffee mug"
                } }
            },
            "assets": { reference: png_asset() }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "box": { "top": 0.25, "bottom": 0.82, "left": 0.44, "right": 0.84 },
            "confidence": 0.92, "present": 0.97, "model": "jev-1.14.0",
            "usage": { "inputTokens": 290, "outputTokens": 2 }
        })
    );
    let sent = transport.body(1);
    assert_eq!(sent["model"], "jev-1.14.0");
    assert_eq!(
        sent["assets"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["f1-badge", reference]
    );
    assert_eq!(structured_of(&with_picture)["confidence"], Value::Null);
}

#[test]
fn an_unreadable_answer_is_an_upstream_failure() {
    let wrong = answered(&json!({ "type": "noul", "noul": "high" }));
    let mut transport = FakeTransport::answering([(200, wrong.as_str())]);
    let answer = call(
        "check",
        &json!({ "state": "x", "question": "q?" }),
        &mut transport,
    );
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.starts_with("TypeSafe sent an answer that could not be read")),
        "{answer:?}"
    );
    let no_box = json!({ "model": "jev-1.14.0", "answers": {} }).to_string();
    let mut no_present: Value = serde_json::from_str(&located(&json!(0.5))).unwrap();
    no_present["answers"]
        .as_object_mut()
        .unwrap()
        .remove("present");
    for api_answer in [no_box, no_present.to_string()] {
        let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
        assert_eq!(
            call(
                "locate",
                &json!({ "image": PNG, "target": "a mug" }),
                &mut transport
            ),
            Err(ConnectorError::Upstream(
                "TypeSafe sent no answer to the question".into()
            )),
            "{api_answer}"
        );
    }
}

#[test]
fn one_picture_goes_under_the_image_reference_alongside_images() {
    let api_answer = answered(&json!({ "type": "noul", "noul": 0.8 }));
    let mut transport = FakeTransport::answering([(200, api_answer.as_str())]);
    call(
        "check",
        &json!({
            "state": { "dog": "{{image}}" },
            "question": "Is the dog in `dog` the one in d1-poster?",
            "image": PNG,
            "images": { "d1-poster": PNG }
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0)["assets"],
        json!({ "d1-poster": png_asset(), "{{image}}": png_asset() })
    );
    assert_eq!(
        transport.header(0, "TypeSafe-Danger-Zone-Images"),
        Some("true")
    );
}

#[test]
fn every_question_tool_takes_image_and_refuses_it_twice_or_unused() {
    let bodies = [
        ("check", json!({ "state": "{{image}}", "question": "Dog?" })),
        (
            "classify",
            json!({ "state": "{{image}}", "options": ["dog", "cat"] }),
        ),
        (
            "score",
            json!({ "state": "{{image}}", "levels": ["calm", "wild"] }),
        ),
        (
            "ask",
            json!({ "state": "{{image}}", "questions": { "b": { "type": "box", "instructions": "the dog" } } }),
        ),
    ];
    let answers = [
        answered(&json!({ "type": "noul", "noul": 0.9 })),
        answered(
            &json!({ "type": "choice", "choice": "dog", "confidence": 0.9, "probabilities": { "dog": 0.95, "cat": 0.05 } }),
        ),
        answered(
            &json!({ "type": "score", "score": 0.2, "confidence": 0.8, "probabilities": { "0": 0.8, "1": 0.2 }, "legend": { "0": "calm", "1": "wild" } }),
        ),
        answered(
            &json!({ "type": "box", "box": { "top": 0.1, "bottom": 0.9, "left": 0.1, "right": 0.9 }, "confidence": 0.7 }),
        ),
    ];
    let mut transport = FakeTransport::answering(answers.iter().map(|a| (200, a.as_str())));
    for (n, (tool, body)) in bodies.iter().enumerate() {
        let mut with_image = body.clone();
        with_image["image"] = json!(PNG);
        call(tool, &with_image, &mut transport).unwrap();
        assert_eq!(
            transport.body(n)["assets"],
            json!({ "{{image}}": png_asset() }),
            "{tool}"
        );

        let mut twice = with_image.clone();
        twice["images"] = json!({ "{{image}}": PNG });
        assert_eq!(
            call(tool, &twice, &mut transport),
            invalid("images.{{image}}: {{image}} is image's reference; give the picture once"),
            "{tool}"
        );

        let mut unused = with_image;
        unused["state"] = json!("no picture here");
        assert_eq!(
            call(tool, &unused, &mut transport),
            invalid(
                "images.{{image}}: write the reference in the state, a question or its criteria"
            ),
            "{tool}"
        );
    }
    assert_eq!(transport.sent.len(), 4, "refusals send nothing");
}

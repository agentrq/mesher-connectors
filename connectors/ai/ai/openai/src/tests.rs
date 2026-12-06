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

/// Runs `tool` with `body` against `answers`, with no inputs set.
fn call(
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

fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

const MODELS: &str = r#"{"object":"list","data":[
    {"id":"gpt-4o","created":3,"owned_by":"system"},
    {"id":"gpt-5","created":1,"owned_by":"system"},
    {"id":"gpt-5.2","created":2,"owned_by":"system"},
    {"id":"gpt-10-mini","created":4,"owned_by":"system"},
    {"id":"text-embedding-3-small","created":5,"owned_by":"system"}]}"#;

const RESPONSE: &str = r#"{"id":"resp_1","object":"response","model":"gpt-5.2-2026","status":"completed",
    "output":[{"type":"reasoning","summary":[]},
              {"type":"message","role":"assistant","content":[
                  {"type":"output_text","text":"{\"city\":","annotations":[]},
                  {"type":"output_audio","data":"..."},
                  {"type":"output_text","text":"\"Lisbon\"}"}]}],
    "usage":{"input_tokens":41,"output_tokens":12,"total_tokens":53,"output_tokens_details":{"reasoning_tokens":4}}}"#;

#[test]
fn create_response_picks_the_newest_gpt_model_and_returns_the_text() {
    let mut transport = FakeTransport::answering([(200, MODELS), (200, RESPONSE)]);
    let answer = call("createResponse", &json!({ "prompt": "Hi" }), &mut transport).unwrap();

    assert_eq!(transport.sent[0].url, "https://api.openai.com/v1/models");
    assert_eq!(transport.sent[1].method, Method::Post);
    assert_eq!(transport.sent[1].url, "https://api.openai.com/v1/responses");
    assert_eq!(
        transport.body(1),
        json!({ "model": "gpt-5.2", "input": "Hi", "store": false })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "id": "resp_1", "model": "gpt-5.2-2026", "status": "completed",
            "text": "{\"city\":\"Lisbon\"}",
            "usage": { "inputTokens": 41, "outputTokens": 12, "reasoningTokens": 4, "totalTokens": 53 }
        })
    );
}

#[test]
fn create_response_sends_every_option_and_parses_json() {
    let settings = FakeSettings::new([
        ("default_model", "gpt-5-mini"),
        ("organization", "org-1\r\n"),
        ("project", "proj_1"),
        ("base_url", "https://proxy.test/v1/"),
    ]);
    let mut transport = FakeTransport::answering([(200, RESPONSE)]);
    let body = json!({
        "input": [{ "role": "user", "content": "Where?" }],
        "instructions": "Be terse.",
        "maxOutputTokens": 256,
        "temperature": 0.2,
        "reasoningEffort": "low",
        "jsonSchema": { "name": "place", "schema": { "type": "object" } }
    });
    let answer = finish(run(
        &request("createResponse", &body),
        &mut transport,
        &settings,
    ))
    .unwrap();

    assert_eq!(transport.sent[0].url, "https://proxy.test/v1/responses");
    assert_eq!(transport.header(0, "openai-organization"), Some("org-1"));
    assert_eq!(transport.header(0, "openai-project"), Some("proj_1"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert_eq!(
        transport.body(0),
        json!({
            "model": "gpt-5-mini",
            "input": [{ "role": "user", "content": "Where?" }],
            "instructions": "Be terse.",
            "max_output_tokens": 256,
            "temperature": 0.2,
            "reasoning": { "effort": "low" },
            "text": { "format": { "type": "json_schema", "name": "place", "schema": { "type": "object" }, "strict": true } },
            "store": false
        })
    );
    assert_eq!(structured_of(&answer)["json"], json!({ "city": "Lisbon" }));
}

#[test]
fn create_response_reports_refusals_cuts_and_unparsable_json() {
    let body = r#"{"id":"r","model":"m","status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},
        "output":[{"type":"message","content":[{"type":"refusal","refusal":"I can't "},{"type":"refusal","refusal":"help."},{"type":"output_text","text":"{\"a\":"}]}]}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let input = json!({ "prompt": "x", "model": "gpt-5", "jsonSchema": { "name": "a", "schema": {}, "strict": false } });
    let answer = structured_of(&call("createResponse", &input, &mut transport).unwrap());

    assert_eq!(transport.body(0)["text"]["format"]["strict"], json!(false));
    assert_eq!(
        answer,
        json!({
            "id": "r", "model": "m", "status": "incomplete", "text": "{\"a\":",
            "refusal": "I can't help.", "incompleteReason": "max_output_tokens",
            "usage": { "inputTokens": 0, "outputTokens": 0, "reasoningTokens": 0, "totalTokens": 0 }
        })
    );
}

#[test]
fn create_response_needs_exactly_one_of_prompt_and_input() {
    let mut transport = FakeTransport::default();
    for body in [json!({}), json!({ "prompt": "a", "input": [{}] })] {
        assert_eq!(
            call("createResponse", &body, &mut transport),
            Err(ConnectorError::InvalidInput(
                "give either prompt or input".into()
            ))
        );
    }
    let unknown = call(
        "createResponse",
        &json!({ "prompt": "a", "stream": true }),
        &mut transport,
    );
    assert!(
        matches!(unknown, Err(ConnectorError::InvalidInput(_))),
        "{unknown:?}"
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn create_response_without_a_gpt_model_asks_for_one() {
    let mut transport = FakeTransport::answering([(200, r#"{"data":[{"id":"o3"}]}"#)]);
    let answer = call("createResponse", &json!({ "prompt": "a" }), &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::InvalidInput(m)) if m.contains("listModels")),
        "{answer:?}"
    );
}

#[test]
fn a_refusal_becomes_a_tool_error() {
    let mut transport =
        FakeTransport::answering([(401, r#"{"error":{"message":"Incorrect API key provided"}}"#)]);
    let answer = call(
        "createResponse",
        &json!({ "prompt": "a", "model": "gpt-5" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        Ok(ToolResponse::error(
            "OpenAI answered 401: Incorrect API key provided"
        ))
    );
}

#[test]
fn gpt_versions_parse_only_plain_ids() {
    assert_eq!(tools::gpt_version("gpt-5"), Some((5, 0)));
    assert_eq!(tools::gpt_version("gpt-5.2"), Some((5, 2)));
    for other in [
        "gpt-4o",
        "gpt-5.",
        "gpt-.1",
        "gpt-5-mini",
        "o3",
        "gpt-99999999999",
    ] {
        assert_eq!(tools::gpt_version(other), None, "{other}");
    }
}

#[test]
fn create_embeddings_returns_vectors_in_input_order() {
    let body = r#"{"data":[{"index":1,"embedding":[0.3]},{"index":0,"embedding":[0.1,0.2]}],
        "model":"text-embedding-3-small","usage":{"prompt_tokens":9,"total_tokens":9}}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let input = json!({ "input": ["a", "b"], "dimensions": 2 });
    let answer = call("createEmbeddings", &input, &mut transport).unwrap();

    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/embeddings"
    );
    assert_eq!(
        transport.body(0),
        json!({ "input": ["a", "b"], "model": "text-embedding-3-small", "dimensions": 2, "encoding_format": "float" })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "text-embedding-3-small", "embeddings": [[0.1, 0.2], [0.3]], "usage": { "inputTokens": 9 } })
    );
}

#[test]
fn create_embeddings_takes_one_text_and_another_model() {
    let mut transport = FakeTransport::answering([(200, r#"{"data":[],"model":"m"}"#)]);
    let answer = call(
        "createEmbeddings",
        &json!({ "input": "a", "model": "m" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0),
        json!({ "input": "a", "model": "m", "encoding_format": "float" })
    );
    assert_eq!(structured_of(&answer)["usage"], json!({ "inputTokens": 0 }));
}

#[test]
fn moderate_keeps_only_the_flagged_categories() {
    let body = r#"{"model":"omni-moderation-2024-09-26","results":[
        {"flagged":true,"categories":{"violence":true,"hate":false,"self-harm/intent":null},
         "category_scores":{"violence":0.71,"hate":0.01}},
        {"flagged":false}]}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let answer = call("moderate", &json!({ "input": ["a", "b"] }), &mut transport).unwrap();

    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/moderations"
    );
    assert_eq!(
        transport.body(0),
        json!({ "input": ["a", "b"], "model": "omni-moderation-latest" })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "omni-moderation-2024-09-26",
            "flagged": true,
            "results": [
                { "flagged": true, "categories": ["violence"], "scores": { "violence": 0.71 } },
                { "flagged": false, "categories": [], "scores": {} }
            ]
        })
    );
}

#[test]
fn moderate_with_nothing_flagged() {
    let mut transport =
        FakeTransport::answering([(200, r#"{"model":"m","results":[{"flagged":false}]}"#)]);
    let answer = call(
        "moderate",
        &json!({ "input": "a", "model": "m" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.body(0)["model"], "m");
    assert_eq!(structured_of(&answer)["flagged"], false);
}

#[test]
fn list_models_sorts_newest_first_and_filters() {
    let mut transport = FakeTransport::answering([(200, MODELS), (200, MODELS)]);
    let all = structured_of(&call("listModels", &json!({}), &mut transport).unwrap());
    let ids: Vec<&str> = all["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "text-embedding-3-small",
            "gpt-10-mini",
            "gpt-4o",
            "gpt-5.2",
            "gpt-5"
        ]
    );
    assert_eq!(
        all["models"][0],
        json!({ "id": "text-embedding-3-small", "created": 5, "ownedBy": "system" })
    );

    let gpt = structured_of(
        &call(
            "listModels",
            &json!({ "contains": "GPT-5" }),
            &mut transport,
        )
        .unwrap(),
    );
    assert_eq!(gpt["models"].as_array().unwrap().len(), 2);
}

#[test]
fn list_models_breaks_ties_by_id() {
    let body = r#"{"data":[{"id":"b","created":1},{"id":"a","created":1}]}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let answer = structured_of(&call("listModels", &json!({}), &mut transport).unwrap());
    assert_eq!(answer["models"][0]["id"], "a");
}

#[test]
fn bad_input_is_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    for tool in ["createEmbeddings", "moderate", "listModels"] {
        let answer = call(tool, &json!({ "unknown": 1 }), &mut transport);
        assert!(
            matches!(answer, Err(ConnectorError::InvalidInput(_))),
            "{tool}: {answer:?}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn every_tool_reports_the_api_refusing() {
    let refused = r#"{"error":{"message":"Rate limit reached"}}"#;
    let error = Ok(ToolResponse::error(
        "OpenAI answered 429: Rate limit reached",
    ));
    for (tool, body) in [
        ("createResponse", json!({ "prompt": "a" })),
        ("createEmbeddings", json!({ "input": "a" })),
        ("moderate", json!({ "input": "a" })),
        ("listModels", json!({})),
    ] {
        let mut transport = FakeTransport::answering([(429, refused)]);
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
    let sent = OpenAi::call_tool(request("listModels", &json!({})));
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
        "https://api.openai.com"
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://openai/openai-models/SKILL.md"));
    assert_eq!(
        manifest["tools"].as_array().unwrap().len(),
        20,
        "one per Tool"
    );
    for field in ["image", "file"] {
        let schema = &manifest["tools"][0]["inputSchema"]["properties"][field];
        assert_eq!(
            schema["contentEncoding"], "base64",
            "{field}: the CLI's -f fills it"
        );
    }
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
        assert!(
            tool["annotations"]["openWorldHint"].as_bool().unwrap(),
            "{name}"
        );
    }
    let skill = OpenAi::skills()
        .read("skill://openai-models/SKILL.md")
        .expect("the skill");
    assert!(skill.contains("createResponse"), "{skill}");
    assert!(OpenAi::skills().list().contains("openai-models"));
}

/// The content blocks of `answer`.
fn blocks_of(answer: &ToolResponse) -> Vec<Value> {
    serde_json::from_str(&answer.content).unwrap()
}

/// The body of the `n`th request `transport` sent, as text.
fn text_body(transport: &FakeTransport, n: usize) -> String {
    String::from_utf8_lossy(&transport.sent[n].body).into_owned()
}

mod actions;
mod media;
mod text;

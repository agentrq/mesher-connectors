// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use super::*;

mod content;
mod generate;
mod image;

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
    call_with(tool, body, transport, &FakeSettings::default())
}

pub(crate) fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings))
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The content blocks after the structured text block.
pub(crate) fn blocks_of(answer: &ToolResponse) -> Vec<Value> {
    let content: Vec<Value> = serde_json::from_str(&answer.content).unwrap();
    content.into_iter().skip(1).collect()
}

pub(crate) fn invalid_input(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("expected invalid input, got {other:?}"),
    }
}

pub(crate) const URL: &str =
    "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-3.8-flash";

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = GoogleVertexKey::call_tool(request("countTokens", &json!({ "prompt": "Hi" })));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn the_inputs_set_the_default_models() {
    let settings = FakeSettings::new([
        ("default_model", " gemini-4-argon "),
        ("image_model", ""),
        ("base_url", "https://aiplatform.us.rep.googleapis.com/"),
    ]);
    let api = Api::new(&settings);
    assert_eq!(api.base, "https://aiplatform.us.rep.googleapis.com");
    assert_eq!(api.text_model, "gemini-4-argon");
    assert_eq!(api.image_model, DEFAULT_IMAGE_MODEL);
}

#[test]
fn models_are_ids_or_publisher_names() {
    let google = Model::pick(None, "gemini-3.8-flash").unwrap();
    assert_eq!(
        google,
        Model {
            id: "gemini-3.8-flash".into(),
            path: "publishers/google/models/gemini-3.8-flash".into(),
        }
    );
    let named = Model::pick(
        Some("publishers/google/models/gemini-2.5-flash@001".into()),
        "x",
    )
    .unwrap();
    assert_eq!(named.id, "gemini-2.5-flash@001");
    assert_eq!(named.path, "publishers/google/models/gemini-2.5-flash@001");

    for bad in [
        "publishers/google",
        "gemini 3",
        "",
        "publishers//models/x",
        "../x/y",
    ] {
        let refused = Model::pick(Some(bad.into()), "x");
        assert!(
            matches!(&refused, Err(Failure::Connector(ConnectorError::InvalidInput(m))) if m.starts_with("model ")),
            "{bad}: {refused:?}"
        );
    }
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!(["https://aiplatform.googleapis.com"])
    );
    let base = manifest["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|input| input["name"] == "base_url")
        .unwrap();
    assert_eq!(base["default"], DEFAULT_BASE_URL);
    assert_eq!(
        manifest["auth"]["schemes"],
        json!([{ "type": "header", "name": "x-goog-api-key" }])
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://google-vertex-key/vertex-gemini/SKILL.md"));
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 3);
    for tool in tools {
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
        assert_eq!(
            tool["annotations"].as_object().map(serde_json::Map::len),
            Some(4),
            "{name} has every annotation"
        );
    }
    let skill = GoogleVertexKey::skills()
        .read("skill://vertex-gemini/SKILL.md")
        .expect("the skill");
    for tool in ["generateContent", "countTokens", "generateImage"] {
        assert!(skill.contains(tool), "the skill shows {tool}");
    }
}

#[test]
fn every_tool_refuses_unknown_fields_and_bad_models() {
    for tool in ["generateContent", "countTokens", "generateImage"] {
        let unknown = call(
            tool,
            &json!({ "prompt": "x", "nope": 1 }),
            &mut FakeTransport::default(),
        );
        assert!(
            matches!(&unknown, Err(ConnectorError::InvalidInput(m)) if m.contains("nope")),
            "{tool}: {unknown:?}"
        );
        let model = invalid_input(call(
            tool,
            &json!({ "prompt": "x", "model": "bad model" }),
            &mut FakeTransport::default(),
        ));
        assert!(model.starts_with("model bad model"), "{tool}: {model}");
    }
}

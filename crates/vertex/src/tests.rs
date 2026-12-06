// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_connectors_kit::{Failure, Transport, finish};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde_json::{Value, json};

use super::*;

mod content;
mod generate;
mod image;

/// The tools, as `google-vertex-key` serves them: on the project-less
/// paths of the global endpoint.
fn run(tool: &str, body: &Value, transport: &mut impl Transport) -> Result<ToolResponse, Failure> {
    let api = Api {
        base: "https://aiplatform.googleapis.com".into(),
        parent: String::new(),
        text_model: DEFAULT_MODEL.into(),
        image_model: DEFAULT_IMAGE_MODEL.into(),
    };
    match tool {
        "generateContent" => crate::generate::generate_content(&api, transport, input(body)?),
        "countTokens" => crate::generate::count_tokens(&api, transport, input(body)?),
        _ => crate::image::generate_image(&api, transport, input(body)?),
    }
}

fn input<T: serde::de::DeserializeOwned>(body: &Value) -> Result<T, Failure> {
    serde_json::from_value(body.clone()).map_err(|err| invalid(err.to_string()))
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(tool, body, transport))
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
fn models_are_ids_or_publisher_names() {
    let google = Model::pick(None, "gemini-3.8-flash").unwrap();
    assert_eq!(
        google,
        Model {
            id: "gemini-3.8-flash".into(),
            publisher: "google".into(),
            path: "publishers/google/models/gemini-3.8-flash".into(),
        }
    );
    let named = Model::pick(
        Some("publishers/anthropic/models/claude-opus-5-5".into()),
        "x",
    )
    .unwrap();
    assert_eq!(named.id, "claude-opus-5-5");
    assert_eq!(named.publisher, "anthropic");
    assert_eq!(named.path, "publishers/anthropic/models/claude-opus-5-5");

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
fn urls_go_under_the_parent() {
    let api = Api {
        base: "https://us-central1-aiplatform.googleapis.com".into(),
        parent: "projects/p/locations/us-central1/".into(),
        text_model: DEFAULT_MODEL.into(),
        image_model: DEFAULT_IMAGE_MODEL.into(),
    };
    let model = Model::pick(None, DEFAULT_MODEL).unwrap();
    let request = api.post(&model, "generateContent", &json!({}));
    assert_eq!(
        request.url,
        "https://us-central1-aiplatform.googleapis.com/v1/projects/p/locations/us-central1/publishers/google/models/gemini-3.8-flash:generateContent"
    );
    assert_eq!(
        api.url("v1beta1", "x"),
        "https://us-central1-aiplatform.googleapis.com/v1beta1/projects/p/locations/us-central1/x"
    );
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

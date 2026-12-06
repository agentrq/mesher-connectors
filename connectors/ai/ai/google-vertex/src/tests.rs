// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use super::*;

mod admin;
mod chat;
mod claude;
mod count;
mod embed;
mod imagen;
mod speak;
mod video;

/// The project-and-location prefix of a `global` call, in v1.
pub(crate) const G: &str = "https://aiplatform.googleapis.com/v1/projects/p/locations/global/";

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

pub(crate) fn settings() -> FakeSettings {
    FakeSettings::new([("project", "p")])
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &settings())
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

/// The text of a tool error.
pub(crate) fn tool_error(answer: &ToolResponse) -> String {
    assert!(answer.is_error, "expected a tool error: {answer:?}");
    let content: Vec<Value> = serde_json::from_str(&answer.content).unwrap();
    content[0]["text"].as_str().unwrap().to_owned()
}

pub(crate) fn invalid_input(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("expected invalid input, got {other:?}"),
    }
}

const TOOLS: [&str; 15] = [
    "generateContent",
    "countTokens",
    "embed",
    "generateImage",
    "editImage",
    "upscaleImage",
    "speak",
    "generateVideo",
    "getVideo",
    "chatCompletions",
    "createClaudeMessage",
    "models",
    "batches",
    "caches",
    "tunings",
];

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = GoogleVertex::call_tool(request("countTokens", &json!({ "prompt": "Hi" })));
    assert!(sent.is_err(), "{sent:?}");
}

#[test]
fn every_tool_refuses_unknown_fields() {
    for tool in TOOLS {
        let unknown = call(tool, &json!({ "nope": 1 }), &mut FakeTransport::default());
        assert!(
            matches!(&unknown, Err(ConnectorError::InvalidInput(m)) if m.starts_with("body: ")),
            "{tool}: {unknown:?}"
        );
    }
}

#[test]
fn a_project_is_required_and_checked() {
    let none = invalid_input(call_with(
        "countTokens",
        &json!({ "prompt": "Hi" }),
        &mut FakeTransport::default(),
        &FakeSettings::default(),
    ));
    assert!(none.starts_with("set the project input"), "{none}");
    let bad = invalid_input(call_with(
        "countTokens",
        &json!({ "prompt": "Hi" }),
        &mut FakeTransport::default(),
        &FakeSettings::new([("project", "../My Project")]),
    ));
    assert!(bad.starts_with("project ../My Project"), "{bad}");
}

#[test]
fn locations_pick_their_host() {
    for (location, prefix) in [
        (
            None,
            "https://aiplatform.googleapis.com/v1/projects/p/locations/global/",
        ),
        (
            Some("us"),
            "https://aiplatform.us.rep.googleapis.com/v1/projects/p/locations/us/",
        ),
        (
            Some("eu"),
            "https://aiplatform.eu.rep.googleapis.com/v1/projects/p/locations/eu/",
        ),
        (
            Some(" europe-west4 "),
            "https://europe-west4-aiplatform.googleapis.com/v1/projects/p/locations/europe-west4/",
        ),
        (
            Some(""),
            "https://aiplatform.googleapis.com/v1/projects/p/locations/global/",
        ),
    ] {
        let mut transport = FakeTransport::answering([(200, "{}")]);
        let mut body = json!({ "prompt": "Hi" });
        if let Some(location) = location {
            body["location"] = json!(location);
        }
        call("countTokens", &body, &mut transport).unwrap();
        assert_eq!(
            transport.sent[0].url,
            format!("{prefix}publishers/google/models/gemini-3.8-flash:countTokens"),
            "{location:?}"
        );
    }
    let null = json!({ "prompt": "Hi", "location": null });
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call("countTokens", &null, &mut transport).unwrap();
    assert!(transport.sent[0].url.starts_with(G));
}

#[test]
fn the_location_input_is_the_default_and_bad_ones_are_refused() {
    let settings = FakeSettings::new([("project", "p"), ("location", "us-central1")]);
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call_with(
        "countTokens",
        &json!({ "prompt": "Hi" }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert!(transport.sent[0].url.starts_with(
        "https://us-central1-aiplatform.googleapis.com/v1/projects/p/locations/us-central1/"
    ));
    let bad = invalid_input(call(
        "countTokens",
        &json!({ "prompt": "Hi", "location": "mars-north1" }),
        &mut FakeTransport::default(),
    ));
    assert!(
        bad.starts_with("location mars-north1: use global, us, eu"),
        "{bad}"
    );
    let typed = invalid_input(call(
        "countTokens",
        &json!({ "prompt": "Hi", "location": 7 }),
        &mut FakeTransport::default(),
    ));
    assert!(typed.starts_with("location must be a string"), "{typed}");
}

#[test]
fn a_custom_base_url_serves_every_location() {
    let settings = FakeSettings::new([
        ("project", "p"),
        ("base_url", "https://vertex.example.com/"),
    ]);
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call_with(
        "countTokens",
        &json!({ "prompt": "Hi", "location": "us-east5" }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://vertex.example.com/v1/projects/p/locations/us-east5/publishers/google/models/gemini-3.8-flash:countTokens"
    );
    let bad = invalid_input(call_with(
        "countTokens",
        &json!({ "prompt": "Hi", "location": "moon" }),
        &mut FakeTransport::default(),
        &settings,
    ));
    assert!(bad.starts_with("location moon"), "{bad}");
}

#[test]
fn the_inputs_set_the_default_models() {
    let settings = FakeSettings::new([
        ("project", "p"),
        ("default_model", "gemini-4-argon"),
        ("image_model", "gemini-4-image"),
        ("claude_model", "claude-sonnet-5-5"),
    ]);
    let at = Vertex::new(&settings, None).unwrap();
    assert_eq!(at.api.text_model, "gemini-4-argon");
    assert_eq!(at.api.image_model, "gemini-4-image");
    assert_eq!(at.claude_model, "claude-sonnet-5-5");
    assert_eq!(at.project, "p");
    assert_eq!(at.location, "global");
    let at = Vertex::new(&self::settings(), None).unwrap();
    assert_eq!(at.claude_model, crate::claude::DEFAULT_CLAUDE_MODEL);
}

#[test]
fn resource_names_are_ids_or_full_names() {
    let at = Vertex::new(&settings(), Some("us-central1".into())).unwrap();
    assert_eq!(
        at.resource("tuningJobs", "123").unwrap(),
        "projects/p/locations/us-central1/tuningJobs/123"
    );
    assert_eq!(
        at.resource("tuningJobs", " projects/q/locations/eu/tuningJobs/9 ")
            .unwrap(),
        "projects/q/locations/eu/tuningJobs/9"
    );
    for bad in ["a/b", "..", "projects/../x", "", "x y"] {
        assert!(at.resource("tuningJobs", bad).is_err(), "{bad}");
    }
    assert!(is_segment("example.com:proj"));
}

#[test]
fn partner_models_take_their_publisher() {
    let claude = partner_model(None, "claude-opus-5-5", "anthropic").unwrap();
    assert_eq!(claude.path, "publishers/anthropic/models/claude-opus-5-5");
    let full = partner_model(
        Some("publishers/anthropic/models/claude-haiku-5-5".into()),
        "x",
        "meta",
    )
    .unwrap();
    assert_eq!(full.publisher, "anthropic");
    assert!(partner_model(Some("bad model".into()), "x", "anthropic").is_err());
    assert!(is_claude(
        &Model::pick(Some("claude-opus-5-5".into()), "x").unwrap()
    ));
    assert!(!is_claude(&Model::pick(None, "gemini-3.8-flash").unwrap()));
}

#[test]
fn generate_content_runs_in_the_project() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"candidates":[{"content":{"parts":[{"text":"Hi"}]},"finishReason":"STOP"}]}"#,
    )]);
    let answer = call(
        "generateContent",
        &json!({ "prompt": "Hi", "location": "eu" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://aiplatform.eu.rep.googleapis.com/v1/projects/p/locations/eu/publishers/google/models/gemini-3.8-flash:generateContent"
    );
    assert_eq!(structured_of(&answer)["text"], "Hi");
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["name"], "google-vertex");
    let scheme = &manifest["auth"]["schemes"][0];
    assert_eq!(scheme["type"], "oauth2");
    assert_eq!(scheme["pkce"], true);
    assert_eq!(scheme["extraAuthParams"]["access_type"], "offline");
    let scopes: Vec<&str> = scheme["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|scope| scope.as_str().or_else(|| scope["name"].as_str()).unwrap())
        .collect();
    assert_eq!(scopes, [SCOPE]);

    let allow: Vec<&str> = manifest["permissions"]["http"]["allow"]
        .as_array()
        .unwrap()
        .iter()
        .map(|origin| origin.as_str().unwrap())
        .collect();
    let mut hosts = vec![
        GLOBAL_BASE_URL.to_owned(),
        host("us").unwrap(),
        host("eu").unwrap(),
    ];
    hosts.extend(REGIONS.iter().map(|region| host(region).unwrap()));
    assert_eq!(allow, hosts);

    let input = |name: &str| {
        manifest["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|input| input["name"] == name)
            .cloned()
            .unwrap()
    };
    assert_eq!(input("base_url")["default"], GLOBAL_BASE_URL);
    assert_eq!(input("location")["default"], DEFAULT_LOCATION);
    assert_eq!(input("project")["required"], true);

    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://google-vertex/vertex-ai/SKILL.md"));
    let tools = manifest["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, TOOLS);
    let skill = GoogleVertex::skills()
        .read("skill://vertex-ai/SKILL.md")
        .expect("the skill");
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(skill.contains(name), "the skill shows {name}");
        assert!(
            tool["inputSchema"]["properties"]["location"].is_object(),
            "{name} takes a location"
        );
        assert!(
            tool["inputSchema"]["examples"].is_array(),
            "{name} has examples"
        );
        assert!(
            tool["outputSchema"]["examples"].is_array(),
            "{name} has an output example"
        );
        assert_eq!(
            tool["annotations"].as_object().map(Map::len),
            Some(4),
            "{name} has every annotation"
        );
    }
}

#[test]
fn the_body_must_be_an_object() {
    let answer = finish(run(
        &ToolRequest {
            tool: "embed".into(),
            body: "[]".into(),
            ..ToolRequest::default()
        },
        &mut FakeTransport::default(),
        &settings(),
    ));
    assert!(matches!(answer, Err(ConnectorError::InvalidInput(m)) if m.starts_with("body: ")));
}

/// Every call a tool makes quotes the API's refusal as a tool error;
/// `ok` answers come first, for the calls before the refused one.
#[test]
fn every_call_quotes_a_refusal() {
    let operation = "projects/p/locations/us-central1/publishers/google/models/veo/operations/o";
    let cases = [
        ("countTokens", json!({ "prompt": "Hi" }), 0),
        (
            "countTokens",
            json!({ "prompt": "Hi", "model": "claude-opus-5-5" }),
            0,
        ),
        ("embed", json!({ "text": "a" }), 0),
        ("embed", json!({ "texts": ["a", "b"] }), 0),
        ("embed", json!({ "file": { "uri": "gs://b/a.png" } }), 0),
        (
            "generateImage",
            json!({ "prompt": "x", "model": "imagen-4.0-generate-001" }),
            0,
        ),
        ("speak", json!({ "text": "Hi" }), 0),
        ("generateVideo", json!({ "prompt": "x" }), 0),
        ("getVideo", json!({ "operation": operation }), 0),
        ("chatCompletions", json!({ "prompt": "Hi" }), 0),
        ("createClaudeMessage", json!({ "prompt": "Hi" }), 0),
        ("models", json!({ "action": "list" }), 0),
        ("models", json!({ "action": "list", "source": "tuned" }), 0),
        (
            "models",
            json!({ "action": "get", "name": "gemini-3.8-flash" }),
            0,
        ),
        ("batches", json!({ "action": "list" }), 0),
        (
            "batches",
            json!({ "action": "create", "model": "m", "input": "gs://a", "output": "gs://b" }),
            0,
        ),
        ("batches", json!({ "action": "get", "name": "1" }), 0),
        ("batches", json!({ "action": "cancel", "name": "1" }), 0),
        ("batches", json!({ "action": "delete", "name": "1" }), 0),
        ("caches", json!({ "action": "list" }), 0),
        ("caches", json!({ "action": "create", "prompt": "x" }), 0),
        ("caches", json!({ "action": "get", "name": "c" }), 0),
        (
            "caches",
            json!({ "action": "update", "name": "c", "ttl": "1s" }),
            0,
        ),
        ("caches", json!({ "action": "delete", "name": "c" }), 0),
        (
            "tunings",
            json!({ "action": "list", "location": "us-central1" }),
            0,
        ),
        (
            "tunings",
            json!({ "action": "create", "location": "us-central1", "baseModel": "m", "trainingDataset": "gs://t" }),
            0,
        ),
        (
            "tunings",
            json!({ "action": "get", "location": "us-central1", "name": "9" }),
            0,
        ),
        (
            "tunings",
            json!({ "action": "cancel", "location": "us-central1", "name": "9" }),
            0,
        ),
    ];
    for (tool, body, ok) in cases {
        let mut answers = vec![(200, "{}"); ok];
        answers.push((500, r#"{"error":{"message":"boom"}}"#));
        let mut transport = FakeTransport::answering(answers);
        let answer = call(tool, &body, &mut transport).unwrap();
        assert_eq!(
            tool_error(&answer),
            "Vertex AI answered 500: boom",
            "{tool} {body}"
        );
    }
}

/// Every name and model a tool reads is checked before anything is sent.
#[test]
fn every_tool_checks_its_names() {
    let cases = [
        ("countTokens", json!({ "prompt": "Hi", "model": "x y" })),
        ("generateImage", json!({ "prompt": "x", "model": "x y" })),
        ("embed", json!({ "file": { "uri": "ftp://a" } })),
        (
            "batches",
            json!({ "action": "create", "model": "x y", "input": "gs://a", "output": "gs://b" }),
        ),
        ("batches", json!({ "action": "get", "name": "a/b" })),
        ("caches", json!({ "action": "get", "name": "a/b" })),
        ("caches", json!({ "action": "create", "file": {} })),
        (
            "caches",
            json!({ "action": "update", "name": "c", "ttl": "1s", "expireTime": "t" }),
        ),
        (
            "tunings",
            json!({ "action": "create", "location": "us-central1", "baseModel": "x y", "trainingDataset": "gs://t" }),
        ),
        (
            "tunings",
            json!({ "action": "cancel", "location": "us-central1", "name": "a/b" }),
        ),
        (
            "tunings",
            json!({ "action": "cancel", "location": "us-central1" }),
        ),
        ("models", json!({ "action": "get", "name": "x y" })),
        (
            "editImage",
            json!({ "prompt": "x", "image": { "uri": "gs://a" }, "storageUri": "s3://b" }),
        ),
        (
            "upscaleImage",
            json!({ "image": { "uri": "gs://a" }, "factor": "x2", "storageUri": "s3://b" }),
        ),
        (
            "upscaleImage",
            json!({ "image": { "uri": "https://a" }, "factor": "x2" }),
        ),
    ];
    for (tool, body) in cases {
        let answer = call(tool, &body, &mut FakeTransport::default());
        assert!(
            matches!(answer, Err(ConnectorError::InvalidInput(_))),
            "{tool} {body}: {answer:?}"
        );
    }
}

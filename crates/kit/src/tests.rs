// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::json;

use super::*;
use crate::fake::{FakeSettings, FakeTransport, response};

#[derive(Debug, Deserialize, PartialEq)]
struct Item {
    id: String,
}

#[test]
fn settings_trim_and_fall_back() {
    let settings = FakeSettings::new([("base", " https://a.test/v1/ "), ("blank", "  ")]);
    assert_eq!(
        settings.value("base").as_deref(),
        Some("https://a.test/v1/")
    );
    assert_eq!(settings.value("blank"), None);
    assert_eq!(settings.value("missing"), None);
    assert_eq!(
        settings.base_url("base", "https://b.test"),
        "https://a.test/v1"
    );
    assert_eq!(
        settings.base_url("blank", "https://b.test/"),
        "https://b.test"
    );
}

#[test]
fn off_wasm_the_host_has_no_inputs_and_sends_nothing() {
    assert_eq!(HostSettings.get("base_url"), None);
    let sent = HostTransport.send(Request::get("https://api.test/"));
    assert!(
        matches!(&sent, Err(HttpError::Transport(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn fetch_decodes_a_2xx_answer() {
    let mut transport = FakeTransport::answering([(200, r#"{"id":"a"}"#)]);
    let item: Item = fetch(&mut transport, "Test", Request::get("https://api.test/a")).unwrap();
    assert_eq!(item, Item { id: "a".into() });
    assert_eq!(transport.sent[0].method, Method::Get);
}

#[test]
fn fetch_stops_on_a_refusal_with_what_the_api_said() {
    let mut transport = FakeTransport::answering([(401, r#"{"error":{"message":"bad key"}}"#)]);
    let refused = fetch::<Item>(&mut transport, "Test", Request::get("https://api.test/"));
    assert_eq!(
        refused,
        Err(Failure::Api(ToolResponse::error(
            "Test answered 401: bad key"
        )))
    );
}

#[test]
fn fetch_reports_unreadable_answers_and_transport_failures() {
    let mut transport = FakeTransport::new([
        Ok(response(200, "<html>")),
        Err(HttpError::Transport("down".into())),
    ]);
    let garbled = fetch::<Item>(&mut transport, "Test", Request::get("https://api.test/"));
    assert!(
        matches!(&garbled, Err(Failure::Connector(ConnectorError::Upstream(m))) if m.starts_with("Test sent an answer")),
        "{garbled:?}"
    );
    let down = fetch::<Item>(&mut transport, "Test", Request::get("https://api.test/"));
    assert!(
        matches!(down, Err(Failure::Connector(ConnectorError::Upstream(_)))),
        "{down:?}"
    );
}

#[test]
fn finish_turns_refusals_into_tool_errors() {
    let ok = ToolResponse::text("fine");
    assert_eq!(finish(Ok(ok.clone())), Ok(ok));
    let refused = ToolResponse::error("no");
    assert_eq!(finish(Err(Failure::Api(refused.clone()))), Ok(refused));
    let failed = ConnectorError::InvalidInput("x".into());
    assert_eq!(finish(Err(failed.clone().into())), Err(failed));
}

#[test]
fn structured_needs_an_object() {
    let answer = structured(&json!({ "a": 1 })).unwrap();
    assert_eq!(answer.structured.as_deref(), Some(r#"{"a":1}"#));
    assert!(matches!(
        structured(&json!([1])),
        Err(Failure::Connector(ConnectorError::Internal(_)))
    ));
}

#[test]
fn refusals_quote_the_error_the_api_sent() {
    let said = |status, body: &str| refusal("API", &response(status, body));
    assert_eq!(
        said(400, r#"{"error":{"message":"no model"}}"#),
        "API answered 400: no model"
    );
    assert_eq!(said(400, r#"{"error":"plain"}"#), "API answered 400: plain");
    assert_eq!(
        said(400, r#"{"error":{"code":1}}"#),
        "API answered 400: {\"error\":{\"code\":1}}"
    );
    assert_eq!(
        said(400, r#"{"detail":"too long"}"#),
        "API answered 400: too long"
    );
    assert_eq!(
        said(
            422,
            r#"{"detail":[{"loc":["body","state"],"msg":"required"},{}]}"#
        ),
        "API answered 422: [\"body\",\"state\"] required; "
    );
    assert_eq!(
        said(400, r#"{"detail":{"why":1}}"#),
        "API answered 400: {\"why\":1}"
    );
    assert_eq!(said(500, "  oops \n"), "API answered 500: oops");
    assert_eq!(
        said(
            401,
            r#"{"detail":{"error_type":"authentication_error","message":"bad key"}}"#
        ),
        "API answered 401: bad key"
    );
    assert_eq!(said(401, r#"{"message":"no"}"#), "API answered 401: no");
    assert_eq!(
        said(502, r#"{"message":1}"#),
        r#"API answered 502: {"message":1}"#
    );
    assert_eq!(said(503, ""), "API answered 503");
    let long = "x".repeat(MAX_ERROR_CHARS + 5);
    assert_eq!(
        said(500, &long).chars().count(),
        "API answered 500: ".len() + MAX_ERROR_CHARS + 1
    );
}

#[test]
fn cut_keeps_whole_characters() {
    assert_eq!(cut("héllo", 2), "hé…");
    assert_eq!(cut("hé", 2), "hé");
}

#[test]
fn encodes_and_builds_queries() {
    assert_eq!(encode("a b/ç~-._"), "a%20b%2F%C3%A7~-._");
    assert_eq!(
        with_query(
            "https://api.test/models",
            [
                ("limit", Some("5".into())),
                ("after", None),
                ("q", Some("a&b".into()))
            ]
        ),
        "https://api.test/models?limit=5&q=a%26b"
    );
    assert_eq!(
        with_query("https://api.test/", [("a", None)]),
        "https://api.test/"
    );
}

#[test]
fn header_values_lose_line_breaks() {
    assert_eq!(header_value("org\r\nX-Evil: 1"), "orgX-Evil: 1");
}

#[test]
fn the_fakes_record_what_they_are_sent() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let request = Request::post("https://api.test/")
        .header("x-a", "1")
        .json(&json!({ "k": "v" }))
        .unwrap();
    transport.send(request).unwrap();
    assert_eq!(transport.body(0), json!({ "k": "v" }));
    assert_eq!(transport.header(0, "x-a"), Some("1"));
    assert_eq!(transport.header(0, "x-b"), None);
}

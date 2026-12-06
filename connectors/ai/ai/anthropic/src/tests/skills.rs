// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `skills`: skills and their versions.

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{call, structured_of};
use crate::ConnectorError;

const SKILL: &str = r#"{"id":"skill_1","type":"skill","display_name":"Haiku","latest_version_id":"skver_2","source":{"type":"custom"},"created_at":"2026-12-06T10:00:00Z","updated_at":"2026-12-06T11:00:00Z"}"#;
const VERSION: &str = r#"{"id":"skver_2","type":"skill_version","skill_id":"skill_1","name":"haiku","description":"Write haiku.","created_at":"2026-12-06T11:00:00Z"}"#;

fn skills(body: &Value, transport: &mut FakeTransport) -> Value {
    structured_of(&call("skills", body, transport).unwrap())
}

fn body_text(transport: &FakeTransport, n: usize) -> String {
    String::from_utf8_lossy(&transport.sent[n].body).into_owned()
}

#[test]
fn create_uploads_files_or_a_zip() {
    let mut transport = FakeTransport::answering([(200, SKILL), (200, SKILL)]);
    let created = skills(
        &json!({
            "action": "create",
            "displayName": "Haiku",
            "files": [{ "path": "haiku/SKILL.md", "data": "LS0t" }, { "path": "haiku/run.py", "data": "cA==" }]
        }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].url, "https://api.anthropic.com/v1/skills");
    let sent = body_text(&transport, 0);
    assert!(
        sent.contains("name=\"files[]\"; filename=\"haiku/SKILL.md\"\r\ncontent-type: text/markdown\r\n\r\n---\r\n"),
        "{sent}"
    );
    assert!(sent.contains("filename=\"haiku/run.py\"\r\ncontent-type: text/x-python\r\n\r\np\r\n"));
    assert!(sent.contains("name=\"display_name\"\r\n\r\nHaiku\r\n"));
    assert_eq!(
        created,
        json!({ "skill": { "id": "skill_1", "displayName": "Haiku", "latestVersionId": "skver_2", "source": "custom", "createdAt": "2026-12-06T10:00:00Z", "updatedAt": "2026-12-06T11:00:00Z" } })
    );

    skills(
        &json!({ "action": "create", "archive": "UEsDBA==" }),
        &mut transport,
    );
    let sent = body_text(&transport, 1);
    assert!(sent.contains("filename=\"skill.zip\"\r\ncontent-type: application/zip\r\n"));
    assert!(!sent.contains("display_name"));
}

#[test]
fn list_get_and_delete_skills() {
    let page = format!(
        r#"{{"data":[{SKILL},{{"id":"pptx","source":{{"type":"anthropic"}}}}],"next_page":"page_2"}}"#
    );
    let mut transport = FakeTransport::answering([
        (200, page.as_str()),
        (200, r#"{"data":[]}"#),
        (200, SKILL),
        (200, r#"{"id":"skill_1","type":"skill_deleted"}"#),
    ]);
    let listed = skills(
        &json!({ "action": "list", "source": "custom", "limit": 5, "page": "page_1" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        "https://api.anthropic.com/v1/skills?limit=5&page=page_1&source=custom"
    );
    assert_eq!(
        listed["skills"][1],
        json!({ "id": "pptx", "source": "anthropic" })
    );
    assert_eq!(listed["nextPage"], "page_2");
    assert_eq!(
        skills(&json!({ "action": "list" }), &mut transport),
        json!({ "skills": [] })
    );
    assert_eq!(transport.sent[1].url, "https://api.anthropic.com/v1/skills");

    let got = skills(
        &json!({ "action": "get", "skillId": "skill_1" }),
        &mut transport,
    );
    assert_eq!(got["skill"]["id"], "skill_1");
    assert_eq!(
        transport.sent[2].url,
        "https://api.anthropic.com/v1/skills/skill_1"
    );
    let gone = skills(
        &json!({ "action": "delete", "skillId": "skill_1" }),
        &mut transport,
    );
    assert_eq!(transport.sent[3].method, Method::Delete);
    assert_eq!(gone, json!({ "deleted": "skill_1" }));
}

#[test]
fn versions_are_created_listed_read_and_deleted() {
    let page = format!(r#"{{"data":[{VERSION}],"next_page":null}}"#);
    let mut transport = FakeTransport::answering([
        (200, VERSION),
        (200, page.as_str()),
        (200, VERSION),
        (200, r#"{"id":"skver_2","type":"skill_version_deleted"}"#),
    ]);
    let created = skills(
        &json!({ "action": "createVersion", "skillId": "skill_1", "archive": "UEsDBA==" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        "https://api.anthropic.com/v1/skills/skill_1/versions"
    );
    assert_eq!(
        created,
        json!({ "version": { "id": "skver_2", "skillId": "skill_1", "name": "haiku", "description": "Write haiku.", "createdAt": "2026-12-06T11:00:00Z" } })
    );
    let listed = skills(
        &json!({ "action": "listVersions", "skillId": "skill_1", "limit": 1 }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[1].url,
        "https://api.anthropic.com/v1/skills/skill_1/versions?limit=1"
    );
    assert_eq!(listed["versions"][0]["id"], "skver_2");
    skills(
        &json!({ "action": "getVersion", "skillId": "skill_1", "version": "latest" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[2].url,
        "https://api.anthropic.com/v1/skills/skill_1/versions/latest"
    );
    let gone = skills(
        &json!({ "action": "deleteVersion", "skillId": "skill_1", "version": "skver_2" }),
        &mut transport,
    );
    assert_eq!(transport.sent[3].method, Method::Delete);
    assert_eq!(gone, json!({ "deleted": "skver_2" }));
}

#[test]
fn missing_or_bad_input_is_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (json!({ "action": "get" }), "action get needs skillId"),
        (json!({ "action": "delete" }), "action delete needs skillId"),
        (
            json!({ "action": "listVersions" }),
            "action listVersions needs skillId",
        ),
        (
            json!({ "action": "createVersion", "files": [{ "path": "a/SKILL.md", "data": "YQ==" }] }),
            "action createVersion needs skillId",
        ),
        (
            json!({ "action": "getVersion", "skillId": "s" }),
            "action getVersion needs version",
        ),
        (
            json!({ "action": "deleteVersion", "version": "v" }),
            "action deleteVersion needs skillId",
        ),
        (
            json!({ "action": "create" }),
            "give archive (a zip of the skill's folder) or files",
        ),
        (
            json!({ "action": "create", "archive": "!" }),
            "archive is not base64: Invalid symbol 33, offset 0.",
        ),
        (
            json!({ "action": "create", "files": [{ "path": "a", "data": "!" }] }),
            "files[0].data is not base64: Invalid symbol 33, offset 0.",
        ),
    ] {
        assert_eq!(
            call("skills", &body, &mut transport),
            Err(ConnectorError::InvalidInput(message.into())),
            "{body}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

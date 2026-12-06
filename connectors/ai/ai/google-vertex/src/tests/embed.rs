// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{G, call, invalid_input, structured_of};

#[test]
fn one_text_uses_embed_content_with_every_option() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"embedding":{"values":[0.1,0.2,0.3]},"truncated":false,"usageMetadata":{"promptTokenCount":2}}"#,
    )]);
    let answer = call(
        "embed",
        &json!({
            "text": "Hello",
            "taskType": "retrieval_document",
            "title": "Greeting",
            "outputDimensionality": 3,
            "autoTruncate": true
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/google/models/gemini-embedding-2:embedContent")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "content": { "parts": [{ "text": "Hello" }] },
            "embedContentConfig": { "taskType": "RETRIEVAL_DOCUMENT", "title": "Greeting",
                                    "outputDimensionality": 3, "autoTruncate": true }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "gemini-embedding-2", "dimensions": 3,
            "embeddings": [{ "values": [0.1, 0.2, 0.3], "truncated": false }],
            "usage": { "promptTokenCount": 2 }
        })
    );
}

#[test]
fn every_task_type_has_its_api_name() {
    for (task, name) in [
        ("retrieval_query", "RETRIEVAL_QUERY"),
        ("semantic_similarity", "SEMANTIC_SIMILARITY"),
        ("classification", "CLASSIFICATION"),
        ("clustering", "CLUSTERING"),
        ("question_answering", "QUESTION_ANSWERING"),
        ("fact_verification", "FACT_VERIFICATION"),
        ("code_retrieval_query", "CODE_RETRIEVAL_QUERY"),
    ] {
        let mut transport = FakeTransport::answering([(200, r#"{"embedding":{"values":[1]}}"#)]);
        call(
            "embed",
            &json!({ "text": "x", "taskType": task }),
            &mut transport,
        )
        .unwrap();
        assert_eq!(transport.body(0)["embedContentConfig"]["taskType"], name);
    }
}

#[test]
fn a_file_and_several_texts_embed() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"embedding":{"values":[1,2],"truncated":true}}"#),
        (
            200,
            r#"{"embeddings":[{"values":[1,0]},{"values":[0,1],"truncated":true}]}"#,
        ),
        (200, "{}"),
    ]);
    let answer = call(
        "embed",
        &json!({ "file": { "uri": "gs://b/a.png" }, "model": "gemini-embedding-001" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0),
        json!({ "content": { "parts": [{ "fileData": { "mimeType": "image/png", "fileUri": "gs://b/a.png" } }] } })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "gemini-embedding-001", "dimensions": 2,
                "embeddings": [{ "values": [1.0, 2.0], "truncated": true }] })
    );
    let answer = call("embed", &json!({ "texts": ["a", "b"] }), &mut transport).unwrap();
    assert_eq!(
        transport.sent[1].url,
        format!("{G}publishers/google/models/gemini-embedding-2:batchEmbedContents")
    );
    assert_eq!(
        transport.body(1),
        json!({ "requests": [{ "content": { "parts": [{ "text": "a" }] } },
                             { "content": { "parts": [{ "text": "b" }] } }] })
    );
    assert_eq!(
        structured_of(&answer)["embeddings"][1],
        json!({ "values": [0.0, 1.0], "truncated": true })
    );
    let answer = call(
        "embed",
        &json!({ "texts": ["a"], "taskType": "clustering" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(2)["requests"][0]["embedContentConfig"]["taskType"],
        "CLUSTERING"
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "gemini-embedding-2", "dimensions": 0, "embeddings": [] })
    );
}

#[test]
fn bad_input_is_refused() {
    for body in [
        json!({}),
        json!({ "text": "a", "texts": ["b"] }),
        json!({ "text": "a", "file": { "uri": "gs://b/a.png" } }),
    ] {
        let message = invalid_input(call("embed", &body, &mut FakeTransport::default()));
        assert_eq!(message, "give exactly one of text, texts or file", "{body}");
    }
    let many: Vec<String> = (0..251).map(|n| n.to_string()).collect();
    let message = invalid_input(call(
        "embed",
        &json!({ "texts": many }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "texts: at most 250 per call");
    let file = invalid_input(call(
        "embed",
        &json!({ "file": {} }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(file, "file needs exactly one of uri or data");
    let model = invalid_input(call(
        "embed",
        &json!({ "text": "a", "model": "x y" }),
        &mut FakeTransport::default(),
    ));
    assert!(model.starts_with("model x y"), "{model}");
}

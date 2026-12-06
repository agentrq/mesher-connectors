// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{blocks_of, call, structured_of};

const IMAGE: &str = r#"{"candidates":[{"content":{"role":"model","parts":[
    {"text":"A lighthouse at dusk."},
    {"inlineData":{"mimeType":"image/png","data":"iVBORw0KGgo="}}
  ]},"finishReason":"STOP"}],
  "usageMetadata":{"promptTokenCount":9,"candidatesTokenCount":1290,"totalTokenCount":1299}}"#;

#[test]
fn generate_image_returns_image_blocks() {
    let mut transport = FakeTransport::answering([(200, IMAGE)]);
    let answer = call(
        "generateImage",
        &json!({
            "prompt": "A lighthouse at dusk",
            "aspectRatio": "16:9",
            "imageSize": "2K",
            "outputMimeType": "image/jpeg",
            "imageConfig": { "personGeneration": "DONT_ALLOW" }
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-3.1-flash-image:generateContent"
    );
    assert_eq!(
        transport.body(0),
        json!({
            "contents": [{ "role": "user", "parts": [{ "text": "A lighthouse at dusk" }] }],
            "generationConfig": {
                "responseModalities": ["TEXT", "IMAGE"],
                "imageConfig": {
                    "aspectRatio": "16:9", "imageSize": "2K",
                    "imageOutputOptions": { "mimeType": "image/jpeg" },
                    "personGeneration": "DONT_ALLOW"
                }
            }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "gemini-3.1-flash-image",
            "images": [{ "mimeType": "image/png", "bytes": 8 }],
            "text": "A lighthouse at dusk.",
            "finishReason": "STOP",
            "usage": { "promptTokens": 9, "outputTokens": 1290, "thoughtsTokens": 0, "cachedTokens": 0,
                       "toolUsePromptTokens": 0, "totalTokens": 1299 }
        })
    );
    assert_eq!(
        blocks_of(&answer),
        vec![json!({ "type": "image", "data": "iVBORw0KGgo=", "mimeType": "image/png" })]
    );
}

#[test]
fn edits_send_the_images_before_the_prompt() {
    let blocked = r#"{"promptFeedback":{"blockReason":"IMAGE_SAFETY"}}"#;
    let mut transport = FakeTransport::answering([(200, blocked)]);
    let answer = call(
        "generateImage",
        &json!({
            "prompt": "Make the sky purple",
            "model": "gemini-3-pro-image",
            "image": { "data": "iVBORw0KGgo=" },
            "images": [{ "uri": "gs://b/style.jpg" }]
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0),
        json!({
            "contents": [{ "role": "user", "parts": [
                { "inlineData": { "mimeType": "image/png", "data": "iVBORw0KGgo=" } },
                { "fileData": { "mimeType": "image/jpeg", "fileUri": "gs://b/style.jpg" } },
                { "text": "Make the sky purple" }
            ]}],
            "generationConfig": { "responseModalities": ["TEXT", "IMAGE"] }
        })
    );
    let out = structured_of(&answer);
    assert_eq!(out["images"], json!([]));
    assert_eq!(out["blockReason"], json!({ "blockReason": "IMAGE_SAFETY" }));
    assert!(out.get("text").is_none());
    assert_eq!(blocks_of(&answer), Vec::<serde_json::Value>::new());
}

#[test]
fn image_inputs_are_checked_and_refusals_quoted() {
    let message = super::invalid_input(call(
        "generateImage",
        &json!({ "prompt": "x", "image": { "data": "AAAA" } }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "image needs mimeType");

    let refused = r#"{"error":{"code":404,"message":"Publisher Model `gemini-x` was not found.","status":"NOT_FOUND"}}"#;
    let mut transport = FakeTransport::answering([(404, refused)]);
    let answer = call(
        "generateImage",
        &json!({ "prompt": "x", "model": "gemini-x" }),
        &mut transport,
    )
    .unwrap();
    assert!(answer.is_error);
    assert!(
        answer
            .content
            .contains("Vertex AI answered 404: Publisher Model"),
        "{}",
        answer.content
    );
}

#[test]
fn image_errors_name_the_image_inputs() {
    let message = super::invalid_input(call(
        "generateImage",
        &json!({ "prompt": "x", "images": [{ "uri": "gs://b/blob" }] }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(
        message,
        "images[0] needs mimeType: gs://b/blob does not say its type"
    );
}

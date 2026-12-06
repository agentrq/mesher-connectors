// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::json;

use super::{G, blocks_of, call, call_with, invalid_input, structured_of, tool_error};

const OPERATION: &str =
    "projects/p/locations/us-central1/publishers/google/models/veo-3.1-generate-001/operations/op1";

#[test]
fn generate_video_sends_every_option() {
    let mut transport =
        FakeTransport::answering([(200, json!({ "name": OPERATION }).to_string().as_str())]);
    let answer = call(
        "generateVideo",
        &json!({
            "prompt": "A lighthouse at dusk",
            "location": "us-central1",
            "image": { "data": "iVBORw0KGgo=" },
            "lastFrame": { "uri": "gs://b/last.png", "mimeType": "image/png" },
            "referenceImages": [{ "image": { "uri": "gs://b/r.png" } }, { "image": { "uri": "gs://b/s.png" }, "referenceType": "style" }],
            "aspectRatio": "16:9",
            "durationSeconds": 8,
            "resolution": "1080p",
            "negativePrompt": "rain",
            "seed": 1,
            "numberOfVideos": 2,
            "generateAudio": true,
            "personGeneration": "allow_adult",
            "enhancePrompt": false,
            "storageUri": "gs://b/out/",
            "parameters": { "fps": 24 }
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://us-central1-aiplatform.googleapis.com/v1/projects/p/locations/us-central1/publishers/google/models/veo-3.1-generate-001:predictLongRunning"
    );
    assert_eq!(
        transport.body(0),
        json!({
            "instances": [{
                "prompt": "A lighthouse at dusk",
                "image": { "bytesBase64Encoded": "iVBORw0KGgo=", "mimeType": "image/png" },
                "lastFrame": { "gcsUri": "gs://b/last.png", "mimeType": "image/png" },
                "referenceImages": [
                    { "image": { "gcsUri": "gs://b/r.png" }, "referenceType": "asset" },
                    { "image": { "gcsUri": "gs://b/s.png" }, "referenceType": "style" }
                ]
            }],
            "parameters": {
                "aspectRatio": "16:9", "durationSeconds": 8, "resolution": "1080p", "negativePrompt": "rain",
                "seed": 1, "sampleCount": 2, "generateAudio": true, "personGeneration": "allow_adult",
                "enhancePrompt": false, "storageUri": "gs://b/out/", "fps": 24
            }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "operation": OPERATION, "model": "veo-3.1-generate-001", "done": false })
    );
}

#[test]
fn a_video_extends_and_bad_input_is_refused() {
    let mut transport = FakeTransport::answering([(200, r#"{"name":"x"}"#)]);
    call(
        "generateVideo",
        &json!({ "video": { "uri": "gs://b/v.mp4" } }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0),
        json!({ "instances": [{ "video": { "gcsUri": "gs://b/v.mp4" } }], "parameters": {} })
    );
    let nothing = invalid_input(call(
        "generateVideo",
        &json!({}),
        &mut FakeTransport::default(),
    ));
    assert_eq!(nothing, "give a prompt, an image or a video to extend");
    let storage = invalid_input(call(
        "generateVideo",
        &json!({ "prompt": "x", "storageUri": "https://b" }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(storage, "storageUri must be a gs:// prefix");
    let file = invalid_input(call(
        "generateVideo",
        &json!({ "prompt": "x", "image": { "uri": "https://b/a.png" } }),
        &mut FakeTransport::default(),
    ));
    assert!(file.starts_with("image.uri must be a gs:// URI"), "{file}");
    let reference = invalid_input(call(
        "generateVideo",
        &json!({ "prompt": "x", "referenceImages": [{ "image": {} }] }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(
        reference,
        "referenceImages[0].image needs exactly one of uri or data"
    );
    let model = invalid_input(call(
        "generateVideo",
        &json!({ "prompt": "x", "model": "x y" }),
        &mut FakeTransport::default(),
    ));
    assert!(model.starts_with("model x y"), "{model}");
}

#[test]
fn get_video_reads_links_and_bytes_on_the_operations_host() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"name":"x","done":false}"#),
        (
            200,
            r#"{"done":true,"response":{"videos":[{"gcsUri":"gs://b/out/1.mp4","mimeType":"video/mp4"},{"bytesBase64Encoded":"AAAAGGZ0eXA="},{}],
                  "raiMediaFilteredCount":1,"raiMediaFilteredReasons":["filtered"]}}"#,
        ),
    ]);
    let answer = call(
        "getVideo",
        &json!({ "operation": format!(" {OPERATION} ") }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://us-central1-aiplatform.googleapis.com/v1/projects/p/locations/us-central1/publishers/google/models/veo-3.1-generate-001:fetchPredictOperation"
    );
    assert_eq!(transport.body(0), json!({ "operationName": OPERATION }));
    assert_eq!(
        structured_of(&answer),
        json!({ "operation": OPERATION, "done": false })
    );

    let answer = call(
        "getVideo",
        &json!({ "operation": OPERATION }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        structured_of(&answer),
        json!({
            "operation": OPERATION, "done": true,
            "videos": [{ "mimeType": "video/mp4", "uri": "gs://b/out/1.mp4" }, { "mimeType": "video/mp4", "bytes": 8 }],
            "filteredCount": 1, "filteredReasons": ["filtered"]
        })
    );
    let blocks = blocks_of(&answer);
    assert_eq!(
        blocks[0],
        json!({ "type": "resource_link", "uri": "gs://b/out/1.mp4", "name": "video-0", "mimeType": "video/mp4" })
    );
    assert_eq!(blocks[1]["type"], "resource");
    assert_eq!(blocks[1]["resource"]["uri"], "vertex://videos/1");
}

#[test]
fn get_video_reports_failures_and_bad_names() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"done":true,"error":{"code":3,"message":"Unsupported prompt"}}"#,
        ),
        (200, r#"{"done":true,"error":{"code":3}}"#),
    ]);
    let answer = call(
        "getVideo",
        &json!({ "operation": OPERATION }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        tool_error(&answer),
        "Vertex AI could not make the video: Unsupported prompt"
    );
    let answer = call(
        "getVideo",
        &json!({ "operation": OPERATION }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        tool_error(&answer),
        r#"Vertex AI could not make the video: {"code":3}"#
    );
    for bad in [
        "op1",
        "projects/p/locations/us-central1/publishers/google/models/../operations/x",
        "projects/p/locations/mars/publishers/google/models/veo/operations/x",
    ] {
        let answer = call(
            "getVideo",
            &json!({ "operation": bad }),
            &mut FakeTransport::default(),
        );
        assert!(
            matches!(answer, Err(mesher_sdk::ConnectorError::InvalidInput(_))),
            "{bad}"
        );
    }
    let settings = FakeSettings::new([("project", "p"), ("base_url", "https://psc.example.com")]);
    let mut transport = FakeTransport::answering([(200, r#"{"done":false}"#)]);
    call_with(
        "getVideo",
        &json!({ "operation": OPERATION }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert!(
        transport.sent[0]
            .url
            .starts_with("https://psc.example.com/v1/projects/p/")
    );
    let bad = call_with(
        "getVideo",
        &json!({ "operation": OPERATION.replace("us-central1", "mars") }),
        &mut FakeTransport::default(),
        &settings,
    );
    assert!(matches!(
        bad,
        Err(mesher_sdk::ConnectorError::InvalidInput(_))
    ));
    let _ = G;
}

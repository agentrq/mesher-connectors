// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{G, blocks_of, call, invalid_input, structured_of, tool_error};

const PNG: &str = "iVBORw0KGgo=";

const PREDICTIONS: &str = r#"{"predictions":[
    {"bytesBase64Encoded":"iVBORw0KGgo=","mimeType":"image/png","prompt":"A brighter lighthouse"},
    {"gcsUri":"gs://b/out/1.png"},
    {"raiFilteredReason":"Filtered for safety"}
]}"#;

#[test]
fn gemini_image_models_go_through_generate_content() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"candidates":[{"content":{"parts":[{"inlineData":{"mimeType":"image/png","data":"iVBORw0KGgo="}}]},"finishReason":"STOP"}]}"#,
    )]);
    let answer = call(
        "generateImage",
        &json!({ "prompt": "A lighthouse", "aspectRatio": "1:1", "image": { "uri": "gs://b/a.png" } }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/google/models/gemini-3.1-flash-image:generateContent")
    );
    assert_eq!(
        transport.body(0)["generationConfig"]["imageConfig"],
        json!({ "aspectRatio": "1:1" })
    );
    assert_eq!(
        structured_of(&answer)["images"],
        json!([{ "mimeType": "image/png", "bytes": 8 }])
    );
    let refused = invalid_input(call(
        "generateImage",
        &json!({ "prompt": "x", "seed": 1 }),
        &mut FakeTransport::default(),
    ));
    assert!(refused.contains("are for Imagen models"), "{refused}");
    for field in [
        json!({ "numberOfImages": 2 }),
        json!({ "negativePrompt": "x" }),
        json!({ "storageUri": "gs://b" }),
        json!({ "personGeneration": "x" }),
        json!({ "safetySetting": "x" }),
        json!({ "addWatermark": true }),
        json!({ "enhancePrompt": true }),
        json!({ "parameters": {} }),
    ] {
        let mut body = json!({ "prompt": "x" });
        body.as_object_mut()
            .unwrap()
            .extend(field.as_object().unwrap().clone());
        let refused = invalid_input(call("generateImage", &body, &mut FakeTransport::default()));
        assert!(refused.contains("are for Imagen models"), "{field}");
    }
}

#[test]
fn imagen_generates_through_predict() {
    let mut transport = FakeTransport::answering([(200, PREDICTIONS)]);
    let answer = call(
        "generateImage",
        &json!({
            "prompt": "A lighthouse",
            "model": "imagen-4.0-generate-001",
            "aspectRatio": "16:9",
            "imageSize": "2K",
            "numberOfImages": 3,
            "negativePrompt": "fog",
            "seed": 5,
            "storageUri": "gs://b/out/",
            "outputMimeType": "image/jpeg",
            "personGeneration": "dont_allow",
            "safetySetting": "block_low_and_above",
            "addWatermark": false,
            "enhancePrompt": true,
            "parameters": { "language": "en" }
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/google/models/imagen-4.0-generate-001:predict")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "instances": [{ "prompt": "A lighthouse" }],
            "parameters": {
                "sampleCount": 3, "negativePrompt": "fog", "seed": 5, "storageUri": "gs://b/out/",
                "outputOptions": { "mimeType": "image/jpeg" }, "personGeneration": "dont_allow",
                "safetySetting": "block_low_and_above", "addWatermark": false,
                "aspectRatio": "16:9", "sampleImageSize": "2K", "enhancePrompt": true, "language": "en"
            }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "imagen-4.0-generate-001",
            "images": [{ "mimeType": "image/png", "bytes": 8 }, { "mimeType": "image/png", "uri": "gs://b/out/1.png" }],
            "filtered": ["Filtered for safety"],
            "enhancedPrompt": "A brighter lighthouse"
        })
    );
    let blocks = blocks_of(&answer);
    assert_eq!(
        blocks[0],
        json!({ "type": "image", "data": PNG, "mimeType": "image/png" })
    );
    assert_eq!(blocks[1]["type"], "resource_link");

    let refused = invalid_input(call(
        "generateImage",
        &json!({ "prompt": "x", "model": "imagen-4.0-generate-001", "image": { "data": PNG } }),
        &mut FakeTransport::default(),
    ));
    assert!(
        refused.starts_with("Imagen makes images from a prompt only"),
        "{refused}"
    );
    let storage = invalid_input(call(
        "generateImage",
        &json!({ "prompt": "x", "model": "imagen-4.0-generate-001", "storageUri": "s3://b" }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(storage, "storageUri must be a gs:// prefix");
}

#[test]
fn a_retired_imagen_quotes_google() {
    let mut transport = FakeTransport::answering([(
        404,
        r#"{"error":{"code":404,"message":"Publisher Model `imagen-3.0-generate-002` was not found.","status":"NOT_FOUND"}}"#,
    )]);
    let answer = call(
        "generateImage",
        &json!({ "prompt": "x", "model": "imagen-3.0-generate-002" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        tool_error(&answer),
        "Vertex AI answered 404: Publisher Model `imagen-3.0-generate-002` was not found."
    );
}

#[test]
fn edit_image_with_a_mask_image() {
    let mut transport = FakeTransport::answering([(200, r#"{"predictions":[]}"#)]);
    let answer = call(
        "editImage",
        &json!({
            "prompt": "Add a boat",
            "image": { "data": PNG },
            "mask": { "uri": "gs://b/mask.png" },
            "maskDilation": 0.01,
            "editMode": "inpaint_insertion",
            "baseSteps": 35,
            "referenceImages": [{ "referenceType": "REFERENCE_TYPE_STYLE", "referenceId": 3 }],
            "numberOfImages": 1
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/google/models/imagen-3.0-capability-001:predict")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "instances": [{ "prompt": "Add a boat", "referenceImages": [
                { "referenceType": "REFERENCE_TYPE_RAW", "referenceId": 1,
                  "referenceImage": { "bytesBase64Encoded": PNG, "mimeType": "image/png" } },
                { "referenceType": "REFERENCE_TYPE_MASK", "referenceId": 2,
                  "maskImageConfig": { "maskMode": "MASK_MODE_USER_PROVIDED", "dilation": 0.01 },
                  "referenceImage": { "gcsUri": "gs://b/mask.png" } },
                { "referenceType": "REFERENCE_TYPE_STYLE", "referenceId": 3 }
            ] }],
            "parameters": { "sampleCount": 1, "editMode": "EDIT_MODE_INPAINT_INSERTION", "editConfig": { "baseSteps": 35 } }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "imagen-3.0-capability-001", "images": [] })
    );
}

#[test]
fn edit_image_with_an_automatic_mask_and_every_mode() {
    for (mode, name) in [
        ("inpaint_removal", "EDIT_MODE_INPAINT_REMOVAL"),
        ("outpaint", "EDIT_MODE_OUTPAINT"),
        ("background_swap", "EDIT_MODE_BGSWAP"),
        ("product_image", "EDIT_MODE_PRODUCT_IMAGE"),
        ("default", "EDIT_MODE_DEFAULT"),
    ] {
        let mut transport = FakeTransport::answering([(200, "{}")]);
        call(
            "editImage",
            &json!({ "prompt": "x", "image": { "uri": "gs://b/a.png" }, "editMode": mode }),
            &mut transport,
        )
        .unwrap();
        assert_eq!(transport.body(0)["parameters"]["editMode"], name);
        assert_eq!(
            transport.body(0)["instances"][0]["referenceImages"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
    for (mode, name) in [
        ("background", "MASK_MODE_BACKGROUND"),
        ("foreground", "MASK_MODE_FOREGROUND"),
        ("semantic", "MASK_MODE_SEMANTIC"),
    ] {
        let mut transport = FakeTransport::answering([(200, "{}")]);
        let mut body =
            json!({ "prompt": "x", "image": { "uri": "gs://b/a.png" }, "maskMode": mode });
        if mode == "semantic" {
            body["maskClasses"] = json!([8, 9]);
        }
        call("editImage", &body, &mut transport).unwrap();
        let mask = &transport.body(0)["instances"][0]["referenceImages"][1];
        assert_eq!(mask["maskImageConfig"]["maskMode"], name);
        assert!(mask.get("referenceImage").is_none());
        if mode == "semantic" {
            assert_eq!(mask["maskImageConfig"]["maskClasses"], json!([8, 9]));
        }
    }
}

#[test]
fn edit_image_refuses_mismatched_masks() {
    for (body, expected) in [
        (
            json!({ "mask": { "uri": "gs://b/m.png" }, "maskMode": "background" }),
            "give mask or maskMode, not both",
        ),
        (
            json!({ "maskMode": "background", "maskClasses": [1] }),
            "maskClasses go with maskMode semantic",
        ),
        (
            json!({ "maskDilation": 0.1 }),
            "maskDilation goes with mask or maskMode",
        ),
        (
            json!({ "mask": {} }),
            "mask needs exactly one of uri or data",
        ),
    ] {
        let mut input = json!({ "prompt": "x", "image": { "uri": "gs://b/a.png" } });
        input
            .as_object_mut()
            .unwrap()
            .extend(body.as_object().unwrap().clone());
        let message = invalid_input(call("editImage", &input, &mut FakeTransport::default()));
        assert_eq!(message, expected, "{body}");
    }
    for (image, expected) in [
        (json!({ "data": "" }), "image.data is empty"),
        (json!({ "data": "%%%" }), "image.data is not base64"),
        (
            json!({ "uri": "gs://b/a", "data": PNG }),
            "image needs exactly one of uri or data",
        ),
    ] {
        let message = invalid_input(call(
            "editImage",
            &json!({ "prompt": "x", "image": image }),
            &mut FakeTransport::default(),
        ));
        assert!(message.starts_with(expected), "{image}: {message}");
    }
    let model = invalid_input(call(
        "editImage",
        &json!({ "prompt": "x", "image": { "uri": "gs://b/a" }, "model": "x y" }),
        &mut FakeTransport::default(),
    ));
    assert!(model.starts_with("model x y"), "{model}");
}

#[test]
fn upscale_image_sends_its_config() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"predictions":[{"bytesBase64Encoded":"iVBORw0KGgo="}]}"#,
    )]);
    let answer = call(
        "upscaleImage",
        &json!({
            "image": { "data": PNG, "mimeType": "image/png" },
            "factor": "x4",
            "enhanceInputImage": true,
            "imagePreservationFactor": 0.6,
            "outputMimeType": "image/jpeg",
            "storageUri": "gs://b/up/",
            "parameters": { "includeRaiReason": true }
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/google/models/imagen-4.0-upscale-preview:predict")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "instances": [{ "image": { "bytesBase64Encoded": PNG, "mimeType": "image/png" } }],
            "parameters": {
                "sampleCount": 1, "storageUri": "gs://b/up/", "outputOptions": { "mimeType": "image/jpeg" },
                "mode": "upscale",
                "upscaleConfig": { "upscaleFactor": "x4", "enhanceInputImage": true, "imagePreservationFactor": 0.6 },
                "includeRaiReason": true
            }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "imagen-4.0-upscale-preview", "images": [{ "mimeType": "image/png", "bytes": 8 }] })
    );
    for factor in ["x2", "x3"] {
        let mut transport = FakeTransport::answering([(200, "{}")]);
        call("upscaleImage", &json!({ "image": { "uri": "gs://b/a.png" }, "factor": factor, "model": "imagen-4.0-upscale-001" }), &mut transport).unwrap();
        assert_eq!(
            transport.body(0)["parameters"]["upscaleConfig"],
            json!({ "upscaleFactor": factor })
        );
    }
    let model = invalid_input(call(
        "upscaleImage",
        &json!({ "image": { "uri": "gs://b/a" }, "factor": "x2", "model": "x y" }),
        &mut FakeTransport::default(),
    ));
    assert!(model.starts_with("model x y"), "{model}");
    let image = invalid_input(call(
        "upscaleImage",
        &json!({ "image": {}, "factor": "x2" }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(image, "image needs exactly one of uri or data");
}

#[test]
fn bytes_of_an_unknown_type_go_without_one() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call(
        "upscaleImage",
        &json!({ "image": { "data": "AAEC" }, "factor": "x2" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0)["instances"][0]["image"],
        json!({ "bytesBase64Encoded": "AAEC" })
    );
}

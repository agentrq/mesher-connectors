// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Images: generate and edit with a GPT Image model (the bytes come back
//! as image blocks, a link when the API gives one), and check a file for
//! OpenAI's provenance signals.

use mesher_connectors_kit::media::{Multipart, link_block, media_block, structured_with};
use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::common::{Upload, decoded_len, image_mime, to_data_url};
use crate::{Api, PROVIDER, invalid};

/// The image model unless a call names one.
pub const DEFAULT_IMAGE_MODEL: &str = "gpt-image-2";

/// What `generateImage` and `editImage` share.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerateImage {
    prompt: String,
    model: Option<String>,
    n: Option<u32>,
    size: Option<String>,
    quality: Option<String>,
    background: Option<String>,
    output_format: Option<String>,
    output_compression: Option<u32>,
    moderation: Option<String>,
    frame_count: Option<u32>,
    frame_duration_ms: Option<u32>,
}

/// `editImage`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditImage {
    prompt: String,
    #[serde(default)]
    images: Vec<String>,
    image: Option<String>,
    mask: Option<String>,
    mask_data: Option<String>,
    model: Option<String>,
    n: Option<u32>,
    size: Option<String>,
    quality: Option<String>,
    background: Option<String>,
    output_format: Option<String>,
    output_compression: Option<u32>,
    input_fidelity: Option<String>,
    moderation: Option<String>,
}

/// The Images API's answer.
#[derive(Debug, Deserialize)]
struct ImagesBody {
    #[serde(default)]
    created: i64,
    #[serde(default)]
    data: Vec<RawImage>,
    output_format: Option<String>,
    size: Option<String>,
    quality: Option<String>,
    background: Option<String>,
    usage: Option<ImageUsage>,
}

#[derive(Debug, Deserialize)]
struct RawImage {
    b64_json: Option<String>,
    url: Option<String>,
    revised_prompt: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_field_names,
    reason = "the token counts the API reports, named as it names them"
)]
struct ImageUsage {
    #[serde(default, alias = "input_tokens")]
    input_tokens: u64,
    #[serde(default, alias = "output_tokens")]
    output_tokens: u64,
    #[serde(default, alias = "total_tokens")]
    total_tokens: u64,
}

/// The images tools' answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_field_names, reason = "the output schema's field name")]
struct Images {
    model: String,
    created: i64,
    images: Vec<ImageInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<ImageUsage>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImageInfo {
    mime_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revised_prompt: Option<String>,
}

/// Generates images from a prompt.
pub fn generate_image(
    api: &Api,
    transport: &mut impl Transport,
    input: GenerateImage,
) -> Result<ToolResponse, Failure> {
    let model = input
        .model
        .unwrap_or_else(|| DEFAULT_IMAGE_MODEL.to_owned());
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("prompt".into(), json!(input.prompt));
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            body.insert(key.to_owned(), value);
        }
    };
    put("n", input.n.map(Value::from));
    put("size", input.size.map(Value::from));
    put("quality", input.quality.map(Value::from));
    put("background", input.background.map(Value::from));
    put("output_format", input.output_format.map(Value::from));
    put(
        "output_compression",
        input.output_compression.map(Value::from),
    );
    put("moderation", input.moderation.map(Value::from));
    put("frame_count", input.frame_count.map(Value::from));
    put(
        "frame_duration_ms",
        input.frame_duration_ms.map(Value::from),
    );
    let answer: ImagesBody = fetch(transport, PROVIDER, api.post("/images/generations", &body))?;
    images(model, answer)
}

/// Edits images, given by URL, file id or base64, following a prompt.
pub fn edit_image(
    api: &Api,
    transport: &mut impl Transport,
    input: EditImage,
) -> Result<ToolResponse, Failure> {
    let mut sources: Vec<Value> = input.images.iter().map(|image| reference(image)).collect();
    if let Some(data) = &input.image {
        sources.push(json!({ "image_url": to_data_url("image", data, "image/png")? }));
    }
    if sources.is_empty() {
        return Err(invalid("give the image to edit: images, image or both"));
    }
    let mask = match (input.mask, input.mask_data) {
        (Some(_), Some(_)) => return Err(invalid("give mask or maskData, not both")),
        (Some(mask), None) => Some(reference(&mask)),
        (None, Some(data)) => {
            Some(json!({ "image_url": to_data_url("maskData", &data, "image/png")? }))
        }
        (None, None) => None,
    };
    let model = input
        .model
        .unwrap_or_else(|| DEFAULT_IMAGE_MODEL.to_owned());
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("prompt".into(), json!(input.prompt));
    body.insert("images".into(), Value::Array(sources));
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            body.insert(key.to_owned(), value);
        }
    };
    put("mask", mask);
    put("n", input.n.map(Value::from));
    put("size", input.size.map(Value::from));
    put("quality", input.quality.map(Value::from));
    put("background", input.background.map(Value::from));
    put("output_format", input.output_format.map(Value::from));
    put(
        "output_compression",
        input.output_compression.map(Value::from),
    );
    put("input_fidelity", input.input_fidelity.map(Value::from));
    put("moderation", input.moderation.map(Value::from));
    let answer: ImagesBody = fetch(transport, PROVIDER, api.post("/images/edits", &body))?;
    images(model, answer)
}

/// An image reference: `{file_id}` for an OpenAI file id, else
/// `{image_url}` for a URL or a `data:` URL.
fn reference(image: &str) -> Value {
    if image.starts_with("file-") {
        json!({ "file_id": image })
    } else {
        json!({ "image_url": image })
    }
}

/// The answer for the images in `body`: their bytes as image blocks, a
/// link for an image the API gives by URL.
fn images(model: String, body: ImagesBody) -> Result<ToolResponse, Failure> {
    let mime = image_mime(body.output_format.as_deref());
    let mut blocks = Vec::new();
    let mut infos = Vec::new();
    for (n, image) in body.data.into_iter().enumerate() {
        if let Some(data) = &image.b64_json {
            blocks.push(media_block("", &mime, data));
        } else if let Some(url) = &image.url {
            blocks.push(link_block(url, &format!("image {}", n + 1), None));
        }
        infos.push(ImageInfo {
            mime_type: mime.clone(),
            bytes: image.b64_json.as_deref().map(decoded_len),
            url: image.url,
            revised_prompt: image.revised_prompt,
        });
    }
    structured_with(
        &Images {
            model,
            created: body.created,
            images: infos,
            size: body.size,
            quality: body.quality,
            background: body.background,
            usage: body.usage,
        },
        blocks,
    )
}

// ---- checkProvenance ----

/// `checkProvenance`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckProvenance {
    data: String,
    filename: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProvenanceBody {
    #[serde(default)]
    results: Vec<Value>,
}

#[derive(Debug, Serialize)]
struct Provenance {
    detected: bool,
    results: Vec<Value>,
}

/// Checks an image or audio file for OpenAI's provenance signals.
pub fn check_provenance(
    api: &Api,
    transport: &mut impl Transport,
    input: &CheckProvenance,
) -> Result<ToolResponse, Failure> {
    let file = Upload::decode("data", &input.data, input.filename.as_deref(), "file")?;
    let request = Multipart::new()
        .file("file", &file.filename, &file.mime, &file.bytes)
        .into_request(api.request(Method::Post, "/content_provenance_checks"));
    let answer: ProvenanceBody = fetch(transport, PROVIDER, request)?;
    structured(&Provenance {
        detected: answer
            .results
            .iter()
            .any(|result| result.get("outcome").and_then(Value::as_str) == Some("detected")),
        results: answer.results,
    })
}

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `generateImage`: images from a Gemini image model, made from a prompt or
//! from images given to edit; the bytes come back as image blocks.

use mesher_connectors_kit::media::structured_with;
use mesher_connectors_kit::{Failure, Transport, fetch};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::content::{Ask, FileInput};
use crate::generate::{Answer, GenerateBody, MediaInfo, PromptFeedback, Usage};
use crate::{Api, Model, PROVIDER};

/// `generateImage`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerateImage {
    /// What to draw, or how to change the images given.
    pub prompt: String,
    /// The model; else the `image_model` input.
    pub model: Option<String>,
    /// An image to edit or draw from.
    pub image: Option<FileInput>,
    #[serde(default)]
    /// More images to draw from.
    pub images: Vec<FileInput>,
    /// Such as `16:9`.
    pub aspect_ratio: Option<String>,
    /// `1K`, `2K` or `4K`.
    pub image_size: Option<String>,
    /// `image/png` or `image/jpeg`.
    pub output_mime_type: Option<String>,
    /// More `imageConfig` fields, as the API names them.
    pub image_config: Option<Map<String, Value>>,
}

/// `generateImage`'s answer: the images' types and sizes (the bytes follow
/// as image blocks) and any text the model wrote with them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_field_names, reason = "the output schema's field name")]
struct Images {
    model: String,
    images: Vec<MediaInfo>,
    #[serde(skip_serializing_if = "String::is_empty")]
    text: String,
    finish_reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    block_reason: Option<PromptFeedback>,
    usage: Usage,
}

/// Makes or edits images following a prompt.
///
/// # Errors
///
/// An invalid input, or the API's refusal as a tool error.
pub fn generate_image(
    api: &Api,
    transport: &mut impl Transport,
    input: GenerateImage,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model, &api.image_model)?;
    let ask = Ask {
        prompt: Some(input.prompt),
        file: input.image,
        files: input.images,
        names: Some(("image", "images")),
        ..Ask::default()
    };
    let mut body = ask.body()?;
    let mut image_config = Map::new();
    if let Some(ratio) = input.aspect_ratio {
        image_config.insert("aspectRatio".into(), json!(ratio));
    }
    if let Some(size) = input.image_size {
        image_config.insert("imageSize".into(), json!(size));
    }
    if let Some(mime) = input.output_mime_type {
        image_config.insert("imageOutputOptions".into(), json!({ "mimeType": mime }));
    }
    image_config.extend(input.image_config.unwrap_or_default());
    let mut config = Map::new();
    config.insert("responseModalities".into(), json!(["TEXT", "IMAGE"]));
    if !image_config.is_empty() {
        config.insert("imageConfig".into(), Value::Object(image_config));
    }
    body.insert("generationConfig".into(), Value::Object(config));

    let answer: GenerateBody = fetch(
        transport,
        PROVIDER,
        api.post(&model, "generateContent", &Value::Object(body)),
    )?;
    let read = Answer::read(model.id, answer, false);
    let answer = read.answer;
    structured_with(
        &Images {
            model: answer.model,
            images: answer.media,
            text: answer.text,
            finish_reason: answer.finish_reason,
            block_reason: answer.block_reason,
            usage: answer.usage,
        },
        read.blocks,
    )
}

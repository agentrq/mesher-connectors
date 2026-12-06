// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Video with Veo: `generateVideo` starts a `:predictLongRunning`
//! operation, `getVideo` reads it through `:fetchPredictOperation`. With
//! `storageUri` the videos are `gs://` links, else their bytes (as
//! resource blocks, up to the host's answer cap).

use mesher_connectors_kit::media::{link_block, media_block, structured_with};
use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_connectors_vertex::content::FileInput;
use mesher_connectors_vertex::generate::decoded_len;
use mesher_connectors_vertex::{API_VERSION, Api, Model, PROVIDER, invalid};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::imagen::media_input;
use crate::{Vertex, is_segment};

/// The Veo model unless a call names one.
pub const DEFAULT_VIDEO_MODEL: &str = "veo-3.1-generate-001";

/// What a reference image gives the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReferenceType {
    Asset,
    Style,
}

/// An image the video should follow.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reference {
    image: FileInput,
    #[serde(default = "asset")]
    reference_type: ReferenceType,
}

const fn asset() -> ReferenceType {
    ReferenceType::Asset
}

/// `generateVideo`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerateVideo {
    prompt: Option<String>,
    model: Option<String>,
    image: Option<FileInput>,
    last_frame: Option<FileInput>,
    video: Option<FileInput>,
    #[serde(default)]
    reference_images: Vec<Reference>,
    aspect_ratio: Option<String>,
    duration_seconds: Option<u32>,
    resolution: Option<String>,
    negative_prompt: Option<String>,
    seed: Option<i64>,
    number_of_videos: Option<u32>,
    generate_audio: Option<bool>,
    person_generation: Option<String>,
    enhance_prompt: Option<bool>,
    storage_uri: Option<String>,
    parameters: Option<Map<String, Value>>,
}

#[derive(Debug, Deserialize)]
struct Started {
    name: String,
}

/// `generateVideo`'s answer: the operation to read with `getVideo`.
#[expect(clippy::struct_field_names, reason = "the output schema's names")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Operation {
    operation: String,
    model: String,
    done: bool,
}

/// Starts making a video.
pub fn generate_video(
    at: &Vertex,
    transport: &mut impl Transport,
    input: GenerateVideo,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model, DEFAULT_VIDEO_MODEL)?;
    if input.prompt.is_none() && input.image.is_none() && input.video.is_none() {
        return Err(invalid("give a prompt, an image or a video to extend"));
    }
    let mut instance = Map::new();
    if let Some(prompt) = input.prompt {
        instance.insert("prompt".into(), json!(prompt));
    }
    for (key, file) in [
        ("image", &input.image),
        ("lastFrame", &input.last_frame),
        ("video", &input.video),
    ] {
        if let Some(file) = file {
            instance.insert(key.into(), media_input(file, key)?);
        }
    }
    if !input.reference_images.is_empty() {
        let references = input
            .reference_images
            .iter()
            .enumerate()
            .map(|(index, reference)| {
                Ok(json!({
                    "image": media_input(&reference.image, &format!("referenceImages[{index}].image"))?,
                    "referenceType": match reference.reference_type {
                        ReferenceType::Asset => "asset",
                        ReferenceType::Style => "style",
                    },
                }))
            })
            .collect::<Result<Vec<Value>, Failure>>()?;
        instance.insert("referenceImages".into(), Value::Array(references));
    }
    if input
        .storage_uri
        .as_deref()
        .is_some_and(|uri| !uri.starts_with("gs://"))
    {
        return Err(invalid("storageUri must be a gs:// prefix"));
    }
    let mut parameters = Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            parameters.insert(key.to_owned(), value);
        }
    };
    put("aspectRatio", input.aspect_ratio.map(Value::from));
    put("durationSeconds", input.duration_seconds.map(Value::from));
    put("resolution", input.resolution.map(Value::from));
    put("negativePrompt", input.negative_prompt.map(Value::from));
    put("seed", input.seed.map(Value::from));
    put("sampleCount", input.number_of_videos.map(Value::from));
    put("generateAudio", input.generate_audio.map(Value::from));
    put("personGeneration", input.person_generation.map(Value::from));
    put("enhancePrompt", input.enhance_prompt.map(Value::from));
    put("storageUri", input.storage_uri.map(Value::from));
    parameters.extend(input.parameters.unwrap_or_default());

    let body = json!({ "instances": [instance], "parameters": parameters });
    let started: Started = fetch(
        transport,
        PROVIDER,
        at.api.post(&model, "predictLongRunning", &body),
    )?;
    structured(&Operation {
        operation: started.name,
        model: model.id,
        done: false,
    })
}

/// `getVideo`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetVideo {
    operation: String,
}

#[derive(Debug, Deserialize)]
struct OperationBody {
    #[serde(default)]
    done: bool,
    error: Option<Value>,
    #[serde(default)]
    response: VideosBody,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideosBody {
    #[serde(default)]
    videos: Vec<VideoBody>,
    rai_media_filtered_count: Option<u64>,
    #[serde(default)]
    rai_media_filtered_reasons: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoBody {
    gcs_uri: Option<String>,
    bytes_base64_encoded: Option<String>,
    mime_type: Option<String>,
}

/// One video: its bytes follow as a resource block, or `uri` is where it
/// was stored.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VideoInfo {
    mime_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uri: Option<String>,
}

/// `getVideo`'s answer.
#[expect(clippy::struct_field_names, reason = "the output schema's names")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Videos {
    operation: String,
    done: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    videos: Vec<VideoInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    filtered_count: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    filtered_reasons: Vec<String>,
}

/// Reads a video operation: still running, failed, or its videos.
pub fn get_video(
    at: &Vertex,
    transport: &mut impl Transport,
    input: &GetVideo,
) -> Result<ToolResponse, Failure> {
    let name = input.operation.trim().to_owned();
    let parts: Vec<&str> = name.split('/').collect();
    let valid = matches!(
        parts.as_slice(),
        [
            "projects",
            _,
            "locations",
            _,
            "publishers",
            _,
            "models",
            _,
            "operations",
            _
        ]
    ) && parts.iter().all(|part| is_segment(part));
    if !valid {
        return Err(invalid(format!(
            "operation {name}: use the operation generateVideo answered, projects/…/publishers/google/models/<model>/operations/<id>"
        )));
    }
    let model_path = parts[..8].join("/");
    let url = format!(
        "{}/{API_VERSION}/{model_path}:fetchPredictOperation",
        at.base_for(parts[3])?
    );
    let answer: OperationBody = fetch(
        transport,
        PROVIDER,
        Api::post_to(url, &json!({ "operationName": name })),
    )?;
    if let Some(error) = answer.error {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .map_or_else(|| error.to_string(), str::to_owned);
        return Err(Failure::Api(ToolResponse::error(format!(
            "{PROVIDER} could not make the video: {message}"
        ))));
    }
    let mut videos = Vec::new();
    let mut blocks = Vec::new();
    for (index, video) in answer.response.videos.into_iter().enumerate() {
        let mime = video.mime_type.unwrap_or_else(|| "video/mp4".to_owned());
        if let Some(data) = video.bytes_base64_encoded {
            blocks.push(media_block(
                &format!("vertex://videos/{index}"),
                &mime,
                &data,
            ));
            videos.push(VideoInfo {
                mime_type: mime,
                bytes: Some(decoded_len(&data)),
                uri: None,
            });
        } else if let Some(uri) = video.gcs_uri {
            blocks.push(link_block(&uri, &format!("video-{index}"), Some(&mime)));
            videos.push(VideoInfo {
                mime_type: mime,
                bytes: None,
                uri: Some(uri),
            });
        }
    }
    structured_with(
        &Videos {
            operation: name,
            done: answer.done,
            videos,
            filtered_count: answer.response.rai_media_filtered_count,
            filtered_reasons: answer.response.rai_media_filtered_reasons,
        },
        blocks,
    )
}

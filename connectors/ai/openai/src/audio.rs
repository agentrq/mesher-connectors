// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Audio: speech from text (the bytes come back as an audio block), and
//! transcription and translation of audio the agent gives as base64.

use mesher_connectors_kit::media::{Multipart, fetch_bytes, media_block, structured_with};
use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::http::Method;
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::common::Upload;
use crate::{Api, PROVIDER};

/// The speech model unless a call names one.
pub const DEFAULT_SPEECH_MODEL: &str = "gpt-4o-mini-tts";

/// The voice unless a call names one.
pub const DEFAULT_VOICE: &str = "marin";

/// The transcription model unless a call names one.
pub const DEFAULT_TRANSCRIPTION_MODEL: &str = "gpt-transcribe";

/// The only model the translations endpoint takes.
pub const TRANSLATION_MODEL: &str = "whisper-1";

/// `speak`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Speak {
    input: String,
    voice: Option<Value>,
    model: Option<String>,
    instructions: Option<String>,
    response_format: Option<String>,
    speed: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Speech {
    model: String,
    voice: Value,
    mime_type: String,
    bytes: usize,
}

/// Speaks the text: the audio comes back as an audio block.
pub fn speak(
    api: &Api,
    transport: &mut impl Transport,
    input: Speak,
) -> Result<ToolResponse, Failure> {
    let model = input
        .model
        .unwrap_or_else(|| DEFAULT_SPEECH_MODEL.to_owned());
    let voice = input.voice.unwrap_or_else(|| json!(DEFAULT_VOICE));
    let format = input.response_format.unwrap_or_else(|| "mp3".to_owned());
    let mut body =
        json!({ "model": model, "input": input.input, "voice": voice, "response_format": format });
    if let Some(instructions) = input.instructions {
        body["instructions"] = json!(instructions);
    }
    if let Some(speed) = input.speed {
        body["speed"] = json!(speed);
    }
    let request = crate::with_json(
        api.request_accepting(Method::Post, "/audio/speech", "application/octet-stream"),
        &body,
    );
    let audio = fetch_bytes(transport, PROVIDER, request, &speech_mime(&format))?;
    let data = mesher_connectors_kit::media::encode_base64(&audio.body);
    structured_with(
        &Speech {
            model,
            voice,
            bytes: audio.body.len(),
            mime_type: audio.mime.clone(),
        },
        vec![media_block("", &audio.mime, &data)],
    )
}

/// The media type of speech in `format`.
fn speech_mime(format: &str) -> String {
    match format {
        "mp3" => "audio/mpeg".to_owned(),
        "pcm" => "audio/pcm".to_owned(),
        other => format!("audio/{other}"),
    }
}

/// `transcribe`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Transcribe {
    audio: String,
    filename: Option<String>,
    model: Option<String>,
    language: Option<String>,
    languages: Option<Vec<String>>,
    prompt: Option<String>,
    keywords: Option<Vec<String>>,
    response_format: Option<String>,
    temperature: Option<f64>,
    timestamp_granularities: Option<Vec<String>>,
    include: Option<Vec<String>>,
    chunking_strategy: Option<Value>,
    known_speaker_names: Option<Vec<String>>,
    known_speaker_references: Option<Vec<String>>,
}

/// `translate`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Translate {
    audio: String,
    filename: Option<String>,
    model: Option<String>,
    prompt: Option<String>,
    response_format: Option<String>,
    temperature: Option<f64>,
}

/// Transcribes audio in its own language.
pub fn transcribe(
    api: &Api,
    transport: &mut impl Transport,
    input: Transcribe,
) -> Result<ToolResponse, Failure> {
    let model = input
        .model
        .unwrap_or_else(|| DEFAULT_TRANSCRIPTION_MODEL.to_owned());
    let fields = [
        ("language", input.language.map(Value::from)),
        ("languages", input.languages.map(Value::from)),
        ("prompt", input.prompt.map(Value::from)),
        ("keywords", input.keywords.map(Value::from)),
        ("response_format", input.response_format.map(Value::from)),
        ("temperature", input.temperature.map(Value::from)),
        (
            "timestamp_granularities",
            input.timestamp_granularities.map(Value::from),
        ),
        ("include", input.include.map(Value::from)),
        ("chunking_strategy", input.chunking_strategy),
        (
            "known_speaker_names",
            input.known_speaker_names.map(Value::from),
        ),
        (
            "known_speaker_references",
            input.known_speaker_references.map(Value::from),
        ),
    ];
    let audio = (&input.audio, input.filename.as_deref());
    hear(
        api,
        transport,
        "/audio/transcriptions",
        audio,
        &model,
        fields,
    )
}

/// Translates audio into English text.
pub fn translate(
    api: &Api,
    transport: &mut impl Transport,
    input: Translate,
) -> Result<ToolResponse, Failure> {
    let model = input.model.unwrap_or_else(|| TRANSLATION_MODEL.to_owned());
    let fields = [
        ("prompt", input.prompt.map(Value::from)),
        ("response_format", input.response_format.map(Value::from)),
        ("temperature", input.temperature.map(Value::from)),
    ];
    let audio = (&input.audio, input.filename.as_deref());
    hear(api, transport, "/audio/translations", audio, &model, fields)
}

/// Sends `audio` (base64, and its file name) with `fields` to `path`; the
/// answer is the API's JSON, or `{"text"}` for a text format.
fn hear<const N: usize>(
    api: &Api,
    transport: &mut impl Transport,
    path: &str,
    (data, filename): (&String, Option<&str>),
    model: &str,
    fields: [(&str, Option<Value>); N],
) -> Result<ToolResponse, Failure> {
    let file = Upload::decode("audio", data, filename, "audio")?;
    let mut form = Multipart::new()
        .file("file", &file.filename, &file.mime, &file.bytes)
        .text("model", model);
    for (name, value) in fields {
        if let Some(value) = value {
            form = form_field(form, name, &value);
        }
    }
    let request = form.into_request(api.request(Method::Post, path));
    let answer = fetch_bytes(transport, PROVIDER, request, "text/plain")?;
    text_or_json(&answer.mime, &answer.body)
}

/// Adds `value` to `form` as the field `name`, as the SDK sends a form:
/// a list as `name[]` fields, an object as `name[key]` fields.
pub fn form_field(form: Multipart, name: &str, value: &Value) -> Multipart {
    match value {
        Value::Array(items) => items.iter().fold(form, |form, item| {
            form_field(form, &format!("{name}[]"), item)
        }),
        Value::Object(map) => map.iter().fold(form, |form, (key, item)| {
            form_field(form, &format!("{name}[{key}]"), item)
        }),
        other => form.optional(name, Some(other)),
    }
}

/// A transcript: the API's JSON as it is, or `{"text"}` for text.
fn text_or_json(mime: &str, body: &[u8]) -> Result<ToolResponse, Failure> {
    if mime == "application/json" {
        let value: Value = serde_json::from_slice(body).map_err(|err| {
            Failure::Connector(ConnectorError::Upstream(format!(
                "{PROVIDER} sent an answer that could not be read: {err}"
            )))
        })?;
        return structured(&value);
    }
    structured(&json!({ "text": String::from_utf8_lossy(body) }))
}

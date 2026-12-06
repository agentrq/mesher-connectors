// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `speak`: speech from a Gemini TTS model, one voice or two speakers.
//! The audio comes back as an audio block: a WAV file, which the tool
//! builds itself when the model sends raw 16-bit PCM.

use mesher_connectors_kit::media::{decode_base64, encode_base64, media_block, structured_with};
use mesher_connectors_kit::{Failure, Transport, fetch};
use mesher_connectors_vertex::generate::{Answer, GenerateBody};
use mesher_connectors_vertex::{Model, PROVIDER, invalid};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Vertex;

/// The speech model unless a call names one.
pub const DEFAULT_TTS_MODEL: &str = "gemini-3.8-flash-tts";

/// The sample rate of raw PCM whose media type names none.
const DEFAULT_RATE: u32 = 24_000;

/// One speaker of a two-voice script.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Speaker {
    speaker: String,
    voice: String,
}

/// `speak`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Speak {
    text: String,
    model: Option<String>,
    voice: Option<String>,
    #[serde(default)]
    speakers: Vec<Speaker>,
    language_code: Option<String>,
}

/// `speak`'s answer; the audio follows as an audio block.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Speech {
    model: String,
    mime_type: String,
    bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    seconds: Option<f64>,
}

/// Reads `text` aloud.
pub fn speak(
    at: &Vertex,
    transport: &mut impl Transport,
    input: Speak,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model, DEFAULT_TTS_MODEL)?;
    let mut speech = Map::new();
    match (input.voice, input.speakers.is_empty()) {
        (Some(voice), true) => {
            speech.insert("voiceConfig".into(), json!({ "voice": voice }));
        }
        (None, false) => {
            let speakers: Vec<Value> = input
                .speakers
                .into_iter()
                .map(|s| json!({ "speaker": s.speaker, "voiceConfig": { "voice": s.voice } }))
                .collect();
            speech.insert(
                "multiSpeakerVoiceConfig".into(),
                json!({ "speakerVoiceConfigs": speakers }),
            );
        }
        (None, true) => {}
        (Some(_), false) => return Err(invalid("give voice or speakers, not both")),
    }
    if let Some(language) = input.language_code {
        speech.insert("languageCode".into(), json!(language));
    }
    let mut config = Map::new();
    config.insert("responseModalities".into(), json!(["AUDIO"]));
    if !speech.is_empty() {
        config.insert("speechConfig".into(), Value::Object(speech));
    }
    let body = json!({
        "contents": [{ "role": "user", "parts": [{ "text": input.text }] }],
        "generationConfig": config,
    });
    let answer: GenerateBody = fetch(
        transport,
        PROVIDER,
        at.api.post(&model, "generateContent", &body),
    )?;
    let read = Answer::read(model.id.clone(), answer, false);
    let (Some(info), Some(block)) = (read.answer.media.first(), read.blocks.first()) else {
        let blocked = read.answer.block_reason.is_some();
        return Err(Failure::Api(ToolResponse::error(format!(
            "{PROVIDER} sent no audio (finish reason \"{}\"){}",
            read.answer.finish_reason,
            if blocked {
                ": the prompt was blocked"
            } else {
                ""
            }
        ))));
    };
    let mime = info.mime_type.as_str();
    let data = block
        .get("data")
        .or_else(|| block.pointer("/resource/blob"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let bytes = decode_base64("inlineData.data", data)?;
    let (wav, rate) = if is_pcm(mime) {
        let rate = rate_of(mime);
        (wav(&bytes, rate), Some(rate))
    } else {
        (bytes, None)
    };
    let mime_type = if rate.is_some() { "audio/wav" } else { mime };
    #[expect(
        clippy::cast_precision_loss,
        reason = "a length in samples is far below 2^52"
    )]
    let seconds = rate.map(|rate| (wav.len() - 44) as f64 / 2.0 / f64::from(rate));
    let block = media_block("vertex://speech", mime_type, &encode_base64(&wav));
    structured_with(
        &Speech {
            model: model.id,
            mime_type: mime_type.to_owned(),
            bytes: wav.len(),
            seconds,
        },
        vec![block],
    )
}

/// Whether `mime` is raw PCM, such as `audio/L16;codec=pcm;rate=24000`.
fn is_pcm(mime: &str) -> bool {
    let kind = mime.split(';').next().unwrap_or_default().trim();
    kind.eq_ignore_ascii_case("audio/L16") || kind.eq_ignore_ascii_case("audio/pcm")
}

/// The `rate=` of a PCM media type.
fn rate_of(mime: &str) -> u32 {
    mime.split(';')
        .filter_map(|param| param.trim().strip_prefix("rate="))
        .find_map(|rate| rate.parse().ok())
        .unwrap_or(DEFAULT_RATE)
}

/// 16-bit little-endian mono PCM at `rate`, as a WAV file.
fn wav(pcm: &[u8], rate: u32) -> Vec<u8> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the host caps an answer far below 4 GiB"
    )]
    let size = pcm.len() as u32;
    let mut out = Vec::with_capacity(pcm.len() + 44);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&size.saturating_add(36).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&rate.saturating_mul(2).to_le_bytes()); // bytes per second
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

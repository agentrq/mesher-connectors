// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What several tools share: token usage, keeping base64 out of structured
//! content, and media types of files the agent gives as base64.

use mesher_connectors_kit::Failure;
use mesher_connectors_kit::media::decode_base64;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Token usage as the Responses and Chat Completions APIs report it.
#[derive(Debug, Default, Deserialize)]
pub struct RawUsage {
    #[serde(default, alias = "prompt_tokens")]
    input_tokens: u64,
    #[serde(default, alias = "completion_tokens")]
    output_tokens: u64,
    #[serde(default)]
    total_tokens: u64,
    #[serde(alias = "completion_tokens_details")]
    output_tokens_details: Option<OutputDetails>,
}

#[derive(Debug, Deserialize)]
struct OutputDetails {
    #[serde(default)]
    reasoning_tokens: u64,
}

/// Token usage in a tool's answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_field_names,
    reason = "the token counts the API reports, named as it names them"
)]
pub struct Usage {
    input_tokens: u64,
    output_tokens: u64,
    reasoning_tokens: u64,
    total_tokens: u64,
}

impl From<RawUsage> for Usage {
    fn from(raw: RawUsage) -> Self {
        Self {
            input_tokens: raw.input_tokens,
            output_tokens: raw.output_tokens,
            reasoning_tokens: raw.output_tokens_details.map_or(0, |d| d.reasoning_tokens),
            total_tokens: raw.total_tokens,
        }
    }
}

/// The number of bytes the padded base64 `data` decodes to.
#[must_use]
pub fn decoded_len(data: &str) -> usize {
    let padding = data.bytes().rev().take_while(|b| *b == b'=').count();
    (data.len() / 4 * 3).saturating_sub(padding)
}

/// `value` with base64 removed, for structured content: a `data:` URL
/// keeps only its media type and size, and the base64 fields the API
/// sends (`b64_json`, an image generation call's `result`, `file_data`)
/// become a note of their size.
///
/// # Examples
///
/// ```text
/// {"image_url": "data:image/png;base64,iVBO…"} → {"image_url": "data:image/png;base64,<4 bytes, removed>"}
/// ```
#[must_use]
pub fn scrub(mut value: Value) -> Value {
    scrub_in_place(&mut value);
    value
}

fn scrub_in_place(value: &mut Value) {
    match value {
        Value::String(text) => {
            if let Some(short) = shorten_data_url(text) {
                *text = short;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(scrub_in_place),
        Value::Object(map) => {
            let image_call =
                map.get("type").and_then(Value::as_str) == Some("image_generation_call");
            for (key, field) in map.iter_mut() {
                let base64 = matches!(key.as_str(), "b64_json" | "file_data")
                    || (image_call && key == "result");
                match field {
                    Value::String(data) if base64 && !data.starts_with("data:") => {
                        *data = format!("<{} bytes of base64, removed>", decoded_len(data));
                    }
                    other => scrub_in_place(other),
                }
            }
        }
        _ => {}
    }
}

/// `data:<mime>;base64,<data>` as `data:<mime>;base64,<N bytes, removed>`.
fn shorten_data_url(text: &str) -> Option<String> {
    let (head, data) = text.strip_prefix("data:")?.split_once(";base64,")?;
    Some(format!(
        "data:{head};base64,<{} bytes, removed>",
        decoded_len(data.trim())
    ))
}

/// A file the agent gave as base64 (or a `data:` URL): its bytes, name and
/// media type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    /// The decoded bytes.
    pub bytes: Vec<u8>,
    /// The file name the API sees.
    pub filename: String,
    /// Its media type.
    pub mime: String,
}

impl Upload {
    /// Decodes `data` from the input `field`, named `filename` if given,
    /// else `fallback` with the extension of the `data:` URL's type.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] with an invalid input when `data` is not
    /// base64.
    pub fn decode(
        field: &str,
        data: &str,
        filename: Option<&str>,
        fallback: &str,
    ) -> Result<Self, Failure> {
        let bytes = decode_base64(field, data)?;
        let declared = data_url_mime(data).or_else(|| sniff(&bytes).map(str::to_owned));
        let filename = filename.map_or_else(
            || {
                let ext = declared.as_deref().map_or("bin", extension_of);
                format!("{fallback}.{ext}")
            },
            str::to_owned,
        );
        let mime = match (declared, mime_of(&filename)) {
            (Some(mime), _) => mime,
            (None, by_name) => by_name.to_owned(),
        };
        Ok(Self {
            bytes,
            filename,
            mime,
        })
    }
}

/// The media type the first bytes of a file show, for the formats the API
/// takes: images, PDF and audio.
#[must_use]
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let at = |offset: usize, magic: &[u8]| bytes.get(offset..offset + magic.len()) == Some(magic);
    Some(if at(0, b"\x89PNG") {
        "image/png"
    } else if at(0, b"\xFF\xD8\xFF") {
        "image/jpeg"
    } else if at(0, b"GIF8") {
        "image/gif"
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        "image/webp"
    } else if at(0, b"RIFF") && at(8, b"WAVE") {
        "audio/wav"
    } else if at(0, b"%PDF") {
        "application/pdf"
    } else if at(0, b"ID3") || at(0, b"\xFF\xFB") || at(0, b"\xFF\xF3") {
        "audio/mpeg"
    } else if at(0, b"OggS") {
        "audio/ogg"
    } else if at(0, b"fLaC") {
        "audio/flac"
    } else if at(4, b"ftyp") {
        "audio/mp4"
    } else if at(0, b"\x1A\x45\xDF\xA3") {
        "audio/webm"
    } else {
        return None;
    })
}

/// The media type of a `data:<mime>;base64,` URL.
#[must_use]
pub fn data_url_mime(text: &str) -> Option<String> {
    let (mime, _) = text.strip_prefix("data:")?.split_once(";base64,")?;
    (!mime.is_empty()).then(|| mime.to_owned())
}

/// The usual file extension for `mime`.
#[must_use]
pub fn extension_of(mime: &str) -> &str {
    match mime {
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/wav" | "audio/x-wav" => "wav",
        "image/jpeg" => "jpg",
        "image/svg+xml" => "svg",
        "text/plain" => "txt",
        "application/jsonl" | "application/x-ndjson" => "jsonl",
        other => other
            .rsplit('/')
            .next()
            .filter(|ext| ext.bytes().all(|b| b.is_ascii_alphanumeric()))
            .unwrap_or("bin"),
    }
}

/// The media type of a file named `filename`, by its extension.
#[must_use]
pub fn mime_of(filename: &str) -> &'static str {
    let ext = filename
        .rsplit_once('.')
        .map_or_else(String::new, |(_, ext)| ext.to_ascii_lowercase());
    match ext.as_str() {
        "mp3" | "mpga" | "mpeg" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "audio/webm",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "jsonl" => "application/jsonl",
        "txt" | "md" => "text/plain",
        "csv" => "text/csv",
        _ => "application/octet-stream",
    }
}

/// The media type of an image in `format` (`png`, `jpeg`, `svg`…).
#[must_use]
pub fn image_mime(format: Option<&str>) -> String {
    match format.unwrap_or("png") {
        "svg" => "image/svg+xml".to_owned(),
        "jpg" => "image/jpeg".to_owned(),
        other => format!("image/{other}"),
    }
}

/// Whether bytes of `mime` read as text.
#[must_use]
pub fn is_text(mime: &str) -> bool {
    mime.starts_with("text/")
        || matches!(
            mime,
            "application/json" | "application/jsonl" | "application/x-ndjson" | "application/xml"
        )
}

/// The base64 the agent gave in the input `field` as a `data:` URL, which
/// the API fetches like any URL: of its declared type, else the type its
/// bytes show, else `fallback`.
///
/// # Errors
///
/// [`Failure::Connector`] with an invalid input when it is not base64.
pub fn to_data_url(field: &str, data: &str, fallback: &str) -> Result<String, Failure> {
    let bytes = decode_base64(field, data)?;
    let mime = data_url_mime(data)
        .or_else(|| sniff(&bytes).map(str::to_owned))
        .unwrap_or_else(|| fallback.to_owned());
    Ok(format!(
        "data:{mime};base64,{}",
        mesher_connectors_kit::media::encode_base64(&bytes)
    ))
}

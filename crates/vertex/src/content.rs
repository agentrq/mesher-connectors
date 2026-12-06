// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The conversation every tool sends: a prompt or `contents`, the files put
//! before the prompt's text, and the system instruction.

use mesher_connectors_kit::Failure;
use mesher_connectors_kit::media::{decode_base64, encode_base64};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::invalid;

/// A file for the model: a URI the API reads itself (`gs://`, a public
/// https URL, a `YouTube` video) or the bytes, base64.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileInput {
    /// A URI the API reads: `gs://`, or a public http(s) URL.
    pub uri: Option<String>,
    /// The bytes, base64 or a `data:` URL.
    pub data: Option<String>,
    /// The media type; else from the URI's extension or the bytes.
    pub mime_type: Option<String>,
}

impl FileInput {
    /// The file as an API part: `fileData` for a URI, `inlineData` for
    /// bytes. `at` names the input in errors.
    ///
    /// # Errors
    ///
    /// An invalid input the API would refuse.
    pub fn part(&self, at: &str) -> Result<Value, Failure> {
        let given = self
            .mime_type
            .as_deref()
            .map(str::trim)
            .filter(|mime| !mime.is_empty());
        match (&self.uri, &self.data) {
            (Some(uri), None) => {
                let uri = uri.trim();
                if !(uri.starts_with("gs://")
                    || uri.starts_with("https://")
                    || uri.starts_with("http://"))
                {
                    return Err(invalid(format!(
                        "{at}.uri must be a gs:// URI or an http(s) URL"
                    )));
                }
                let mime = given.or_else(|| mime_of_uri(uri)).ok_or_else(|| {
                    invalid(format!("{at} needs mimeType: {uri} does not say its type"))
                })?;
                Ok(json!({ "fileData": { "mimeType": mime, "fileUri": uri } }))
            }
            (None, Some(data)) => {
                let from_url = data
                    .strip_prefix("data:")
                    .and_then(|rest| rest.split_once(";base64,"))
                    .map(|(mime, _)| mime);
                let bytes = decode_base64(&format!("{at}.data"), data)?;
                if bytes.is_empty() {
                    return Err(invalid(format!("{at}.data is empty")));
                }
                let mime = given
                    .or(from_url)
                    .or_else(|| sniff(&bytes))
                    .ok_or_else(|| invalid(format!("{at} needs mimeType")))?;
                Ok(json!({ "inlineData": { "mimeType": mime, "data": encode_base64(&bytes) } }))
            }
            _ => Err(invalid(format!("{at} needs exactly one of uri or data"))),
        }
    }
}

/// The media type of a file, from its first bytes: images, PDF, audio and
/// video the models read.
#[must_use]
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let at = |range: std::ops::Range<usize>| bytes.get(range).unwrap_or_default();
    if bytes.starts_with(b"%PDF") {
        Some("application/pdf")
    } else if bytes.starts_with(b"\x89PNG") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && at(8..12) == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"RIFF") && at(8..12) == b"WAVE" {
        Some("audio/wav")
    } else if bytes.starts_with(b"ID3") || bytes.starts_with(&[0xFF, 0xFB]) {
        Some("audio/mpeg")
    } else if bytes.starts_with(b"fLaC") {
        Some("audio/flac")
    } else if at(4..8) == b"ftyp" {
        Some("video/mp4")
    } else {
        None
    }
}

/// The media type a URI's extension names; a `YouTube` link is a video.
fn mime_of_uri(uri: &str) -> Option<&'static str> {
    let host = uri
        .split_once("://")
        .map_or_default(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or_default())
        .to_ascii_lowercase();
    if host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com") {
        return Some("video/mp4");
    }
    let path = uri.split(['?', '#']).next().unwrap_or_default();
    let name = path.rsplit('/').next().unwrap_or_default();
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match extension.as_str() {
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mpeg" | "mpg" => "video/mpeg",
        _ => return None,
    })
}

/// What every tool asks the model: a prompt or `contents`, with files put
/// before the text of the last user turn, and a system instruction.
#[derive(Debug, Default)]
pub struct Ask {
    /// A prompt: one user turn.
    pub prompt: Option<String>,
    /// A conversation, in the API's `contents` shape.
    pub contents: Option<Vec<Map<String, Value>>>,
    /// The system instruction.
    pub system_instruction: Option<String>,
    /// A file for the model.
    pub file: Option<FileInput>,
    /// More files for the model.
    pub files: Vec<FileInput>,
    /// The input names of `file` and `files`, for errors; default
    /// `file` and `files`.
    pub names: Option<(&'static str, &'static str)>,
}

impl Ask {
    /// The request body's `contents` and `systemInstruction`, in the API's
    /// names.
    ///
    /// # Errors
    ///
    /// An invalid input the API would refuse.
    pub fn body(self) -> Result<Map<String, Value>, Failure> {
        let (one, many) = self.names.unwrap_or(("file", "files"));
        let mut parts = Vec::new();
        if let Some(file) = &self.file {
            parts.push(file.part(one)?);
        }
        for (index, file) in self.files.iter().enumerate() {
            parts.push(file.part(&format!("{many}[{index}]"))?);
        }
        let contents = match (self.prompt, self.contents) {
            (Some(prompt), None) => {
                parts.push(json!({ "text": prompt }));
                vec![json!({ "role": "user", "parts": parts })]
            }
            (None, Some(mut contents)) => {
                if !parts.is_empty() {
                    let last_user = contents
                        .iter()
                        .rposition(|turn| {
                            turn.get("role").and_then(Value::as_str).unwrap_or("user") == "user"
                        })
                        .ok_or_else(|| invalid("files need a user turn in contents"))?;
                    let turn = &mut contents[last_user];
                    if let Some(Value::Array(existing)) = turn.remove("parts") {
                        parts.extend(existing);
                    }
                    turn.insert("parts".into(), Value::Array(parts));
                }
                contents.into_iter().map(Value::Object).collect()
            }
            _ => return Err(invalid("give either prompt or contents")),
        };
        let mut body = Map::new();
        body.insert("contents".into(), Value::Array(contents));
        if let Some(system) = self.system_instruction {
            body.insert(
                "systemInstruction".into(),
                json!({ "parts": [{ "text": system }] }),
            );
        }
        Ok(body)
    }
}

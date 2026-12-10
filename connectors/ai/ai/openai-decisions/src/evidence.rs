// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The evidence every question is about: the request's `input`. The agent
//! gives it as the API takes it (text, or an ordered array of messages and
//! tool calls and outputs), and may add JSON and images, which go in a user
//! message as `input_json` and `input_image` parts.

use std::io;

use mesher_connectors_kit::Failure;
use mesher_connectors_kit::media::{decode_base64, encode_base64};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::invalid;

/// The most bytes of compact UTF-8 JSON an `input_json` part may hold.
pub const MAX_JSON_BYTES: usize = 256 * 1024;

/// How closely the model looks at an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    Low,
    High,
    Auto,
    Original,
}

/// What the agent gave as evidence.
#[derive(Debug)]
pub struct Evidence {
    /// Text, or an array of input items, as the API takes them.
    pub input: Option<Value>,
    /// A JSON object or an array of objects.
    pub json: Option<Value>,
    /// One image as base64 (or a base64 data URL).
    pub image: Option<String>,
    /// Images as http(s) or data URLs.
    pub image_urls: Vec<String>,
    /// The detail level of every image above.
    pub detail: Option<Detail>,
}

impl Evidence {
    /// The request's `input`: `input` as it is when nothing else is given,
    /// else a user message of its text (or after its items) with the JSON
    /// and images as parts.
    pub fn into_input(self) -> Result<Value, Failure> {
        let mut parts = Vec::new();
        if let Some(data) = self.json {
            parts.push(json_part(data)?);
        }
        if let Some(image) = &self.image {
            parts.push(image_part(data_url(image)?, self.detail));
        }
        for (n, url) in self.image_urls.into_iter().enumerate() {
            check_url(&format!("imageUrls[{n}]"), &url)?;
            parts.push(image_part(url, self.detail));
        }
        if self.detail.is_some() && parts.iter().all(|part| part["type"] != "input_image") {
            return Err(invalid("detail applies to image and imageUrls: give one"));
        }
        let mut items = match self.input {
            None if parts.is_empty() => {
                return Err(invalid("give input, json, image or imageUrls"));
            }
            None => Vec::new(),
            Some(Value::String(text)) if parts.is_empty() => return Ok(Value::String(text)),
            Some(Value::String(text)) => {
                parts.insert(0, json!({ "type": "input_text", "text": text }));
                Vec::new()
            }
            Some(Value::Array(items)) => {
                if let Some(n) = items.iter().position(|item| !item.is_object()) {
                    return Err(invalid(format!(
                        "input[{n}] must be an object: a message, a tool call or its output"
                    )));
                }
                items
            }
            Some(_) => return Err(invalid("input must be text or an array of input items")),
        };
        if !parts.is_empty() {
            items.push(json!({ "role": "user", "content": parts }));
        }
        Ok(Value::Array(items))
    }
}

/// An `input_json` part of `data`, after refusing what the API refuses: a
/// value that is not an object or an array of objects, or one too large.
fn json_part(data: Value) -> Result<Value, Failure> {
    let shaped = match &data {
        Value::Object(_) => true,
        Value::Array(items) => items.iter().all(Value::is_object),
        _ => false,
    };
    if !shaped {
        return Err(invalid("json must be an object or an array of objects"));
    }
    let mut size = Count(0);
    // Writing a `Value` to a writer that never fails cannot fail.
    let _ = serde_json::to_writer(&mut size, &data);
    if size.0 > MAX_JSON_BYTES {
        return Err(invalid(format!(
            "json may have {MAX_JSON_BYTES} bytes as compact JSON; it has {}",
            size.0
        )));
    }
    Ok(Value::Object(Map::from_iter([
        ("type".to_owned(), Value::from("input_json")),
        ("data".to_owned(), data),
    ])))
}

/// A writer that only counts the bytes written to it.
pub(crate) struct Count(pub(crate) usize);

impl io::Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An `input_image` part of `url`.
fn image_part(url: String, detail: Option<Detail>) -> Value {
    let mut part = Map::from_iter([
        ("type".to_owned(), Value::from("input_image")),
        ("image_url".to_owned(), Value::String(url)),
    ]);
    if let Some(detail) = detail {
        part.insert("detail".to_owned(), json!(detail));
    }
    Value::Object(part)
}

/// The base64 data URL of the image given as base64, after refusing what
/// is not base64 or not a PNG, JPEG, WEBP or GIF file.
fn data_url(image: &str) -> Result<String, Failure> {
    let bytes = decode_base64("image", image)?;
    let mime =
        image_type(&bytes).ok_or_else(|| invalid("image: give a PNG, JPEG, WEBP or GIF image"))?;
    Ok(format!("data:{mime};base64,{}", encode_base64(&bytes)))
}

/// The media type of an image file, read from its first bytes: the image
/// types OpenAI's models take.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Refuses an image URL the API refuses: one that is neither http(s) nor a
/// data URL. `at` names the field.
pub fn check_url(at: &str, url: &str) -> Result<(), Failure> {
    if ["data:", "https://", "http://"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
    {
        Ok(())
    } else {
        Err(invalid(format!(
            "{at}: give an http(s) URL or a base64 data URL (file ids are not taken)"
        )))
    }
}

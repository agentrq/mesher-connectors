// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Binary data in and out of tools: what a model makes (an image, speech, a
//! video) goes back to the agent as an MCP content block, and what the agent
//! gives as base64 goes to the API as a multipart upload.
//!
//! A tool returns a provider's own link when the provider gives one; the
//! bytes travel in a content block only when the provider gives no link.

use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use mesher_sdk::http::Request;
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{Failure, Transport, refusal};

/// Encodes `bytes` as standard, padded base64.
#[must_use]
pub fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// Decodes the base64 the agent gave in the input `field`, also as a
/// `data:<mime>;base64,` URL, ignoring whitespace.
///
/// # Errors
///
/// [`ConnectorError::InvalidInput`] naming `field` when it is not base64.
pub fn decode_base64(field: &str, text: &str) -> Result<Vec<u8>, ConnectorError> {
    let data = text
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(";base64,"))
        .map_or(text, |(_, data)| data);
    let data: String = data.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    STANDARD
        .decode(data)
        .map_err(|err| ConnectorError::InvalidInput(format!("{field} is not base64: {err}")))
}

/// An MCP content block holding `data`, base64 of media type `mime`: an
/// `image` or `audio` block for those types, else an embedded `resource`
/// with `uri` as its address.
#[must_use]
pub fn media_block(uri: &str, mime: &str, data: &str) -> Value {
    match mime.split('/').next() {
        Some(kind @ ("image" | "audio")) => {
            json!({ "type": kind, "data": data, "mimeType": mime })
        }
        _ => json!({
            "type": "resource",
            "resource": { "uri": uri, "mimeType": mime, "blob": data },
        }),
    }
}

/// An MCP `resource_link` block pointing at `url`, a link the provider
/// gave, named `name`.
#[must_use]
pub fn link_block(url: &str, name: &str, mime: Option<&str>) -> Value {
    let mut block = json!({ "type": "resource_link", "uri": url, "name": name });
    if let Some(mime) = mime {
        block["mimeType"] = json!(mime);
    }
    block
}

/// A tool answer with `value` as structured content (and as its text),
/// followed by `blocks`, such as the [`media_block`]s of what the model
/// made. Keep the bytes out of `value`: the blocks carry them.
///
/// # Errors
///
/// [`Failure::Connector`] when `value` is not a JSON object.
pub fn structured_with(
    value: &impl Serialize,
    blocks: Vec<Value>,
) -> Result<ToolResponse, Failure> {
    let mut response = ToolResponse::structured(value)?;
    if !blocks.is_empty() {
        let mut content: Vec<Value> = serde_json::from_str(&response.content).unwrap_or_default();
        content.extend(blocks);
        response.content = Value::Array(content).to_string();
    }
    Ok(response)
}

/// A 2xx answer's body and media type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bytes {
    /// The body.
    pub body: Vec<u8>,
    /// Its `content-type` without parameters, else `fallback`.
    pub mime: String,
}

/// Sends `request` and returns a 2xx answer's raw body, such as speech
/// audio or a video, with its media type (`fallback` when it has none).
///
/// # Errors
///
/// As [`fetch`](crate::fetch): [`Failure::Api`] outside 2xx, else
/// [`Failure::Connector`] when the request fails.
pub fn fetch_bytes(
    transport: &mut impl Transport,
    provider: &str,
    request: Request,
    fallback: &str,
) -> Result<Bytes, Failure> {
    let response = transport.send(request)?;
    if !(200..300).contains(&response.status) {
        return Err(Failure::Api(ToolResponse::error(refusal(
            provider, &response,
        ))));
    }
    let mime = response
        .header("content-type")
        .and_then(|value| value.split(';').next())
        .map(str::trim)
        .filter(|mime| !mime.is_empty())
        .unwrap_or(fallback)
        .to_owned();
    Ok(Bytes {
        body: response.body,
        mime,
    })
}

/// A `multipart/form-data` body, built part by part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Multipart {
    body: Vec<u8>,
}

/// The boundary between parts: fixed, so tests can compare bodies, and long
/// enough not to occur in a file by chance.
const BOUNDARY: &str = "mesher-connectors-kit-5c1b9e0d7a3f4e21b6d8";

impl Multipart {
    /// An empty form.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the text field `name`.
    #[must_use]
    pub fn text(mut self, name: &str, value: &str) -> Self {
        self.head(name, None, None);
        self.body.extend_from_slice(value.as_bytes());
        self.body.extend_from_slice(b"\r\n");
        self
    }

    /// Adds the text field `name` when `value` is set, as its JSON text
    /// for anything but a string.
    #[must_use]
    pub fn optional(self, name: &str, value: Option<&Value>) -> Self {
        match value {
            None | Some(Value::Null) => self,
            Some(Value::String(text)) => self.text(name, text),
            Some(other) => self.text(name, &other.to_string()),
        }
    }

    /// Adds the file `filename` of media type `mime` as the field `name`.
    #[must_use]
    pub fn file(mut self, name: &str, filename: &str, mime: &str, bytes: &[u8]) -> Self {
        self.head(name, Some(filename), Some(mime));
        self.body.extend_from_slice(bytes);
        self.body.extend_from_slice(b"\r\n");
        self
    }

    fn head(&mut self, name: &str, filename: Option<&str>, mime: Option<&str>) {
        let mut head = format!(
            "--{BOUNDARY}\r\ncontent-disposition: form-data; name=\"{}\"",
            quoted(name)
        );
        if let Some(filename) = filename {
            let _ = write!(head, "; filename=\"{}\"", quoted(filename));
        }
        head.push_str("\r\n");
        if let Some(mime) = mime {
            let _ = write!(head, "content-type: {}\r\n", crate::header_value(mime));
        }
        head.push_str("\r\n");
        self.body.extend_from_slice(head.as_bytes());
    }

    /// `request` with this form as its body and `content-type`.
    #[must_use]
    pub fn into_request(mut self, request: Request) -> Request {
        self.body
            .extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        request
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(self.body)
    }
}

/// `text` safe inside a quoted header parameter: quotes, backslashes and
/// line breaks become `_`.
fn quoted(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '"' | '\\' | '\r' | '\n' => '_',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests;

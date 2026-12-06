// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What the connectors in this repository share.
//!
//! A connector reads its inputs through [`Settings`] and sends through a
//! [`Transport`], so its tools are plain functions that the tests drive with
//! fakes (the `test-util` feature). [`fetch`] sends one request and decodes
//! the answer; a refusal by the API stops the tool with a [`Failure::Api`],
//! which [`finish`] turns into a tool error the model can react to.

use std::fmt::Write as _;

use mesher_sdk::http::{HttpError, Request, Response};
use mesher_sdk::{ConnectorError, ToolResponse, host};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

#[cfg(any(test, feature = "test-util"))]
pub mod fake;
pub mod media;

/// The most characters of an API's error text a tool error repeats.
pub const MAX_ERROR_CHARS: usize = 1000;

/// Sends HTTP requests.
pub trait Transport {
    /// Sends `request` and returns the answer, whatever its status.
    ///
    /// # Errors
    ///
    /// [`HttpError`] when the request cannot be sent or no answer comes.
    fn send(&mut self, request: Request) -> Result<Response, HttpError>;
}

/// The host's HTTP client, which checks the allowlist and adds the stored
/// credential after the request leaves the component.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostTransport;

impl Transport for HostTransport {
    fn send(&mut self, request: Request) -> Result<Response, HttpError> {
        request.send()
    }
}

/// The values a user set for a connector's inputs.
pub trait Settings {
    /// The raw value of the input `key`, if it was set.
    fn get(&self, key: &str) -> Option<String>;

    /// The value of `key`, trimmed; blank counts as unset.
    fn value(&self, key: &str) -> Option<String> {
        self.get(key)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    }

    /// The base URL in `key`, else `default`, without a trailing slash.
    fn base_url(&self, key: &str, default: &str) -> String {
        let base = self.value(key).unwrap_or_else(|| default.to_owned());
        base.trim_end_matches('/').to_owned()
    }
}

/// The inputs the host stores for the connector.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostSettings;

impl Settings for HostSettings {
    fn get(&self, key: &str) -> Option<String> {
        host::config(key)
    }
}

/// Why a tool stopped before it had an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The call itself failed: bad input, no network, an unreadable answer.
    Connector(ConnectorError),
    /// The API refused: a tool error that says why, for the model to act on.
    Api(ToolResponse),
}

impl From<ConnectorError> for Failure {
    fn from(err: ConnectorError) -> Self {
        Self::Connector(err)
    }
}

impl From<HttpError> for Failure {
    fn from(err: HttpError) -> Self {
        Self::Connector(err.into())
    }
}

/// The tool's result: an API refusal becomes a tool error, so the model sees
/// it, and every other failure stays an error of the call.
///
/// # Errors
///
/// The [`ConnectorError`] of a [`Failure::Connector`].
pub fn finish(result: Result<ToolResponse, Failure>) -> Result<ToolResponse, ConnectorError> {
    match result {
        Ok(response) | Err(Failure::Api(response)) => Ok(response),
        Err(Failure::Connector(err)) => Err(err),
    }
}

/// Sends `request` and decodes a 2xx JSON answer.
///
/// # Errors
///
/// - [`Failure::Api`] when the API answers outside 2xx, saying what
///   `provider` answered.
/// - [`Failure::Connector`] with [`ConnectorError::Upstream`] when the
///   request fails or the answer is not the JSON expected.
pub fn fetch<T: DeserializeOwned>(
    transport: &mut impl Transport,
    provider: &str,
    request: Request,
) -> Result<T, Failure> {
    let response = transport.send(request)?;
    if !(200..300).contains(&response.status) {
        return Err(Failure::Api(ToolResponse::error(refusal(
            provider, &response,
        ))));
    }
    serde_json::from_slice(&response.body).map_err(|err| {
        Failure::Connector(ConnectorError::Upstream(format!(
            "{provider} sent an answer that could not be read: {err}"
        )))
    })
}

/// A tool answer with `value` as structured content (and as its text).
///
/// # Errors
///
/// [`Failure::Connector`] when `value` is not a JSON object.
pub fn structured(value: &impl Serialize) -> Result<ToolResponse, Failure> {
    Ok(ToolResponse::structured(value)?)
}

/// What an API's refusal says, for a tool error: its status and the error
/// message it sent (`error.message`, a `detail`, else the body), cut to
/// [`MAX_ERROR_CHARS`].
#[must_use]
pub fn refusal(provider: &str, response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let message = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|value| error_message(&value))
        .unwrap_or_else(|| body.trim().to_owned());
    let mut text = format!("{provider} answered {}", response.status);
    if !message.is_empty() {
        let _ = write!(text, ": {}", cut(&message, MAX_ERROR_CHARS));
    }
    text
}

/// The message in an error body: `{"error": {"message"}}` (as `OpenAI`
/// and Anthropic send it), `{"error": "…"}`, `{"message": "…"}` (as
/// some gateways send it) or `{"detail": …}` (as `TypeSafe` sends it),
/// where a validation `detail` is a list of `{"loc", "msg"}` and another
/// `detail` object may hold a `message`, as a refused key's does.
fn error_message(value: &Value) -> Option<String> {
    if let Some(error) = value.get("error") {
        return error
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| error.as_str())
            .map(str::to_owned);
    }
    if let Some(message) = value.get("message").and_then(Value::as_str) {
        return Some(message.to_owned());
    }
    match value.get("detail")? {
        Value::String(text) => Some(text.clone()),
        Value::Array(items) => Some(
            items
                .iter()
                .map(|item| {
                    let at = item.get("loc").map_or_default(Value::to_string);
                    let msg = item.get("msg").and_then(Value::as_str).unwrap_or_default();
                    format!("{at} {msg}").trim().to_owned()
                })
                .collect::<Vec<_>>()
                .join("; "),
        ),
        other => Some(error_message(other).unwrap_or_else(|| other.to_string())),
    }
}

/// The first `max` characters of `text`, with an ellipsis when cut.
#[must_use]
pub fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// Percent-encodes `text` for a path segment or a query value: everything
/// but RFC 3986's unreserved characters.
#[must_use]
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// `url` with a query string of the `pairs` that have a value, encoded.
#[must_use]
pub fn with_query<'a>(
    url: &str,
    pairs: impl IntoIterator<Item = (&'a str, Option<String>)>,
) -> String {
    let mut out = url.to_owned();
    let mut separator = '?';
    for (key, value) in pairs {
        if let Some(value) = value {
            let _ = write!(out, "{separator}{key}={}", encode(&value));
            separator = '&';
        }
    }
    out
}

/// `value` with carriage returns and line feeds removed, safe in a header.
#[must_use]
pub fn header_value(value: &str) -> String {
    value
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n'))
        .collect()
}

#[cfg(test)]
mod tests;

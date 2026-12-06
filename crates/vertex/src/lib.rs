// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What the Vertex AI connectors (`google-vertex` and `google-vertex-key`)
//! share: the conversation a tool sends (a prompt or `contents`, files and
//! the system instruction), `generateContent` and `countTokens`, the
//! reading of a Gemini answer, and images from the Gemini image models.
//!
//! The connectors differ in where a model lives: an API key reaches the
//! project-less `publishers/<publisher>/models/<id>` paths, a signed-in
//! user the ones under `projects/<project>/locations/<location>/`. [`Api`]
//! holds that prefix, so every tool here works for both.

use mesher_connectors_kit::Failure;
use mesher_sdk::ConnectorError;
use mesher_sdk::http::Request;
use serde_json::Value;

pub mod content;
pub mod generate;
pub mod image;

/// The API version every path is under unless a tool says otherwise.
pub const API_VERSION: &str = "v1";

/// The text model unless a call or the `default_model` input names one.
pub const DEFAULT_MODEL: &str = "gemini-3.8-flash";

/// The image model unless a call or the `image_model` input names one.
pub const DEFAULT_IMAGE_MODEL: &str = "gemini-3.1-flash-image";

/// The name tool errors give the API.
pub const PROVIDER: &str = "Vertex AI";

/// Where the API is, the prefix its model paths take, and the models a
/// call uses when it names none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Api {
    /// The base URL, without a trailing slash.
    pub base: String,
    /// What goes before `publishers/…`: empty, or
    /// `projects/<project>/locations/<location>/`.
    pub parent: String,
    /// The model text tools use when a call names none.
    pub text_model: String,
    /// The model `generateImage` uses when a call names none.
    pub image_model: String,
}

impl Api {
    /// The URL of `path` under the parent, in API `version`.
    #[must_use]
    pub fn url(&self, version: &str, path: &str) -> String {
        format!("{}/{version}/{}{path}", self.base, self.parent)
    }

    /// A POST of `body` as JSON to `url`.
    ///
    /// # Panics
    ///
    /// Never: every body is a JSON value, which always encodes.
    #[must_use]
    pub fn post_to(url: String, body: &Value) -> Request {
        Request::post(url)
            .json(body)
            .expect("request bodies always encode as JSON")
            .header("accept", "application/json")
    }

    /// A POST of `body` as JSON to `model`'s `method`, such as
    /// `generateContent`.
    #[must_use]
    pub fn post(&self, model: &Model, method: &str, body: &Value) -> Request {
        Self::post_to(
            self.url(API_VERSION, &format!("{}:{method}", model.path)),
            body,
        )
    }
}

/// A model checked before anything is sent: its id, as answers name it,
/// its publisher, and its resource path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// The id, such as `gemini-3.8-flash`.
    pub id: String,
    /// The publisher, such as `google` or `anthropic`.
    pub publisher: String,
    /// `publishers/<publisher>/models/<id>`.
    pub path: String,
}

impl Model {
    /// The model `given` names, else `default`: a bare id such as
    /// `gemini-3.1-flash` (a Google model), or a full
    /// `publishers/<publisher>/models/<id>` name.
    ///
    /// # Errors
    ///
    /// An invalid input when the name is neither.
    pub fn pick(given: Option<String>, default: &str) -> Result<Self, Failure> {
        let name = given.unwrap_or_else(|| default.to_owned());
        let (publisher, id) = match name.strip_prefix("publishers/") {
            Some(rest) => match rest.split_once("/models/") {
                Some((publisher, id)) => (publisher.to_owned(), id.to_owned()),
                None => {
                    return Err(invalid(format!(
                        "model {name}: use an id or publishers/<publisher>/models/<id>"
                    )));
                }
            },
            None => ("google".to_owned(), name.clone()),
        };
        if !is_name(&publisher) || !is_name(&id) {
            return Err(invalid(format!(
                "model {name}: use an id such as {DEFAULT_MODEL} or publishers/<publisher>/models/<id>"
            )));
        }
        Ok(Self {
            path: format!("publishers/{publisher}/models/{id}"),
            publisher,
            id,
        })
    }
}

/// Whether `part` is a safe resource-name segment: letters, digits and
/// `-._@`, not empty.
#[must_use]
pub fn is_name(part: &str) -> bool {
    !part.is_empty()
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'@'))
}

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

#[cfg(test)]
mod tests;

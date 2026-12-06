// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Google's Gemini models on Vertex AI (now the Gemini Enterprise Agent
//! Platform) through an API key: an express-mode key, or a key bound to a
//! service account. Text or JSON from `generateContent` with files, Google
//! Search grounding, code execution, URL context, function calling and
//! thinking; token counts; images from the Gemini image models.
//!
//! Google documents API keys for `generateContent` and `countTokens` only,
//! on the project-less `publishers/google/models` paths, so every tool is
//! one of those two. The host adds the key as the `x-goog-api-key` header
//! after a request leaves the component, so this code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::Request;
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod content;
mod generate;
mod image;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise: the global
/// endpoint, the one express mode serves.
pub const DEFAULT_BASE_URL: &str = "https://aiplatform.googleapis.com";

/// The API version every path is under.
pub const API_VERSION: &str = "v1";

/// The text model unless a call or the `default_model` input names one.
pub const DEFAULT_MODEL: &str = "gemini-3.8-flash";

/// The image model unless a call or the `image_model` input names one.
pub const DEFAULT_IMAGE_MODEL: &str = "gemini-3.1-flash-image";

/// The name tool errors give the API.
const PROVIDER: &str = "Vertex AI";

/// The connector.
#[derive(Debug)]
pub struct GoogleVertexKey;

impl Connector for GoogleVertexKey {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GoogleVertexKey);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    GenerateContent,
    CountTokens,
    GenerateImage,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "generateContent" => Ok(Self::GenerateContent),
            "countTokens" => Ok(Self::CountTokens),
            "generateImage" => Ok(Self::GenerateImage),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let api = Api::new(settings);
    match tool {
        Tool::GenerateContent => generate::generate_content(&api, transport, request.json()?),
        Tool::CountTokens => generate::count_tokens(&api, transport, request.json()?),
        Tool::GenerateImage => image::generate_image(&api, transport, request.json()?),
    }
}

/// Where the API is, and the models a call uses when it names none.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    text_model: String,
    image_model: String,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        let model =
            |key: &str, default: &str| settings.value(key).unwrap_or_else(|| default.to_owned());
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            text_model: model("default_model", DEFAULT_MODEL),
            image_model: model("image_model", DEFAULT_IMAGE_MODEL),
        }
    }

    /// A POST of `body` as JSON to `model`'s `method`, such as
    /// `generateContent`.
    ///
    /// # Panics
    ///
    /// Never: every body is a JSON value, which always encodes.
    fn post(&self, model: &Model, method: &str, body: &serde_json::Value) -> Request {
        Request::post(format!(
            "{}/{API_VERSION}/{}:{method}",
            self.base, model.path
        ))
        .json(body)
        .expect("request bodies always encode as JSON")
        .header("accept", "application/json")
    }
}

/// A model checked before anything is sent: its id, as answers name it,
/// and its resource path.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Model {
    id: String,
    path: String,
}

impl Model {
    /// The model `given` names, else `default`: a bare id such as
    /// `gemini-3.1-flash` (a Google model), or a full
    /// `publishers/<publisher>/models/<id>` name.
    fn pick(given: Option<String>, default: &str) -> Result<Self, Failure> {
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
        let valid = |part: &str| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'@'))
        };
        if !valid(&publisher) || !valid(&id) {
            return Err(invalid(format!(
                "model {name}: use an id such as {DEFAULT_MODEL} or publishers/<publisher>/models/<id>"
            )));
        }
        Ok(Self {
            path: format!("publishers/{publisher}/models/{id}"),
            id,
        })
    }
}

/// Input the API would refuse, refused before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

#[cfg(test)]
mod tests;

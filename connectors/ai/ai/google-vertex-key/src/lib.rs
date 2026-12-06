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
use mesher_connectors_vertex::{Api, generate, image};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

pub use mesher_connectors_vertex::{DEFAULT_IMAGE_MODEL, DEFAULT_MODEL};

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise: the global
/// endpoint, the one express mode serves.
pub const DEFAULT_BASE_URL: &str = "https://aiplatform.googleapis.com";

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
    let api = api(settings);
    match tool {
        Tool::GenerateContent => generate::generate_content(&api, transport, request.json()?),
        Tool::CountTokens => generate::count_tokens(&api, transport, request.json()?),
        Tool::GenerateImage => image::generate_image(&api, transport, request.json()?),
    }
}

/// Where the API is, on the project-less paths an API key reaches, and the
/// models a call uses when it names none.
fn api(settings: &impl Settings) -> Api {
    let model =
        |key: &str, default: &str| settings.value(key).unwrap_or_else(|| default.to_owned());
    Api {
        base: settings.base_url("base_url", DEFAULT_BASE_URL),
        parent: String::new(),
        text_model: model("default_model", DEFAULT_MODEL),
        image_model: model("image_model", DEFAULT_IMAGE_MODEL),
    }
}

#[cfg(test)]
mod tests;

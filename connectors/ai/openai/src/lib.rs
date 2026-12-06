// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! OpenAI models through the user's API key: the Responses API for text and
//! JSON, embeddings, moderation and the model list.
//!
//! The host adds the key as `Authorization: Bearer …` after a request
//! leaves the component, so this code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, finish, header_value,
};
use mesher_sdk::http::Request;
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod tools;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";

/// The name tool errors give the API.
const PROVIDER: &str = "OpenAI";

/// The connector.
#[derive(Debug)]
pub struct OpenAi;

impl Connector for OpenAi {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(OpenAi);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    CreateResponse,
    CreateEmbeddings,
    Moderate,
    ListModels,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "createResponse" => Ok(Self::CreateResponse),
            "createEmbeddings" => Ok(Self::CreateEmbeddings),
            "moderate" => Ok(Self::Moderate),
            "listModels" => Ok(Self::ListModels),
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
        Tool::CreateResponse => tools::create_response(&api, transport, request.json()?),
        Tool::CreateEmbeddings => tools::create_embeddings(&api, transport, &request.json()?),
        Tool::Moderate => tools::moderate(&api, transport, &request.json()?),
        Tool::ListModels => tools::list_models(&api, transport, &request.json()?),
    }
}

/// Where the API is and what every request carries.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    organization: Option<String>,
    project: Option<String>,
    default_model: Option<String>,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            organization: settings.value("organization"),
            project: settings.value("project"),
            default_model: settings.value("default_model"),
        }
    }

    /// A GET of `path` under the base URL.
    fn get(&self, path: &str) -> Request {
        self.headers(Request::get(format!("{}{path}", self.base)))
    }

    /// A POST of `body` as JSON to `path` under the base URL.
    ///
    /// # Panics
    ///
    /// Never: every body is a derived `Serialize` of strings, numbers and
    /// JSON values, which always encodes.
    fn post(&self, path: &str, body: &impl serde::Serialize) -> Request {
        let request = Request::post(format!("{}{path}", self.base))
            .json(body)
            .expect("request bodies always encode as JSON");
        self.headers(request)
    }

    fn headers(&self, request: Request) -> Request {
        let mut request = request.header("accept", "application/json");
        if let Some(organization) = &self.organization {
            request = request.header("openai-organization", header_value(organization));
        }
        if let Some(project) = &self.project {
            request = request.header("openai-project", header_value(project));
        }
        request
    }
}

#[cfg(test)]
mod tests;

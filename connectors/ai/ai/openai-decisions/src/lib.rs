// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! OpenAI's Decisions API (`POST /v1/decisions`) through the user's API
//! key: typed answers about text, JSON, images and conversations, as the
//! probability that a statement is true, a pick among choices or a score
//! on ordered levels.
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

mod evidence;
mod questions;
mod tools;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";

/// The model asked unless a call or the `default_model` input names one:
/// the only one the Decisions API takes.
pub const DEFAULT_MODEL: &str = "gpt-6-luna";

/// The name tool errors give the API.
const PROVIDER: &str = "OpenAI";

/// The connector.
#[derive(Debug)]
pub struct OpenAiDecisions;

impl Connector for OpenAiDecisions {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(OpenAiDecisions);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Check,
    Classify,
    Score,
    Ask,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "check" => Ok(Self::Check),
            "classify" => Ok(Self::Classify),
            "score" => Ok(Self::Score),
            "ask" => Ok(Self::Ask),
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
        Tool::Check => tools::check(&api, transport, request.json()?),
        Tool::Classify => tools::classify(&api, transport, request.json()?),
        Tool::Score => tools::score(&api, transport, request.json()?),
        Tool::Ask => tools::ask(&api, transport, request.json()?),
    }
}

/// Where the API is, what every request carries and the model asked by
/// default.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    organization: Option<String>,
    project: Option<String>,
    default_model: String,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            organization: settings.value("organization"),
            project: settings.value("project"),
            default_model: settings
                .value("default_model")
                .unwrap_or_else(|| DEFAULT_MODEL.to_owned()),
        }
    }

    /// A POST of `body` as JSON to `path` under the base URL, with the
    /// organization and project headers when they are set.
    ///
    /// # Panics
    ///
    /// Never: every body is a derived `Serialize` of strings, numbers and
    /// JSON values, which always encodes.
    fn post(&self, path: &str, body: &impl serde::Serialize) -> Request {
        let mut request = Request::post(format!("{}{path}", self.base))
            .json(body)
            .expect("request bodies always encode as JSON")
            .header("accept", "application/json");
        if let Some(organization) = &self.organization {
            request = request.header("openai-organization", header_value(organization));
        }
        if let Some(project) = &self.project {
            request = request.header("openai-project", header_value(project));
        }
        request
    }
}

/// The refusal of input the API would refuse, before anything is sent.
fn invalid(why: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(why.into()))
}

#[cfg(test)]
mod tests;

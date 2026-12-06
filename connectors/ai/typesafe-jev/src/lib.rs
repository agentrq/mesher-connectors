// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! TypeSafe's Jev decision models through the user's API key: typed
//! answers about a text, JSON or image state, as yes/no probabilities, a
//! pick among options, a score on a rubric or a box around something in a
//! picture.
//!
//! The host adds the key as `Authorization: Bearer` after a request leaves
//! the component, so this code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::Request;
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod images;
mod tools;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.typesafe.ai";

/// The model asked unless a call or the `default_model` input names one.
pub const DEFAULT_MODEL: &str = "jev-latest";

/// The name tool errors give the API.
const PROVIDER: &str = "TypeSafe";

/// The connector.
#[derive(Debug)]
pub struct TypeSafeJev;

impl Connector for TypeSafeJev {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(TypeSafeJev);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Check,
    Classify,
    Score,
    Locate,
    Ask,
    ListModels,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "check" => Ok(Self::Check),
            "classify" => Ok(Self::Classify),
            "score" => Ok(Self::Score),
            "locate" => Ok(Self::Locate),
            "ask" => Ok(Self::Ask),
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
        Tool::Check => tools::check(&api, transport, request.json()?),
        Tool::Classify => tools::classify(&api, transport, request.json()?),
        Tool::Score => tools::score(&api, transport, request.json()?),
        Tool::Locate => tools::locate(&api, transport, request.json()?),
        Tool::Ask => tools::ask(&api, transport, &request.json()?),
        Tool::ListModels => tools::list_models(&api, transport, &request.json()?),
    }
}

/// Where the API is and the model asked by default.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    default_model: String,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            default_model: settings
                .value("default_model")
                .unwrap_or_else(|| DEFAULT_MODEL.to_owned()),
        }
    }

    /// A GET of `path` under the base URL.
    fn get(&self, path: &str) -> Request {
        Request::get(format!("{}{path}", self.base)).header("accept", "application/json")
    }

    /// A POST of `body` as JSON to `path` under the base URL.
    ///
    /// # Panics
    ///
    /// Never: every body is a derived `Serialize` of strings, maps and JSON
    /// values, which always encodes.
    fn post(&self, path: &str, body: &impl serde::Serialize) -> Request {
        Request::post(format!("{}{path}", self.base))
            .json(body)
            .expect("request bodies always encode as JSON")
            .header("accept", "application/json")
    }
}

#[cfg(test)]
mod tests;

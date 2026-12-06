// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Anthropic's Claude models through the user's API key: the Messages API
//! (text, JSON, images and documents, server tools, citations and tool use),
//! token counts, models, Message Batches, the Files API and Skills.
//!
//! The host adds the key as the `x-api-key` header after a request leaves
//! the component, so this code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::media::Multipart;
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, finish, header_value,
};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod tools;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// The API version every request asks for.
pub const API_VERSION: &str = "2026-10-21";

/// The name tool errors give the API.
const PROVIDER: &str = "Anthropic";

/// The connector.
#[derive(Debug)]
pub struct Anthropic;

impl Connector for Anthropic {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Anthropic);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    CreateMessage,
    CountTokens,
    ListModels,
    GetModel,
    MessageBatches,
    Files,
    Skills,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "createMessage" => Ok(Self::CreateMessage),
            "countTokens" => Ok(Self::CountTokens),
            "listModels" => Ok(Self::ListModels),
            "getModel" => Ok(Self::GetModel),
            "messageBatches" => Ok(Self::MessageBatches),
            "files" => Ok(Self::Files),
            "skills" => Ok(Self::Skills),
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
        Tool::CreateMessage => tools::messages::create_message(&api, transport, request.json()?),
        Tool::CountTokens => tools::messages::count_tokens(&api, transport, request.json()?),
        Tool::ListModels => tools::models::list_models(&api, transport, &request.json()?),
        Tool::GetModel => tools::models::get_model(&api, transport, &request.json()?),
        Tool::MessageBatches => tools::batches::message_batches(&api, transport, request.json()?),
        Tool::Files => tools::files::files(&api, transport, request.json()?),
        Tool::Skills => tools::skills::skills(&api, transport, &request.json()?),
    }
}

/// Where the API is and what every request carries.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    default_model: Option<String>,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            default_model: settings.value("default_model"),
        }
    }

    /// The absolute URL of `path` under the base URL.
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// A GET of `path` under the base URL.
    fn get(&self, path: &str) -> Request {
        Self::headers(Request::get(self.url(path)), "application/json")
    }

    /// A GET of the raw bytes at `path`, such as a file's content.
    fn get_bytes(&self, path: &str) -> Request {
        Self::headers(Request::get(self.url(path)), "application/binary")
    }

    /// A DELETE of `path` under the base URL.
    fn delete(&self, path: &str) -> Request {
        Self::headers(
            Request::new(Method::Delete, self.url(path)),
            "application/json",
        )
    }

    /// A POST of `body` as JSON to `path` under the base URL.
    ///
    /// # Panics
    ///
    /// Never: every body is a derived `Serialize` of strings, numbers and
    /// JSON values, which always encodes.
    fn post(&self, path: &str, body: &impl serde::Serialize) -> Request {
        let request = Request::post(self.url(path))
            .json(body)
            .expect("request bodies always encode as JSON");
        Self::headers(request, "application/json")
    }

    /// A POST without a body to `path`, such as a cancel.
    fn post_empty(&self, path: &str) -> Request {
        Self::headers(Request::post(self.url(path)), "application/json")
    }

    /// A POST of `form` as `multipart/form-data` to `path`.
    fn post_form(&self, path: &str, form: Multipart) -> Request {
        Self::headers(
            form.into_request(Request::post(self.url(path))),
            "application/json",
        )
    }

    fn headers(request: Request, accept: &str) -> Request {
        request
            .header("accept", accept)
            .header("anthropic-version", API_VERSION)
    }
}

/// `request` with the `anthropic-beta` header naming `betas`, if any.
fn with_betas(request: Request, betas: &[String]) -> Request {
    if betas.is_empty() {
        request
    } else {
        request.header("anthropic-beta", header_value(&betas.join(",")))
    }
}

#[cfg(test)]
mod tests;

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! OpenAI through the user's API key: the Responses API with its built-in
//! tools, chat completions, decisions, embeddings, moderation, images,
//! speech and transcription, and the resources around them (files, vector
//! stores, batches, fine-tuning, containers, conversations).
//!
//! The host adds the key as `Authorization: Bearer …` after a request
//! leaves the component, so this code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, finish, header_value,
};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod actions;
mod audio;
mod chat;
mod common;
mod images;
mod responses;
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
    Responses,
    Conversations,
    CreateChatCompletion,
    ChatCompletions,
    Decide,
    CreateEmbeddings,
    Moderate,
    ListModels,
    GenerateImage,
    EditImage,
    CheckProvenance,
    Speak,
    Transcribe,
    Translate,
    Files,
    VectorStores,
    Batches,
    FineTuning,
    Containers,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "createResponse" => Self::CreateResponse,
            "responses" => Self::Responses,
            "conversations" => Self::Conversations,
            "createChatCompletion" => Self::CreateChatCompletion,
            "chatCompletions" => Self::ChatCompletions,
            "decide" => Self::Decide,
            "createEmbeddings" => Self::CreateEmbeddings,
            "moderate" => Self::Moderate,
            "listModels" => Self::ListModels,
            "generateImage" => Self::GenerateImage,
            "editImage" => Self::EditImage,
            "checkProvenance" => Self::CheckProvenance,
            "speak" => Self::Speak,
            "transcribe" => Self::Transcribe,
            "translate" => Self::Translate,
            "files" => Self::Files,
            "vectorStores" => Self::VectorStores,
            "batches" => Self::Batches,
            "fineTuning" => Self::FineTuning,
            "containers" => Self::Containers,
            other => return Err(ConnectorError::NotFound(format!("no tool {other}"))),
        })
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
    let api = &api;
    match tool {
        Tool::CreateResponse => responses::create_response(api, transport, request.json()?),
        Tool::CreateChatCompletion => chat::create_chat_completion(api, transport, request.json()?),
        Tool::Decide => chat::decide(api, transport, &request.json()?),
        Tool::CreateEmbeddings => tools::create_embeddings(api, transport, &request.json()?),
        Tool::Moderate => tools::moderate(api, transport, request.json()?),
        Tool::ListModels => tools::list_models(api, transport, &request.json()?),
        Tool::GenerateImage => images::generate_image(api, transport, request.json()?),
        Tool::EditImage => images::edit_image(api, transport, request.json()?),
        Tool::CheckProvenance => images::check_provenance(api, transport, &request.json()?),
        Tool::Speak => audio::speak(api, transport, request.json()?),
        Tool::Transcribe => audio::transcribe(api, transport, request.json()?),
        Tool::Translate => audio::translate(api, transport, request.json()?),
        Tool::Responses
        | Tool::Conversations
        | Tool::ChatCompletions
        | Tool::Files
        | Tool::VectorStores
        | Tool::Batches
        | Tool::FineTuning
        | Tool::Containers => actions::run(tool, api, transport, request.json()?),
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

    /// The full URL of `path` under the base URL.
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// A GET of `path` under the base URL.
    fn get(&self, path: &str) -> Request {
        self.request(Method::Get, path)
    }

    /// A request of `path` under the base URL, answered with JSON.
    fn request(&self, method: Method, path: &str) -> Request {
        self.request_accepting(method, path, "application/json")
    }

    /// A request of `path` under the base URL, answered as `accept`.
    fn request_accepting(&self, method: Method, path: &str, accept: &str) -> Request {
        let mut request = Request::new(method, self.url(path)).header("accept", accept);
        if let Some(organization) = &self.organization {
            request = request.header("openai-organization", header_value(organization));
        }
        if let Some(project) = &self.project {
            request = request.header("openai-project", header_value(project));
        }
        request
    }

    /// A POST of `body` as JSON to `path` under the base URL.
    fn post(&self, path: &str, body: &impl serde::Serialize) -> Request {
        with_json(self.request(Method::Post, path), body)
    }
}

/// `request` with `body` as JSON.
///
/// # Panics
///
/// Never: every body is a derived `Serialize` of strings, numbers and JSON
/// values, or a JSON value itself, which always encodes.
fn with_json(request: Request, body: &impl serde::Serialize) -> Request {
    request
        .json(body)
        .expect("request bodies always encode as JSON")
}

/// The refusal of input the API would refuse, before anything is sent.
fn invalid(why: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(why.into()))
}

#[cfg(test)]
mod tests;

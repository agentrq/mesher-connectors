// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Google Vertex AI (now the Gemini Enterprise Agent Platform) through a
//! Google sign-in with the connector's own OAuth client: Gemini text,
//! JSON, files, tools and thinking; token counts and lists; embeddings;
//! Gemini and Imagen images; speech; Veo video; partner models through the
//! OpenAI-compatible chat endpoint and Claude through `rawPredict`; and
//! the models, batch jobs, context caches and tuning jobs of the project.
//!
//! Every call goes to `projects/<project>/locations/<location>/…` on the
//! location's host. The host adds the signed-in user's access token after
//! a request leaves the component, so this code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_connectors_vertex::{Api, DEFAULT_IMAGE_MODEL, DEFAULT_MODEL, Model, generate, invalid};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

mod admin;
mod chat;
mod claude;
mod count;
mod embed;
mod imagen;
mod speak;
mod video;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The OAuth scope the sign-in asks for, as the manifest's `auth` names
/// it: `cloud-platform`, because batches, caches, `computeTokens` and v1
/// `countTokens` accept no narrower one.
pub const SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";

/// The global endpoint's host: the `base_url` input's default.
pub const GLOBAL_BASE_URL: &str = "https://aiplatform.googleapis.com";

/// The location unless the `location` input or a call names one.
pub const DEFAULT_LOCATION: &str = "global";

/// The regions with a `<region>-aiplatform.googleapis.com` host, as
/// Google's generative AI locations page lists them; the manifest allows
/// each host.
pub const REGIONS: [&str; 29] = [
    "us-west1",
    "us-west4",
    "us-central1",
    "us-east1",
    "us-east4",
    "us-east5",
    "us-south1",
    "northamerica-northeast1",
    "southamerica-east1",
    "europe-west1",
    "europe-west2",
    "europe-west3",
    "europe-west4",
    "europe-west6",
    "europe-west8",
    "europe-west9",
    "europe-north1",
    "europe-central2",
    "europe-southwest1",
    "asia-east1",
    "asia-east2",
    "asia-northeast1",
    "asia-northeast3",
    "asia-south1",
    "asia-southeast1",
    "australia-southeast1",
    "me-west1",
    "me-central1",
    "me-central2",
];

/// The connector.
#[derive(Debug)]
pub struct GoogleVertex;

impl Connector for GoogleVertex {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GoogleVertex);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    GenerateContent,
    CountTokens,
    Embed,
    GenerateImage,
    EditImage,
    UpscaleImage,
    Speak,
    GenerateVideo,
    GetVideo,
    ChatCompletions,
    CreateClaudeMessage,
    Models,
    Batches,
    Caches,
    Tunings,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "generateContent" => Self::GenerateContent,
            "countTokens" => Self::CountTokens,
            "embed" => Self::Embed,
            "generateImage" => Self::GenerateImage,
            "editImage" => Self::EditImage,
            "upscaleImage" => Self::UpscaleImage,
            "speak" => Self::Speak,
            "generateVideo" => Self::GenerateVideo,
            "getVideo" => Self::GetVideo,
            "chatCompletions" => Self::ChatCompletions,
            "createClaudeMessage" => Self::CreateClaudeMessage,
            "models" => Self::Models,
            "batches" => Self::Batches,
            "caches" => Self::Caches,
            "tunings" => Self::Tunings,
            other => return Err(ConnectorError::NotFound(format!("no tool {other}"))),
        })
    }
}

/// Runs the tool `request` names. Every tool takes a `location`, which is
/// taken out of the input before the tool reads the rest.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut body: Map<String, Value> = request.json()?;
    let location = match body.remove("location") {
        None | Some(Value::Null) => None,
        Some(Value::String(location)) => Some(location),
        Some(_) => return Err(invalid("location must be a string, such as us-central1")),
    };
    let at = Vertex::new(settings, location)?;
    let input = Value::Object(body);
    match tool {
        Tool::GenerateContent => generate::generate_content(&at.api, transport, parse(input)?),
        Tool::CountTokens => count::count_tokens(&at, transport, parse(input)?),
        Tool::Embed => embed::embed(&at, transport, parse(input)?),
        Tool::GenerateImage => imagen::generate_image(&at, transport, parse(input)?),
        Tool::EditImage => imagen::edit_image(&at, transport, parse(input)?),
        Tool::UpscaleImage => imagen::upscale_image(&at, transport, parse(input)?),
        Tool::Speak => speak::speak(&at, transport, parse(input)?),
        Tool::GenerateVideo => video::generate_video(&at, transport, parse(input)?),
        Tool::GetVideo => video::get_video(&at, transport, &parse(input)?),
        Tool::ChatCompletions => chat::chat_completions(&at, transport, parse(input)?),
        Tool::CreateClaudeMessage => claude::create_message(&at, transport, parse(input)?),
        Tool::Models => admin::models(&at, transport, parse(input)?),
        Tool::Batches => admin::batches(&at, transport, parse(input)?),
        Tool::Caches => admin::caches(&at, transport, parse(input)?),
        Tool::Tunings => admin::tunings(&at, transport, parse(input)?),
    }
}

/// A tool's input, as the SDK's `ToolRequest::json` reads one.
fn parse<T: DeserializeOwned>(input: Value) -> Result<T, Failure> {
    serde_json::from_value(input).map_err(|err| invalid(format!("body: {err}")))
}

/// Where a call goes: the project, the location and its host, and the
/// models a call uses when it names none.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Vertex {
    /// The base URL, parent and default models every shared tool reads.
    api: Api,
    /// The Claude model `createClaudeMessage` uses when a call names none.
    claude_model: String,
    project: String,
    location: String,
    /// The `base_url` input, when it is not the global host: it then
    /// serves every location (Private Service Connect, a proxy).
    custom_base: Option<String>,
}

impl Vertex {
    fn new(settings: &impl Settings, location: Option<String>) -> Result<Self, Failure> {
        let project = settings.value("project").ok_or_else(|| {
            invalid("set the project input to your Google Cloud project id first")
        })?;
        if !project.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.' | b':')
        }) {
            return Err(invalid(format!(
                "project {project}: use a project id such as my-project"
            )));
        }
        let location = location
            .map(|location| location.trim().to_owned())
            .filter(|location| !location.is_empty())
            .or_else(|| settings.value("location"))
            .unwrap_or_else(|| DEFAULT_LOCATION.to_owned());
        let base = settings.base_url("base_url", GLOBAL_BASE_URL);
        let custom_base = (base != GLOBAL_BASE_URL).then_some(base);
        let host = match &custom_base {
            Some(base) => {
                check_location(&location)?;
                base.clone()
            }
            None => host(&location)?,
        };
        let model =
            |key: &str, default: &str| settings.value(key).unwrap_or_else(|| default.to_owned());
        Ok(Self {
            api: Api {
                base: host,
                parent: format!("projects/{project}/locations/{location}/"),
                text_model: model("default_model", DEFAULT_MODEL),
                image_model: model("image_model", DEFAULT_IMAGE_MODEL),
            },
            claude_model: model("claude_model", claude::DEFAULT_CLAUDE_MODEL),
            project,
            location,
            custom_base,
        })
    }

    /// The base URL that serves `location`.
    fn base_for(&self, location: &str) -> Result<String, Failure> {
        match &self.custom_base {
            Some(base) => {
                check_location(location)?;
                Ok(base.clone())
            }
            None => host(location),
        }
    }

    /// The URL of `path` under the project and location, in API `version`.
    fn url(&self, version: &str, path: &str) -> String {
        self.api.url(version, path)
    }

    /// A project-level resource name: `name` as given when it starts with
    /// `projects/`, else `<parent><collection>/<name>`.
    fn resource(&self, collection: &str, name: &str) -> Result<String, Failure> {
        let name = name.trim();
        let full = name.starts_with("projects/");
        if name.split('/').all(is_segment) && (full || !name.contains('/')) {
            Ok(if full {
                name.to_owned()
            } else {
                format!("{}{collection}/{name}", self.api.parent)
            })
        } else {
            Err(invalid(format!(
                "name {name}: use an id or projects/…/{collection}/<id>"
            )))
        }
    }
}

/// Whether `part` is a safe resource-name segment: letters, digits and
/// `-._@:`, neither empty nor `.` or `..`.
fn is_segment(part: &str) -> bool {
    !matches!(part, "" | "." | "..")
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'@' | b':'))
}

/// The host of `location`: `global` the global host, `us` and `eu` the
/// multi-region ones, a region its regional host.
fn host(location: &str) -> Result<String, Failure> {
    check_location(location)?;
    Ok(match location {
        "global" => GLOBAL_BASE_URL.to_owned(),
        "us" | "eu" => format!("https://aiplatform.{location}.rep.googleapis.com"),
        region => format!("https://{region}-aiplatform.googleapis.com"),
    })
}

/// Refuses a location Vertex AI does not serve generative AI in.
fn check_location(location: &str) -> Result<(), Failure> {
    if matches!(location, "global" | "us" | "eu") || REGIONS.contains(&location) {
        Ok(())
    } else {
        Err(invalid(format!(
            "location {location}: use global, us, eu or a region: {}",
            REGIONS.join(", ")
        )))
    }
}

/// The model `given` names, else `default`, published by `publisher`
/// unless the name is a full `publishers/<publisher>/models/<id>`.
fn partner_model(given: Option<String>, default: &str, publisher: &str) -> Result<Model, Failure> {
    let full = given
        .as_deref()
        .is_some_and(|name| name.starts_with("publishers/"));
    let model = Model::pick(given, default)?;
    Ok(if full {
        model
    } else {
        Model {
            path: format!("publishers/{publisher}/models/{}", model.id),
            publisher: publisher.to_owned(),
            id: model.id,
        }
    })
}

/// Whether `model` is a Claude model, served through `rawPredict`.
fn is_claude(model: &Model) -> bool {
    model.publisher == "anthropic" || model.id.starts_with("claude-")
}

#[cfg(test)]
mod tests;

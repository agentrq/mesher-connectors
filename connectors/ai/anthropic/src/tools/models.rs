// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listModels`, `getModel` and the model a call gets when it names none.

use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::invalid;
use crate::{Api, PROVIDER};

/// The listing of every model, newest first, in one page.
const MODELS_PATH: &str = "/v1/models?limit=1000";

/// The model family picked when a call names no model.
const PREFERRED_LINE: &str = "sonnet";

/// `listModels`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListModels {
    contains: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModelList {
    data: Vec<Model>,
}

/// A model as the API describes it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Model {
    id: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lifecycle: Option<String>,
    #[serde(default, skip_serializing)]
    line: Option<String>,
}

#[derive(Debug, Serialize)]
struct Models {
    models: Vec<Model>,
}

/// Every model the key can use, newest first as the API lists them.
fn models(api: &Api, transport: &mut impl Transport) -> Result<Vec<Model>, Failure> {
    let listed: ModelList = fetch(transport, PROVIDER, api.get(MODELS_PATH))?;
    Ok(listed.data)
}

/// The models the key can use, newest first, optionally filtered.
pub fn list_models(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListModels,
) -> Result<ToolResponse, Failure> {
    let needle = input.contains.as_deref().map(str::to_lowercase);
    let models: Vec<Model> = models(api, transport)?
        .into_iter()
        .filter(|model| {
            needle.as_deref().is_none_or(|needle| {
                model.id.to_lowercase().contains(needle)
                    || model.display_name.to_lowercase().contains(needle)
            })
        })
        .collect();
    structured(&Models { models })
}

/// `getModel`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetModel {
    model: String,
}

/// One model with everything the API says about it.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct ModelInfo {
    id: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    lifecycle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deprecated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    capabilities: Option<Value>,
}

/// One model: its limits, lifecycle and capabilities.
pub fn get_model(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetModel,
) -> Result<ToolResponse, Failure> {
    let path = format!("/v1/models/{}", encode(&input.model));
    let model: ModelInfo = fetch(transport, PROVIDER, api.get(&path))?;
    structured(&model)
}

/// Picks models for calls that name none, listing the models at most once.
#[derive(Debug, Default)]
pub struct ModelPicker {
    picked: Option<String>,
}

impl ModelPicker {
    /// The model a call names, else the `default_model` input, else the
    /// newest Sonnet model (or the newest model when there is none).
    pub fn pick(
        &mut self,
        api: &Api,
        transport: &mut impl Transport,
        named: Option<String>,
    ) -> Result<String, Failure> {
        if let Some(model) = named
            .or_else(|| api.default_model.clone())
            .or_else(|| self.picked.clone())
        {
            return Ok(model);
        }
        let listed = models(api, transport)?;
        let preferred = listed.iter().position(|model| {
            model.line.as_deref() == Some(PREFERRED_LINE) || model.id.contains(PREFERRED_LINE)
        });
        let model = listed
            .into_iter()
            .nth(preferred.unwrap_or(0))
            .map(|model| model.id)
            .ok_or_else(|| invalid("no model given and the key lists none: pass model"))?;
        self.picked = Some(model.clone());
        Ok(model)
    }
}

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The project's resources, one tool each, with an `action`: `models`
//! (Model Garden's publisher models, v1beta1, or the project's tuned
//! models), `batches` (batch prediction jobs), `caches` (context caches)
//! and `tunings` (supervised tuning jobs, which `global` does not serve).

use mesher_connectors_kit::{Failure, Transport, fetch, structured, with_query};
use mesher_connectors_vertex::content::{Ask, FileInput};
use mesher_connectors_vertex::{API_VERSION, Api, Model, PROVIDER, invalid, is_name};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::{Method, Request};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Vertex;

/// The version Model Garden lists publisher models in.
const BETA: &str = "v1beta1";

/// What an admin tool does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    List,
    Get,
    Create,
    Update,
    Cancel,
    Delete,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Get => "get",
            Self::Create => "create",
            Self::Update => "update",
            Self::Cancel => "cancel",
            Self::Delete => "delete",
        }
    }
}

/// Refuses an action the tool does not take.
fn only(tool: &str, action: Action, allowed: &[Action]) -> Result<(), Failure> {
    if allowed.contains(&action) {
        Ok(())
    } else {
        let names: Vec<&str> = allowed.iter().map(|a| a.name()).collect();
        Err(invalid(format!(
            "{tool} does not {}: use {}",
            action.name(),
            names.join(", ")
        )))
    }
}

/// `field` for `action`, which needs it.
fn needs<T>(field: Option<T>, name: &str, action: Action) -> Result<T, Failure> {
    field.ok_or_else(|| invalid(format!("{} needs {name}", action.name())))
}

/// A list's URL: `url` with its paging, filter and `more` parameters.
fn list_url(
    url: &str,
    page: &Page,
    filter: Option<String>,
    more: Option<(&'static str, String)>,
) -> String {
    let (key, value) = more.map_or(("", None), |(key, value)| (key, Some(value)));
    with_query(
        url,
        [
            ("pageSize", page.page_size.map(|size| size.to_string())),
            ("pageToken", page.page_token.clone()),
            ("filter", filter),
            (key, value),
        ],
    )
}

fn get(url: String) -> Request {
    Request::get(url).header("accept", "application/json")
}

fn delete(url: String) -> Request {
    Request::new(Method::Delete, url).header("accept", "application/json")
}

/// A list's paging.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    page_size: Option<u32>,
    page_token: Option<String>,
}

/// A page of a list: the items, compacted, and the token of the next page.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    #[serde(flatten)]
    items: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_page_token: Option<String>,
}

/// A list answer's `key` items with only the `fields` named kept, under
/// `out`, with its next-page token.
fn listed(mut answer: Map<String, Value>, key: &str, out: &str, fields: &[&str]) -> Listed {
    let items: Vec<Value> = match answer.remove(key) {
        Some(Value::Array(items)) => items
            .into_iter()
            .map(|item| {
                let kept: Map<String, Value> = fields
                    .iter()
                    .filter_map(|field| Some(((*field).to_owned(), item.get(*field)?.clone())))
                    .collect();
                Value::Object(kept)
            })
            .collect(),
        _ => Vec::new(),
    };
    let next_page_token = answer
        .remove("nextPageToken")
        .and_then(|token| token.as_str().map(str::to_owned))
        .filter(|token| !token.is_empty());
    let mut map = Map::new();
    map.insert(out.into(), Value::Array(items));
    Listed {
        items: map,
        next_page_token,
    }
}

/// An answer holding one resource under `key`.
fn one(key: &str, value: Value) -> Result<ToolResponse, Failure> {
    let mut out = Map::new();
    out.insert(key.into(), value);
    structured(&out)
}

/// An answer for an action with no body back: the resource's name and
/// what was done.
fn done(name: &str, action: Action) -> Result<ToolResponse, Failure> {
    structured(&json!({ "name": name, "action": action.name(), "done": true }))
}

// ---- models ----

/// Which models `models` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Publisher,
    Tuned,
}

/// `models`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Models {
    action: Action,
    #[serde(default)]
    source: Source,
    publisher: Option<String>,
    name: Option<String>,
    filter: Option<String>,
    list_all_versions: Option<bool>,
    page_size: Option<u32>,
    page_token: Option<String>,
}

/// Lists or reads models: Model Garden's (by publisher) or the project's
/// tuned ones.
pub fn models(
    at: &Vertex,
    transport: &mut impl Transport,
    input: Models,
) -> Result<ToolResponse, Failure> {
    only("models", input.action, &[Action::List, Action::Get])?;
    let page = Page {
        page_size: input.page_size,
        page_token: input.page_token,
    };
    match (input.action, input.source) {
        (Action::List, Source::Publisher) => {
            let publisher = input.publisher.unwrap_or_else(|| "google".to_owned());
            if !is_name(&publisher) {
                return Err(invalid(format!(
                    "publisher {publisher}: use a publisher such as google, anthropic or meta"
                )));
            }
            let url = format!("{}/{BETA}/publishers/{publisher}/models", at.api.base);
            let all = input
                .list_all_versions
                .map(|all| ("listAllVersions", all.to_string()));
            let url = list_url(&url, &page, input.filter, all);
            let answer: Map<String, Value> = fetch(transport, PROVIDER, get(url))?;
            structured(&listed(
                answer,
                "publisherModels",
                "models",
                &["name", "versionId", "launchStage", "openSourceCategory"],
            ))
        }
        (Action::List, Source::Tuned) => {
            let filter = match input.filter {
                Some(filter) => format!("labels.tune-type:* AND ({filter})"),
                None => "labels.tune-type:*".to_owned(),
            };
            let url = list_url(&at.url(API_VERSION, "models"), &page, Some(filter), None);
            let answer: Map<String, Value> = fetch(transport, PROVIDER, get(url))?;
            structured(&listed(
                answer,
                "models",
                "models",
                &["name", "displayName", "versionId", "createTime", "labels"],
            ))
        }
        (_, source) => {
            let name = needs(input.name, "name", input.action)?;
            let url = if source == Source::Publisher || name.starts_with("publishers/") {
                let publisher = input.publisher.unwrap_or_else(|| "google".to_owned());
                let given = if name.starts_with("publishers/") {
                    name
                } else {
                    format!("publishers/{publisher}/models/{name}")
                };
                let model = Model::pick(Some(given), "")?;
                format!("{}/{BETA}/{}", at.api.base, model.path)
            } else {
                format!(
                    "{}/{API_VERSION}/{}",
                    at.api.base,
                    at.resource("models", &name)?
                )
            };
            let answer: Value = fetch(transport, PROVIDER, get(url))?;
            one("model", answer)
        }
    }
}

// ---- batches ----

/// `batches`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Batches {
    action: Action,
    name: Option<String>,
    model: Option<String>,
    input: Option<String>,
    output: Option<String>,
    display_name: Option<String>,
    filter: Option<String>,
    page_size: Option<u32>,
    page_token: Option<String>,
}

/// Where a batch reads or writes: a Cloud Storage path or a `BigQuery`
/// table, and the format that goes with it.
fn storage(uri: &str, field: &str, gcs: &str) -> Result<(Value, &'static str), Failure> {
    if uri.starts_with("gs://") {
        Ok((
            json!({ gcs: if field == "input" { json!({ "uris": [uri] }) } else { json!({ "outputUriPrefix": uri }) } }),
            "jsonl",
        ))
    } else if uri.starts_with("bq://") {
        let (key, inner) = if field == "input" {
            ("bigquerySource", "inputUri")
        } else {
            ("bigqueryDestination", "outputUri")
        };
        Ok((json!({ key: { inner: uri } }), "bigquery"))
    } else {
        Err(invalid(format!(
            "{field} must be a gs:// path or a bq:// table"
        )))
    }
}

/// Runs, lists, reads, cancels or deletes batch prediction jobs.
pub fn batches(
    at: &Vertex,
    transport: &mut impl Transport,
    input: Batches,
) -> Result<ToolResponse, Failure> {
    only(
        "batches",
        input.action,
        &[
            Action::List,
            Action::Get,
            Action::Create,
            Action::Cancel,
            Action::Delete,
        ],
    )?;
    let page = Page {
        page_size: input.page_size,
        page_token: input.page_token,
    };
    match input.action {
        Action::List => {
            let url = list_url(
                &at.url(API_VERSION, "batchPredictionJobs"),
                &page,
                input.filter,
                None,
            );
            let answer: Map<String, Value> = fetch(transport, PROVIDER, get(url))?;
            structured(&listed(
                answer,
                "batchPredictionJobs",
                "batches",
                &[
                    "name",
                    "displayName",
                    "model",
                    "state",
                    "createTime",
                    "endTime",
                    "outputInfo",
                ],
            ))
        }
        Action::Create => {
            let model = Model::pick(Some(needs(input.model, "model", input.action)?), "")?;
            let source = needs(input.input, "input", input.action)?;
            let target = needs(input.output, "output", input.action)?;
            let (mut input_config, instances_format) = storage(&source, "input", "gcsSource")?;
            input_config["instancesFormat"] = json!(instances_format);
            let (mut output_config, predictions_format) =
                storage(&target, "output", "gcsDestination")?;
            output_config["predictionsFormat"] = json!(predictions_format);
            let body = json!({
                "displayName": input.display_name.unwrap_or_else(|| format!("batch-{}", model.id)),
                "model": model.path,
                "inputConfig": input_config,
                "outputConfig": output_config,
            });
            let answer: Value = fetch(
                transport,
                PROVIDER,
                Api::post_to(at.url(API_VERSION, "batchPredictionJobs"), &body),
            )?;
            one("batch", answer)
        }
        action => {
            let name = at.resource("batchPredictionJobs", &needs(input.name, "name", action)?)?;
            let url = format!("{}/{API_VERSION}/{name}", at.api.base);
            match action {
                Action::Get => {
                    let answer: Value = fetch(transport, PROVIDER, get(url))?;
                    one("batch", answer)
                }
                Action::Cancel => {
                    let _: Value = fetch(
                        transport,
                        PROVIDER,
                        Api::post_to(format!("{url}:cancel"), &json!({})),
                    )?;
                    done(&name, action)
                }
                _ => {
                    let _: Value = fetch(transport, PROVIDER, delete(url))?;
                    done(&name, action)
                }
            }
        }
    }
}

// ---- caches ----

/// `caches`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Caches {
    action: Action,
    name: Option<String>,
    model: Option<String>,
    prompt: Option<String>,
    contents: Option<Vec<Map<String, Value>>>,
    system_instruction: Option<String>,
    file: Option<FileInput>,
    #[serde(default)]
    files: Vec<FileInput>,
    ttl: Option<String>,
    expire_time: Option<String>,
    display_name: Option<String>,
    page_size: Option<u32>,
    page_token: Option<String>,
}

/// The cache's expiry: `ttl` (`3600s`) or `expireTime`, not both.
fn expiry(
    ttl: Option<String>,
    expire_time: Option<String>,
) -> Result<Option<(&'static str, String)>, Failure> {
    match (ttl, expire_time) {
        (Some(_), Some(_)) => Err(invalid("give ttl or expireTime, not both")),
        (Some(ttl), None) => Ok(Some(("ttl", ttl))),
        (None, Some(time)) => Ok(Some(("expireTime", time))),
        (None, None) => Ok(None),
    }
}

/// Caches context for later `generateContent` calls (their
/// `extra.cachedContent`), or lists, reads, extends or deletes caches.
pub fn caches(
    at: &Vertex,
    transport: &mut impl Transport,
    input: Caches,
) -> Result<ToolResponse, Failure> {
    only(
        "caches",
        input.action,
        &[
            Action::List,
            Action::Get,
            Action::Create,
            Action::Update,
            Action::Delete,
        ],
    )?;
    let page = Page {
        page_size: input.page_size,
        page_token: input.page_token,
    };
    match input.action {
        Action::List => {
            let url = list_url(&at.url(API_VERSION, "cachedContents"), &page, None, None);
            let answer: Map<String, Value> = fetch(transport, PROVIDER, get(url))?;
            structured(&listed(
                answer,
                "cachedContents",
                "caches",
                &[
                    "name",
                    "displayName",
                    "model",
                    "createTime",
                    "expireTime",
                    "usageMetadata",
                ],
            ))
        }
        Action::Create => {
            let model = Model::pick(input.model, &at.api.text_model)?;
            let ask = Ask {
                prompt: input.prompt,
                contents: input.contents,
                system_instruction: input.system_instruction,
                file: input.file,
                files: input.files,
                names: None,
            };
            let mut body = ask.body()?;
            body.insert(
                "model".into(),
                json!(format!("{}{}", at.api.parent, model.path)),
            );
            if let Some(name) = input.display_name {
                body.insert("displayName".into(), json!(name));
            }
            if let Some((key, value)) = expiry(input.ttl, input.expire_time)? {
                body.insert(key.into(), json!(value));
            }
            let answer: Value = fetch(
                transport,
                PROVIDER,
                Api::post_to(at.url(API_VERSION, "cachedContents"), &Value::Object(body)),
            )?;
            one("cache", answer)
        }
        action => {
            let name = at.resource("cachedContents", &needs(input.name, "name", action)?)?;
            let url = format!("{}/{API_VERSION}/{name}", at.api.base);
            match action {
                Action::Get => {
                    let answer: Value = fetch(transport, PROVIDER, get(url))?;
                    one("cache", answer)
                }
                Action::Update => {
                    let (key, value) = expiry(input.ttl, input.expire_time)?
                        .ok_or_else(|| invalid("update needs ttl or expireTime"))?;
                    let request = Request::new(Method::Patch, format!("{url}?updateMask={key}"))
                        .json(&json!({ key: value }))
                        .expect("request bodies always encode as JSON")
                        .header("accept", "application/json");
                    let answer: Value = fetch(transport, PROVIDER, request)?;
                    one("cache", answer)
                }
                _ => {
                    let _: Value = fetch(transport, PROVIDER, delete(url))?;
                    done(&name, action)
                }
            }
        }
    }
}

// ---- tunings ----

/// `tunings`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tunings {
    action: Action,
    name: Option<String>,
    base_model: Option<String>,
    training_dataset: Option<String>,
    validation_dataset: Option<String>,
    epochs: Option<u32>,
    learning_rate_multiplier: Option<f64>,
    adapter_size: Option<String>,
    tuned_model_display_name: Option<String>,
    filter: Option<String>,
    page_size: Option<u32>,
    page_token: Option<String>,
}

/// Starts, lists, reads or cancels supervised tuning jobs.
pub fn tunings(
    at: &Vertex,
    transport: &mut impl Transport,
    input: Tunings,
) -> Result<ToolResponse, Failure> {
    only(
        "tunings",
        input.action,
        &[Action::List, Action::Get, Action::Create, Action::Cancel],
    )?;
    if at.location == "global" {
        return Err(invalid(
            "tuning is not available on the global endpoint: give a region as location, such as us-central1",
        ));
    }
    let page = Page {
        page_size: input.page_size,
        page_token: input.page_token,
    };
    match input.action {
        Action::List => {
            let url = list_url(
                &at.url(API_VERSION, "tuningJobs"),
                &page,
                input.filter,
                None,
            );
            let answer: Map<String, Value> = fetch(transport, PROVIDER, get(url))?;
            structured(&listed(
                answer,
                "tuningJobs",
                "tunings",
                &[
                    "name",
                    "baseModel",
                    "state",
                    "createTime",
                    "endTime",
                    "tunedModel",
                    "tunedModelDisplayName",
                ],
            ))
        }
        Action::Create => {
            let base_model = Model::pick(
                Some(needs(input.base_model, "baseModel", input.action)?),
                "",
            )?;
            let training = needs(input.training_dataset, "trainingDataset", input.action)?;
            for (field, uri) in [
                ("trainingDataset", Some(&training)),
                ("validationDataset", input.validation_dataset.as_ref()),
            ] {
                if uri.is_some_and(|uri| !uri.starts_with("gs://")) {
                    return Err(invalid(format!("{field} must be a gs:// JSONL file")));
                }
            }
            let mut spec = json!({ "trainingDatasetUri": training });
            if let Some(validation) = input.validation_dataset {
                spec["validationDatasetUri"] = json!(validation);
            }
            let mut hyper = Map::new();
            if let Some(epochs) = input.epochs {
                hyper.insert("epochCount".into(), json!(epochs.to_string()));
            }
            if let Some(rate) = input.learning_rate_multiplier {
                hyper.insert("learningRateMultiplier".into(), json!(rate));
            }
            if let Some(size) = input.adapter_size {
                hyper.insert("adapterSize".into(), json!(size));
            }
            if !hyper.is_empty() {
                spec["hyperParameters"] = Value::Object(hyper);
            }
            let mut body = json!({ "baseModel": base_model.id, "supervisedTuningSpec": spec });
            if let Some(name) = input.tuned_model_display_name {
                body["tunedModelDisplayName"] = json!(name);
            }
            let answer: Value = fetch(
                transport,
                PROVIDER,
                Api::post_to(at.url(API_VERSION, "tuningJobs"), &body),
            )?;
            one("tuning", answer)
        }
        action => {
            let name = at.resource("tuningJobs", &needs(input.name, "name", action)?)?;
            let url = format!("{}/{API_VERSION}/{name}", at.api.base);
            if action == Action::Get {
                let answer: Value = fetch(transport, PROVIDER, get(url))?;
                one("tuning", answer)
            } else {
                let _: Value = fetch(
                    transport,
                    PROVIDER,
                    Api::post_to(format!("{url}:cancel"), &json!({})),
                )?;
                done(&name, action)
            }
        }
    }
}

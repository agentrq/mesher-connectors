// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use indexmap::IndexMap;
use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Api, PROVIDER};

/// The most options a choice question may have.
pub const MAX_OPTIONS: usize = 255;

/// The most levels a score question's rubric may have.
pub const MAX_LEVELS: usize = 10;

/// The endpoint that answers questions about a state.
const SYSTEM_ONE: &str = "/v1/systemone";

/// The name the one-question tools give their question.
const QUESTION: &str = "answer";

/// A typed question about the state, as the API takes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Question {
    /// Yes or no; answered with the probability of yes.
    Noul {
        #[serde(skip_serializing_if = "Option::is_none")]
        instructions: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        criteria: Option<NoulCriteria>,
    },
    /// One of named options, each with what it means.
    Choice {
        #[serde(skip_serializing_if = "Option::is_none")]
        instructions: Option<String>,
        criteria: IndexMap<String, String>,
    },
    /// A level on a rubric, lowest first.
    Score {
        #[serde(skip_serializing_if = "Option::is_none")]
        instructions: Option<String>,
        criteria: Vec<String>,
    },
}

/// What counts as yes and as no.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NoulCriteria {
    #[serde(rename = "true")]
    when_true: String,
    #[serde(rename = "false")]
    when_false: String,
}

impl Question {
    /// Refuses a question the API would refuse for its size.
    fn validate(&self, name: &str) -> Result<(), Failure> {
        match self {
            Self::Choice { criteria, .. } if !(1..=MAX_OPTIONS).contains(&criteria.len()) => {
                Err(invalid(format!("{name}: give 1 to {MAX_OPTIONS} options")))
            }
            Self::Score { criteria, .. } if !(1..=MAX_LEVELS).contains(&criteria.len()) => {
                Err(invalid(format!("{name}: give 1 to {MAX_LEVELS} levels")))
            }
            _ => Ok(()),
        }
    }
}

/// The `/v1/systemone` request body.
#[derive(Debug, Serialize)]
struct SystemOne<'a> {
    model: &'a str,
    state: &'a Value,
    questions: &'a IndexMap<String, Question>,
}

/// A `/v1/systemone` answer, with each question's answer read as `T`; `ask`
/// returns it as it is.
#[derive(Debug, Deserialize, Serialize)]
struct Answered<T> {
    answers: IndexMap<String, T>,
    model: String,
    #[serde(default)]
    usage: Usage,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
}

/// A one-question tool's answer: the answer's fields, the model and usage.
#[derive(Debug, Serialize)]
struct Single<T> {
    #[serde(flatten)]
    answer: T,
    model: String,
    usage: Usage,
}

fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// Refuses a state or questions the API would refuse.
///
/// Not generic, unlike its caller, so that every check is one function for
/// coverage, whichever answer type a tool reads.
fn validate(state: &Value, questions: &IndexMap<String, Question>) -> Result<(), Failure> {
    if !(state.is_string() || state.is_object() || state.is_array()) {
        return Err(invalid("state must be text, an object or an array"));
    }
    if questions.is_empty() {
        return Err(invalid("give at least one question"));
    }
    questions
        .iter()
        .try_for_each(|(name, question)| question.validate(name))
}

/// Asks `questions` about `state`, after checking what the API would refuse.
fn system_one<T: DeserializeOwned>(
    api: &Api,
    transport: &mut impl Transport,
    state: &Value,
    model: Option<&str>,
    questions: &IndexMap<String, Question>,
) -> Result<Answered<T>, Failure> {
    validate(state, questions)?;
    let body = SystemOne {
        model: model.unwrap_or(&api.default_model),
        state,
        questions,
    };
    fetch(transport, PROVIDER, api.post(SYSTEM_ONE, &body))
}

/// Asks one question and returns its answer, read as `T`, with the model
/// and usage.
fn one<T: DeserializeOwned + Serialize>(
    api: &Api,
    transport: &mut impl Transport,
    state: &Value,
    model: Option<&str>,
    question: Question,
) -> Result<ToolResponse, Failure> {
    let questions = IndexMap::from([(QUESTION.to_owned(), question)]);
    let mut answered: Answered<T> = system_one(api, transport, state, model, &questions)?;
    let answer = answered.answers.swap_remove(QUESTION).ok_or_else(|| {
        Failure::Connector(ConnectorError::Upstream(format!(
            "{PROVIDER} sent no answer to the question"
        )))
    })?;
    structured(&Single {
        answer,
        model: answered.model,
        usage: answered.usage,
    })
}

// ---- check ----

/// `check`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    state: Value,
    question: String,
    when_true: Option<String>,
    when_false: Option<String>,
    model: Option<String>,
}

/// A yes/no answer.
#[derive(Debug, Deserialize, Serialize)]
struct Probability {
    #[serde(rename(deserialize = "noul"))]
    probability: f64,
}

/// The probability that a yes/no question about the state is true.
pub fn check(
    api: &Api,
    transport: &mut impl Transport,
    input: Check,
) -> Result<ToolResponse, Failure> {
    let criteria = match (input.when_true, input.when_false) {
        (Some(when_true), Some(when_false)) => Some(NoulCriteria {
            when_true,
            when_false,
        }),
        (None, None) => None,
        _ => return Err(invalid("give whenTrue and whenFalse together")),
    };
    let question = Question::Noul {
        instructions: Some(input.question),
        criteria,
    };
    one::<Probability>(
        api,
        transport,
        &input.state,
        input.model.as_deref(),
        question,
    )
}

// ---- classify ----

/// `classify`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Classify {
    state: Value,
    options: Options,
    instructions: Option<String>,
    model: Option<String>,
}

/// Options as bare names, or names mapped to what each means.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Options {
    Names(Vec<String>),
    Described(IndexMap<String, String>),
}

impl Options {
    /// Each option mapped to what it means; a bare name means itself.
    fn into_criteria(self) -> IndexMap<String, String> {
        match self {
            Self::Names(names) => names.into_iter().map(|name| (name.clone(), name)).collect(),
            Self::Described(described) => described,
        }
    }
}

/// A pick among options.
#[derive(Debug, Deserialize, Serialize)]
struct Pick {
    choice: String,
    confidence: f64,
    probabilities: IndexMap<String, f64>,
}

/// The option that fits the state best, with every option's probability.
pub fn classify(
    api: &Api,
    transport: &mut impl Transport,
    input: Classify,
) -> Result<ToolResponse, Failure> {
    let question = Question::Choice {
        instructions: input.instructions,
        criteria: input.options.into_criteria(),
    };
    one::<Pick>(
        api,
        transport,
        &input.state,
        input.model.as_deref(),
        question,
    )
}

// ---- score ----

/// `score`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Score {
    state: Value,
    levels: Vec<String>,
    instructions: Option<String>,
    model: Option<String>,
}

/// A grade on a rubric.
#[derive(Debug, Deserialize, Serialize)]
struct Grade {
    score: f64,
    confidence: f64,
    probabilities: IndexMap<String, f64>,
    legend: Value,
}

/// The state's grade on an ordered rubric.
pub fn score(
    api: &Api,
    transport: &mut impl Transport,
    input: Score,
) -> Result<ToolResponse, Failure> {
    let question = Question::Score {
        instructions: input.instructions,
        criteria: input.levels,
    };
    one::<Grade>(
        api,
        transport,
        &input.state,
        input.model.as_deref(),
        question,
    )
}

// ---- ask ----

/// `ask`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    state: Value,
    questions: IndexMap<String, Question>,
    model: Option<String>,
}

/// Every question's answer, under the question's name.
pub fn ask(
    api: &Api,
    transport: &mut impl Transport,
    input: &Ask,
) -> Result<ToolResponse, Failure> {
    let answered: Answered<Value> = system_one(
        api,
        transport,
        &input.state,
        input.model.as_deref(),
        &input.questions,
    )?;
    structured(&answered)
}

// ---- listModels ----

/// `listModels`' input: none.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListModels {}

#[derive(Debug, Deserialize, Serialize)]
struct ModelList {
    models: Vec<Model>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Model {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    release_date: String,
}

/// The models and aliases the key can use.
pub fn list_models(
    api: &Api,
    transport: &mut impl Transport,
    _input: &ListModels,
) -> Result<ToolResponse, Failure> {
    let listed: ModelList = fetch(transport, PROVIDER, api.get("/v1/models"))?;
    structured(&listed)
}

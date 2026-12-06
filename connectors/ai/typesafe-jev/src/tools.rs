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
use serde_json::{Value, json};

use crate::images::{self, Asset, IMAGES_HEADER, LONG_CONTEXT_HEADER};
use crate::{Api, PROVIDER};

/// The most options a choice question may have.
pub const MAX_OPTIONS: usize = 255;

/// The most levels a score question's rubric may have.
pub const MAX_LEVELS: usize = 10;

/// The endpoint that answers questions about a state.
const SYSTEM_ONE: &str = "/v1/systemone";

/// The name the one-question tools give their question.
const QUESTION: &str = "answer";

/// A typed question about the state, as the API takes it. Instructions and
/// criteria are text or any JSON structure.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Question {
    /// Yes or no; answered with the probability of yes.
    Noul {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instructions: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        criteria: Option<NoulCriteria>,
    },
    /// One of named options, each with what it means.
    Choice {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instructions: Option<Value>,
        criteria: IndexMap<String, Value>,
    },
    /// A level on a rubric, lowest first.
    Score {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instructions: Option<Value>,
        criteria: Vec<Value>,
    },
    /// Where something is in a picture of the request.
    Box {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instructions: Option<Value>,
    },
}

/// What counts as yes and as no.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NoulCriteria {
    #[serde(rename = "true", default, skip_serializing_if = "Option::is_none")]
    when_true: Option<Value>,
    #[serde(rename = "false", default, skip_serializing_if = "Option::is_none")]
    when_false: Option<Value>,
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

    /// The values where a picture's reference may occur.
    fn texts(&self) -> Vec<&Value> {
        let (instructions, mut texts): (_, Vec<&Value>) = match self {
            Self::Noul {
                instructions,
                criteria,
            } => (
                instructions,
                criteria
                    .iter()
                    .flat_map(|c| [&c.when_true, &c.when_false])
                    .flatten()
                    .collect(),
            ),
            Self::Choice {
                instructions,
                criteria,
            } => (instructions, criteria.values().collect()),
            Self::Score {
                instructions,
                criteria,
            } => (instructions, criteria.iter().collect()),
            Self::Box { instructions } => (instructions, Vec::new()),
        };
        texts.extend(instructions);
        texts
    }
}

/// The `/v1/systemone` request body.
#[derive(Debug, Serialize)]
struct SystemOne<'a> {
    model: &'a str,
    state: &'a Value,
    questions: &'a IndexMap<String, Question>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    assets: IndexMap<String, Asset>,
}

/// A `/v1/systemone` answer; `ask` returns it as it is.
#[derive(Debug, Deserialize, Serialize)]
struct Answered {
    answers: IndexMap<String, Value>,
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

/// What every call sends: the state, its questions, the pictures they
/// refer to and how.
#[derive(Debug)]
struct Call<'a> {
    state: &'a Value,
    questions: &'a IndexMap<String, Question>,
    model: Option<&'a str>,
    images: &'a IndexMap<String, String>,
    long_context: bool,
}

pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

fn no_answer(detail: &str) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!("{PROVIDER} {detail}")))
}

/// Refuses a state, questions or pictures the API would refuse, and
/// returns the pictures as assets.
fn validate(call: &Call<'_>) -> Result<IndexMap<String, Asset>, Failure> {
    let state = call.state;
    if !(state.is_string() || state.is_object() || state.is_array()) {
        return Err(invalid("state must be text, an object or an array"));
    }
    if call.questions.is_empty() {
        return Err(invalid("give at least one question"));
    }
    call.questions
        .iter()
        .try_for_each(|(name, question)| question.validate(name))?;
    if call.images.is_empty() && has_box(call.questions) {
        return Err(invalid("a box question needs a picture: give images"));
    }
    let mut texts = vec![state];
    texts.extend(call.questions.values().flat_map(Question::texts));
    images::assets(call.images, &texts)
}

fn has_box(questions: &IndexMap<String, Question>) -> bool {
    questions
        .values()
        .any(|q| matches!(q, Question::Box { .. }))
}

/// Asks the call's questions, after checking what the API would refuse.
fn system_one(
    api: &Api,
    transport: &mut impl Transport,
    call: &Call<'_>,
) -> Result<Answered, Failure> {
    let assets = validate(call)?;
    let images = !assets.is_empty();
    let body = SystemOne {
        model: call.model.unwrap_or(&api.default_model),
        state: call.state,
        questions: call.questions,
        assets,
    };
    let mut request = api.post(SYSTEM_ONE, &body);
    if images {
        request = request.header(IMAGES_HEADER, "true");
    }
    if call.long_context {
        request = request.header(LONG_CONTEXT_HEADER, "true");
    }
    fetch(transport, PROVIDER, request)
}

/// The answer named `name`, read as `T`.
fn take<T: DeserializeOwned>(
    answers: &mut IndexMap<String, Value>,
    name: &str,
) -> Result<T, Failure> {
    let answer = answers
        .swap_remove(name)
        .ok_or_else(|| no_answer("sent no answer to the question"))?;
    serde_json::from_value(answer)
        .map_err(|err| no_answer(&format!("sent an answer that could not be read: {err}")))
}

/// Asks one question and returns its answer, read as `T`, with the model
/// and usage.
fn one<T: DeserializeOwned + Serialize>(
    api: &Api,
    transport: &mut impl Transport,
    input: &Common,
    question: Question,
) -> Result<ToolResponse, Failure> {
    let questions = IndexMap::from([(QUESTION.to_owned(), question)]);
    let mut answered = system_one(api, transport, &input.call(&questions))?;
    let answer: T = take(&mut answered.answers, QUESTION)?;
    structured(&Single {
        answer,
        model: answered.model,
        usage: answered.usage,
    })
}

/// The reference of the one picture given as `image`.
pub const IMAGE: &str = "{{image}}";

/// `images` with the picture given as `image` under [`IMAGE`].
fn pictures(
    mut images: IndexMap<String, String>,
    image: Option<String>,
) -> Result<IndexMap<String, String>, Failure> {
    if let Some(image) = image {
        if images.contains_key(IMAGE) {
            return Err(invalid(format!(
                "images.{IMAGE}: {IMAGE} is image's reference; give the picture once"
            )));
        }
        images.insert(IMAGE.to_owned(), image);
    }
    Ok(images)
}

/// The fields every question tool takes besides its question.
#[derive(Debug)]
struct Common {
    state: Value,
    model: Option<String>,
    images: IndexMap<String, String>,
    long_context: bool,
}

impl Common {
    fn call<'a>(&'a self, questions: &'a IndexMap<String, Question>) -> Call<'a> {
        Call {
            state: &self.state,
            questions,
            model: self.model.as_deref(),
            images: &self.images,
            long_context: self.long_context,
        }
    }
}

// ---- check ----

/// `check`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    state: Value,
    question: Value,
    when_true: Option<Value>,
    when_false: Option<Value>,
    model: Option<String>,
    image: Option<String>,
    #[serde(default)]
    images: IndexMap<String, String>,
    #[serde(default)]
    long_context: bool,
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
            when_true: Some(when_true),
            when_false: Some(when_false),
        }),
        (None, None) => None,
        _ => return Err(invalid("give whenTrue and whenFalse together")),
    };
    let question = Question::Noul {
        instructions: Some(input.question),
        criteria,
    };
    let common = Common {
        state: input.state,
        model: input.model,
        images: pictures(input.images, input.image)?,
        long_context: input.long_context,
    };
    one::<Probability>(api, transport, &common, question)
}

// ---- classify ----

/// `classify`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Classify {
    state: Value,
    options: Options,
    instructions: Option<Value>,
    model: Option<String>,
    image: Option<String>,
    #[serde(default)]
    images: IndexMap<String, String>,
    #[serde(default)]
    long_context: bool,
}

/// Options as bare names, or names mapped to what each means.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Options {
    Names(Vec<String>),
    Described(IndexMap<String, Value>),
}

impl Options {
    /// Each option mapped to what it means; a bare name means itself.
    fn into_criteria(self) -> IndexMap<String, Value> {
        match self {
            Self::Names(names) => names
                .into_iter()
                .map(|name| (name.clone(), Value::String(name)))
                .collect(),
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
    let common = Common {
        state: input.state,
        model: input.model,
        images: pictures(input.images, input.image)?,
        long_context: input.long_context,
    };
    one::<Pick>(api, transport, &common, question)
}

// ---- score ----

/// `score`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Score {
    state: Value,
    levels: Vec<Value>,
    instructions: Option<Value>,
    model: Option<String>,
    image: Option<String>,
    #[serde(default)]
    images: IndexMap<String, String>,
    #[serde(default)]
    long_context: bool,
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
    let common = Common {
        state: input.state,
        model: input.model,
        images: pictures(input.images, input.image)?,
        long_context: input.long_context,
    };
    one::<Grade>(api, transport, &common, question)
}

// ---- locate ----

/// `locate`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Locate {
    image: String,
    target: Value,
    model: Option<String>,
    #[serde(default)]
    images: IndexMap<String, String>,
}

/// The reference `locate` gives its picture: the whole state.
const LOCATE_IMAGE: &str = "e0c5a7f2-mesher-locate-image";

/// The box question `locate` asks, and its companion yes/no.
const LOCATE_BOX: &str = "box";
const LOCATE_PRESENT: &str = "present";

/// A box answer: its edges and the model's confidence in them.
#[derive(Debug, Deserialize, Serialize)]
struct Located {
    #[serde(rename = "box")]
    edges: Edges,
    confidence: Option<f64>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Edges {
    top: f64,
    bottom: f64,
    left: f64,
    right: f64,
}

/// `locate`'s answer.
#[derive(Debug, Serialize)]
struct Location {
    #[serde(flatten)]
    located: Located,
    present: f64,
    model: String,
    usage: Usage,
}

/// Where the target is in the picture, as a box of fractions of its size,
/// with the probability that the target is there at all (a box answer
/// always holds a box).
pub fn locate(
    api: &Api,
    transport: &mut impl Transport,
    input: Locate,
) -> Result<ToolResponse, Failure> {
    let present = json!({ "question": "Is this in the image?", "target": input.target });
    let questions = IndexMap::from([
        (
            LOCATE_BOX.to_owned(),
            Question::Box {
                instructions: Some(input.target),
            },
        ),
        (
            LOCATE_PRESENT.to_owned(),
            Question::Noul {
                instructions: Some(present),
                criteria: None,
            },
        ),
    ]);
    let mut images = input.images;
    images.insert(LOCATE_IMAGE.to_owned(), input.image);
    let state = Value::String(LOCATE_IMAGE.to_owned());
    let mut answered = system_one(
        api,
        transport,
        &Call {
            state: &state,
            questions: &questions,
            model: input.model.as_deref(),
            images: &images,
            long_context: false,
        },
    )?;
    let located: Located = take(&mut answered.answers, LOCATE_BOX)?;
    let present: Probability = take(&mut answered.answers, LOCATE_PRESENT)?;
    structured(&Location {
        located,
        present: present.probability,
        model: answered.model,
        usage: answered.usage,
    })
}

// ---- ask ----

/// `ask`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ask {
    state: Value,
    questions: IndexMap<String, Question>,
    model: Option<String>,
    image: Option<String>,
    #[serde(default)]
    images: IndexMap<String, String>,
    #[serde(default)]
    long_context: bool,
}

/// Every question's answer, under the question's name.
pub fn ask(api: &Api, transport: &mut impl Transport, input: Ask) -> Result<ToolResponse, Failure> {
    let images = pictures(input.images, input.image)?;
    let answered = system_one(
        api,
        transport,
        &Call {
            state: &input.state,
            questions: &input.questions,
            model: input.model.as_deref(),
            images: &images,
            long_context: input.long_context,
        },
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

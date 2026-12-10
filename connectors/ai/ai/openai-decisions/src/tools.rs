// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the request they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::http::Request;
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::evidence::{Detail, Evidence};
use crate::questions::{
    Choice, ChoiceValue, Level, MAX_QUESTIONS, Question, validate_choices, validate_instructions,
    validate_levels,
};
use crate::{Api, PROVIDER, invalid};

/// The endpoint that answers questions.
const DECISIONS: &str = "/decisions";

/// The longest `promptCacheKey`, in characters.
pub const MAX_CACHE_KEY: usize = 64;

/// The longest `safetyIdentifier`, in characters.
pub const MAX_SAFETY_IDENTIFIER: usize = 128;

/// Whether OpenAI adds its own cache breakpoint at the end of the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CacheMode {
    Implicit,
    Explicit,
}

/// What every call sends besides its questions.
#[derive(Debug)]
struct Call {
    evidence: Evidence,
    model: Option<String>,
    prompt_cache_key: Option<String>,
    safety_identifier: Option<String>,
    cache_mode: Option<CacheMode>,
}

/// The `/decisions` request body.
#[derive(Debug, Serialize)]
struct Body<'a> {
    model: &'a str,
    input: Value,
    questions: &'a [Question],
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt_cache_key: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt_cache_options: Option<CacheOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    safety_identifier: Option<&'a str>,
}

#[derive(Debug, Serialize)]
struct CacheOptions {
    mode: CacheMode,
}

/// The request asking `questions` (already checked) about the call's
/// evidence, after refusing what the API would refuse.
fn request(api: &Api, call: Call, questions: &[Question]) -> Result<Request, Failure> {
    if let Some(key) = &call.prompt_cache_key {
        at_most("promptCacheKey", key, MAX_CACHE_KEY)?;
    }
    if let Some(id) = &call.safety_identifier {
        at_most("safetyIdentifier", id, MAX_SAFETY_IDENTIFIER)?;
    }
    let body = Body {
        model: call.model.as_deref().unwrap_or(&api.default_model),
        input: call.evidence.into_input()?,
        questions,
        prompt_cache_key: call.prompt_cache_key.as_deref(),
        prompt_cache_options: call.cache_mode.map(|mode| CacheOptions { mode }),
        safety_identifier: call.safety_identifier.as_deref(),
    };
    Ok(api.post(DECISIONS, &body))
}

/// Refuses `text` longer than `most` characters.
fn at_most(field: &str, text: &str, most: usize) -> Result<(), Failure> {
    if text.chars().count() > most {
        return Err(invalid(format!("{field} may have {most} characters")));
    }
    Ok(())
}

/// A `/decisions` answer, its answers read as `A`.
#[derive(Debug, Deserialize)]
struct Decision<A> {
    model: String,
    answers: Vec<A>,
    #[serde(default)]
    usage: RawUsage,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawUsage {
    input_tokens: u64,
    input_tokens_details: InputDetails,
    output_tokens: u64,
    output_tokens_details: OutputDetails,
    total_tokens: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct InputDetails {
    cached_tokens: u64,
    cache_write_tokens: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct OutputDetails {
    reasoning_tokens: u64,
}

/// Token usage, flat. Cached and cache-write tokens are part of
/// `inputTokens`, not added to it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_field_names,
    reason = "the names are OpenAI's usage fields, flattened"
)]
struct Usage {
    input_tokens: u64,
    cached_tokens: u64,
    cache_write_tokens: u64,
    output_tokens: u64,
    reasoning_tokens: u64,
    total_tokens: u64,
}

impl From<RawUsage> for Usage {
    fn from(raw: RawUsage) -> Self {
        Self {
            input_tokens: raw.input_tokens,
            cached_tokens: raw.input_tokens_details.cached_tokens,
            cache_write_tokens: raw.input_tokens_details.cache_write_tokens,
            output_tokens: raw.output_tokens,
            reasoning_tokens: raw.output_tokens_details.reasoning_tokens,
            total_tokens: raw.total_tokens,
        }
    }
}

/// One answer, as the one-question tools read it.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(crate) enum Answer {
    Predicate {
        probability: f64,
    },
    Choice {
        choice: ChoiceValue,
        confidence: f64,
        probabilities: Vec<ChoiceProbability>,
    },
    Score {
        score: f64,
        confidence: f64,
        probabilities: Vec<LevelProbability>,
    },
    Refusal {},
}

impl Answer {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Predicate { .. } => "predicate",
            Self::Choice { .. } => "choice",
            Self::Score { .. } => "score",
            Self::Refusal {} => "refusal",
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct ChoiceProbability {
    value: ChoiceValue,
    probability: f64,
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct LevelProbability {
    label: String,
    value: i64,
    probability: f64,
}

/// Asks one question and returns its answer (`None` when the model
/// refused it), the model and the usage.
fn ask_one(
    api: &Api,
    transport: &mut impl Transport,
    call: Call,
    question: &Question,
) -> Result<(Option<Answer>, String, Usage), Failure> {
    let request = request(api, call, std::slice::from_ref(question))?;
    let decision: Decision<Answer> = fetch(transport, PROVIDER, request)?;
    let answer = only(decision.answers)?;
    Ok((answer, decision.model, decision.usage.into()))
}

/// The one answer to a one-question request; `None` for a refusal.
fn only(answers: Vec<Answer>) -> Result<Option<Answer>, Failure> {
    let count = answers.len();
    let mut answers = answers.into_iter();
    match (answers.next(), count) {
        (Some(Answer::Refusal {}), 1) => Ok(None),
        (Some(answer), 1) => Ok(Some(answer)),
        _ => Err(upstream(&format!("sent {count} answers to one question"))),
    }
}

/// The failure of an answer of another type than the question's.
fn mismatch(answer: &Answer, asked: &str) -> Failure {
    upstream(&format!(
        "sent a {} answer to a {asked} question",
        answer.kind()
    ))
}

fn upstream(detail: &str) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!("{PROVIDER} {detail}")))
}

// ---- check ----

/// `check`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    question: Value,
    input: Option<Value>,
    json: Option<Value>,
    image: Option<String>,
    #[serde(default)]
    image_urls: Vec<String>,
    detail: Option<Detail>,
    model: Option<String>,
    prompt_cache_key: Option<String>,
    safety_identifier: Option<String>,
    prompt_cache_mode: Option<CacheMode>,
}

#[derive(Debug, Serialize)]
struct Checked {
    probability: Option<f64>,
    refused: bool,
    model: String,
    usage: Usage,
}

/// The probability that a statement about the input is true.
pub fn check(
    api: &Api,
    transport: &mut impl Transport,
    input: Check,
) -> Result<ToolResponse, Failure> {
    validate_instructions("question", &input.question)?;
    let call = Call {
        evidence: Evidence {
            input: input.input,
            json: input.json,
            image: input.image,
            image_urls: input.image_urls,
            detail: input.detail,
        },
        model: input.model,
        prompt_cache_key: input.prompt_cache_key,
        safety_identifier: input.safety_identifier,
        cache_mode: input.prompt_cache_mode,
    };
    let question = Question::Predicate {
        instructions: input.question,
        name: None,
    };
    let (answer, model, usage) = ask_one(api, transport, call, &question)?;
    let probability = match answer {
        None => None,
        Some(Answer::Predicate { probability }) => Some(probability),
        Some(other) => return Err(mismatch(&other, "predicate")),
    };
    structured(&Checked {
        probability,
        refused: probability.is_none(),
        model,
        usage,
    })
}

// ---- classify ----

/// `classify`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Classify {
    question: Value,
    choices: Vec<ChoiceInput>,
    input: Option<Value>,
    json: Option<Value>,
    image: Option<String>,
    #[serde(default)]
    image_urls: Vec<String>,
    detail: Option<Detail>,
    model: Option<String>,
    prompt_cache_key: Option<String>,
    safety_identifier: Option<String>,
    prompt_cache_mode: Option<CacheMode>,
}

/// A choice as a bare value or as `{value, description}`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ChoiceInput {
    Bare(ChoiceValue),
    Described(Choice),
}

impl From<ChoiceInput> for Choice {
    fn from(input: ChoiceInput) -> Self {
        match input {
            ChoiceInput::Bare(value) => Self {
                value,
                description: None,
            },
            ChoiceInput::Described(choice) => choice,
        }
    }
}

#[derive(Debug, Serialize)]
struct Classified {
    choice: Option<ChoiceValue>,
    confidence: Option<f64>,
    probabilities: Vec<ChoiceProbability>,
    refused: bool,
    model: String,
    usage: Usage,
}

/// The choice that fits the input best, with every choice's probability.
pub fn classify(
    api: &Api,
    transport: &mut impl Transport,
    input: Classify,
) -> Result<ToolResponse, Failure> {
    validate_instructions("question", &input.question)?;
    let choices: Vec<Choice> = input.choices.into_iter().map(Choice::from).collect();
    validate_choices("choices", &choices)?;
    let call = Call {
        evidence: Evidence {
            input: input.input,
            json: input.json,
            image: input.image,
            image_urls: input.image_urls,
            detail: input.detail,
        },
        model: input.model,
        prompt_cache_key: input.prompt_cache_key,
        safety_identifier: input.safety_identifier,
        cache_mode: input.prompt_cache_mode,
    };
    let question = Question::Choice {
        instructions: input.question,
        choices,
        name: None,
    };
    let (answer, model, usage) = ask_one(api, transport, call, &question)?;
    let (choice, confidence, probabilities) = match answer {
        None => (None, None, Vec::new()),
        Some(Answer::Choice {
            choice,
            confidence,
            probabilities,
        }) => (Some(choice), Some(confidence), probabilities),
        Some(other) => return Err(mismatch(&other, "choice")),
    };
    structured(&Classified {
        refused: choice.is_none(),
        choice,
        confidence,
        probabilities,
        model,
        usage,
    })
}

// ---- score ----

/// `score`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Score {
    question: Value,
    levels: Vec<LevelInput>,
    input: Option<Value>,
    json: Option<Value>,
    image: Option<String>,
    #[serde(default)]
    image_urls: Vec<String>,
    detail: Option<Detail>,
    model: Option<String>,
    prompt_cache_key: Option<String>,
    safety_identifier: Option<String>,
    prompt_cache_mode: Option<CacheMode>,
}

/// A level as a bare label or as `{label, description}`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum LevelInput {
    Bare(String),
    Described(Level),
}

impl From<LevelInput> for Level {
    fn from(input: LevelInput) -> Self {
        match input {
            LevelInput::Bare(label) => Self {
                label,
                description: None,
            },
            LevelInput::Described(level) => level,
        }
    }
}

#[derive(Debug, Serialize)]
struct Scored {
    score: Option<f64>,
    confidence: Option<f64>,
    probabilities: Vec<LevelProbability>,
    refused: bool,
    model: String,
    usage: Usage,
}

/// Where the input falls on ordered levels: the probability-weighted level
/// index, 0 for the first.
pub fn score(
    api: &Api,
    transport: &mut impl Transport,
    input: Score,
) -> Result<ToolResponse, Failure> {
    validate_instructions("question", &input.question)?;
    let levels: Vec<Level> = input.levels.into_iter().map(Level::from).collect();
    validate_levels("levels", &levels)?;
    let call = Call {
        evidence: Evidence {
            input: input.input,
            json: input.json,
            image: input.image,
            image_urls: input.image_urls,
            detail: input.detail,
        },
        model: input.model,
        prompt_cache_key: input.prompt_cache_key,
        safety_identifier: input.safety_identifier,
        cache_mode: input.prompt_cache_mode,
    };
    let question = Question::Score {
        instructions: input.question,
        levels,
        name: None,
    };
    let (answer, model, usage) = ask_one(api, transport, call, &question)?;
    let (score, confidence, probabilities) = match answer {
        None => (None, None, Vec::new()),
        Some(Answer::Score {
            score,
            confidence,
            probabilities,
        }) => (Some(score), Some(confidence), probabilities),
        Some(other) => return Err(mismatch(&other, "score")),
    };
    structured(&Scored {
        refused: score.is_none(),
        score,
        confidence,
        probabilities,
        model,
        usage,
    })
}

// ---- ask ----

/// `ask`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ask {
    questions: Vec<Question>,
    input: Option<Value>,
    json: Option<Value>,
    image: Option<String>,
    #[serde(default)]
    image_urls: Vec<String>,
    detail: Option<Detail>,
    model: Option<String>,
    prompt_cache_key: Option<String>,
    prompt_cache_mode: Option<CacheMode>,
    safety_identifier: Option<String>,
}

#[derive(Debug, Serialize)]
struct Asked {
    answers: Vec<Value>,
    model: String,
    usage: Usage,
}

/// Every question's answer, in question order, as the API gives them.
pub fn ask(api: &Api, transport: &mut impl Transport, input: Ask) -> Result<ToolResponse, Failure> {
    if !(1..=MAX_QUESTIONS).contains(&input.questions.len()) {
        return Err(invalid(format!("questions: give 1 to {MAX_QUESTIONS}")));
    }
    for (n, question) in input.questions.iter().enumerate() {
        question.validate(&format!("questions[{n}]"))?;
    }
    let call = Call {
        evidence: Evidence {
            input: input.input,
            json: input.json,
            image: input.image,
            image_urls: input.image_urls,
            detail: input.detail,
        },
        model: input.model,
        prompt_cache_key: input.prompt_cache_key,
        safety_identifier: input.safety_identifier,
        cache_mode: input.prompt_cache_mode,
    };
    let request = request(api, call, &input.questions)?;
    let decision: Decision<Value> = fetch(transport, PROVIDER, request)?;
    structured(&Asked {
        answers: decision.answers,
        model: decision.model,
        usage: decision.usage.into(),
    })
}

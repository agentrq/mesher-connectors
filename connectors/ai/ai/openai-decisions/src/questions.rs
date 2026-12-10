// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Questions as the Decisions API takes them, and the checks that refuse
//! what it would refuse before anything is sent.

use std::collections::HashSet;
use std::fmt;

use mesher_connectors_kit::Failure;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::evidence::check_url;
use crate::invalid;

/// The most questions one request may ask.
pub const MAX_QUESTIONS: usize = 400;

/// The fewest and most choices of a choice question.
pub const CHOICES: (usize, usize) = (2, 255);

/// The fewest and most levels of a score question.
pub const LEVELS: (usize, usize) = (2, 10);

/// The most parts a question's instructions may have.
pub const MAX_PARTS: usize = 16_384;

/// A question about the input.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Question {
    /// How likely a statement about the input is true.
    Predicate {
        instructions: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Which of the choices fits the input.
    Choice {
        instructions: Value,
        choices: Vec<Choice>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Where the input falls on ordered levels, lowest first.
    Score {
        instructions: Value,
        levels: Vec<Level>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

impl Question {
    /// Refuses a question the API would refuse; `at` names it, such as
    /// `questions[2]`.
    pub fn validate(&self, at: &str) -> Result<(), Failure> {
        match self {
            Self::Predicate { instructions, .. } => {
                validate_instructions(&format!("{at}.instructions"), instructions)
            }
            Self::Choice {
                instructions,
                choices,
                ..
            } => {
                validate_instructions(&format!("{at}.instructions"), instructions)?;
                validate_choices(&format!("{at}.choices"), choices)
            }
            Self::Score {
                instructions,
                levels,
                ..
            } => {
                validate_instructions(&format!("{at}.instructions"), instructions)?;
                validate_levels(&format!("{at}.levels"), levels)
            }
        }
    }
}

/// A choice's value: text, or a boolean (distinct from the text `"true"`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ChoiceValue {
    Flag(bool),
    Text(String),
}

impl fmt::Display for ChoiceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flag(flag) => write!(f, "{flag}"),
            Self::Text(text) => write!(f, "{text:?}"),
        }
    }
}

/// One of a choice question's options.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: ChoiceValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// One of a score question's levels.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Refuses instructions that are neither text nor 1 to [`MAX_PARTS`]
/// `input_text`, `input_image` or `input_json` parts. `at` names them.
pub fn validate_instructions(at: &str, instructions: &Value) -> Result<(), Failure> {
    match instructions {
        Value::String(_) => Ok(()),
        Value::Array(parts) if (1..=MAX_PARTS).contains(&parts.len()) => parts
            .iter()
            .enumerate()
            .try_for_each(|(n, part)| validate_part(&format!("{at}[{n}]"), part)),
        Value::Array(_) => Err(invalid(format!("{at}: give 1 to {MAX_PARTS} parts"))),
        _ => Err(invalid(format!(
            "{at} must be text or an array of input_text, input_image and input_json parts"
        ))),
    }
}

/// Refuses an instructions part of another type, or an image without an
/// http(s) or data URL.
fn validate_part(at: &str, part: &Value) -> Result<(), Failure> {
    match part.get("type").and_then(Value::as_str) {
        Some("input_text" | "input_json") => Ok(()),
        Some("input_image") => match part.get("image_url").and_then(Value::as_str) {
            Some(url) => check_url(&format!("{at}.image_url"), url),
            None => Err(invalid(format!("{at}: an input_image needs image_url"))),
        },
        _ => Err(invalid(format!(
            "{at}: a part's type is input_text, input_image or input_json"
        ))),
    }
}

/// Refuses too few or too many choices, or a value given twice.
pub fn validate_choices(at: &str, choices: &[Choice]) -> Result<(), Failure> {
    let (fewest, most) = CHOICES;
    if !(fewest..=most).contains(&choices.len()) {
        return Err(invalid(format!("{at}: give {fewest} to {most} choices")));
    }
    let mut seen = HashSet::with_capacity(choices.len());
    match choices.iter().find(|choice| !seen.insert(&choice.value)) {
        Some(twice) => Err(invalid(format!("{at}: {} is given twice", twice.value))),
        None => Ok(()),
    }
}

/// Refuses too few or too many levels.
pub fn validate_levels(at: &str, levels: &[Level]) -> Result<(), Failure> {
    let (fewest, most) = LEVELS;
    if (fewest..=most).contains(&levels.len()) {
        Ok(())
    } else {
        Err(invalid(format!("{at}: give {fewest} to {most} levels")))
    }
}

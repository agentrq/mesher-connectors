// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Fakes of [`Transport`] and [`Settings`] for tests.

use std::collections::VecDeque;

use mesher_sdk::http::{HttpError, Request, Response};

use crate::{Settings, Transport};

/// A transport that records what it is sent and answers from a queue.
#[derive(Debug, Default)]
pub struct FakeTransport {
    /// Every request sent, in order.
    pub sent: Vec<Request>,
    answers: VecDeque<Result<Response, HttpError>>,
}

impl FakeTransport {
    /// A transport that answers with `answers`, one per request.
    #[must_use]
    pub fn new(answers: impl IntoIterator<Item = Result<Response, HttpError>>) -> Self {
        Self {
            sent: Vec::new(),
            answers: answers.into_iter().collect(),
        }
    }

    /// A transport whose every request gets one of `answers`, in order:
    /// `(status, body)` pairs.
    #[must_use]
    pub fn answering<'a>(answers: impl IntoIterator<Item = (u16, &'a str)>) -> Self {
        Self::new(
            answers
                .into_iter()
                .map(|(status, body)| Ok(response(status, body))),
        )
    }

    /// The body of the `n`th request sent, as JSON.
    ///
    /// # Panics
    ///
    /// When fewer than `n + 1` requests were sent or the body is not JSON.
    #[must_use]
    pub fn body(&self, n: usize) -> serde_json::Value {
        serde_json::from_slice(&self.sent[n].body).expect("a JSON body")
    }

    /// The value of header `name` on the `n`th request sent.
    ///
    /// # Panics
    ///
    /// When fewer than `n + 1` requests were sent.
    #[must_use]
    pub fn header(&self, n: usize, name: &str) -> Option<&str> {
        self.sent[n]
            .headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

impl Transport for FakeTransport {
    fn send(&mut self, request: Request) -> Result<Response, HttpError> {
        self.sent.push(request);
        self.answers
            .pop_front()
            .expect("an answer queued for every request")
    }
}

/// An answer with `status` and `body`.
#[must_use]
pub fn response(status: u16, body: &str) -> Response {
    Response {
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

/// A binary answer with `status`, a `content-type` of `mime` and `body`.
#[must_use]
pub fn binary(status: u16, mime: &str, body: &[u8]) -> Response {
    Response {
        status,
        headers: vec![("content-type".to_owned(), mime.to_owned())],
        body: body.to_vec(),
    }
}

/// Inputs set to fixed values.
#[derive(Debug, Clone, Default)]
pub struct FakeSettings(Vec<(String, String)>);

impl FakeSettings {
    /// Inputs with these `(key, value)` pairs.
    #[must_use]
    pub fn new<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect(),
        )
    }
}

impl Settings for FakeSettings {
    fn get(&self, key: &str) -> Option<String> {
        self.0
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    }
}

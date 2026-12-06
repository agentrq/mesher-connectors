// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::Failure;
use mesher_sdk::ConnectorError;
use serde::Serialize;

pub mod batches;
pub mod files;
pub mod messages;
pub mod models;
pub mod skills;

/// Input the API would refuse, refused before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// The value of an input an action needs, else an error naming it.
fn required<T>(value: Option<T>, field: &str, action: &str) -> Result<T, Failure> {
    value.ok_or_else(|| invalid(format!("action {action} needs {field}")))
}

/// What a delete answers: the id of what is gone.
#[derive(Debug, Serialize)]
struct Deleted {
    deleted: String,
}

/// The media type a file name's extension suggests, for uploads that name
/// none.
pub(crate) fn mime_of(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map_or_else(String::new, |(_, ext)| ext.to_ascii_lowercase());
    match extension.as_str() {
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "py" => "text/x-python",
        "html" => "text/html",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "zip" => "application/zip",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

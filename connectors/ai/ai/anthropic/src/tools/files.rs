// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `files`: the Files API. Upload once and refer to the file by id in
//! messages; download what code execution and skills made.

use mesher_connectors_kit::media::{
    Multipart, decode_base64, encode_base64, fetch_bytes, media_block, structured_with,
};
use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured, with_query};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use super::{Deleted, invalid, mime_of, required};
use crate::{Api, PROVIDER};

/// The shortest and longest `expiresInSeconds` the API takes.
const EXPIRY_SECONDS: std::ops::RangeInclusive<u64> = 3_600..=7_776_000;

/// What `files` does.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Upload,
    List,
    Get,
    Delete,
    Download,
}

/// `files`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Files {
    action: Action,
    file_id: Option<String>,
    data: Option<String>,
    filename: Option<String>,
    mime_type: Option<String>,
    expires_in_seconds: Option<u64>,
    limit: Option<u32>,
    page: Option<String>,
    ids: Option<Vec<String>>,
}

/// A file's metadata.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct File {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    downloadable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
}

impl File {
    /// A file known only by its id.
    pub fn bare(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            filename: None,
            mime_type: None,
            size_bytes: None,
            created_at: None,
            downloadable: None,
            expires_at: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct FileList {
    data: Vec<File>,
    #[serde(default)]
    next_page: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeletedBody {
    id: String,
}

/// `files`' answer: the field the action fills.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<File>,
    #[serde(skip_serializing_if = "Option::is_none")]
    files: Option<Vec<File>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_page: Option<String>,
}

impl Answer {
    fn file(file: File) -> Self {
        Self {
            file: Some(file),
            files: None,
            next_page: None,
        }
    }
}

/// Runs the `files` action the input names.
pub fn files(
    api: &Api,
    transport: &mut impl Transport,
    input: Files,
) -> Result<ToolResponse, Failure> {
    match input.action {
        Action::Upload => upload(api, transport, input),
        Action::List => list(api, transport, input),
        Action::Get => {
            let id = required(input.file_id, "fileId", "get")?;
            structured(&Answer::file(metadata(api, transport, &id)?))
        }
        Action::Delete => {
            let id = required(input.file_id, "fileId", "delete")?;
            let path = format!("/v1/files/{}", encode(&id));
            let gone: DeletedBody = fetch(transport, PROVIDER, api.delete(&path))?;
            structured(&Deleted { deleted: gone.id })
        }
        Action::Download => {
            let id = required(input.file_id, "fileId", "download")?;
            download(api, transport, &id)
        }
    }
}

fn metadata(api: &Api, transport: &mut impl Transport, id: &str) -> Result<File, Failure> {
    fetch(
        transport,
        PROVIDER,
        api.get(&format!("/v1/files/{}", encode(id))),
    )
}

/// Uploads base64 `data` as a file named `filename`.
fn upload(
    api: &Api,
    transport: &mut impl Transport,
    input: Files,
) -> Result<ToolResponse, Failure> {
    let data = required(input.data, "data", "upload")?;
    let filename = required(input.filename, "filename", "upload")?;
    if let Some(seconds) = input.expires_in_seconds
        && !EXPIRY_SECONDS.contains(&seconds)
    {
        return Err(invalid(
            "expiresInSeconds must be between 3600 (an hour) and 7776000 (90 days)",
        ));
    }
    let bytes = decode_base64("data", &data)?;
    let from_url = data
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(";base64,"))
        .map(|(mime, _)| mime.to_owned());
    let mime = input
        .mime_type
        .or(from_url)
        .unwrap_or_else(|| mime_of(&filename).to_owned());
    let mut form = Multipart::new().file("file", &filename, &mime, &bytes);
    if let Some(seconds) = input.expires_in_seconds {
        form = form.text("expires_in_seconds", &seconds.to_string());
    }
    let file: File = fetch(transport, PROVIDER, api.post_form("/v1/files", form))?;
    structured(&Answer::file(file))
}

/// A page of files, newest first, or the files `ids` names.
fn list(api: &Api, transport: &mut impl Transport, input: Files) -> Result<ToolResponse, Failure> {
    let url = match input.ids {
        Some(_) if input.limit.is_some() || input.page.is_some() => {
            return Err(invalid("ids cannot be combined with limit or page"));
        }
        Some(ids) => {
            let query: Vec<String> = ids
                .iter()
                .map(|id| format!("ids%5B%5D={}", encode(id)))
                .collect();
            format!("/v1/files?{}", query.join("&"))
        }
        None => with_query(
            "/v1/files",
            [
                ("limit", input.limit.map(|limit| limit.to_string())),
                ("page", input.page),
            ],
        ),
    };
    let listed: FileList = fetch(transport, PROVIDER, api.get(&url))?;
    structured(&Answer {
        file: None,
        files: Some(listed.data),
        next_page: listed.next_page,
    })
}

/// A downloadable file's bytes as a content block, with its metadata.
fn download(api: &Api, transport: &mut impl Transport, id: &str) -> Result<ToolResponse, Failure> {
    let file = metadata(api, transport, id)?;
    if file.downloadable == Some(false) {
        return Err(invalid(format!(
            "{id} is not downloadable: only files made by code execution or skills are"
        )));
    }
    let path = format!("/v1/files/{}/content", encode(id));
    let bytes = fetch_bytes(
        transport,
        PROVIDER,
        api.get_bytes(&path),
        "application/octet-stream",
    )?;
    let mime = file.mime_type.clone().unwrap_or(bytes.mime);
    let block = media_block(&api.url(&path), &mime, &encode_base64(&bytes.body));
    structured_with(&Answer::file(file), vec![block])
}

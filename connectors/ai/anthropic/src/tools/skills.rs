// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `skills`: the Skills API. Custom skills, uploaded as a zip or as files,
//! load into the code execution container of `createMessage`.

use mesher_connectors_kit::media::{Multipart, decode_base64};
use mesher_connectors_kit::{Failure, Transport, encode, fetch, structured, with_query};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Deleted, invalid, mime_of, required};
use crate::{Api, PROVIDER};

/// What `skills` does.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Create,
    List,
    Get,
    Delete,
    CreateVersion,
    ListVersions,
    GetVersion,
    DeleteVersion,
}

/// `skills`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkillsInput {
    action: Action,
    skill_id: Option<String>,
    version: Option<String>,
    display_name: Option<String>,
    archive: Option<String>,
    #[serde(default)]
    files: Vec<SkillFile>,
    source: Option<String>,
    limit: Option<u32>,
    page: Option<String>,
}

/// One file of a skill: its path under the skill's folder and its bytes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillFile {
    path: String,
    data: String,
}

/// A skill as the API describes it.
#[derive(Debug, Deserialize)]
struct SkillBody {
    id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    latest_version_id: Option<String>,
    #[serde(default)]
    source: Value,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Skill {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latest_version_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,
}

impl From<SkillBody> for Skill {
    fn from(body: SkillBody) -> Self {
        Self {
            id: body.id,
            display_name: body.display_name,
            latest_version_id: body.latest_version_id,
            source: body.source["type"].as_str().map(str::to_owned),
            created_at: body.created_at,
            updated_at: body.updated_at,
        }
    }
}

/// A version of a skill.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Version {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skill_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Page<T> {
    data: Vec<T>,
    #[serde(default)]
    next_page: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeletedBody {
    id: String,
}

/// `skills`' answer: the field the action fills.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    #[serde(skip_serializing_if = "Option::is_none")]
    skill: Option<Skill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skills: Option<Vec<Skill>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<Version>,
    #[serde(skip_serializing_if = "Option::is_none")]
    versions: Option<Vec<Version>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_page: Option<String>,
}

/// Runs the `skills` action the input names.
pub fn skills(
    api: &Api,
    transport: &mut impl Transport,
    input: &SkillsInput,
) -> Result<ToolResponse, Failure> {
    let skill_path = |action: &str| -> Result<String, Failure> {
        let id = required(input.skill_id.as_deref(), "skillId", action)?;
        Ok(format!("/v1/skills/{}", encode(id)))
    };
    let version_path = |action: &str| -> Result<String, Failure> {
        let skill = skill_path(action)?;
        let version = required(input.version.as_deref(), "version", action)?;
        Ok(format!("{skill}/versions/{}", encode(version)))
    };
    let page = || {
        [
            ("limit", input.limit.map(|limit| limit.to_string())),
            ("page", input.page.clone()),
        ]
    };
    let answer = match input.action {
        Action::Create => {
            let mut form = upload_form(input.archive.as_deref(), &input.files)?;
            if let Some(name) = &input.display_name {
                form = form.text("display_name", name);
            }
            let skill: SkillBody = fetch(transport, PROVIDER, api.post_form("/v1/skills", form))?;
            Answer {
                skill: Some(skill.into()),
                ..Answer::default()
            }
        }
        Action::List => {
            let mut query = page().to_vec();
            query.push(("source", input.source.clone()));
            let url = with_query("/v1/skills", query);
            let listed: Page<SkillBody> = fetch(transport, PROVIDER, api.get(&url))?;
            Answer {
                skills: Some(listed.data.into_iter().map(Skill::from).collect()),
                next_page: listed.next_page,
                ..Answer::default()
            }
        }
        Action::Get => {
            let skill: SkillBody = fetch(transport, PROVIDER, api.get(&skill_path("get")?))?;
            Answer {
                skill: Some(skill.into()),
                ..Answer::default()
            }
        }
        Action::Delete => return delete(api, transport, &skill_path("delete")?),
        Action::CreateVersion => {
            let path = format!("{}/versions", skill_path("createVersion")?);
            let form = upload_form(input.archive.as_deref(), &input.files)?;
            let version: Version = fetch(transport, PROVIDER, api.post_form(&path, form))?;
            Answer {
                version: Some(version),
                ..Answer::default()
            }
        }
        Action::ListVersions => {
            let path = format!("{}/versions", skill_path("listVersions")?);
            let url = with_query(&path, page());
            let listed: Page<Version> = fetch(transport, PROVIDER, api.get(&url))?;
            Answer {
                versions: Some(listed.data),
                next_page: listed.next_page,
                ..Answer::default()
            }
        }
        Action::GetVersion => {
            let version: Version =
                fetch(transport, PROVIDER, api.get(&version_path("getVersion")?))?;
            Answer {
                version: Some(version),
                ..Answer::default()
            }
        }
        Action::DeleteVersion => {
            return delete(api, transport, &version_path("deleteVersion")?);
        }
    };
    structured(&answer)
}

fn delete(api: &Api, transport: &mut impl Transport, path: &str) -> Result<ToolResponse, Failure> {
    let gone: DeletedBody = fetch(transport, PROVIDER, api.delete(path))?;
    structured(&Deleted { deleted: gone.id })
}

/// The `files[]` parts of a skill upload: a zip `archive`, or `files` by
/// path, with a `SKILL.md` at the top of one folder.
fn upload_form(archive: Option<&str>, files: &[SkillFile]) -> Result<Multipart, Failure> {
    if archive.is_none() && files.is_empty() {
        return Err(invalid(
            "give archive (a zip of the skill's folder) or files",
        ));
    }
    let mut form = Multipart::new();
    if let Some(archive) = archive {
        let bytes = decode_base64("archive", archive)?;
        form = form.file("files[]", "skill.zip", "application/zip", &bytes);
    }
    for (index, file) in files.iter().enumerate() {
        let bytes = decode_base64(&format!("files[{index}].data"), &file.data)?;
        form = form.file("files[]", &file.path, mime_of(&file.path), &bytes);
    }
    Ok(form)
}

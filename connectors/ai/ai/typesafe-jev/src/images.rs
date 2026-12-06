// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Pictures in a request: the agent gives each as base64 under a reference
//! it writes wherever the picture belongs (the state, a question's
//! instructions, its criteria), and the request lists them in `assets`.
//! The API takes no image links, only the bytes.

use indexmap::IndexMap;
use mesher_connectors_kit::Failure;
use mesher_connectors_kit::media::{decode_base64, encode_base64};
use serde::Serialize;
use serde_json::Value;

use crate::tools::invalid;

/// The header a request with a picture or a box question must send.
pub const IMAGES_HEADER: &str = "TypeSafe-Danger-Zone-Images";

/// The header that raises the context limits to 262k tokens.
pub const LONG_CONTEXT_HEADER: &str = "TypeSafe-Danger-Zone-Long-Context";

/// The largest image file the API takes, decoded.
pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;

/// The longest reference, in bytes of UTF-8.
pub const MAX_REFERENCE_BYTES: usize = 1024;

/// The most bytes all of a request's references may have together.
pub const MAX_REFERENCES_BYTES: usize = 65_536;

/// An image as the request's `assets` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asset {
    #[serde(rename = "type")]
    kind: &'static str,
    format: &'static str,
    data_base64: String,
}

/// The format of an image file, read from its first bytes: the API takes
/// PNG and JPEG only.
fn format(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else {
        None
    }
}

/// Whether `reference` occurs in a string anywhere in `value` (object keys
/// excluded, as the API replaces only values).
fn mentions(value: &Value, reference: &str) -> bool {
    match value {
        Value::String(text) => text.contains(reference),
        Value::Array(items) => items.iter().any(|item| mentions(item, reference)),
        Value::Object(map) => map.values().any(|item| mentions(item, reference)),
        _ => false,
    }
}

/// The `assets` for `images`, after refusing what the API would refuse: a
/// blank, long or unused reference, a file that is not base64, not PNG or
/// JPEG, or too large. `texts` are where references may occur.
pub fn assets(
    images: &IndexMap<String, String>,
    texts: &[&Value],
) -> Result<IndexMap<String, Asset>, Failure> {
    let total: usize = images.keys().map(String::len).sum();
    if total > MAX_REFERENCES_BYTES {
        return Err(invalid(format!(
            "images: references may have {MAX_REFERENCES_BYTES} bytes together"
        )));
    }
    images
        .iter()
        .map(|(reference, data)| {
            if reference.trim().is_empty() {
                return Err(invalid("images: a reference cannot be blank"));
            }
            if reference.len() > MAX_REFERENCE_BYTES {
                return Err(invalid(format!(
                    "images: a reference may have {MAX_REFERENCE_BYTES} bytes"
                )));
            }
            if !texts.iter().any(|text| mentions(text, reference)) {
                return Err(invalid(format!(
                    "images.{reference}: write the reference in the state, a question or its criteria"
                )));
            }
            let bytes = decode_base64(&format!("images.{reference}"), data)?;
            let format = format(&bytes)
                .ok_or_else(|| invalid(format!("images.{reference}: give a PNG or JPEG image")))?;
            if bytes.len() > MAX_IMAGE_BYTES {
                return Err(invalid(format!(
                    "images.{reference}: an image may have 16 MiB"
                )));
            }
            let asset = Asset {
                kind: "image",
                format,
                data_base64: encode_base64(&bytes),
            };
            Ok((reference.clone(), asset))
        })
        .collect()
}

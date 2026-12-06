// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{URL, call, invalid_input};
use crate::content::sniff;

const COUNT: &str = r#"{"totalTokens":7}"#;

/// The `contents` `countTokens` sends for `input`.
fn contents_of(input: &serde_json::Value) -> serde_json::Value {
    let mut transport = FakeTransport::answering([(200, COUNT)]);
    call("countTokens", input, &mut transport).unwrap();
    assert_eq!(transport.sent[0].url, format!("{URL}:countTokens"));
    transport.body(0)["contents"].clone()
}

#[test]
fn files_go_before_the_prompt_by_uri_or_bytes() {
    let contents = contents_of(&json!({
        "prompt": "Compare them.",
        "file": { "uri": "gs://bucket/report.pdf" },
        "files": [
            { "uri": "https://www.youtube.com/watch?v=abc" },
            { "uri": "https://example.com/a/clip?x=1", "mimeType": "video/webm" },
            { "data": "data:image/png;base64,iVBORw0KGgo=" },
            { "data": "JVBERi0x" },
            { "data": "aGVsbG8=", "mimeType": " text/plain " }
        ]
    }));
    assert_eq!(
        contents,
        json!([{ "role": "user", "parts": [
            { "fileData": { "mimeType": "application/pdf", "fileUri": "gs://bucket/report.pdf" } },
            { "fileData": { "mimeType": "video/mp4", "fileUri": "https://www.youtube.com/watch?v=abc" } },
            { "fileData": { "mimeType": "video/webm", "fileUri": "https://example.com/a/clip?x=1" } },
            { "inlineData": { "mimeType": "image/png", "data": "iVBORw0KGgo=" } },
            { "inlineData": { "mimeType": "application/pdf", "data": "JVBERi0x" } },
            { "inlineData": { "mimeType": "text/plain", "data": "aGVsbG8=" } },
            { "text": "Compare them." }
        ]}])
    );
}

#[test]
fn uri_extensions_and_hosts_name_the_type() {
    let cases = [
        ("https://youtu.be/abc", "video/mp4"),
        ("https://m.youtube.com/watch?v=abc", "video/mp4"),
        ("https://youtube.com/shorts/abc", "video/mp4"),
        ("http://example.com/notes.TXT", "text/plain"),
        ("gs://b/readme.md", "text/markdown"),
        ("gs://b/t.csv", "text/csv"),
        ("gs://b/p.htm", "text/html"),
        ("gs://b/p.html", "text/html"),
        ("gs://b/d.json", "application/json"),
        ("gs://b/i.png", "image/png"),
        ("gs://b/i.jpg", "image/jpeg"),
        ("gs://b/i.jpeg", "image/jpeg"),
        ("gs://b/i.gif", "image/gif"),
        ("gs://b/i.webp", "image/webp"),
        ("gs://b/i.heic", "image/heic"),
        ("gs://b/a.wav", "audio/wav"),
        ("gs://b/a.mp3", "audio/mpeg"),
        ("gs://b/a.flac", "audio/flac"),
        ("gs://b/a.ogg", "audio/ogg"),
        ("gs://b/a.m4a", "audio/mp4"),
        ("gs://b/v.mp4#t=3", "video/mp4"),
        ("gs://b/v.mov", "video/quicktime"),
        ("gs://b/v.webm", "video/webm"),
        ("gs://b/v.mpeg", "video/mpeg"),
        ("gs://b/v.mpg", "video/mpeg"),
    ];
    for (uri, mime) in cases {
        let contents = contents_of(&json!({ "prompt": "x", "file": { "uri": uri } }));
        assert_eq!(
            contents[0]["parts"][0]["fileData"]["mimeType"], mime,
            "{uri}"
        );
    }
}

#[test]
fn a_uri_without_a_known_type_needs_one() {
    for uri in [
        "gs://b/blob.bin",
        "gs://b/folder.v2/blob",
        "https://example.com/",
    ] {
        let message = invalid_input(call(
            "countTokens",
            &json!({ "prompt": "x", "file": { "uri": uri } }),
            &mut FakeTransport::default(),
        ));
        assert_eq!(
            message,
            format!("file needs mimeType: {uri} does not say its type")
        );
    }
}

#[test]
fn files_are_checked_before_anything_is_sent() {
    let cases = [
        (
            json!({ "uri": "ftp://x/y.pdf" }),
            "file.uri must be a gs:// URI or an http(s) URL",
        ),
        (json!({}), "file needs exactly one of uri or data"),
        (
            json!({ "uri": "gs://b/a.pdf", "data": "AA==" }),
            "file needs exactly one of uri or data",
        ),
        (json!({ "data": "" }), "file.data is empty"),
        (json!({ "data": "AAAA" }), "file needs mimeType"),
    ];
    for (file, expected) in cases {
        let message = invalid_input(call(
            "countTokens",
            &json!({ "prompt": "x", "file": file }),
            &mut FakeTransport::default(),
        ));
        assert_eq!(message, expected, "{file}");
    }
    let message = invalid_input(call(
        "countTokens",
        &json!({ "prompt": "x", "files": [{ "data": "!!" }] }),
        &mut FakeTransport::default(),
    ));
    assert!(
        message.starts_with("files[0].data is not base64"),
        "{message}"
    );
}

#[test]
fn files_join_the_last_user_turn_of_contents() {
    let contents = contents_of(&json!({
        "contents": [
            { "role": "user", "parts": [{ "text": "Hi" }] },
            { "role": "model", "parts": [{ "text": "Hello" }] },
            { "parts": [{ "text": "What is in it?" }] }
        ],
        "file": { "uri": "gs://b/i.png" }
    }));
    assert_eq!(
        contents[2],
        json!({ "parts": [
            { "fileData": { "mimeType": "image/png", "fileUri": "gs://b/i.png" } },
            { "text": "What is in it?" }
        ]})
    );

    let without_parts = contents_of(&json!({
        "contents": [{ "role": "user" }],
        "file": { "uri": "gs://b/i.png" }
    }));
    assert_eq!(
        without_parts,
        json!([{ "role": "user", "parts": [{ "fileData": { "mimeType": "image/png", "fileUri": "gs://b/i.png" } }] }])
    );

    let message = invalid_input(call(
        "countTokens",
        &json!({ "contents": [{ "role": "model", "parts": [] }], "file": { "uri": "gs://b/i.png" } }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(message, "files need a user turn in contents");
}

#[test]
fn contents_go_as_given_without_files() {
    let given = json!([{ "role": "user", "parts": [{ "text": "Hi" }] }]);
    assert_eq!(contents_of(&json!({ "contents": given })), given);
}

#[test]
fn a_conversation_is_a_prompt_or_contents() {
    for input in [
        json!({}),
        json!({ "prompt": "x", "contents": [{ "role": "user", "parts": [] }] }),
    ] {
        let message = invalid_input(call("countTokens", &input, &mut FakeTransport::default()));
        assert_eq!(message, "give either prompt or contents");
    }
}

#[test]
fn bytes_name_their_type() {
    let cases: [(&[u8], Option<&str>); 12] = [
        (b"%PDF-1.7", Some("application/pdf")),
        (b"\x89PNG\r\n", Some("image/png")),
        (&[0xFF, 0xD8, 0xFF, 0xE0], Some("image/jpeg")),
        (b"GIF89a", Some("image/gif")),
        (b"RIFF\0\0\0\0WEBPVP8 ", Some("image/webp")),
        (b"RIFF\0\0\0\0WAVEfmt ", Some("audio/wav")),
        (b"ID3\x04", Some("audio/mpeg")),
        (&[0xFF, 0xFB, 0x90], Some("audio/mpeg")),
        (b"fLaC\0", Some("audio/flac")),
        (b"\0\0\0\x18ftypmp42", Some("video/mp4")),
        (b"RIFF", None),
        (b"plain", None),
    ];
    for (bytes, mime) in cases {
        assert_eq!(sniff(bytes), mime, "{bytes:?}");
    }
}

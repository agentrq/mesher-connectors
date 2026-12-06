// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_sdk::http::HttpError;
use serde_json::json;

use super::*;
use crate::fake::{FakeTransport, binary, response};

#[test]
fn base64_round_trips_and_takes_data_urls() {
    assert_eq!(encode_base64(b"hi!"), "aGkh");
    assert_eq!(decode_base64("image", "aGkh").unwrap(), b"hi!");
    assert_eq!(
        decode_base64("image", "data:image/png;base64,aG\nkh").unwrap(),
        b"hi!"
    );
    let bad = decode_base64("image", "not base64!");
    assert!(
        matches!(&bad, Err(ConnectorError::InvalidInput(m)) if m.starts_with("image is not base64")),
        "{bad:?}"
    );
}

#[test]
fn media_blocks_by_type() {
    assert_eq!(
        media_block("openai://image/1", "image/png", "aGkh"),
        json!({"type": "image", "data": "aGkh", "mimeType": "image/png"})
    );
    assert_eq!(
        media_block("openai://speech/1", "audio/mpeg", "aGkh"),
        json!({"type": "audio", "data": "aGkh", "mimeType": "audio/mpeg"})
    );
    assert_eq!(
        media_block("openai://video/v1", "video/mp4", "aGkh"),
        json!({
            "type": "resource",
            "resource": {"uri": "openai://video/v1", "mimeType": "video/mp4", "blob": "aGkh"},
        })
    );
}

#[test]
fn link_blocks_name_the_type_when_known() {
    assert_eq!(
        link_block("https://cdn.test/a.png", "image 1", Some("image/png")),
        json!({"type": "resource_link", "uri": "https://cdn.test/a.png", "name": "image 1", "mimeType": "image/png"})
    );
    assert_eq!(
        link_block("https://cdn.test/a", "a", None),
        json!({"type": "resource_link", "uri": "https://cdn.test/a", "name": "a"})
    );
}

#[test]
fn structured_answers_carry_extra_blocks() {
    let image = media_block("x://1", "image/png", "aGkh");
    let answer = structured_with(&json!({"images": 1}), vec![image.clone()]).unwrap();
    let content: Value = serde_json::from_str(&answer.content).unwrap();
    assert_eq!(
        content,
        json!([{"type": "text", "text": r#"{"images":1}"#}, image])
    );
    assert_eq!(answer.structured.as_deref(), Some(r#"{"images":1}"#));

    let plain = structured_with(&json!({"a": 1}), Vec::new()).unwrap();
    assert_eq!(plain, ToolResponse::structured(&json!({"a": 1})).unwrap());
    assert!(matches!(
        structured_with(&json!([1]), Vec::new()),
        Err(Failure::Connector(ConnectorError::Internal(_)))
    ));
}

#[test]
fn fetch_bytes_returns_the_body_and_its_type() {
    let mut transport = FakeTransport::new([
        Ok(binary(200, "audio/mpeg; charset=binary", b"ID3")),
        Ok(response(200, "raw")),
        Ok(binary(200, " ", b"x")),
        Ok(response(404, r#"{"error":{"message":"no such video"}}"#)),
        Err(HttpError::Transport("down".into())),
    ]);
    let request = || Request::get("https://api.test/content");
    let got = fetch_bytes(
        &mut transport,
        "Test",
        request(),
        "application/octet-stream",
    );
    assert_eq!(
        got,
        Ok(Bytes {
            body: b"ID3".to_vec(),
            mime: "audio/mpeg".into()
        })
    );
    let untyped = fetch_bytes(&mut transport, "Test", request(), "video/mp4").unwrap();
    assert_eq!(untyped.mime, "video/mp4");
    let blank = fetch_bytes(&mut transport, "Test", request(), "video/mp4").unwrap();
    assert_eq!(blank.mime, "video/mp4");
    assert_eq!(
        fetch_bytes(&mut transport, "Test", request(), "video/mp4"),
        Err(Failure::Api(ToolResponse::error(
            "Test answered 404: no such video"
        )))
    );
    assert!(matches!(
        fetch_bytes(&mut transport, "Test", request(), "video/mp4"),
        Err(Failure::Connector(ConnectorError::Upstream(_)))
    ));
}

#[test]
fn multipart_forms_hold_fields_and_files() {
    let request = Multipart::new()
        .text("model", "whisper-1")
        .optional("temperature", Some(&json!(0.2)))
        .optional("language", Some(&json!("en")))
        .optional("prompt", None)
        .optional("skip", Some(&Value::Null))
        .file("file", "a\"b.mp3", "audio/mpeg\r\n", b"ID3")
        .into_request(Request::post("https://api.test/v1/audio/transcriptions"));
    assert_eq!(
        request.headers,
        [(
            "content-type".to_owned(),
            format!("multipart/form-data; boundary={BOUNDARY}")
        )]
    );
    let expected = format!(
        "--{BOUNDARY}\r\ncontent-disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n\
         --{BOUNDARY}\r\ncontent-disposition: form-data; name=\"temperature\"\r\n\r\n0.2\r\n\
         --{BOUNDARY}\r\ncontent-disposition: form-data; name=\"language\"\r\n\r\nen\r\n\
         --{BOUNDARY}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"a_b.mp3\"\r\n\
         content-type: audio/mpeg\r\n\r\nID3\r\n\
         --{BOUNDARY}--\r\n"
    );
    assert_eq!(String::from_utf8(request.body).unwrap(), expected);
}

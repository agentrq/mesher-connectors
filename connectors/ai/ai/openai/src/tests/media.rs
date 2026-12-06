// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Images, provenance, speech and transcription, and the media helpers.

use mesher_connectors_kit::fake::{FakeTransport, binary};
use mesher_sdk::http::Method;
use serde_json::json;

use super::{blocks_of, call, structured_of, text_body};
use crate::ConnectorError;
use crate::common::{Upload, extension_of, image_mime, is_text, mime_of, sniff};

const PNG: &str = "iVBORw0KGgo=";

#[test]
fn generate_image_returns_image_blocks_and_links() {
    let body = r#"{"created":1,"output_format":"jpeg","size":"1024x1024","quality":"high","background":"opaque",
        "data":[{"b64_json":"/9j/4A==","revised_prompt":"a red fox"},{"url":"https://img.test/1.png"},{}],
        "usage":{"input_tokens":10,"output_tokens":100,"total_tokens":110}}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let input = json!({
        "prompt": "A fox", "n": 2, "size": "1024x1024", "quality": "high", "background": "opaque",
        "outputFormat": "jpeg", "outputCompression": 80, "moderation": "low",
        "frameCount": 4, "frameDurationMs": 100
    });
    let answer = call("generateImage", &input, &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/images/generations"
    );
    assert_eq!(
        transport.body(0),
        json!({
            "model": "gpt-image-2", "prompt": "A fox", "n": 2, "size": "1024x1024", "quality": "high",
            "background": "opaque", "output_format": "jpeg", "output_compression": 80, "moderation": "low",
            "frame_count": 4, "frame_duration_ms": 100
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "gpt-image-2", "created": 1,
            "images": [
                { "mimeType": "image/jpeg", "bytes": 4, "revisedPrompt": "a red fox" },
                { "mimeType": "image/jpeg", "url": "https://img.test/1.png" },
                { "mimeType": "image/jpeg" }
            ],
            "size": "1024x1024", "quality": "high", "background": "opaque",
            "usage": { "inputTokens": 10, "outputTokens": 100, "totalTokens": 110 }
        })
    );
    let blocks = blocks_of(&answer);
    assert_eq!(blocks.len(), 3);
    assert_eq!(
        blocks[1],
        json!({ "type": "image", "data": "/9j/4A==", "mimeType": "image/jpeg" })
    );
    assert_eq!(
        blocks[2],
        json!({ "type": "resource_link", "uri": "https://img.test/1.png", "name": "image 2" })
    );
}

#[test]
fn edit_image_takes_urls_file_ids_and_base64() {
    let body = r#"{"created":2,"data":[{"b64_json":"iVBORw0KGgo="}]}"#;
    let mut transport = FakeTransport::answering([(200, body), (200, body)]);
    let input = json!({
        "prompt": "Add a hat", "images": ["https://img.test/a.png", "file-a"], "image": PNG,
        "mask": "file-mask", "model": "gpt-image-2.5-flare", "n": 1, "size": "auto", "quality": "low",
        "background": "transparent", "outputFormat": "png", "outputCompression": 100,
        "inputFidelity": "high", "moderation": "auto"
    });
    let answer = call("editImage", &input, &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/images/edits"
    );
    assert_eq!(
        transport.body(0),
        json!({
            "model": "gpt-image-2.5-flare", "prompt": "Add a hat",
            "images": [
                { "image_url": "https://img.test/a.png" }, { "file_id": "file-a" },
                { "image_url": "data:image/png;base64,iVBORw0KGgo=" }
            ],
            "mask": { "file_id": "file-mask" }, "n": 1, "size": "auto", "quality": "low",
            "background": "transparent", "output_format": "png", "output_compression": 100,
            "input_fidelity": "high", "moderation": "auto"
        })
    );
    assert_eq!(structured_of(&answer)["images"][0]["mimeType"], "image/png");

    let input = json!({ "prompt": "x", "images": ["file-a"], "maskData": PNG });
    call("editImage", &input, &mut transport).unwrap();
    assert_eq!(
        transport.body(1)["mask"],
        json!({ "image_url": "data:image/png;base64,iVBORw0KGgo=" })
    );
}

#[test]
fn edit_image_refuses_missing_images_and_two_masks() {
    let mut transport = FakeTransport::default();
    for (input, why) in [
        (
            json!({ "prompt": "x" }),
            "give the image to edit: images, image or both",
        ),
        (
            json!({ "prompt": "x", "images": ["file-a"], "mask": "file-m", "maskData": PNG }),
            "give mask or maskData, not both",
        ),
    ] {
        assert_eq!(
            call("editImage", &input, &mut transport),
            Err(ConnectorError::InvalidInput(why.into()))
        );
    }
    let bad = call(
        "editImage",
        &json!({ "prompt": "x", "image": "%" }),
        &mut transport,
    );
    assert!(
        matches!(bad, Err(ConnectorError::InvalidInput(m)) if m.starts_with("image is not base64"))
    );
    let bad = call(
        "editImage",
        &json!({ "prompt": "x", "images": ["file-a"], "maskData": "%" }),
        &mut transport,
    );
    assert!(
        matches!(bad, Err(ConnectorError::InvalidInput(m)) if m.starts_with("maskData is not base64"))
    );
}

#[test]
fn check_provenance_uploads_the_file() {
    let body = r#"{"object":"content_provenance_check","created_at":1,"results":[
        {"type":"c2pa","outcome":"detected","model":"gpt-image-2","validation_state":"valid"},
        {"type":"synthid","outcome":"not_detected"}]}"#;
    let mut transport = FakeTransport::answering([(200, body), (200, r#"{"results":[]}"#)]);
    let answer = call("checkProvenance", &json!({ "data": PNG }), &mut transport).unwrap();
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/content_provenance_checks"
    );
    let sent = text_body(&transport, 0);
    assert!(
        sent.contains("name=\"file\"; filename=\"file.png\"\r\ncontent-type: image/png"),
        "{sent}"
    );
    let summary = structured_of(&answer);
    assert_eq!(summary["detected"], true);
    assert_eq!(summary["results"][0]["validation_state"], "valid");

    let input = json!({ "data": "aGk=", "filename": "voice.wav" });
    let answer = call("checkProvenance", &input, &mut transport).unwrap();
    assert!(text_body(&transport, 1).contains("filename=\"voice.wav\"\r\ncontent-type: audio/wav"));
    assert_eq!(
        structured_of(&answer),
        json!({ "detected": false, "results": [] })
    );
}

#[test]
fn speak_returns_an_audio_block() {
    let mut transport = FakeTransport::new([Ok(binary(200, "audio/mpeg", b"ID3abc"))]);
    let answer = call("speak", &json!({ "input": "Hello" }), &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/audio/speech"
    );
    assert_eq!(
        transport.header(0, "accept"),
        Some("application/octet-stream")
    );
    assert_eq!(
        transport.body(0),
        json!({ "model": "gpt-4o-mini-tts", "input": "Hello", "voice": "marin", "response_format": "mp3" })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "gpt-4o-mini-tts", "voice": "marin", "mimeType": "audio/mpeg", "bytes": 6 })
    );
    assert_eq!(
        blocks_of(&answer)[1],
        json!({ "type": "audio", "data": "SUQzYWJj", "mimeType": "audio/mpeg" })
    );
}

#[test]
fn speak_sends_every_option_and_falls_back_on_the_format() {
    for (format, mime) in [
        ("wav", "audio/wav"),
        ("pcm", "audio/pcm"),
        ("mp3", "audio/mpeg"),
    ] {
        let mut transport = FakeTransport::answering([(200, "RIFF")]);
        let input = json!({
            "input": "Hi", "voice": { "id": "voice_1" }, "model": "tts-1", "instructions": "Whisper.",
            "responseFormat": format, "speed": 1.5
        });
        let answer = call("speak", &input, &mut transport).unwrap();
        assert_eq!(transport.body(0)["voice"], json!({ "id": "voice_1" }));
        assert_eq!(transport.body(0)["instructions"], "Whisper.");
        assert_eq!(transport.body(0)["speed"], 1.5);
        assert_eq!(structured_of(&answer)["mimeType"], mime);
    }
}

#[test]
fn transcribe_sends_a_form_and_returns_the_json() {
    let body = r#"{"text":"Hello there.","usage":{"type":"duration","seconds":2}}"#;
    let mut transport = FakeTransport::new([Ok(binary(200, "application/json", body.as_bytes()))]);
    let input = json!({
        "audio": "SUQzYWJj", "language": "en", "languages": ["en", "fr"], "prompt": "Names: Ada.",
        "keywords": ["Ada"], "responseFormat": "json", "temperature": 0, "timestampGranularities": ["word"],
        "include": ["logprobs"], "chunkingStrategy": { "type": "server_vad", "threshold": 0.5 },
        "knownSpeakerNames": ["agent"], "knownSpeakerReferences": ["data:audio/wav;base64,UklGRg=="]
    });
    let answer = call("transcribe", &input, &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/audio/transcriptions"
    );
    let sent = text_body(&transport, 0);
    for part in [
        "name=\"file\"; filename=\"audio.mp3\"\r\ncontent-type: audio/mpeg\r\n\r\nID3abc\r\n",
        "name=\"model\"\r\n\r\ngpt-transcribe\r\n",
        "name=\"languages[]\"\r\n\r\nfr\r\n",
        "name=\"temperature\"\r\n\r\n0.0\r\n",
        "name=\"chunking_strategy[type]\"\r\n\r\nserver_vad\r\n",
        "name=\"chunking_strategy[threshold]\"\r\n\r\n0.5\r\n",
        "name=\"known_speaker_references[]\"\r\n\r\ndata:audio/wav;base64,UklGRg==\r\n",
    ] {
        assert!(sent.contains(part), "{part:?} in {sent}");
    }
    assert_eq!(
        structured_of(&answer),
        json!({ "text": "Hello there.", "usage": { "type": "duration", "seconds": 2 } })
    );
}

#[test]
fn transcripts_in_text_formats_come_back_as_text() {
    let mut transport = FakeTransport::new([
        Ok(binary(
            200,
            "text/plain; charset=utf-8",
            b"1\n00:00 --> 00:01\nHi\n",
        )),
        Ok(binary(200, "application/json", b"{nope")),
    ]);
    let input = json!({ "audio": "data:audio/wav;base64,UklGRg==", "responseFormat": "srt", "model": "whisper-1" });
    let answer = call("transcribe", &input, &mut transport).unwrap();
    assert!(text_body(&transport, 0).contains("filename=\"audio.wav\"\r\ncontent-type: audio/wav"));
    assert_eq!(
        structured_of(&answer),
        json!({ "text": "1\n00:00 --> 00:01\nHi\n" })
    );
    let broken = call(
        "transcribe",
        &json!({ "audio": "UklGRg==" }),
        &mut transport,
    );
    assert!(
        matches!(&broken, Err(ConnectorError::Upstream(m)) if m.contains("could not be read")),
        "{broken:?}"
    );
}

#[test]
fn translate_uses_whisper() {
    let mut transport =
        FakeTransport::new([Ok(binary(200, "application/json", br#"{"text":"Hello"}"#))]);
    let input = json!({ "audio": "T2dnUw==", "filename": "talk.ogg", "prompt": "p", "responseFormat": "json", "temperature": 0.2 });
    let answer = call("translate", &input, &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/audio/translations"
    );
    let sent = text_body(&transport, 0);
    assert!(
        sent.contains("filename=\"talk.ogg\"\r\ncontent-type: audio/ogg"),
        "{sent}"
    );
    assert!(sent.contains("name=\"model\"\r\n\r\nwhisper-1\r\n"));
    assert_eq!(structured_of(&answer), json!({ "text": "Hello" }));
    let bad = call("translate", &json!({ "audio": "!" }), &mut transport);
    assert!(
        matches!(bad, Err(ConnectorError::InvalidInput(m)) if m.starts_with("audio is not base64"))
    );
}

#[test]
fn moderate_judges_images_with_text() {
    let body = r#"{"model":"omni-moderation-latest","results":[{"flagged":false}]}"#;
    let mut transport = FakeTransport::answering([(200, body), (200, body), (200, body)]);
    call(
        "moderate",
        &json!({ "input": "caption", "images": ["https://img.test/a.png"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0)["input"],
        json!([
            { "type": "text", "text": "caption" },
            { "type": "image_url", "image_url": { "url": "https://img.test/a.png" } }
        ])
    );
    call(
        "moderate",
        &json!({ "input": ["a", "b"], "images": ["https://img.test/a.png"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.body(1)["input"].as_array().unwrap().len(), 3);
    call(
        "moderate",
        &json!({ "images": ["https://img.test/a.png"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.body(2)["input"].as_array().unwrap().len(), 1);
    assert_eq!(
        call("moderate", &json!({}), &mut transport),
        Err(ConnectorError::InvalidInput(
            "give input, images or both".into()
        ))
    );
}

#[test]
fn list_models_gets_one_model_by_id() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"id":"ft:gpt-5:acme:1","created":5,"owned_by":"org-1"}"#,
    )]);
    let answer = call(
        "listModels",
        &json!({ "id": "ft:gpt-5:acme:1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/models/ft%3Agpt-5%3Aacme%3A1"
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "models": [{ "id": "ft:gpt-5:acme:1", "created": 5, "ownedBy": "org-1" }] })
    );
}

#[test]
fn media_types_by_bytes_name_and_format() {
    for (bytes, mime) in [
        (&b"\x89PNG...."[..], Some("image/png")),
        (b"\xFF\xD8\xFF\xE0", Some("image/jpeg")),
        (b"GIF89a", Some("image/gif")),
        (b"RIFF\0\0\0\0WEBPVP8", Some("image/webp")),
        (b"RIFF\0\0\0\0WAVEfmt", Some("audio/wav")),
        (b"%PDF-1.7", Some("application/pdf")),
        (b"ID3\x04", Some("audio/mpeg")),
        (b"\xFF\xFB\x90", Some("audio/mpeg")),
        (b"\xFF\xF3\x90", Some("audio/mpeg")),
        (b"OggS", Some("audio/ogg")),
        (b"fLaC", Some("audio/flac")),
        (b"\0\0\0\x20ftypM4A ", Some("audio/mp4")),
        (b"\x1A\x45\xDF\xA3", Some("audio/webm")),
        (b"RIFF\0\0\0\0AVI ", None),
        (b"hi", None),
    ] {
        assert_eq!(sniff(bytes), mime, "{bytes:?}");
    }
    for (mime, ext) in [
        ("audio/mpeg", "mp3"),
        ("audio/mp4", "m4a"),
        ("audio/x-wav", "wav"),
        ("image/jpeg", "jpg"),
        ("image/svg+xml", "svg"),
        ("text/plain", "txt"),
        ("application/x-ndjson", "jsonl"),
        ("application/pdf", "pdf"),
        ("application/vnd.ms-excel", "bin"),
    ] {
        assert_eq!(extension_of(mime), ext, "{mime}");
    }
    for (name, mime) in [
        ("a.MP3", "audio/mpeg"),
        ("a.m4a", "audio/mp4"),
        ("a.mp4", "video/mp4"),
        ("a.webm", "audio/webm"),
        ("a.flac", "audio/flac"),
        ("a.jpeg", "image/jpeg"),
        ("a.webp", "image/webp"),
        ("a.gif", "image/gif"),
        ("a.pdf", "application/pdf"),
        ("a.json", "application/json"),
        ("a.jsonl", "application/jsonl"),
        ("a.md", "text/plain"),
        ("a.csv", "text/csv"),
        ("noext", "application/octet-stream"),
    ] {
        assert_eq!(mime_of(name), mime, "{name}");
    }
    assert_eq!(image_mime(Some("svg")), "image/svg+xml");
    assert_eq!(image_mime(Some("jpg")), "image/jpeg");
    assert_eq!(image_mime(None), "image/png");
    assert!(is_text("text/csv") && is_text("application/jsonl") && !is_text("image/png"));
}

#[test]
fn uploads_name_themselves_from_their_type() {
    let upload = Upload::decode("data", "aGk=", None, "file").unwrap();
    assert_eq!(
        (upload.filename.as_str(), upload.mime.as_str()),
        ("file.bin", "application/octet-stream")
    );
    let upload = Upload::decode("data", "data:text/csv;base64,YSxi", None, "file").unwrap();
    assert_eq!(
        (upload.filename.as_str(), upload.mime.as_str()),
        ("file.csv", "text/csv")
    );
    assert_eq!(upload.bytes, b"a,b");
}

#[test]
fn media_tools_report_the_api_refusing_and_bad_input() {
    let refused = r#"{"error":{"message":"Your organization must be verified"}}"#;
    let error = Ok(crate::ToolResponse::error(
        "OpenAI answered 403: Your organization must be verified",
    ));
    for (tool, input) in [
        ("generateImage", json!({ "prompt": "a" })),
        ("editImage", json!({ "prompt": "a", "images": ["file-a"] })),
        ("checkProvenance", json!({ "data": PNG })),
        ("speak", json!({ "input": "a" })),
        ("transcribe", json!({ "audio": "SUQz" })),
        ("translate", json!({ "audio": "SUQz" })),
        ("listModels", json!({ "id": "gpt-5" })),
        (
            "createChatCompletion",
            json!({ "prompt": "a", "model": "m" }),
        ),
        ("decide", json!({ "input": "a", "questions": [] })),
    ] {
        let mut transport = FakeTransport::answering([(403, refused)]);
        assert_eq!(call(tool, &input, &mut transport), error, "{tool}");
    }
    let mut transport = FakeTransport::answering([(401, refused)]);
    let answer = call(
        "createChatCompletion",
        &json!({ "prompt": "a" }),
        &mut transport,
    );
    assert!(
        matches!(answer, Ok(r) if r.is_error),
        "picking the model is refused"
    );

    for tool in [
        "createChatCompletion",
        "decide",
        "generateImage",
        "editImage",
        "checkProvenance",
        "speak",
        "transcribe",
        "translate",
    ] {
        let answer = call(tool, &json!({ "unknown": 1 }), &mut transport);
        assert!(
            matches!(answer, Err(ConnectorError::InvalidInput(_))),
            "{tool}: {answer:?}"
        );
    }
    let bad = call("checkProvenance", &json!({ "data": "%" }), &mut transport);
    assert!(
        matches!(bad, Err(ConnectorError::InvalidInput(m)) if m.starts_with("data is not base64"))
    );
}

#[test]
fn generate_and_edit_with_only_what_they_need() {
    let body = r#"{"created":3,"data":[]}"#;
    let mut transport = FakeTransport::answering([(200, body), (200, body)]);
    call(
        "generateImage",
        &json!({ "prompt": "a", "model": "gpt-image-2.6-flare" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0),
        json!({ "model": "gpt-image-2.6-flare", "prompt": "a" })
    );
    let answer = call(
        "editImage",
        &json!({ "prompt": "a", "images": ["file-a"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1),
        json!({ "model": "gpt-image-2", "prompt": "a", "images": [{ "file_id": "file-a" }] })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "gpt-image-2", "created": 3, "images": [] })
    );
}

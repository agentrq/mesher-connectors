// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_connectors_kit::media::{decode_base64, encode_base64};
use serde_json::json;

use super::{G, blocks_of, call, invalid_input, structured_of, tool_error};

fn audio(mime: &str, bytes: &[u8]) -> String {
    json!({ "candidates": [{ "content": { "parts": [{ "inlineData": { "mimeType": mime, "data": encode_base64(bytes) } }] },
                             "finishReason": "STOP" }] })
    .to_string()
}

#[test]
fn raw_pcm_becomes_a_wav_file() {
    let pcm = [1u8, 0, 2, 0, 3, 0, 4, 0];
    let mut transport =
        FakeTransport::answering([(200, audio("audio/L16;codec=pcm;rate=8000", &pcm).as_str())]);
    let answer = call(
        "speak",
        &json!({ "text": "Say cheerfully: hello", "voice": "Kore", "languageCode": "en-US" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{G}publishers/google/models/gemini-3.8-flash-tts:generateContent")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "contents": [{ "role": "user", "parts": [{ "text": "Say cheerfully: hello" }] }],
            "generationConfig": { "responseModalities": ["AUDIO"],
                "speechConfig": { "voiceConfig": { "voice": "Kore" }, "languageCode": "en-US" } }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "gemini-3.8-flash-tts", "mimeType": "audio/wav", "bytes": 52, "seconds": 0.0005 })
    );
    let blocks = blocks_of(&answer);
    assert_eq!(blocks[0]["type"], "audio");
    assert_eq!(blocks[0]["mimeType"], "audio/wav");
    let wav = decode_base64("wav", blocks[0]["data"].as_str().unwrap()).unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[4..8], &44u32.to_le_bytes());
    assert_eq!(&wav[24..28], &8000u32.to_le_bytes());
    assert_eq!(&wav[40..44], &8u32.to_le_bytes());
    assert_eq!(&wav[44..], &pcm);
}

#[test]
fn a_wav_passes_through_and_two_speakers_speak() {
    let file = b"RIFF\x04\x00\x00\x00WAVE";
    let mut transport = FakeTransport::answering([
        (200, audio("audio/wav", file).as_str()),
        (200, audio("audio/pcm", &[0, 0]).as_str()),
        (200, audio("application/octet-stream", &[7]).as_str()),
    ]);
    let answer = call(
        "speak",
        &json!({ "text": "Joe: Hi\nJane: Hello", "speakers": [
            { "speaker": "Joe", "voice": "Kore" }, { "speaker": "Jane", "voice": "Puck" }] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0)["generationConfig"]["speechConfig"],
        json!({ "multiSpeakerVoiceConfig": { "speakerVoiceConfigs": [
            { "speaker": "Joe", "voiceConfig": { "voice": "Kore" } },
            { "speaker": "Jane", "voiceConfig": { "voice": "Puck" } }] } })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "model": "gemini-3.8-flash-tts", "mimeType": "audio/wav", "bytes": 12 })
    );
    let answer = call(
        "speak",
        &json!({ "text": "Hi", "model": "gemini-3.8-flash-lite-tts" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1)["generationConfig"],
        json!({ "responseModalities": ["AUDIO"] })
    );
    let out = structured_of(&answer);
    assert_eq!(out["mimeType"], "audio/wav");
    assert_eq!(out["seconds"], json!(1.0 / 24_000.0));
    let answer = call("speak", &json!({ "text": "Hi" }), &mut transport).unwrap();
    assert_eq!(
        structured_of(&answer)["mimeType"],
        "application/octet-stream"
    );
    assert_eq!(blocks_of(&answer)[0]["type"], "resource");
}

#[test]
fn no_audio_is_a_tool_error() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"candidates":[{"finishReason":"OTHER"}]}"#),
        (200, r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#),
    ]);
    let answer = call("speak", &json!({ "text": "Hi" }), &mut transport).unwrap();
    assert_eq!(
        tool_error(&answer),
        r#"Vertex AI sent no audio (finish reason "OTHER")"#
    );
    let answer = call("speak", &json!({ "text": "Hi" }), &mut transport).unwrap();
    assert_eq!(
        tool_error(&answer),
        r#"Vertex AI sent no audio (finish reason ""): the prompt was blocked"#
    );
}

#[test]
fn bad_input_is_refused() {
    let both = invalid_input(call(
        "speak",
        &json!({ "text": "Hi", "voice": "Kore", "speakers": [{ "speaker": "a", "voice": "b" }] }),
        &mut FakeTransport::default(),
    ));
    assert_eq!(both, "give voice or speakers, not both");
    let model = invalid_input(call(
        "speak",
        &json!({ "text": "Hi", "model": "x y" }),
        &mut FakeTransport::default(),
    ));
    assert!(model.starts_with("model x y"), "{model}");
}

#[test]
fn unreadable_audio_is_refused() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"candidates":[{"content":{"parts":[{"inlineData":{"mimeType":"audio/pcm","data":"%%%"}}]}}]}"#,
    )]);
    let message = invalid_input(call("speak", &json!({ "text": "Hi" }), &mut transport));
    assert!(
        message.starts_with("inlineData.data is not base64"),
        "{message}"
    );
}

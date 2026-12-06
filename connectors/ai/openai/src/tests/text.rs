// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! createResponse's inputs and outputs beyond text, createChatCompletion
//! and decide.

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{blocks_of, call, structured_of};
use crate::ConnectorError;

const DONE: &str = r#"{"id":"resp_2","model":"gpt-5","status":"completed","output":[]}"#;

#[test]
fn create_response_sends_images_files_tools_and_state() {
    let mut transport = FakeTransport::answering([(200, DONE)]);
    let input = json!({
        "prompt": "What is in these?",
        "model": "gpt-5",
        "images": ["https://example.com/a.png", "file-img"],
        "files": ["file-doc", "data:application/pdf;base64,JVBERg==", "https://example.com/b.pdf"],
        "image": "iVBORw0KGgo=",
        "file": "JVBERi0=",
        "tools": [{ "type": "web_search" }],
        "toolChoice": "auto",
        "maxToolCalls": 3,
        "include": ["web_search_call.action.sources"],
        "previousResponseId": "resp_1",
        "background": true,
        "metadata": { "run": "7" },
        "serviceTier": "flex",
        "truncation": "auto",
        "verbosity": "low"
    });
    call("createResponse", &input, &mut transport).unwrap();
    let body = transport.body(0);
    assert_eq!(
        body["input"],
        json!([{ "role": "user", "content": [
            { "type": "input_text", "text": "What is in these?" },
            { "type": "input_image", "image_url": "https://example.com/a.png", "detail": "auto" },
            { "type": "input_image", "file_id": "file-img", "detail": "auto" },
            { "type": "input_image", "image_url": "data:image/png;base64,iVBORw0KGgo=", "detail": "auto" },
            { "type": "input_file", "file_id": "file-doc" },
            { "type": "input_file", "filename": "file2.pdf", "file_data": "data:application/pdf;base64,JVBERg==" },
            { "type": "input_file", "file_url": "https://example.com/b.pdf" },
            { "type": "input_file", "filename": "file.pdf", "file_data": "data:application/pdf;base64,JVBERi0=" }
        ]}])
    );
    assert_eq!(body["tools"], json!([{ "type": "web_search" }]));
    assert_eq!(body["tool_choice"], "auto");
    assert_eq!(body["max_tool_calls"], 3);
    assert_eq!(body["include"], json!(["web_search_call.action.sources"]));
    assert_eq!(body["previous_response_id"], "resp_1");
    assert_eq!(body["background"], true);
    assert_eq!(body.get("store"), None, "background responses are stored");
    assert_eq!(body["metadata"], json!({ "run": "7" }));
    assert_eq!(body["service_tier"], "flex");
    assert_eq!(body["truncation"], "auto");
    assert_eq!(body["text"], json!({ "verbosity": "low" }));
}

#[test]
fn create_response_appends_parts_to_input_and_names_files() {
    let mut transport = FakeTransport::answering([(200, DONE), (200, DONE), (200, DONE)]);
    let input = json!({
        "input": [{ "role": "user", "content": "Hi" }],
        "model": "gpt-5",
        "file": "data:text/csv;base64,YSxi",
        "filename": "table.csv",
        "conversation": "conv_1",
        "store": true
    });
    call("createResponse", &input, &mut transport).unwrap();
    let body = transport.body(0);
    assert_eq!(
        body["input"][1],
        json!({ "role": "user", "content": [
            { "type": "input_file", "filename": "table.csv", "file_data": "data:text/csv;base64,YSxi" }
        ]})
    );
    assert_eq!(body["conversation"], "conv_1");
    assert_eq!(body["store"], true);

    let conversation = json!({ "prompt": "Hi", "model": "gpt-5", "conversation": "conv_1" });
    call("createResponse", &conversation, &mut transport).unwrap();
    assert_eq!(transport.body(1).get("store"), None);
    let plain = json!({ "input": [{ "role": "user", "content": "Hi" }], "model": "gpt-5" });
    call("createResponse", &plain, &mut transport).unwrap();
    assert_eq!(
        transport.body(2)["input"],
        json!([{ "role": "user", "content": "Hi" }])
    );
}

#[test]
fn create_response_refuses_bad_files_and_base64() {
    let mut transport = FakeTransport::default();
    for (input, why) in [
        (
            json!({ "prompt": "a", "files": ["notes.pdf"] }),
            "files[0] is not a URL, a data: URL or a file id (file-…)",
        ),
        (
            json!({ "prompt": "a", "files": ["data:text/plain,hi"] }),
            "files[0] is not a URL",
        ),
        (
            json!({ "prompt": "a", "image": "%%" }),
            "image is not base64",
        ),
        (json!({ "prompt": "a", "file": "%%" }), "file is not base64"),
    ] {
        let answer = call("createResponse", &input, &mut transport);
        assert!(
            matches!(&answer, Err(ConnectorError::InvalidInput(m)) if m.starts_with(why)),
            "{answer:?}"
        );
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn a_response_summarises_citations_images_and_tool_calls() {
    let body = json!({
        "id": "resp_3", "model": "gpt-5", "status": "failed",
        "error": { "code": "server_error", "message": "boom" },
        "text": { "format": { "type": "json_schema" } },
        "output": [
            { "type": "web_search_call", "id": "ws_1", "status": "completed", "action": { "query": "news" } },
            { "type": "message", "content": [
                { "type": "output_text", "text": "{\"a\":1}", "annotations": [
                    { "type": "url_citation", "url": "https://n.test", "title": "N", "start_index": 0, "end_index": 3 },
                    { "type": "url_citation", "url": "https://n.test", "title": "N", "start_index": 4, "end_index": 6 },
                    { "type": "container_file_citation", "container_id": "cntr_1", "file_id": "cfile_1", "filename": "plot.png" }
                ]},
                { "type": "output_text", "text": "" }
            ]},
            { "type": "image_generation_call", "id": "ig_1", "status": "completed", "result": "iVBORw0KGgo=",
              "output_format": "webp", "size": "1024x1024", "revised_prompt": "a fox" },
            { "type": "image_generation_call", "id": "ig_2", "status": "failed",
              "error": { "message": "moderation_blocked" } },
            { "type": "code_interpreter_call", "id": "ci_1", "container_id": "cntr_1", "code": "print(1)",
              "outputs": [{ "type": "logs", "logs": "1" }, { "type": "image", "url": "https://files.test/plot.png" }] },
            { "type": "function_call", "call_id": "call_1", "name": "lookup", "arguments": "{}" },
            { "type": "message" },
            {}
        ]
    })
    .to_string();
    let mut transport = FakeTransport::answering([(200, body.as_str())]);
    let answer = call(
        "responses",
        &json!({ "action": "get", "responseId": "resp_3", "include": ["code_interpreter_call.outputs"] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/responses/resp_3?include%5B%5D=code_interpreter_call.outputs"
    );
    let summary = structured_of(&answer);
    assert_eq!(summary["json"], json!({ "a": 1 }));
    assert_eq!(summary["error"], "server_error: boom");
    assert_eq!(
        summary["citations"],
        json!([
            { "type": "url_citation", "url": "https://n.test", "title": "N" },
            { "type": "container_file_citation", "fileId": "cfile_1", "filename": "plot.png", "containerId": "cntr_1" }
        ])
    );
    assert_eq!(
        summary["images"],
        json!([
            { "id": "ig_1", "status": "completed", "mimeType": "image/webp", "bytes": 8,
              "size": "1024x1024", "revisedPrompt": "a fox" },
            { "id": "ig_2", "status": "failed", "error": "moderation_blocked" }
        ])
    );
    let calls = summary["toolCalls"].as_array().unwrap();
    assert_eq!(calls.len(), 4);
    assert_eq!(calls[2]["call_id"], "call_1");
    assert_eq!(calls[3], json!({}));
    let blocks = blocks_of(&answer);
    assert_eq!(
        blocks[1],
        json!({ "type": "image", "data": "iVBORw0KGgo=", "mimeType": "image/webp" })
    );
    assert_eq!(
        blocks[2],
        json!({ "type": "resource_link", "uri": "https://files.test/plot.png", "name": "code interpreter image" })
    );
    assert!(
        !answer.structured.unwrap().contains("iVBOR"),
        "no base64 in structured content"
    );
}

#[test]
fn an_unreadable_response_is_an_upstream_error() {
    let mut transport = FakeTransport::answering([(200, r#"{"status":"x"}"#)]);
    let answer = call(
        "responses",
        &json!({ "action": "cancel", "responseId": "resp_1" }),
        &mut transport,
    );
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("could not be read")),
        "{answer:?}"
    );
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/responses/resp_1/cancel"
    );
    assert_eq!(transport.sent[0].body.len(), 0);
}

#[test]
fn input_items_hide_base64() {
    let items = r#"{"object":"list","data":[{"type":"message","content":[
        {"type":"input_image","image_url":"data:image/png;base64,iVBORw0KGgo="},
        {"type":"input_file","file_data":"JVBERi0="},
        {"type":"input_file","file_data":"data:application/pdf;base64,JVBERi0="},
        {"type":"image_generation_call","result":"iVBORw0KGgo="},
        {"type":"other","result":"kept"},
        {"type":"input_text","text":"hi","n":1}]}],"has_more":false}"#;
    let mut transport = FakeTransport::answering([(200, items)]);
    let answer = call(
        "responses",
        &json!({ "action": "inputItems", "responseId": "resp_1", "limit": 5, "order": "asc" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/responses/resp_1/input_items?limit=5&order=asc"
    );
    let parts = structured_of(&answer)["data"][0]["content"].clone();
    assert_eq!(
        parts[0]["image_url"],
        "data:image/png;base64,<8 bytes, removed>"
    );
    assert_eq!(parts[1]["file_data"], "<5 bytes of base64, removed>");
    assert_eq!(
        parts[2]["file_data"],
        "data:application/pdf;base64,<5 bytes, removed>"
    );
    assert_eq!(parts[3]["result"], "<8 bytes of base64, removed>");
    assert_eq!(parts[4]["result"], "kept");
    assert_eq!(parts[5]["text"], "hi");
}

const CHAT: &str = r#"{"id":"chatcmpl_1","model":"gpt-5-2026","choices":[{"finish_reason":"tool_calls","message":{
    "content":"{\"ok\":true}","refusal":null,
    "tool_calls":[{"id":"call_1","type":"function","function":{"name":"lookup","arguments":"{\"q\":1}"}},
                  {"id":"call_2","type":"custom","custom":{"name":"sql","input":"select 1"}},
                  {"id":"call_3"}],
    "annotations":[{"type":"url_citation","url_citation":{"url":"https://a.test","title":"A","start_index":0,"end_index":1}},{"type":"other"}],
    "audio":{"id":"audio_1","data":"UklGRg==","transcript":"ok","expires_at":9}}}],
    "usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15,"completion_tokens_details":{"reasoning_tokens":2}}}"#;

#[test]
fn create_chat_completion_sends_every_option_and_reads_the_answer() {
    let mut transport = FakeTransport::answering([(200, CHAT)]);
    let input = json!({
        "prompt": "Hi",
        "instructions": "Be brief.",
        "model": "gpt-5",
        "maxCompletionTokens": 100,
        "temperature": 0.5,
        "reasoningEffort": "low",
        "verbosity": "low",
        "jsonSchema": { "name": "ok", "schema": { "type": "object" }, "strict": true },
        "tools": [{ "type": "function", "function": { "name": "lookup" } }],
        "toolChoice": "auto",
        "stop": ["\n"],
        "seed": 7,
        "audio": { "voice": "marin", "format": "mp3" },
        "modalities": ["text", "audio"],
        "webSearchOptions": {},
        "store": true,
        "metadata": { "k": "v" },
        "serviceTier": "auto"
    });
    let answer = call("createChatCompletion", &input, &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        transport.body(0),
        json!({
            "model": "gpt-5",
            "messages": [{ "role": "developer", "content": "Be brief." }, { "role": "user", "content": "Hi" }],
            "max_completion_tokens": 100, "temperature": 0.5, "reasoning_effort": "low", "verbosity": "low",
            "response_format": { "type": "json_schema", "json_schema": { "name": "ok", "schema": { "type": "object" }, "strict": true } },
            "tools": [{ "type": "function", "function": { "name": "lookup" } }], "tool_choice": "auto",
            "stop": ["\n"], "seed": 7, "audio": { "voice": "marin", "format": "mp3" },
            "modalities": ["text", "audio"], "web_search_options": {}, "store": true,
            "metadata": { "k": "v" }, "service_tier": "auto"
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "id": "chatcmpl_1", "model": "gpt-5-2026", "text": "{\"ok\":true}", "json": { "ok": true },
            "finishReason": "tool_calls",
            "toolCalls": [
                { "id": "call_1", "name": "lookup", "arguments": "{\"q\":1}" },
                { "id": "call_2", "name": "sql", "arguments": "select 1" },
                { "id": "call_3", "name": "", "arguments": "" }
            ],
            "citations": [{ "url": "https://a.test", "title": "A" }],
            "audio": { "id": "audio_1", "transcript": "ok", "mimeType": "audio/mpeg", "bytes": 4, "expiresAt": 9 },
            "usage": { "inputTokens": 10, "outputTokens": 5, "reasoningTokens": 2, "totalTokens": 15 }
        })
    );
    assert_eq!(
        blocks_of(&answer)[1],
        json!({ "type": "audio", "data": "UklGRg==", "mimeType": "audio/mpeg" })
    );
}

#[test]
fn chat_audio_formats_name_their_media_types() {
    for (format, mime) in [
        (json!({ "voice": "marin" }), "audio/wav"),
        (json!({ "format": "pcm16" }), "audio/pcm"),
        (json!({ "format": "flac" }), "audio/flac"),
    ] {
        let mut transport = FakeTransport::answering([(200, CHAT)]);
        let input = json!({ "messages": [{ "role": "user", "content": "Hi" }], "model": "m", "audio": format });
        let answer = call("createChatCompletion", &input, &mut transport).unwrap();
        assert_eq!(structured_of(&answer)["audio"]["mimeType"], mime);
    }
}

#[test]
fn create_chat_completion_needs_one_of_prompt_and_messages_and_a_choice() {
    let mut transport = FakeTransport::answering([(200, r#"{"id":"c","choices":[]}"#)]);
    for input in [json!({}), json!({ "prompt": "a", "messages": [] })] {
        assert_eq!(
            call("createChatCompletion", &input, &mut transport),
            Err(ConnectorError::InvalidInput(
                "give either prompt or messages".into()
            ))
        );
    }
    let answer = call(
        "createChatCompletion",
        &json!({ "prompt": "a", "model": "m" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        Err(ConnectorError::Upstream(
            "OpenAI answered with no choice".into()
        ))
    );
}

#[test]
fn create_chat_completion_with_plain_text() {
    let body = r#"{"id":"c","model":"m","choices":[{"finish_reason":"stop","message":{"content":null,"refusal":"No."}}]}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let answer = call(
        "createChatCompletion",
        &json!({ "prompt": "a", "model": "m" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        structured_of(&answer),
        json!({ "id": "c", "model": "m", "text": "", "refusal": "No.", "finishReason": "stop",
                "usage": { "inputTokens": 0, "outputTokens": 0, "reasoningTokens": 0, "totalTokens": 0 } })
    );
}

#[test]
fn decide_asks_the_questions() {
    let body = r#"{"model":"gpt-6-luna","answers":[{"type":"predicate","name":"spam","probability":0.9}],
        "usage":{"input_tokens":20,"output_tokens":1,"total_tokens":21,"output_tokens_details":{"reasoning_tokens":0}}}"#;
    let mut transport = FakeTransport::answering([(200, body), (200, "{}")]);
    let questions =
        json!([{ "type": "predicate", "name": "spam", "instructions": "Is this spam?" }]);
    let answer = call(
        "decide",
        &json!({ "input": "WIN A PRIZE", "questions": questions }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[0].url, "https://api.openai.com/v1/decisions");
    assert_eq!(
        transport.body(0),
        json!({ "model": "gpt-6-luna", "input": "WIN A PRIZE", "questions": questions })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "model": "gpt-6-luna",
            "answers": [{ "type": "predicate", "name": "spam", "probability": 0.9 }],
            "usage": { "inputTokens": 20, "outputTokens": 1, "reasoningTokens": 0, "totalTokens": 21 }
        })
    );
    call(
        "decide",
        &json!({ "input": "a", "questions": [], "model": "m" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.body(1)["model"], "m");
}

#[test]
fn base64_of_unknown_type_falls_back_and_odd_data_urls_stay() {
    let mut transport = FakeTransport::answering([
        (200, DONE),
        (
            200,
            r#"{"data":["data:text/plain,hi","data:;base64,aGk="]}"#,
        ),
    ]);
    call(
        "createResponse",
        &json!({ "prompt": "a", "model": "m", "image": "aGk=", "files": ["data:;base64,aGk="] }),
        &mut transport,
    )
    .unwrap_err();
    let mut transport = FakeTransport::answering([
        (200, DONE),
        (
            200,
            r#"{"data":["data:text/plain,hi","data:;base64,aGk="]}"#,
        ),
    ]);
    call(
        "createResponse",
        &json!({ "prompt": "a", "model": "m", "image": "aGk=" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(0)["input"][0]["content"][1]["image_url"],
        "data:image/png;base64,aGk="
    );
    let answer = call(
        "conversations",
        &json!({ "action": "listItems", "conversationId": "c" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        structured_of(&answer)["data"],
        json!(["data:text/plain,hi", "data:;base64,<2 bytes, removed>"])
    );
}

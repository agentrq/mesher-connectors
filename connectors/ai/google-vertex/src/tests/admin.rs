// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::{G, call, invalid_input, structured_of};

const US: &str =
    "https://us-central1-aiplatform.googleapis.com/v1/projects/p/locations/us-central1/";

#[test]
fn models_lists_publisher_and_tuned_models() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"publisherModels":[{"name":"publishers/google/models/gemini-3.8-flash","versionId":"001","launchStage":"GA","predictSchemata":{}}],"nextPageToken":"n2"}"#,
        ),
        (
            200,
            r#"{"models":[{"name":"projects/p/locations/global/models/7","displayName":"mine","trainingStage":"x"}],"nextPageToken":""}"#,
        ),
        (200, r#"{"models":[]}"#),
        (200, "{}"),
    ]);
    let answer = call(
        "models",
        &json!({ "action": "list", "publisher": "anthropic", "filter": "x", "pageSize": 5, "pageToken": "n1", "listAllVersions": true }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(
        transport.sent[0].url,
        "https://aiplatform.googleapis.com/v1beta1/publishers/anthropic/models?pageSize=5&pageToken=n1&filter=x&listAllVersions=true"
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "models": [{ "name": "publishers/google/models/gemini-3.8-flash", "versionId": "001", "launchStage": "GA" }],
                "nextPageToken": "n2" })
    );
    let answer = call(
        "models",
        &json!({ "action": "list", "source": "tuned" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[1].url,
        format!("{G}models?filter=labels.tune-type%3A%2A")
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "models": [{ "name": "projects/p/locations/global/models/7", "displayName": "mine" }] })
    );
    call(
        "models",
        &json!({ "action": "list", "source": "tuned", "filter": "display_name=\"a\"" }),
        &mut transport,
    )
    .unwrap();
    assert!(
        transport.sent[2]
            .url
            .ends_with("filter=labels.tune-type%3A%2A%20AND%20%28display_name%3D%22a%22%29")
    );
    let answer = call("models", &json!({ "action": "list" }), &mut transport).unwrap();
    assert_eq!(
        transport.sent[3].url,
        "https://aiplatform.googleapis.com/v1beta1/publishers/google/models"
    );
    assert_eq!(structured_of(&answer), json!({ "models": [] }));
}

#[test]
fn models_reads_one() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"name":"x"}"#),
        (200, "{}"),
        (200, "{}"),
        (200, "{}"),
    ]);
    let answer = call(
        "models",
        &json!({ "action": "get", "name": "gemini-3.8-flash" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://aiplatform.googleapis.com/v1beta1/publishers/google/models/gemini-3.8-flash"
    );
    assert_eq!(structured_of(&answer), json!({ "model": { "name": "x" } }));
    call(
        "models",
        &json!({ "action": "get", "name": "publishers/meta/models/llama-4", "source": "tuned" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[1].url,
        "https://aiplatform.googleapis.com/v1beta1/publishers/meta/models/llama-4"
    );
    call(
        "models",
        &json!({ "action": "get", "name": "claude-opus-5-5", "publisher": "anthropic" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[2].url,
        "https://aiplatform.googleapis.com/v1beta1/publishers/anthropic/models/claude-opus-5-5"
    );
    call(
        "models",
        &json!({ "action": "get", "name": "7", "source": "tuned" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[3].url, format!("{G}models/7"));
}

#[test]
fn models_refuses_bad_input() {
    for (body, expected) in [
        (
            json!({ "action": "create" }),
            "models does not create: use list, get",
        ),
        (json!({ "action": "get" }), "get needs name"),
        (
            json!({ "action": "list", "publisher": "a b" }),
            "publisher a b: use a publisher such as google, anthropic or meta",
        ),
        (
            json!({ "action": "get", "name": "a/b", "source": "tuned" }),
            "name a/b: use an id or projects/…/models/<id>",
        ),
    ] {
        let message = invalid_input(call("models", &body, &mut FakeTransport::default()));
        assert_eq!(message, expected, "{body}");
    }
}

#[test]
fn batches_create_list_get_cancel_delete() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"name":"projects/p/locations/global/batchPredictionJobs/1","state":"JOB_STATE_PENDING"}"#,
        ),
        (200, "{}"),
        (
            200,
            r#"{"batchPredictionJobs":[{"name":"b1","displayName":"d","model":"m","state":"JOB_STATE_SUCCEEDED","inputConfig":{}}]}"#,
        ),
        (200, r#"{"name":"b1"}"#),
        (200, "{}"),
        (200, r#"{"name":"op"}"#),
    ]);
    let answer = call(
        "batches",
        &json!({ "action": "create", "model": "gemini-3.8-flash", "input": "gs://b/in.jsonl", "output": "gs://b/out/", "displayName": "nightly" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[0].url, format!("{G}batchPredictionJobs"));
    assert_eq!(
        transport.body(0),
        json!({
            "displayName": "nightly",
            "model": "publishers/google/models/gemini-3.8-flash",
            "inputConfig": { "gcsSource": { "uris": ["gs://b/in.jsonl"] }, "instancesFormat": "jsonl" },
            "outputConfig": { "gcsDestination": { "outputUriPrefix": "gs://b/out/" }, "predictionsFormat": "jsonl" }
        })
    );
    assert_eq!(
        structured_of(&answer)["batch"]["state"],
        "JOB_STATE_PENDING"
    );
    call(
        "batches",
        &json!({ "action": "create", "model": "gemini-3.8-flash", "input": "bq://p.d.in", "output": "bq://p.d" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1),
        json!({
            "displayName": "batch-gemini-3.8-flash",
            "model": "publishers/google/models/gemini-3.8-flash",
            "inputConfig": { "bigquerySource": { "inputUri": "bq://p.d.in" }, "instancesFormat": "bigquery" },
            "outputConfig": { "bigqueryDestination": { "outputUri": "bq://p.d" }, "predictionsFormat": "bigquery" }
        })
    );
    let answer = call(
        "batches",
        &json!({ "action": "list", "filter": "state=JOB_STATE_SUCCEEDED" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[2].url,
        format!("{G}batchPredictionJobs?filter=state%3DJOB_STATE_SUCCEEDED")
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "batches": [{ "name": "b1", "displayName": "d", "model": "m", "state": "JOB_STATE_SUCCEEDED" }] })
    );
    let answer = call(
        "batches",
        &json!({ "action": "get", "name": "1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[3].url, format!("{G}batchPredictionJobs/1"));
    assert_eq!(structured_of(&answer), json!({ "batch": { "name": "b1" } }));
    let answer = call(
        "batches",
        &json!({ "action": "cancel", "name": "1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[4].url,
        format!("{G}batchPredictionJobs/1:cancel")
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "name": "projects/p/locations/global/batchPredictionJobs/1", "action": "cancel", "done": true })
    );
    call(
        "batches",
        &json!({ "action": "delete", "name": "projects/p/locations/global/batchPredictionJobs/1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[5].method, Method::Delete);
}

#[test]
fn batches_refuse_bad_input() {
    for (body, expected) in [
        (
            json!({ "action": "update" }),
            "batches does not update: use list, get, create, cancel, delete",
        ),
        (json!({ "action": "create" }), "create needs model"),
        (
            json!({ "action": "create", "model": "m" }),
            "create needs input",
        ),
        (
            json!({ "action": "create", "model": "m", "input": "gs://a" }),
            "create needs output",
        ),
        (
            json!({ "action": "create", "model": "m", "input": "s3://a", "output": "gs://b" }),
            "input must be a gs:// path or a bq:// table",
        ),
        (
            json!({ "action": "create", "model": "m", "input": "gs://a", "output": "s3://b" }),
            "output must be a gs:// path or a bq:// table",
        ),
        (json!({ "action": "cancel" }), "cancel needs name"),
    ] {
        let message = invalid_input(call("batches", &body, &mut FakeTransport::default()));
        assert_eq!(message, expected, "{body}");
    }
}

#[test]
fn caches_create_list_get_update_delete() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"name":"projects/p/locations/global/cachedContents/c1","expireTime":"t"}"#,
        ),
        (
            200,
            r#"{"cachedContents":[{"name":"c1","model":"m","expireTime":"t","contents":[]}],"nextPageToken":"n"}"#,
        ),
        (200, r#"{"name":"c1"}"#),
        (200, r#"{"name":"c1","expireTime":"t2"}"#),
        (200, r#"{"name":"c1"}"#),
        (200, "{}"),
    ]);
    let answer = call(
        "caches",
        &json!({ "action": "create", "prompt": "A long contract…", "systemInstruction": "Be a lawyer.",
                 "file": { "uri": "gs://b/contract.pdf" }, "ttl": "3600s", "displayName": "contract" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[0].url, format!("{G}cachedContents"));
    assert_eq!(
        transport.body(0),
        json!({
            "contents": [{ "role": "user", "parts": [
                { "fileData": { "mimeType": "application/pdf", "fileUri": "gs://b/contract.pdf" } },
                { "text": "A long contract…" }] }],
            "systemInstruction": { "parts": [{ "text": "Be a lawyer." }] },
            "model": "projects/p/locations/global/publishers/google/models/gemini-3.8-flash",
            "displayName": "contract",
            "ttl": "3600s"
        })
    );
    assert_eq!(structured_of(&answer)["cache"]["expireTime"], "t");
    let answer = call(
        "caches",
        &json!({ "action": "list", "pageSize": 2 }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[1].url,
        format!("{G}cachedContents?pageSize=2")
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "caches": [{ "name": "c1", "model": "m", "expireTime": "t" }], "nextPageToken": "n" })
    );
    call(
        "caches",
        &json!({ "action": "get", "name": "c1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[2].url, format!("{G}cachedContents/c1"));
    let answer = call(
        "caches",
        &json!({ "action": "update", "name": "c1", "ttl": "7200s" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[3].method, Method::Patch);
    assert_eq!(
        transport.sent[3].url,
        format!("{G}cachedContents/c1?updateMask=ttl")
    );
    assert_eq!(transport.body(3), json!({ "ttl": "7200s" }));
    assert_eq!(structured_of(&answer)["cache"]["expireTime"], "t2");
    call(
        "caches",
        &json!({ "action": "update", "name": "c1", "expireTime": "2026-12-07T00:00:00Z" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.sent[4].url,
        format!("{G}cachedContents/c1?updateMask=expireTime")
    );
    let answer = call(
        "caches",
        &json!({ "action": "delete", "name": "c1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[5].method, Method::Delete);
    assert_eq!(structured_of(&answer)["action"], "delete");
}

#[test]
fn caches_refuse_bad_input() {
    for (body, expected) in [
        (
            json!({ "action": "cancel" }),
            "caches does not cancel: use list, get, create, update, delete",
        ),
        (
            json!({ "action": "create", "prompt": "x", "ttl": "1s", "expireTime": "t" }),
            "give ttl or expireTime, not both",
        ),
        (
            json!({ "action": "create" }),
            "give either prompt or contents",
        ),
        (
            json!({ "action": "create", "prompt": "x", "model": "x y" }),
            "model x y: use an id such as gemini-3.8-flash or publishers/<publisher>/models/<id>",
        ),
        (
            json!({ "action": "update", "name": "c1" }),
            "update needs ttl or expireTime",
        ),
        (json!({ "action": "delete" }), "delete needs name"),
    ] {
        let message = invalid_input(call("caches", &body, &mut FakeTransport::default()));
        assert_eq!(message, expected, "{body}");
    }
    let mut transport = FakeTransport::answering([(200, "{}")]);
    call(
        "caches",
        &json!({ "action": "create", "prompt": "x" }),
        &mut transport,
    )
    .unwrap();
    assert!(transport.body(0).get("ttl").is_none());
}

#[test]
fn tunings_need_a_region() {
    let message = invalid_input(call(
        "tunings",
        &json!({ "action": "list" }),
        &mut FakeTransport::default(),
    ));
    assert!(
        message.starts_with("tuning is not available on the global endpoint"),
        "{message}"
    );
}

#[test]
fn tunings_create_list_get_cancel() {
    let mut transport = FakeTransport::answering([
        (
            200,
            r#"{"name":"projects/p/locations/us-central1/tuningJobs/9","state":"JOB_STATE_PENDING"}"#,
        ),
        (200, "{}"),
        (
            200,
            r#"{"tuningJobs":[{"name":"t9","baseModel":"gemini-3.5-flash","state":"JOB_STATE_RUNNING","tuningDataStats":{}}]}"#,
        ),
        (200, r#"{"name":"t9"}"#),
        (200, "{}"),
    ]);
    let answer = call(
        "tunings",
        &json!({
            "action": "create", "location": "us-central1", "baseModel": "gemini-3.5-flash",
            "trainingDataset": "gs://b/train.jsonl", "validationDataset": "gs://b/val.jsonl",
            "epochs": 3, "learningRateMultiplier": 1.5, "adapterSize": "ADAPTER_SIZE_FOUR",
            "tunedModelDisplayName": "contracts"
        }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[0].url, format!("{US}tuningJobs"));
    assert_eq!(
        transport.body(0),
        json!({
            "baseModel": "gemini-3.5-flash",
            "supervisedTuningSpec": {
                "trainingDatasetUri": "gs://b/train.jsonl",
                "validationDatasetUri": "gs://b/val.jsonl",
                "hyperParameters": { "epochCount": "3", "learningRateMultiplier": 1.5, "adapterSize": "ADAPTER_SIZE_FOUR" }
            },
            "tunedModelDisplayName": "contracts"
        })
    );
    assert_eq!(
        structured_of(&answer)["tuning"]["state"],
        "JOB_STATE_PENDING"
    );
    call(
        "tunings",
        &json!({ "action": "create", "location": "us-central1", "baseModel": "gemini-3.5-flash", "trainingDataset": "gs://b/t.jsonl" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1),
        json!({ "baseModel": "gemini-3.5-flash", "supervisedTuningSpec": { "trainingDatasetUri": "gs://b/t.jsonl" } })
    );
    let answer = call(
        "tunings",
        &json!({ "action": "list", "location": "us-central1" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[2].url, format!("{US}tuningJobs"));
    assert_eq!(
        structured_of(&answer),
        json!({ "tunings": [{ "name": "t9", "baseModel": "gemini-3.5-flash", "state": "JOB_STATE_RUNNING" }] })
    );
    call(
        "tunings",
        &json!({ "action": "get", "location": "us-central1", "name": "9" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[3].url, format!("{US}tuningJobs/9"));
    let answer = call(
        "tunings",
        &json!({ "action": "cancel", "location": "us-central1", "name": "9" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent[4].url, format!("{US}tuningJobs/9:cancel"));
    assert_eq!(structured_of(&answer)["done"], true);
}

#[test]
fn tunings_refuse_bad_input() {
    for (body, expected) in [
        (
            json!({ "action": "delete" }),
            "tunings does not delete: use list, get, create, cancel",
        ),
        (json!({ "action": "create" }), "create needs baseModel"),
        (
            json!({ "action": "create", "baseModel": "m" }),
            "create needs trainingDataset",
        ),
        (
            json!({ "action": "create", "baseModel": "m", "trainingDataset": "s3://t" }),
            "trainingDataset must be a gs:// JSONL file",
        ),
        (
            json!({ "action": "create", "baseModel": "m", "trainingDataset": "gs://t", "validationDataset": "x" }),
            "validationDataset must be a gs:// JSONL file",
        ),
        (json!({ "action": "get" }), "get needs name"),
    ] {
        let mut body = body;
        body["location"] = json!("us-central1");
        let message = invalid_input(call("tunings", &body, &mut FakeTransport::default()));
        assert_eq!(message, expected, "{body}");
    }
}

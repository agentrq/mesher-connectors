---
name: openai-models
description: "How to use the openai connector: which tool to call, how to get JSON back with jsonSchema, how to pick a model, and worked request/response examples for createResponse, createEmbeddings, moderate and listModels. Use before calling an OpenAI model through mesher, or when chaining its results in a workflow."
---

# OpenAI models

| You want | Call | Read from the answer |
|---|---|---|
| An answer to a prompt | `createResponse` with `prompt` | `text` |
| Data in a fixed shape | `createResponse` with `jsonSchema` | `json` |
| A conversation, or an image | `createResponse` with `input` items | `text` |
| Vectors for search or clustering | `createEmbeddings` | `embeddings[i]`, in input order |
| A safety check | `moderate` | `flagged`, `results[i].categories` |
| A model id | `listModels` | `models[].id`, newest first |

- **Model.** Leave `model` out: the connector uses the `default_model`
  input, else the newest `gpt-N` model the key can use (one extra call).
  Pass `model` only for a specific one, such as a `-mini` model to save cost.
- **JSON.** In strict mode every property must be listed in `required` and
  every object needs `"additionalProperties": false`. The parsed answer is in
  `json`; `text` holds the same JSON as a string.
- **Cut short.** `status` is `incomplete` and `incompleteReason` says why
  (`max_output_tokens`): raise `maxOutputTokens`, or ask for less.
- **Refusals** come back in `refusal`, with `text` empty.
- Nothing is stored at OpenAI (`store: false`), so there is no follow-up by
  response id: pass earlier turns in `input` instead.
- A refused call comes back as a tool error, such as
  `OpenAI answered 401: Incorrect API key provided`: fix the cause, don't
  retry blindly. 429 means rate limited: wait, then retry once.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop `openai.tools`
for `mesher openai tools`.

### createResponse: text

```
openai.tools createResponse -b '{"prompt":"Name three uses of Rust, one line each.","instructions":"Be terse."}'
```

```json
{"id":"resp_67c9","model":"gpt-5.2-2026-05-01","status":"completed","text":"1. CLI tools\n2. WebAssembly\n3. Embedded firmware","usage":{"inputTokens":24,"outputTokens":15,"reasoningTokens":0,"totalTokens":39}}
```

### createResponse: JSON in a fixed shape

```
openai.tools createResponse -b '{"prompt":"Extract the city and date: See you in Lisbon on 3 May.","jsonSchema":{"name":"meeting","schema":{"type":"object","properties":{"city":{"type":"string"},"date":{"type":"string"}},"required":["city","date"],"additionalProperties":false}}}'
```

```json
{"id":"resp_67ca","model":"gpt-5.2-2026-05-01","status":"completed","text":"{\"city\":\"Lisbon\",\"date\":\"3 May\"}","json":{"city":"Lisbon","date":"3 May"},"usage":{"inputTokens":41,"outputTokens":12,"reasoningTokens":0,"totalTokens":53}}
```

### createResponse: a conversation

```
openai.tools createResponse -b '{"input":[{"role":"user","content":"My name is Ada."},{"role":"assistant","content":"Hello Ada!"},{"role":"user","content":"What is my name?"}]}'
```

### createEmbeddings

```
openai.tools createEmbeddings -b '{"input":["cheap flights to Lisbon","budget travel Portugal"],"dimensions":256}'
```

```json
{"model":"text-embedding-3-small","embeddings":[[0.011,-0.024,"…256 numbers"],[0.009,-0.021,"…"]],"usage":{"inputTokens":9}}
```

### moderate

```
openai.tools moderate -b '{"input":"I will find you."}'
```

```json
{"model":"omni-moderation-2024-09-26","flagged":true,"results":[{"flagged":true,"categories":["harassment/threatening","violence"],"scores":{"harassment/threatening":0.83,"violence":0.71}}]}
```

### listModels

```
openai.tools listModels -b '{"contains":"embedding"}'
```

```json
{"models":[{"id":"text-embedding-3-large","created":1705953180,"ownedBy":"system"},{"id":"text-embedding-3-small","created":1705948997,"ownedBy":"system"}]}
```

## In a workflow

Every answer is structured JSON matching the tool's `outputSchema`, so a
step can read a field of the one before: classify with `createResponse` +
`jsonSchema` and branch on `json.<field>`, or `moderate` first and stop when
`flagged` is true.

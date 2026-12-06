---
name: claude-messages
description: "How to use the anthropic connector: which tool to call, how to get JSON back with jsonSchema, how to pick a Claude model and effort, and worked request/response examples for createMessage, countTokens and listModels. Use before calling a Claude model through mesher, or when chaining its results in a workflow."
---

# Claude messages

| You want | Call | Read from the answer |
|---|---|---|
| An answer to a prompt | `createMessage` with `prompt` | `text` |
| Data in a fixed shape | `createMessage` with `jsonSchema` | `json` |
| A multi-turn conversation, or an image | `createMessage` with `messages` | `text` |
| The cost of a prompt before sending it | `countTokens` | `inputTokens` |
| A model id | `listModels` | `models[].id`, newest first |

- **Model.** Leave `model` out: the connector uses the `default_model`
  input, else the newest Sonnet model (one extra call). Pick Opus for the
  hardest reasoning, Haiku for fast and cheap work: `listModels` with
  `contains` finds their ids.
- **Effort.** `effort` trades quality for speed and cost: `low` for
  extraction and classification, `high` or `max` for hard problems.
  `thinking: true` lets the model reason before it answers; its reasoning is
  not returned, only the answer.
- **JSON.** `jsonSchema` is a plain JSON Schema: every object needs
  `"additionalProperties": false`; no `oneOf`, no recursion. The parsed answer
  is in `json`; `text` holds the same JSON as a string.
- **Stop reasons.** `end_turn` is done. `max_tokens` means cut short: raise
  `maxTokens` (default 4096). `refusal` means the model declined.
- **Images.** In `messages`, content may be blocks:
  `[{"type":"image","source":{"type":"url","url":"https://…/chart.png"}},{"type":"text","text":"What does this show?"}]`.
- A refused call comes back as a tool error, such as
  `Anthropic answered 401: invalid x-api-key`. 429 is a rate limit and 529
  means overloaded: wait, then retry once.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`anthropic.tools` for `mesher anthropic tools`.

### createMessage: text

```
anthropic.tools createMessage -b '{"prompt":"Write a haiku about the borrow checker.","effort":"low"}'
```

```json
{"id":"msg_01","model":"claude-sonnet-5-5","stopReason":"end_turn","text":"Two owners? Never.\nOne mutable, or many\nreaders: peace, then speed.","usage":{"inputTokens":17,"outputTokens":21,"cacheReadInputTokens":0,"cacheCreationInputTokens":0}}
```

### createMessage: JSON in a fixed shape

```
anthropic.tools createMessage -b '{"prompt":"Extract the parties: This agreement is between Acme Ltd and Globex Inc.","jsonSchema":{"type":"object","properties":{"parties":{"type":"array","items":{"type":"string"}}},"required":["parties"],"additionalProperties":false}}'
```

```json
{"id":"msg_02","model":"claude-sonnet-5-5","stopReason":"end_turn","text":"{\"parties\":[\"Acme Ltd\",\"Globex Inc\"]}","json":{"parties":["Acme Ltd","Globex Inc"]},"usage":{"inputTokens":52,"outputTokens":14,"cacheReadInputTokens":0,"cacheCreationInputTokens":0}}
```

### createMessage: a conversation with a system prompt

```
anthropic.tools createMessage -b '{"system":"You are a terse Rust tutor.","messages":[{"role":"user","content":"What is a lifetime?"},{"role":"assistant","content":"How long a reference stays valid."},{"role":"user","content":"Show one."}]}'
```

### countTokens

```
anthropic.tools countTokens -b '{"prompt":"How long is this prompt?","system":"Be brief."}'
```

```json
{"model":"claude-sonnet-5-5","inputTokens":18}
```

### listModels

```
anthropic.tools listModels -b '{"contains":"haiku"}'
```

```json
{"models":[{"id":"claude-haiku-5-5","displayName":"Claude Haiku 5.5","createdAt":"2026-10-15T00:00:00Z","maxInputTokens":200000,"maxTokens":64000}]}
```

## In a workflow

Every answer is structured JSON matching the tool's `outputSchema`: extract
with `createMessage` + `jsonSchema` and pass `json.<field>` to the next step,
or check `countTokens.inputTokens` before a large call and branch on it.

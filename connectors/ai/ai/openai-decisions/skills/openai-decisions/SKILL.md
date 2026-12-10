---
name: openai-decisions
description: "How to use the openai-decisions connector (OpenAI's Decisions API, gpt-6-luna): which tool answers which kind of decision (is it true, pick one, rate on levels, many at once), how to give text, conversations, JSON and images as evidence, how to phrase questions and set thresholds, prompt caching, and worked request/response examples for check, classify, score and ask. Use before asking OpenAI Decisions about text, JSON or images, or when branching a workflow on its answers."
---

# Asking OpenAI typed questions

The Decisions API reads an **input** (text, a conversation with tool calls,
JSON, images) and answers **typed questions** about it with numbers, not
prose, about 10x faster than the Responses API. Use it to classify, route,
filter and prioritize: decisions a workflow branches on. It does not write
text or extract fields; use the `openai` connector's `createResponse` for
that.

| You want | Tool | You get |
| --- | --- | --- |
| Is it true? | `check` | `probability` 0..1 |
| Which one? | `classify` | `choice`, `confidence`, each choice's `probability` |
| How much? | `score` | `score` 0..levels-1 (fractional), `confidence`, each level's `probability` |
| Several of these about one input | `ask` | `answers[]` in question order, each with its `name` |

Every tool also returns `model` and `usage` (`inputTokens`, of which
`cachedTokens` and `cacheWriteTokens`; `outputTokens`, `reasoningTokens`,
`totalTokens`).

## Guidance

- Decide with thresholds you set from labelled examples of your own, by the
  cost of a false positive versus a false negative: for example act when
  `probability > 0.8` and send 0.3–0.8 to a person.
- Write questions around what can be observed in the input; one concern per
  question.
- `classify`: 2–255 distinct choices. The model reads each `value` and its
  `description`, so prefer meaningful values (`billing`, not a UUID), keep
  descriptions short, and add a fallback such as `other`. Values are text or
  booleans; `true` and `"true"` are different choices.
- `score`: 2–10 levels, lowest first, with distinct criteria for adjacent
  levels. The score is the probability-weighted level index, so 1.1 on
  three levels means mostly the middle one. Use `classify` for unordered
  categories.
- `ask` takes 1–400 independent questions; give each a unique `name` to
  find its answer. A question that depends on another's answer needs a
  second call.
- Any answer may be a refusal: the one-question tools then return
  `refused: true` with null answer fields; in `ask` it is
  `{"type": "refusal", "name": …}` and the other answers still come back.
- No `model`: the connector's `default_model` input, else `gpt-6-luna`, the
  only model the API takes today.

## The input

- **Text:** `input` as a string.
- **A conversation:** `input` as an array of items, in order: messages
  `{"role": "user"|"developer"|"system"|"assistant", "content": …}` and
  `function_call` / `function_call_output` or `custom_tool_call` /
  `custom_tool_call_output` items, each output matching its call by
  `call_id`. User content may be text, `input_image` and `input_json`
  parts; developer and system messages take text only (system counts as
  developer); assistant messages take `output_text` and `refusal` parts.
  Files, audio and item references are not taken.
- **JSON:** `json`, an object or an array of objects (up to 256 KiB as
  compact JSON). Keys such as `role` or `image_url` inside it are plain
  data.
- **Images:** `image`, one image as base64 PNG, JPEG, WEBP or GIF (on the
  CLI `-f image=photo.png` reads the file); `imageUrls`, publicly reachable
  `http://` or `https://` URLs, or `data:` URLs. No file ids. `detail` (`low`, `high`,
  `auto`, `original`) applies to all of them.

`json`, `image` and `imageUrls` go in one user message: after the text of a
string `input`, or after the items of an array `input`.

**Per-question images:** a question's `question` (or `instructions` in
`ask`) may be an array of parts instead of text: `input_text`,
`input_image` (`image_url`, `detail`) and `input_json`. Put what every
question shares in the input and what one question compares against in its
own instructions.

## Prompt caching

A repeated identical start of the input (at least 1,024 tokens, questions
not counted) is read from cache at a discount; by default the cache ends at
the end of the input. Keep the shared part first and identical, and set
`promptCacheKey` (≤ 64 characters) to group calls. To choose the boundary
yourself, give `input` as items, mark text or image parts of them with
`"prompt_cache_breakpoint": {"mode": "explicit"}` and set `promptCacheMode`
to `explicit` (every tool takes it) to use only those marks (no marks then
means no caching). `usage.cachedTokens` shows
cache reads, `usage.cacheWriteTokens` writes.

`safetyIdentifier` (≤ 128 characters) is an opaque id of your end user, such
as a hash, for OpenAI's abuse detection; never an email.

## check

```json
{"input": "The package arrived with a broken screen.",
 "question": "Does the customer report a damaged item?"}
```

```json
{"probability": 0.95, "refused": false, "model": "gpt-6-luna",
 "usage": {"inputTokens": 42, "cachedTokens": 0, "cacheWriteTokens": 0, "outputTokens": 0, "reasoningTokens": 0, "totalTokens": 42}}
```

With a photo (CLI):

```
mesher openai-decisions tools check -b '{"input":"Inspect the product in this photo.","question":"Does the product have visible damage, such as a crack, tear, or dent? Ignore shadows and damage to the packaging."}' -f image=product.png
```

## classify

```json
{"input": "I was charged twice for my order.",
 "question": "Which department should handle this complaint?",
 "choices": [
   {"value": "billing", "description": "Payments, invoices, and refunds."},
   {"value": "technical", "description": "Problems using the product."},
   {"value": "shipping", "description": "Delivery and tracking."},
   {"value": "other", "description": "Requests outside these categories."}]}
```

```json
{"choice": "billing", "confidence": 0.93,
 "probabilities": [{"value": "billing", "probability": 0.95}, {"value": "technical", "probability": 0.02}, {"value": "shipping", "probability": 0.01}, {"value": "other", "probability": 0.02}],
 "refused": false, "model": "gpt-6-luna",
 "usage": {"inputTokens": 88, "cachedTokens": 0, "cacheWriteTokens": 0, "outputTokens": 0, "reasoningTokens": 0, "totalTokens": 88}}
```

Bare values work too: `"choices": ["billing", "technical", "other"]`.

## score

```json
{"input": "Export fails in Safari but works in Chrome.",
 "question": "How severe is this issue?",
 "levels": [
   {"label": "Cosmetic", "description": "Appearance only; no lost functionality."},
   {"label": "Workaround available", "description": "A task fails, but another way works."},
   {"label": "Fully blocked", "description": "A task fails with no workaround."}]}
```

```json
{"score": 1.1, "confidence": 0.55,
 "probabilities": [{"label": "Cosmetic", "value": 0, "probability": 0.1}, {"label": "Workaround available", "value": 1, "probability": 0.7}, {"label": "Fully blocked", "value": 2, "probability": 0.2}],
 "refused": false, "model": "gpt-6-luna",
 "usage": {"inputTokens": 70, "cachedTokens": 0, "cacheWriteTokens": 0, "outputTokens": 0, "reasoningTokens": 0, "totalTokens": 70}}
```

## ask

```json
{"input": [{"role": "user", "content": [
   {"type": "input_text", "text": "Evaluate the ticket using the order evidence."},
   {"type": "input_json", "data": {"ticket": {"body": "Please refund the duplicate charge."}, "order": {"charges": [49, 49]}}}]}],
 "questions": [
   {"type": "predicate", "name": "duplicate_charge", "instructions": "Does the ticket describe a duplicate charge supported by the order?"},
   {"type": "choice", "name": "department", "instructions": "Which department should handle this?", "choices": [{"value": "billing"}, {"value": "shipping"}, {"value": "other"}]},
   {"type": "score", "name": "urgency", "instructions": "How urgent is this request?", "levels": [{"label": "low"}, {"label": "medium"}, {"label": "high"}]}]}
```

```json
{"answers": [
   {"type": "predicate", "name": "duplicate_charge", "probability": 0.97},
   {"type": "choice", "name": "department", "choice": "billing", "confidence": 0.93, "probabilities": [{"value": "billing", "probability": 0.93}, {"value": "shipping", "probability": 0.02}, {"value": "other", "probability": 0.05}]},
   {"type": "score", "name": "urgency", "score": 0.9, "confidence": 0.6, "probabilities": [{"label": "low", "value": 0, "probability": 0.25}, {"label": "medium", "value": 1, "probability": 0.6}, {"label": "high", "value": 2, "probability": 0.15}]}],
 "model": "gpt-6-luna",
 "usage": {"inputTokens": 131, "cachedTokens": 0, "cacheWriteTokens": 0, "outputTokens": 0, "reasoningTokens": 0, "totalTokens": 131}}
```

The `check`, `classify` and `score` answers are the ones OpenAI's guide and
API reference show for these requests; the `ask` answers illustrate the
shape. `confidence` is a field of its own, not the top probability.

## Errors

Input the API would refuse (no evidence, 1 choice, 11 levels, 401
questions, a file id as an image, a too-long `promptCacheKey`) is refused
before anything is sent. Other refusals come back as a tool error quoting
OpenAI: `OpenAI answered 400: …`.

---
name: claude-messages
description: "How to use the anthropic connector: which tool to call, how to attach images and PDFs, get JSON with jsonSchema, cite documents, search the web, run code or skills that make files, call your own tools, batch requests, and manage files and skills, with worked request/response examples for createMessage, countTokens, listModels, getModel, messageBatches, files and skills. Use before calling a Claude model through mesher, or when chaining its results in a workflow."
---

# Claude messages

| You want | Call | Read from the answer |
|---|---|---|
| An answer to a prompt | `createMessage` with `prompt` | `text` |
| Data in a fixed shape | `createMessage` with `jsonSchema` | `json` |
| A multi-turn conversation | `createMessage` with `messages` | `text` |
| To ask about an image or PDF | `createMessage` with `attachment` (`url`, `data` or `fileId`) | `text` |
| Answers that cite the documents | `createMessage` with `citations: true` | `text`, `citations` |
| Fresh facts from the web | `createMessage` with `serverTools: ["web_search"]` (or `web_fetch`) | `text`, `citations` |
| A spreadsheet, deck, chart or other file | `createMessage` with `skills: ["xlsx"]` or `serverTools: ["code_execution"]`, then `files` `download` | `files[].id` |
| Claude to call your own tools | `createMessage` with `tools` | `toolUses`, `content` |
| The cost of a prompt before sending it | `countTokens` | `inputTokens` |
| A model id, or what a model supports | `listModels`, `getModel` | `models[].id`; `capabilities` |
| Many prompts at half price (within 24 h) | `messageBatches` `create`, then `get` until `ended`, then `results` | `results[]` by `customId` |
| A file to reuse in many messages | `files` `upload` | `file.id` |
| A file Claude made | `files` `download` | the content block |
| Your own skill | `skills` `create` | `skill.id`, then `skills: ["skill_…"]` |

- **Model.** Leave `model` out: the connector uses the `default_model`
  input, else the newest Sonnet model (one extra call). Pick Opus for the
  hardest reasoning, Haiku for fast and cheap work: `listModels` with
  `contains` finds their ids, `getModel` says what one supports
  (`capabilities.pdf_input`, `capabilities.code_execution`...).
- **Effort and thinking.** `effort` trades quality for speed and cost: `low`
  for extraction and classification, `high` or `max` for hard problems.
  `thinking: true` turns on adaptive thinking (newer models think anyway);
  `thinking: {"type":"adaptive","display":"summarized"}` also returns a
  summary of it in `thinking`. Sampling settings such as `temperature` are
  gone from the API.
- **JSON.** `jsonSchema` is a plain JSON Schema: every object needs
  `"additionalProperties": false`; no `oneOf`, no recursion. The parsed answer
  is in `json`; `text` holds the same JSON as a string. Not with `citations`.
- **Attachments.** `attachment` (one) and `attachments` (more) go before the
  text of the last user turn. Give one of: `url` (a public https link the API
  fetches itself; `.pdf` is a document, `.png`/`.jpg`/`.gif`/`.webp` an image,
  else say `kind`), `data` (base64 or a `data:` URL of a JPEG, PNG, GIF, WebP
  or PDF, whose type is read from the bytes, or UTF-8 text with
  `mimeType: "text/plain"`), or `fileId` (from `files` `upload`; its type is
  looked up). Other files (CSV, XLSX, DOCX) go to code execution:
  upload them and attach `{"fileId": "…", "kind": "container"}` with
  `serverTools: ["code_execution"]`. `title` and `context` describe a document.
- **Citations.** `citations: true` lets Claude cite the attached documents and
  `web_fetch` pages; web search always cites. `citations` lists what the text
  cites (`cited_text`, `document_index`, `url`, `title`, page or character
  ranges), as the API gives it.
- **Server tools.** `serverTools` declares Anthropic-run tools at their
  newest versions (for Claude 4.6 and later): `web_search`, `web_fetch`
  (fetches only URLs already in the conversation), `code_execution` (a
  sandbox without internet), and `tool_search_tool_regex`/`_bm25` (with your
  `tools` marked `defer_loading`). For other options or versions, put the
  API's tool object in `tools`, such as
  `{"type":"web_search_20260318","name":"web_search","max_uses":3,"allowed_domains":["rust-lang.org"]}`.
- **Files Claude makes.** With code execution or skills, the files written to
  `$OUTPUT_DIR` come back in `files` (id, name, type, size). Download one with
  `files` `download`. Pass `container` (the answer's `container.id`) to keep
  working in the same sandbox.
- **Skills.** `skills: ["xlsx"]` (also `pptx`, `docx`, `pdf`, or your own
  `skill_…` ids from `skills`) loads them at their latest version and adds
  code execution.
- **Your own tools.** Put `{name, description, input_schema}` objects in
  `tools`; when Claude calls them, `stopReason` is `tool_use`, `toolUses`
  lists the calls, and `content` holds the whole answer. To continue, send
  `messages` with the earlier turns, then `{"role":"assistant","content":<content>}`,
  then a user turn of `tool_result` blocks, one per call:
  `{"type":"tool_result","tool_use_id":"toolu_…","content":"…"}`. The same
  goes for `pause_turn` (a long server-tool turn paused): send `content` back
  as the assistant turn and call again. Base64 inside `content` (a fetched
  PDF) is elided.
- **Mid-conversation instructions.** A `{"role":"system","content":"…"}` turn
  after a user turn adds an operator instruction on newer models.
- **Betas and the rest.** `betas` sends the `anthropic-beta` header (such as
  `mcp-client-2025-11-20` with `extra.mcp_servers` and an `mcp_toolset` in
  `tools`); `extra` adds any other request field in the API's snake_case
  names (`context_management`, `inference_geo`...). `cache: true` caches the
  prompt; `speed: "fast"` asks for fast mode where the model has it.
- **Stop reasons.** `end_turn` is done. `max_tokens` means cut short: raise
  `maxTokens` (default 4096). `tool_use`: run `toolUses`. `pause_turn`: send
  `content` back. `refusal`: the model declined (`stopDetails` says why).
- A refused call comes back as a tool error, such as
  `Anthropic answered 401: invalid x-api-key`. 429 is a rate limit and 529
  means overloaded: wait, then retry once.

## Files on the command line

Every base64 input has a fixed path with `contentEncoding: base64`, so the CLI
reads it from a file with `-f <path>=<file>`: `attachment.data` for
`createMessage` and `countTokens`, `data` for `files` `upload`, `archive` (a
zip) for `skills`. `-o <file>` saves what a tool returns as bytes, such as a
`files` `download`.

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

### createMessage: a local PDF, cited

```
mesher anthropic tools createMessage -b '{"prompt":"What notice does termination need?","citations":true}' -f attachment.data=./contract.pdf
```

```json
{"id":"msg_04","model":"claude-sonnet-5-5","stopReason":"end_turn","text":"Either party may terminate with 30 days' written notice.","citations":[{"type":"page_location","cited_text":"Either party may terminate this Agreement upon thirty (30) days' written notice.","document_index":0,"document_title":null,"start_page_number":4,"end_page_number":5}],"usage":{"inputTokens":3120,"outputTokens":40,"cacheReadInputTokens":0,"cacheCreationInputTokens":0}}
```

An image by URL instead: `"attachment":{"url":"https://example.com/chart.png"}`.

### createMessage: web search

```
anthropic.tools createMessage -b '{"prompt":"What is the newest stable Rust release?","serverTools":["web_search"]}'
```

```json
{"id":"msg_05","model":"claude-sonnet-5-5","stopReason":"end_turn","text":"The newest stable release is Rust 1.97.","citations":[{"type":"web_search_result_location","url":"https://blog.rust-lang.org/releases/","title":"Rust Releases","cited_text":"Rust 1.97.0 is now stable","encrypted_index":"Eo8B"}],"usage":{"inputTokens":9800,"outputTokens":60,"cacheReadInputTokens":0,"cacheCreationInputTokens":0},"content":[{"type":"server_tool_use","id":"srvtoolu_01","name":"web_search","input":{"query":"latest stable Rust release"}},{"type":"web_search_tool_result","tool_use_id":"srvtoolu_01","content":[{"type":"web_search_result","url":"https://blog.rust-lang.org/releases/","title":"Rust Releases","encrypted_content":"EqgB","page_age":null}]},{"type":"text","text":"The newest stable release is Rust 1.97.","citations":[{"type":"web_search_result_location","url":"https://blog.rust-lang.org/releases/","title":"Rust Releases","cited_text":"Rust 1.97.0 is now stable","encrypted_index":"Eo8B"}]}]}
```

### createMessage: a spreadsheet from a skill, then download it

```
anthropic.tools createMessage -b '{"prompt":"Make a spreadsheet of the first 10 primes and their squares.","skills":["xlsx"]}'
```

```json
{"id":"msg_03","model":"claude-sonnet-5-5","stopReason":"end_turn","text":"Here is your spreadsheet: primes.xlsx.","files":[{"id":"file_011CPMxVD3fHLUhvTqtsQA5w","filename":"primes.xlsx","mimeType":"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet","sizeBytes":5120,"createdAt":"2026-12-06T10:00:00Z","downloadable":true}],"container":{"id":"container_011CPMxV","expiresAt":"2026-12-06T11:00:00Z"},"usage":{"inputTokens":2210,"outputTokens":640,"cacheReadInputTokens":0,"cacheCreationInputTokens":0},"content":["…the code execution blocks…"]}
```

```
mesher anthropic tools files -b '{"action":"download","fileId":"file_011CPMxVD3fHLUhvTqtsQA5w"}' -o primes.xlsx
```

### createMessage: your own tool

```
anthropic.tools createMessage -b '{"prompt":"Weather in Paris?","tools":[{"name":"get_weather","description":"Weather for a city","input_schema":{"type":"object","properties":{"city":{"type":"string"}},"required":["city"]}}]}'
```

```json
{"id":"msg_06","model":"claude-sonnet-5-5","stopReason":"tool_use","text":"","toolUses":[{"id":"toolu_01","name":"get_weather","input":{"city":"Paris"}}],"usage":{"inputTokens":410,"outputTokens":38,"cacheReadInputTokens":0,"cacheCreationInputTokens":0},"content":[{"type":"tool_use","id":"toolu_01","name":"get_weather","input":{"city":"Paris"}}]}
```

Then answer it:

```
anthropic.tools createMessage -b '{"tools":[…the same…],"messages":[{"role":"user","content":"Weather in Paris?"},{"role":"assistant","content":[{"type":"tool_use","id":"toolu_01","name":"get_weather","input":{"city":"Paris"}}]},{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_01","content":"14°C, light rain"}]}]}'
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
{"models":[{"id":"claude-haiku-5-5","displayName":"Claude Haiku 5.5","createdAt":"2026-10-15T00:00:00Z","maxInputTokens":1000000,"maxTokens":128000,"lifecycle":"active"}]}
```

### getModel

```
anthropic.tools getModel -b '{"model":"claude-opus-5-5"}'
```

```json
{"id":"claude-opus-5-5","displayName":"Claude Opus 5.5","createdAt":"2026-11-12T00:00:00Z","lifecycle":"active","line":"opus","maxInputTokens":1000000,"maxTokens":128000,"capabilities":{"image_input":{"supported":true},"pdf_input":{"supported":true},"citations":{"supported":true},"structured_outputs":{"supported":true}}}
```

### messageBatches

Each request's `params` is a `createMessage` input. Create, then poll `get`
until `processingStatus` is `ended`, then read `results` (in any order:
match by `customId`; `json` is set when the text is a JSON object or array).

```
anthropic.tools messageBatches -b '{"action":"create","requests":[{"customId":"q1","params":{"prompt":"Capital of France?","maxTokens":100}},{"customId":"q2","params":{"prompt":"Capital of Japan?","maxTokens":100}}]}'
```

```json
{"batch":{"id":"msgbatch_01HkcTjaV5uDC8jWR4ZsDV8d","processingStatus":"in_progress","requestCounts":{"processing":2,"succeeded":0,"errored":0,"canceled":0,"expired":0},"createdAt":"2026-12-06T10:00:00Z","expiresAt":"2026-12-07T10:00:00Z"}}
```

```
anthropic.tools messageBatches -b '{"action":"results","batchId":"msgbatch_01HkcTjaV5uDC8jWR4ZsDV8d"}'
```

```json
{"batchId":"msgbatch_01HkcTjaV5uDC8jWR4ZsDV8d","results":[{"customId":"q1","type":"succeeded","id":"msg_01","model":"claude-sonnet-5-5","stopReason":"end_turn","text":"Paris.","usage":{"inputTokens":12,"outputTokens":4,"cacheReadInputTokens":0,"cacheCreationInputTokens":0}},{"customId":"q2","type":"succeeded","id":"msg_02","model":"claude-sonnet-5-5","stopReason":"end_turn","text":"Tokyo.","usage":{"inputTokens":12,"outputTokens":4,"cacheReadInputTokens":0,"cacheCreationInputTokens":0}}]}
```

`list` pages with `limit` and `afterId` (the last `lastId`) and answers
`{"batches":[…],"hasMore":true,"firstId":"…","lastId":"…"}`; `cancel` stops a
running batch (answers `{"batch":…}` with `processingStatus` `canceling`);
`delete` removes an ended one: `{"deleted":"msgbatch_…"}`.

### files

```
mesher anthropic tools files -b '{"action":"upload","filename":"report.pdf"}' -f data=./report.pdf
```

```json
{"file":{"id":"file_011CNha8iCJcU1wXNR6q4V8w","filename":"report.pdf","mimeType":"application/pdf","sizeBytes":1024000,"createdAt":"2026-12-06T10:00:00Z","downloadable":false}}
```

Then attach it: `"attachment":{"fileId":"file_011CNha8iCJcU1wXNR6q4V8w"}`.
`list` answers `{"files":[…],"nextPage":"page_…"}` (pass `page` for more, or
`ids` for given files); `get` answers `{"file":…}`; `delete` answers
`{"deleted":"file_…"}`. `download` answers `{"file":…}` plus the bytes as an
image, audio or resource block; only files Claude made are downloadable.

### skills

```
mesher anthropic tools skills -b '{"action":"create"}' -f archive=./haiku-skill.zip
```

```json
{"skill":{"id":"skill_01AbCdEfGhIjKlMnOpQrStUv","displayName":"haiku","latestVersionId":"skver_01AbCdEfGhIjKlMnOpQrStUv","source":"custom","createdAt":"2026-12-06T10:00:00Z","updatedAt":"2026-12-06T10:00:00Z"}}
```

Or give `files`: `[{"path":"haiku/SKILL.md","data":"<base64>"}]`. Use it with
`createMessage` `"skills":["skill_01AbCdEfGhIjKlMnOpQrStUv"]`. `list`
(`source` custom or anthropic) answers `{"skills":[…],"nextPage":…}`;
`createVersion` uploads a full new snapshot and answers `{"version":…}`;
`listVersions` answers `{"versions":[{"id":"skver_…","skillId":"skill_…","name":"haiku","description":"Write haiku.","createdAt":"…"}]}`;
`getVersion` takes a version id or `latest`; `delete` removes the skill and
every version, `deleteVersion` one version: `{"deleted":"…"}`.

## In a workflow

Every answer is structured JSON matching the tool's `outputSchema`: extract
with `createMessage` + `jsonSchema` and pass `json.<field>` to the next step,
check `countTokens.inputTokens` before a large call and branch on it, or pass
`files[0].id` from a code execution answer to `files` `download`.

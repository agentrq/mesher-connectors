---
name: openai-models
description: "How to use the openai connector: which tool to call for text, JSON, web search, images, speech, transcription, classification, files, vector stores, batches, fine-tuning, containers and conversations; how to pass images, files and audio; how binary results come back; and a worked request/response for every tool. Use before calling OpenAI through mesher, or when chaining its results in a workflow."
---

# OpenAI

| You want | Call | Read from the answer |
|---|---|---|
| An answer to a prompt | `createResponse` with `prompt` | `text` |
| Data in a fixed shape | `createResponse` with `jsonSchema` | `json` |
| An answer about images or PDFs | `createResponse` with `images` / `files` (or `image` / `file` base64) | `text` |
| Fresh facts from the web, with sources | `createResponse` with `tools: [{"type":"web_search"}]` | `text`, `citations` |
| Answers from your documents | `vectorStores` create, then `createResponse` with a `file_search` tool | `text`, `citations` |
| Code run on data | `createResponse` with a `code_interpreter` tool | `text`, `toolCalls`, `containers` fileContent |
| An image inside a conversation | `createResponse` with an `image_generation` tool | image blocks, `images` |
| A long job without waiting | `createResponse` with `background: true`, then `responses` get | `status`, then `text` |
| A follow-up turn | `createResponse` with `previousResponseId` (stored) or `conversation` | `text` |
| A stored response: get, cancel, delete, items, token count, compaction | `responses` | as createResponse, or OpenAI's object |
| A conversation that keeps its own history | `conversations` create, then `createResponse` with `conversation` | `id` |
| Chat Completions (function calling, spoken answers) | `createChatCompletion` | `text`, `toolCalls`, audio block |
| Stored chat completions | `chatCompletions` | OpenAI's object |
| Yes/no, choice or score answers about a text | `decide` | `answers[i]`, in question order |
| Vectors for search or clustering | `createEmbeddings` | `embeddings[i]`, in input order |
| A safety check of text and images | `moderate` | `flagged`, `results[i].categories` |
| A model id | `listModels` | `models[].id`, newest first |
| A new image | `generateImage` | image blocks, `images[i]` |
| A changed image | `editImage` | image blocks, `images[i]` |
| Whether a file was made by OpenAI | `checkProvenance` | `detected`, `results` |
| Speech from text | `speak` | audio block |
| Text from speech | `transcribe` | `text` |
| English text from foreign speech | `translate` | `text` |
| Upload, list, read or delete files | `files` | OpenAI's object; content: `text` or a block |
| Many requests at half price | `files` upload (purpose batch), `batches` create | `output_file_id`, then `files` content |
| A custom model | `files` upload (purpose fine-tune), `fineTuning` create | `fine_tuned_model` |
| A sandbox's files | `containers` | OpenAI's object |

- **Model.** Leave `model` out of `createResponse` and `createChatCompletion`:
  the connector uses the `default_model` input, else the newest `gpt-N` model
  the key can use (one extra call). Images default to `gpt-image-2`, speech
  to `gpt-4o-mini-tts` with voice `marin`, transcription to `gpt-transcribe`,
  `decide` to `gpt-6-luna` (the only model it takes).
- **Images, files and audio in.** Give what the API fetches itself: an https
  URL, a `data:` URL or an OpenAI file id (`file-…`, from `files` upload), in
  `images`, `files`, `mask`. Bytes you hold go in a base64 field: `image`,
  `file`, `maskData`, `audio`, `data`. On the CLI, `-f <field>=<path>` reads a
  file into such a field: `-f image=photo.png`. The connector downloads no
  URL itself: to process a file from elsewhere, fetch it first and pass it as
  base64.
- **Binary out.** Images, speech and file bytes come back as MCP content
  blocks (image, audio, or an embedded resource), never as base64 in the
  structured answer, which holds metadata (`mimeType`, `bytes`, revised
  prompt). When OpenAI gives a link instead, it comes as a `resource_link`
  block. On the CLI, `-o <path>` saves them: `-o fox.png`. A file larger than
  the host's response limit (16 MiB by default) is a tool error: download it
  outside mesher.
- **JSON.** In strict mode every property must be in `required` and every
  object needs `"additionalProperties": false`. The parsed answer is in `json`.
- **State.** `createResponse` stores nothing unless you set `store: true` (or
  use `background` or `conversation`). Without it, pass earlier turns in
  `input` instead of `previousResponseId`.
- **Background.** `background: true` answers at once with `status: queued`;
  call `responses` get with the `id` until `status` is `completed` (or
  `failed`, `cancelled`), or `responses` cancel.
- **Resource tools** (`responses`, `conversations`, `chatCompletions`, `files`,
  `vectorStores`, `batches`, `fineTuning`, `containers`) take `action` and the
  fields that action uses (the tool's help lists them); a field the action
  does not use is refused. They answer with OpenAI's own objects (snake_case);
  lists are `{data, has_more, last_id}`: pass `after: last_id` for the next
  page. `delete` actions cannot be undone.
- **Cut short.** `status` is `incomplete` and `incompleteReason` says why
  (`max_output_tokens`): raise `maxOutputTokens`, or ask for less.
- **Refusals** come back in `refusal`, with `text` empty.
- A refused call comes back as a tool error, such as
  `OpenAI answered 401: Incorrect API key provided`: fix the cause, don't
  retry blindly. 429 means rate limited: wait, then retry once.
- **Retired:** DALL·E, image variations, the Videos API (Sora) and the Evals
  API are shut down at OpenAI; `translate`'s whisper-1 and the speech models
  shut down in early 2027.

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

### createResponse: an image from disk, and a PDF by URL

```
mesher openai tools createResponse -b '{"prompt":"Does the chart match the report?","files":["https://example.com/q3.pdf"]}' -f image=chart.png
```

```json
{"id":"resp_67cb","model":"gpt-5.2-2026-05-01","status":"completed","text":"Mostly: the chart shows 12% growth, the report says 11.8%.","usage":{"inputTokens":3120,"outputTokens":21,"reasoningTokens":0,"totalTokens":3141}}
```

### createResponse: web search with citations

```
openai.tools createResponse -b '{"prompt":"What did the ECB decide at its last meeting?","tools":[{"type":"web_search"}]}'
```

```json
{"id":"resp_67cc","model":"gpt-5.2-2026-05-01","status":"completed","text":"The ECB held rates at 2.0%…","citations":[{"type":"url_citation","url":"https://www.ecb.europa.eu/press/…","title":"Monetary policy decisions"}],"toolCalls":[{"type":"web_search_call","id":"ws_67cc","status":"completed","action":{"type":"search","query":"ECB decision"}}],"usage":{"inputTokens":8210,"outputTokens":180,"reasoningTokens":0,"totalTokens":8390}}
```

### createResponse: image generation

```
mesher openai tools createResponse -b '{"prompt":"Draw a watercolor fox.","tools":[{"type":"image_generation"}]}' -o fox.png
```

```json
{"id":"resp_68b1","model":"gpt-5.2-2026-05-01","status":"completed","text":"Here is your fox.","images":[{"id":"ig_68b1","status":"completed","mimeType":"image/png","bytes":1482204,"size":"1024x1024","revisedPrompt":"A watercolor painting of a red fox"}],"usage":{"inputTokens":2310,"outputTokens":1620,"reasoningTokens":0,"totalTokens":3930}}
```

followed by an `image` content block with the PNG.

### createResponse: background, then responses get

```
openai.tools createResponse -b '{"prompt":"Write a 2,000-word market report on e-bikes.","background":true}'
```

```json
{"id":"resp_68c0","model":"gpt-5.2-2026-05-01","status":"queued","text":"","usage":{"inputTokens":0,"outputTokens":0,"reasoningTokens":0,"totalTokens":0}}
```

### responses

```
openai.tools responses -b '{"action":"get","responseId":"resp_68c0"}'
```

```json
{"id":"resp_68c0","model":"gpt-5.2-2026-05-01","status":"completed","text":"# E-bike market report…","usage":{"inputTokens":31,"outputTokens":2870,"reasoningTokens":512,"totalTokens":2901}}
```

```
openai.tools responses -b '{"action":"inputTokens","model":"gpt-5.2","input":"How long is this prompt?"}'
```

```json
{"object":"response.input_tokens","input_tokens":7}
```

### conversations

```
openai.tools conversations -b '{"action":"create","metadata":{"topic":"trip"}}'
```

```json
{"id":"conv_68af","object":"conversation","created_at":1767225600,"metadata":{"topic":"trip"}}
```

Then `createResponse` with `"conversation":"conv_68af"` on every turn; `listItems` shows the history.

### createChatCompletion

```
openai.tools createChatCompletion -b '{"messages":[{"role":"user","content":"Weather in Paris?"}],"tools":[{"type":"function","function":{"name":"get_weather","parameters":{"type":"object","properties":{"city":{"type":"string"}},"required":["city"]}}}]}'
```

```json
{"id":"chatcmpl_B9","model":"gpt-5.2-2026-05-01","text":"","finishReason":"tool_calls","toolCalls":[{"id":"call_1","name":"get_weather","arguments":"{\"city\":\"Paris\"}"}],"usage":{"inputTokens":61,"outputTokens":17,"reasoningTokens":0,"totalTokens":78}}
```

With `"modalities":["text","audio"],"audio":{"voice":"marin","format":"mp3"}` and an audio model the answer also has `audio` (`transcript`, `mimeType`) and an `audio` content block.

### chatCompletions

```
openai.tools chatCompletions -b '{"action":"list","limit":1}'
```

```json
{"object":"list","data":[{"id":"chatcmpl_B9","object":"chat.completion","model":"gpt-5.2-2026-05-01","choices":[…]}],"first_id":"chatcmpl_B9","last_id":"chatcmpl_B9","has_more":true}
```

### decide

```
openai.tools decide -b '{"input":"I want my money back, this is the third time it broke.","questions":[{"type":"predicate","name":"refund","instructions":"The customer asks for a refund."},{"type":"choice","name":"team","instructions":"Which team handles this?","choices":[{"value":"billing"},{"value":"support"}]}]}'
```

```json
{"model":"gpt-6-luna","answers":[{"type":"predicate","name":"refund","probability":0.97},{"type":"choice","name":"team","choice":"billing","confidence":0.88,"probabilities":[{"value":"billing","probability":0.88},{"value":"support","probability":0.12}]}],"usage":{"inputTokens":140,"outputTokens":2,"reasoningTokens":0,"totalTokens":142}}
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
openai.tools moderate -b '{"input":"I will find you.","images":["https://example.com/upload.jpg"]}'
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

### generateImage

```
mesher openai tools generateImage -b '{"prompt":"A watercolor fox in a snowy forest","size":"1536x1024","quality":"high"}' -o fox.png
```

```json
{"model":"gpt-image-2","created":1767225600,"images":[{"mimeType":"image/png","bytes":2210388}],"size":"1536x1024","quality":"high","background":"opaque","usage":{"inputTokens":18,"outputTokens":4160,"totalTokens":4178}}
```

followed by an `image` content block.

### editImage

```
mesher openai tools editImage -b '{"prompt":"Put a red scarf on the fox"}' -f image=fox.png -o fox-scarf.png
```

```json
{"model":"gpt-image-2","created":1767225700,"images":[{"mimeType":"image/png","bytes":1630112}],"size":"1536x1024","quality":"medium","background":"opaque","usage":{"inputTokens":1210,"outputTokens":1056,"totalTokens":2266}}
```

### checkProvenance

```
mesher openai tools checkProvenance -f data=fox.png
```

```json
{"detected":true,"results":[{"type":"c2pa","outcome":"detected","model":"gpt-image-2","issuer":"OpenAI","validation_state":"trusted"},{"type":"synthid","outcome":"detected"}]}
```

`not_detected` does not prove a file was not made by OpenAI: metadata can be stripped.

### speak

```
mesher openai tools speak -b '{"input":"Your order has shipped.","voice":"cedar","instructions":"Warm and upbeat."}' -o shipped.mp3
```

```json
{"model":"gpt-4o-mini-tts","voice":"cedar","mimeType":"audio/mpeg","bytes":48216}
```

followed by an `audio` content block.

### transcribe

```
mesher openai tools transcribe -b '{"language":"en"}' -f audio=call.mp3
```

```json
{"text":"Hi, this is Ada from support.","usage":{"type":"tokens","input_tokens":64,"output_tokens":9,"total_tokens":73}}
```

`"responseFormat":"srt"` (with `whisper-1`) answers `{"text":"1\n00:00:00,000 --> …"}`.

### translate

```
mesher openai tools translate -f audio=nachricht.ogg
```

```json
{"text":"Hello, I will be ten minutes late."}
```

### files

```
mesher openai tools files -b '{"action":"upload","purpose":"batch","filename":"requests.jsonl"}' -f data=requests.jsonl
```

```json
{"id":"file-6F2ksmvXxt4VdoqmHRw6kL","object":"file","bytes":24816,"created_at":1767225600,"filename":"requests.jsonl","purpose":"batch","status":"processed"}
```

```
openai.tools files -b '{"action":"content","fileId":"file-9Hq1"}'
```

```json
{"mimeType":"application/jsonl","bytes":61234,"text":"{\"custom_id\":\"1\",\"response\":{…}}\n…"}
```

### vectorStores

```
openai.tools vectorStores -b '{"action":"create","name":"Support docs","fileIds":["file-6F2ksmvXxt4VdoqmHRw6kL"]}'
```

```json
{"id":"vs_68af","object":"vector_store","name":"Support docs","status":"in_progress","file_counts":{"in_progress":1,"completed":0,"failed":0,"cancelled":0,"total":1}}
```

```
openai.tools vectorStores -b '{"action":"search","vectorStoreId":"vs_68af","query":"refund policy","maxNumResults":3}'
```

```json
{"object":"vector_store.search_results.page","search_query":["refund policy"],"data":[{"file_id":"file-6F2k","filename":"policy.pdf","score":0.91,"attributes":{},"content":[{"type":"text","text":"Refunds within 30 days…"}]}],"has_more":false,"next_page":null}
```

Then `createResponse` with `"tools":[{"type":"file_search","vector_store_ids":["vs_68af"]}]`.

### batches

```
openai.tools batches -b '{"action":"create","inputFileId":"file-6F2ksmvXxt4VdoqmHRw6kL","endpoint":"/v1/responses"}'
```

```json
{"id":"batch_68af","object":"batch","endpoint":"/v1/responses","status":"validating","input_file_id":"file-6F2k","completion_window":"24h","request_counts":{"total":0,"completed":0,"failed":0}}
```

Each line of the input file is `{"custom_id":"1","method":"POST","url":"/v1/responses","body":{…}}`. When `status` is `completed`, read `output_file_id` with `files` content.

### fineTuning

```
openai.tools fineTuning -b '{"action":"create","model":"gpt-4.1-mini-2025-04-14","trainingFile":"file-6F2ksmvXxt4VdoqmHRw6kL","suffix":"support"}'
```

```json
{"id":"ftjob_68af","object":"fine_tuning.job","model":"gpt-4.1-mini-2025-04-14","status":"validating_files","fine_tuned_model":null,"training_file":"file-6F2k"}
```

`events`, `checkpoints`, `pause`, `resume` and `cancel` take `jobId`; `runGrader` tests a grader on one sample:

```
openai.tools fineTuning -b '{"action":"runGrader","grader":{"type":"string_check","name":"exact","input":"{{sample.output_text}}","reference":"{{item.answer}}","operation":"eq"},"modelSample":"Paris","item":{"answer":"Paris"}}'
```

```json
{"reward":1.0,"metadata":{"name":"exact","type":"string_check","errors":{}},"sub_rewards":{}}
```

### containers

```
mesher openai tools containers -b '{"action":"addFile","containerId":"cntr_68af","filename":"data.csv"}' -f data=data.csv
```

```json
{"id":"cfile_68b0","object":"container.file","container_id":"cntr_68af","path":"/mnt/data/data.csv","bytes":1024,"source":"user"}
```

```
mesher openai tools containers -b '{"action":"fileContent","containerId":"cntr_68af","fileId":"cfile_68b1"}' -o plot.png
```

```json
{"mimeType":"image/png","bytes":48213}
```

followed by an `image` content block.

## In a workflow

Every answer is structured JSON matching the tool's `outputSchema`, so a
step can read a field of the one before: classify with `decide` and branch
on `answers[0].probability`, `moderate` first and stop when `flagged` is
true, or upload with `files` and pass `id` on to `batches` or `vectorStores`.

---
name: vertex-ai
description: "How to use the google-vertex connector (Vertex AI through Google sign-in): which tool to call for Gemini text and JSON, token counts, embeddings, Gemini and Imagen images, speech, Veo video, partner models through chat completions, Claude, and the project's models, batch jobs, context caches and tuning jobs; how locations and files work; with a worked request and response for every tool. Use before calling Vertex AI through mesher with a Google account, or when chaining its results in a workflow."
---

# Vertex AI, signed in with Google

| You want | Call | Read from the answer |
|---|---|---|
| An answer to a prompt, or data in a fixed shape | `generateContent` (`prompt`, `jsonSchema`) | `text`, `json` |
| To ask about a PDF, image, audio or video | `generateContent` with `file` | `text` |
| Fresh facts with sources, Python run for you, your own functions | `generateContent` with `builtInTools` or `functions` | `grounding`, `content`, `functionCalls` |
| The cost of a prompt, or its tokens | `countTokens` (`showTokens: true` lists them) | `totalTokens`, `tokens` |
| Vectors for search or clustering | `embed` (`text`, `texts` or `file`) | `embeddings[].values` |
| A new image | `generateImage` (Gemini, or an `imagen-` model) | the image blocks; `images` |
| An image changed by a prompt | `generateImage` with `image` (Gemini) or `editImage` (Imagen) | the image blocks |
| A bigger image | `upscaleImage` | the image block |
| Speech | `speak` | the WAV audio block |
| A video | `generateVideo`, then `getVideo` until `done` | `videos`, the video blocks or links |
| Llama, DeepSeek, gpt-oss, Mistral, Grok (or Gemini) in the OpenAI shape | `chatCompletions` | `text`, `toolCalls` |
| Claude | `createClaudeMessage` | `text`, `json`, `toolUses` |
| Which models there are | `models` (`action: list`) | `models` |
| Many prompts at half the price, later | `batches` (`action: create`), then `get` | `batch.state`, the output in Cloud Storage |
| A long context reused across calls | `caches` (`action: create`), then `generateContent` with `extra.cachedContent` | `cache.name` |
| A Gemini model tuned on your examples | `tunings` (`action: create`, in a region) | `tuning.state`, `tuning.tunedModel` |

- **Sign-in.** The connector signs in with its own Google OAuth client, never
  mesher's login. An admin creates a *Web application* OAuth client in the
  Google Cloud console, adds mesher's redirect URI and stores the client id and
  secret; each user then signs in and grants the `cloud-platform` scope (no
  narrower scope covers batches, caches and token lists). The host adds the
  user's access token to each request. A user's Google account needs Vertex AI
  access in the project (such as the Vertex AI User role).
- **Project and location.** The `project` input is required. Every call goes to
  `projects/<project>/locations/<location>/…` on the location's host:
  `global` → `aiplatform.googleapis.com`, `us`/`eu` →
  `aiplatform.us.rep.googleapis.com` / `aiplatform.eu.rep.googleapis.com`, a
  region such as `us-central1` → `us-central1-aiplatform.googleapis.com`. The
  `location` input sets the default (`global`); every tool takes `location` for
  one call. Models and quotas differ by location: newer Gemini and Claude
  models are often only on `global`; tuning is never on `global`, so
  `tunings` needs a region. A `base_url` other than the default (Private
  Service Connect, a proxy) serves every location.
- **Models.** Bare ids are Google's (`gemini-3.8-flash`); any tool also takes
  `publishers/<publisher>/models/<id>`. Defaults: `default_model` (else
  `gemini-3.8-flash`), `image_model` (else `gemini-3.1-flash-image`),
  `claude_model` (else `claude-opus-5-5`); `embed` uses `gemini-embedding-2`,
  `speak` `gemini-3.8-flash-tts`, `generateVideo` `veo-3.1-generate-001`,
  `editImage` `imagen-3.0-capability-001`, `upscaleImage`
  `imagen-4.0-upscale-preview`.
- **Files.** `file`/`files` (and `image`, `mask`, `lastFrame`, `video`) take
  `uri` or `data`. Gemini reads a `gs://` URI, a public http(s) URL or a
  YouTube link; Imagen and Veo read only `gs://`. `data` is base64 (or a
  `data:` URL); the type comes from the bytes or the URI, else say
  `mimeType`. Vertex AI has no Files API: big files go in Cloud Storage.
- **Gemini text.** As in the API-key connector: `jsonSchema` (parsed in
  `json`), `builtInTools` (`google_search`, `google_maps`, `code_execution`,
  `url_context`), `functions` with `functionCalls` and `content` to send back,
  `thinkingLevel`, `includeThoughts`, sampling fields, `generationConfig` and
  `extra` for any other request field. `extra.cachedContent` names a cache from
  `caches`.
- **Imagen is retired.** Google retired the Imagen models in 2026 and some are
  discontinued: a project without access gets Google's error, quoted
  (`Vertex AI answered 404: …`). Prefer the Gemini image models for new work.
  With `storageUri` (a `gs://` prefix) Imagen stores the images and the answer
  carries `gs://` links instead of bytes.
- **Speech.** `speak` returns a WAV file as an audio block. Steer the style in
  the text ("Say cheerfully: …"); a dialogue names its speakers in the text and
  in `speakers` (two). TTS models take no temperature or system instruction.
- **Video.** `generateVideo` only starts the work and answers an `operation`.
  Call `getVideo` with it every 15–30 s until `done` is true (a video takes one
  to a few minutes). With `storageUri` the videos are `gs://` links; without,
  their bytes come back as resource blocks, which only short videos fit (the
  host caps an answer's size), so give `storageUri` for anything long.
- **Partner models.** `chatCompletions` speaks the OpenAI Chat Completions
  shape to `endpoints/openapi/chat/completions`; name the model
  `<publisher>/<model>` (`meta/llama-4-maverick-17b-128e-instruct-maas`,
  `deepseek-ai/deepseek-v3.2-maas`, `openai/gpt-oss-120b-maas`,
  `google/gemini-3.8-flash`). Enable a partner model in Model Garden first.
- **Claude.** `createClaudeMessage` sends the Messages API body to
  `publishers/anthropic/models/<model>:rawPredict`; the connector adds
  `anthropic_version: vertex-2023-10-16` and leaves `model` out of the body, as
  Vertex AI wants. Claude ids are bare: `claude-opus-5-5`, `claude-sonnet-5-5`,
  `claude-haiku-5-5`. `countTokens` with a Claude model counts through
  `count-tokens:rawPredict` (give `prompt` or `messages`).
- **Admin tools.** `models`, `batches`, `caches` and `tunings` take an `action`.
  Lists are compact and paged (`pageSize`, `pageToken` → `nextPageToken`); `get`
  and `create` answer the resource as Google gives it; `cancel`/`delete` answer
  `{name, action, done}`. A name is the id or the full `projects/…` name.
  Batches read a `gs://` JSONL file or a `bq://` table and write to a `gs://`
  prefix or a `bq://` dataset.
- A refused call comes back as a tool error quoting Google, such as `Vertex AI
  answered 403: Permission 'aiplatform.endpoints.predict' denied …` (the
  signed-in user lacks a role in the project) or `… 404: Publisher Model … was
  not found` (the model is not in that location, or not enabled). A 429 is a
  quota limit: wait, then retry once.

## Files on the command line

Every base64 input has a fixed path with `contentEncoding: base64`, so the CLI
reads it from a file with `-f <path>=<file>`: `file.data` (generateContent,
countTokens, embed, caches), `image.data` (generateImage, editImage,
upscaleImage, generateVideo), `mask.data` (editImage), `lastFrame.data` and
`video.data` (generateVideo). `-o <file>` saves the images, audio or video a
tool returns.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`google-vertex.tools` for `mesher google-vertex tools`.

### generateContent

```
google-vertex.tools generateContent -b '{"prompt":"Extract the parties.","file":{"uri":"gs://my-bucket/contract.pdf"},"jsonSchema":{"type":"object","properties":{"parties":{"type":"array","items":{"type":"string"}}},"required":["parties"]}}'
```

```json
{"model":"gemini-3.8-flash","finishReason":"STOP","text":"{\"parties\":[\"Acme Ltd\",\"Globex Inc\"]}","json":{"parties":["Acme Ltd","Globex Inc"]},"usage":{"promptTokens":1290,"outputTokens":14,"thoughtsTokens":52,"cachedTokens":0,"toolUsePromptTokens":0,"totalTokens":1356}}
```

On top of a context cache, in the cache's location:

```
google-vertex.tools generateContent -b '{"prompt":"What is the leave policy?","location":"us-central1","extra":{"cachedContent":"projects/my-project/locations/us-central1/cachedContents/4321"}}'
```

### countTokens

```
google-vertex.tools countTokens -b '{"prompt":"Count me.","showTokens":true}'
```

```json
{"model":"gemini-3.8-flash","totalTokens":3,"promptTokensDetails":[{"modality":"TEXT","tokenCount":3}],"tokens":[{"role":"user","tokens":["Count"," me","."],"tokenIds":["10587","682","235265"]}]}
```

For Claude:

```
google-vertex.tools countTokens -b '{"model":"claude-opus-5-5","messages":[{"role":"user","content":"Hello, Claude"}]}'
```

```json
{"model":"claude-opus-5-5","totalTokens":12}
```

### embed

```
google-vertex.tools embed -b '{"texts":["first document","second document"],"taskType":"retrieval_document","outputDimensionality":4}'
```

```json
{"model":"gemini-embedding-2","dimensions":4,"embeddings":[{"values":[0.0123,-0.0456,0.0789,0.0012]},{"values":[0.0311,0.0042,-0.0217,0.0655]}],"usage":{"promptTokenCount":6}}
```

Real vectors are longer (3072 by default); `outputDimensionality` cuts them.

### generateImage

```
mesher google-vertex tools generateImage -b '{"prompt":"A watercolour fox reading a map, warm light","aspectRatio":"16:9"}' -o fox.png
```

```json
{"model":"gemini-3.1-flash-image","images":[{"mimeType":"image/png","bytes":1482113}],"finishReason":"STOP","usage":{"promptTokens":12,"outputTokens":1290,"thoughtsTokens":0,"cachedTokens":0,"toolUsePromptTokens":0,"totalTokens":1302}}
```

With Imagen, stored in Cloud Storage:

```
google-vertex.tools generateImage -b '{"prompt":"A product shot of a red teapot","model":"imagen-4.0-generate-001","numberOfImages":2,"storageUri":"gs://my-bucket/images/"}'
```

```json
{"model":"imagen-4.0-generate-001","images":[{"mimeType":"image/png","uri":"gs://my-bucket/images/1733470000/sample_0.png"},{"mimeType":"image/png","uri":"gs://my-bucket/images/1733470000/sample_1.png"}]}
```

### editImage

```
mesher google-vertex tools editImage -b '{"prompt":"Put a red kite in the sky","editMode":"inpaint_insertion","maskMode":"background"}' -f image.data=./beach.png -o beach-kite.png
```

```json
{"model":"imagen-3.0-capability-001","images":[{"mimeType":"image/png","bytes":1823004}]}
```

With your own mask (white where to edit): `"mask":{"uri":"gs://my-bucket/room-mask.png"},"editMode":"inpaint_removal"`.

### upscaleImage

```
mesher google-vertex tools upscaleImage -b '{"image":{"uri":"gs://my-bucket/logo.png"},"factor":"x4"}' -o logo-4x.png
```

```json
{"model":"imagen-4.0-upscale-preview","images":[{"mimeType":"image/png","bytes":9123456}]}
```

### speak

```
mesher google-vertex tools speak -b '{"text":"Joe: How was the trip?\nJane: Long, but worth it.","speakers":[{"speaker":"Joe","voice":"Kore"},{"speaker":"Jane","voice":"Puck"}]}' -o dialogue.wav
```

```json
{"model":"gemini-3.8-flash-tts","mimeType":"audio/wav","bytes":230444,"seconds":4.8}
```

The audio follows as an audio block (`-o` saved it).

### generateVideo, then getVideo

```
google-vertex.tools generateVideo -b '{"prompt":"A drone shot over a misty pine forest at dawn","durationSeconds":8,"generateAudio":true,"storageUri":"gs://my-bucket/videos/"}'
```

```json
{"operation":"projects/my-project/locations/global/publishers/google/models/veo-3.1-generate-001/operations/2a5c3f9e-1b2d-4e5f-8a9b-0c1d2e3f4a5b","model":"veo-3.1-generate-001","done":false}
```

```
google-vertex.tools getVideo -b '{"operation":"projects/my-project/locations/global/publishers/google/models/veo-3.1-generate-001/operations/2a5c3f9e-1b2d-4e5f-8a9b-0c1d2e3f4a5b"}'
```

```json
{"operation":"projects/my-project/locations/global/publishers/google/models/veo-3.1-generate-001/operations/2a5c3f9e-1b2d-4e5f-8a9b-0c1d2e3f4a5b","done":true,"videos":[{"mimeType":"video/mp4","uri":"gs://my-bucket/videos/9876/sample_0.mp4"}]}
```

While Veo works, the answer is `{"operation":"…","done":false}`: call again
later. A failed video is a tool error quoting Google's reason.

### chatCompletions

```
google-vertex.tools chatCompletions -b '{"prompt":"Write a haiku about the sea.","model":"meta/llama-4-maverick-17b-128e-instruct-maas"}'
```

```json
{"model":"meta/llama-4-maverick-17b-128e-instruct-maas","id":"chatcmpl-1","finishReason":"stop","text":"Grey waves fold and break\nsalt wind carries gull voices\nthe tide keeps its time","usage":{"prompt_tokens":14,"completion_tokens":21,"total_tokens":35}}
```

### createClaudeMessage

```
google-vertex.tools createClaudeMessage -b '{"prompt":"Summarise: the meeting moved to Friday.","effort":"low","jsonSchema":{"type":"object","properties":{"summary":{"type":"string"}},"required":["summary"],"additionalProperties":false}}'
```

```json
{"model":"claude-opus-5-5","id":"msg_vrtx_01ABC","stopReason":"end_turn","text":"{\"summary\":\"The meeting is now on Friday.\"}","json":{"summary":"The meeting is now on Friday."},"usage":{"input_tokens":41,"output_tokens":14}}
```

When Claude calls your `tools`, `toolUses` lists them and `content` holds the
assistant turn: send it back in `messages`, then a user turn of `tool_result`
blocks.

### models

```
google-vertex.tools models -b '{"action":"list","publisher":"anthropic","pageSize":20}'
```

```json
{"models":[{"name":"publishers/anthropic/models/claude-opus-5-5","versionId":"001","launchStage":"GA"}],"nextPageToken":"CiAK"}
```

`{"action":"list","source":"tuned"}` lists the project's tuned models;
`{"action":"get","name":"gemini-3.8-flash"}` reads one.

### batches

```
google-vertex.tools batches -b '{"action":"create","location":"us-central1","model":"gemini-3.8-flash","input":"gs://my-bucket/batch/requests.jsonl","output":"gs://my-bucket/batch/out/"}'
```

```json
{"batch":{"name":"projects/123/locations/us-central1/batchPredictionJobs/1234567890","displayName":"batch-gemini-3.8-flash","model":"publishers/google/models/gemini-3.8-flash","state":"JOB_STATE_PENDING"}}
```

Each JSONL line is `{"request": <a generateContent body>}`. Poll with
`{"action":"get","name":"1234567890","location":"us-central1"}` until `state`
is `JOB_STATE_SUCCEEDED`; the results are under the output prefix.
`{"action":"cancel",…}` answers `{"name":"projects/…/batchPredictionJobs/1234567890","action":"cancel","done":true}`.

### caches

```
google-vertex.tools caches -b '{"action":"create","location":"us-central1","file":{"uri":"gs://my-bucket/handbook.pdf"},"systemInstruction":"Answer from the handbook.","ttl":"3600s"}'
```

```json
{"cache":{"name":"projects/123/locations/us-central1/cachedContents/4321","model":"projects/my-project/locations/us-central1/publishers/google/models/gemini-3.8-flash","createTime":"2026-12-06T09:00:00Z","expireTime":"2026-12-06T10:00:00Z","usageMetadata":{"totalTokenCount":48210}}}
```

A cache needs enough tokens to be worth it (Google sets a minimum). Use it with
`generateContent` (`extra.cachedContent`, same model and location); extend it
with `{"action":"update","name":"4321","ttl":"7200s"}`.

### tunings

```
google-vertex.tools tunings -b '{"action":"create","location":"us-central1","baseModel":"gemini-2.5-flash","trainingDataset":"gs://my-bucket/tune/train.jsonl","epochs":3}'
```

```json
{"tuning":{"name":"projects/123/locations/us-central1/tuningJobs/987654321","baseModel":"gemini-2.5-flash","state":"JOB_STATE_PENDING"}}
```

Poll with `{"action":"get","name":"987654321","location":"us-central1"}`; when
`state` is `JOB_STATE_SUCCEEDED`, `tunedModel` names the tuned model and the
endpoint it is deployed to (`models` with `source: tuned` lists it). On
`global` the tool refuses: tuning runs in a region.

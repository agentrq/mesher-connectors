---
name: vertex-gemini
description: "How to use the google-vertex-key connector: which tool to call, how to give files (gs:// URIs, https URLs, YouTube, base64), get JSON with jsonSchema, ground answers in Google Search, run code, call your own functions and continue after their calls, count tokens, and make or edit images with the Gemini image models, with worked request/response examples for generateContent, countTokens and generateImage. Use before calling a Gemini model on Vertex AI through mesher with an API key, or when chaining its results in a workflow."
---

# Gemini on Vertex AI, with an API key

| You want | Call | Read from the answer |
|---|---|---|
| An answer to a prompt | `generateContent` with `prompt` | `text` |
| Data in a fixed shape | `generateContent` with `jsonSchema` | `json` |
| A multi-turn conversation | `generateContent` with `contents` | `text` |
| To ask about a PDF, image, audio or video | `generateContent` with `file` (`uri` or `data`) | `text` |
| Fresh facts, with sources | `generateContent` with `builtInTools: ["google_search"]` | `text`, `grounding` |
| A calculation or data work done in Python | `generateContent` with `builtInTools: ["code_execution"]` | `text`, `content` |
| An answer about the pages a prompt links | `generateContent` with `builtInTools: ["url_context"]` | `text`, `urlContext` |
| The model to call your own functions | `generateContent` with `functions` | `functionCalls`, `content` |
| The cost of a prompt before sending it | `countTokens` | `totalTokens` |
| A new image | `generateImage` with `prompt` | the image blocks; `images` |
| An edited image | `generateImage` with `prompt` and `image` | the image blocks; `images` |

- **The key.** An express-mode key (from a Gmail account's Vertex AI express
  sign-up), or a Google Cloud API key bound to a service account. The host
  sends it as `x-goog-api-key`; requests go to the global endpoint
  `https://aiplatform.googleapis.com/v1/publishers/google/models/<model>`, with
  no project or region. Google documents API keys only for `generateContent`
  and `countTokens`, so embeddings, Veo, batches, context caches and tuning are
  not in this connector.
- **Models.** Leave `model` out: the connector uses the `default_model` input,
  else `gemini-3.8-flash` (text), and the `image_model` input, else
  `gemini-3.1-flash-image` (images). An express-mode key serves only the
  models express mode lists, such as `gemini-3.1-pro-preview`,
  `gemini-3-flash-preview`, `gemini-2.5-pro`, `gemini-2.5-flash`,
  `gemini-2.5-flash-lite`, and the image models `gemini-3.1-flash-image`,
  `gemini-3-pro-image` and `gemini-2.5-flash-image`. A model is a bare id or
  `publishers/google/models/<id>`.
- **Files.** `file` (one) and `files` (more) go before the prompt's text, or
  before the parts of the last user turn of `contents`. Give one of:
  - `uri`: a `gs://` object (public, or in the key's project), a public
    http(s) URL up to 15 MiB, or one YouTube video URL. The type comes from the
    extension (`.pdf`, `.png`, `.mp3`, `.mp4`...; a YouTube link is
    `video/mp4`); otherwise say `mimeType`.
  - `data`: the bytes as base64 or a `data:` URL. PNG, JPEG, GIF, WebP, PDF,
    WAV, MP3, FLAC and MP4 are recognised from the bytes; otherwise say
    `mimeType`.

  Vertex AI has no Files API: put big files in Cloud Storage and pass their
  `gs://` URI.
- **JSON.** `jsonSchema` is a JSON Schema. The parsed answer is in `json`, and
  `text` holds the same JSON as a string.
- **Google's tools.** `builtInTools` turns on `google_search` (sources and
  search queries in `grounding`), `google_maps`, `code_execution` (the code
  and its output are in `content`) and `url_context` (reads the URLs in the
  prompt; `urlContext` says which).
- **Your own functions.** Put `{name, description, parametersJsonSchema}` (or
  `parameters`) objects in `functions`; `toolConfig` forces or forbids calls.
  When the model calls them, `functionCalls` lists each `{name, args}` and
  `content` holds the model's whole turn. To continue, send `contents` with
  the earlier turns, then `content` as it came (a `{"role":"model",...}` turn;
  keep its `thoughtSignature`, the model needs it), then a user turn with one
  `{"functionResponse":{"name":"…","response":{…}}}` part per call.
- **Thinking.** `thinkingLevel` (`minimal` to `xhigh`) sets how much a
  Gemini 3 or later model thinks; `thinkingBudget` is the older models' token
  budget. `includeThoughts: true` returns a summary in `thoughts`; the tokens
  spent are `usage.thoughtsTokens`.
- **Sampling and the rest.** `temperature`, `topP`, `maxOutputTokens`,
  `stopSequences`, `seed`, `mediaResolution` and `safetySettings` are as the
  API names them. `generationConfig` adds any other generationConfig field
  (camelCase), and `extra` adds any other request field, such as `labels`.
- **Images.** `generateImage` asks an image model for text and images. The
  images come back as MCP image blocks after the structured answer, and
  `images` lists their type and size. Give `image` (and `images`) to edit or
  combine pictures. `aspectRatio` (`1:1`, `16:9`, `9:16`, `4:3`...),
  `imageSize` (`1K`, `2K`, `4K`) and `outputMimeType` shape the result;
  `imageConfig` adds the API's other imageConfig fields. An image the model
  makes inside `generateContent` comes back the same way, as a block listed in
  `media`.
- **Finish reasons.** `STOP` is done. `MAX_TOKENS` means cut short: raise
  `maxOutputTokens`. `SAFETY`, `RECITATION`, `PROHIBITED_CONTENT`,
  `IMAGE_SAFETY` or `NO_IMAGE` mean the model stopped or made no image. A
  prompt blocked before any answer has an empty `finishReason` and a
  `blockReason`.
- A refused call comes back as a tool error quoting Google, such as
  `Vertex AI answered 404: Publisher Model … was not found` (a model the key
  cannot use). `Vertex AI answered 401: API keys are not supported by this
  API…` means Vertex AI did not accept the key: it is not a Vertex AI key (a
  Gemini Developer API key from AI Studio is not one), it was deleted, or its
  service account lacks access. A 429 is a quota limit: wait, then retry once.

## Files on the command line

Every base64 input has a fixed path with `contentEncoding: base64`, so the CLI
reads it from a file with `-f <path>=<file>`: `file.data` for
`generateContent` and `countTokens`, `image.data` for `generateImage`.
`-o <file>` saves what a tool returns as bytes, such as the image of
`generateImage`.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`google-vertex-key.tools` for `mesher google-vertex-key tools`.

### generateContent: text

```
google-vertex-key.tools generateContent -b '{"prompt":"Write a haiku about the borrow checker.","thinkingLevel":"low"}'
```

```json
{"model":"gemini-3.8-flash","modelVersion":"gemini-3.8-flash","responseId":"mDNnaZ2iBf2v0-kPm9ekeA","finishReason":"STOP","text":"Two owners? Never.\nOne mutable, or many\nreaders: peace, then speed.","usage":{"promptTokens":9,"outputTokens":21,"thoughtsTokens":34,"cachedTokens":0,"toolUsePromptTokens":0,"totalTokens":64}}
```

### generateContent: JSON from a PDF in Cloud Storage

```
google-vertex-key.tools generateContent -b '{"prompt":"Extract the parties.","file":{"uri":"gs://my-bucket/contract.pdf"},"jsonSchema":{"type":"object","properties":{"parties":{"type":"array","items":{"type":"string"}}},"required":["parties"]}}'
```

```json
{"model":"gemini-3.8-flash","finishReason":"STOP","text":"{\"parties\":[\"Acme Ltd\",\"Globex Inc\"]}","json":{"parties":["Acme Ltd","Globex Inc"]},"usage":{"promptTokens":1290,"outputTokens":14,"thoughtsTokens":52,"cachedTokens":0,"toolUsePromptTokens":0,"totalTokens":1356}}
```

A local file instead: `mesher google-vertex-key tools generateContent -b '{"prompt":"Extract the parties."}' -f file.data=./contract.pdf`.

### generateContent: a YouTube video

```
google-vertex-key.tools generateContent -b '{"prompt":"List the chapters with timestamps.","file":{"uri":"https://www.youtube.com/watch?v=9hE5-98ZeCg"},"mediaResolution":"low"}'
```

### generateContent: grounded in Google Search

```
google-vertex-key.tools generateContent -b '{"prompt":"Who won the 2026 Tour de France?","builtInTools":["google_search"]}'
```

```json
{"model":"gemini-3.8-flash","finishReason":"STOP","text":"…","grounding":{"webSearchQueries":["2026 Tour de France winner"],"groundingChunks":[{"web":{"uri":"https://vertexaisearch.cloud.google.com/grounding-api-redirect/…","title":"letour.fr"}}],"groundingSupports":[{"segment":{"startIndex":0,"endIndex":52},"groundingChunkIndices":[0]}]},"usage":{"promptTokens":12,"outputTokens":40,"thoughtsTokens":0,"cachedTokens":0,"toolUsePromptTokens":80,"totalTokens":132}}
```

### generateContent: your own function, then its result

```
google-vertex-key.tools generateContent -b '{"prompt":"What should I wear in Paris today?","functions":[{"name":"get_weather","description":"Weather for a city","parametersJsonSchema":{"type":"object","properties":{"city":{"type":"string"}},"required":["city"]}}]}'
```

```json
{"model":"gemini-3.8-flash","finishReason":"STOP","text":"","functionCalls":[{"name":"get_weather","args":{"city":"Paris"}}],"usage":{"promptTokens":61,"outputTokens":7,"thoughtsTokens":0,"cachedTokens":0,"toolUsePromptTokens":0,"totalTokens":68},"content":{"role":"model","parts":[{"functionCall":{"name":"get_weather","args":{"city":"Paris"}},"thoughtSignature":"CiQB0e2Kb..."}]}}
```

Run the function, then send the turns back with its result:

```
google-vertex-key.tools generateContent -b '{"functions":[…the same…],"contents":[{"role":"user","parts":[{"text":"What should I wear in Paris today?"}]},{"role":"model","parts":[{"functionCall":{"name":"get_weather","args":{"city":"Paris"}},"thoughtSignature":"CiQB0e2Kb..."}]},{"role":"user","parts":[{"functionResponse":{"name":"get_weather","response":{"tempC":9,"sky":"rain"}}}]}]}'
```

```json
{"model":"gemini-3.8-flash","finishReason":"STOP","text":"It is 9 °C and raining: a warm coat and an umbrella.","usage":{"promptTokens":104,"outputTokens":15,"thoughtsTokens":0,"cachedTokens":0,"toolUsePromptTokens":0,"totalTokens":119}}
```

### countTokens

```
google-vertex-key.tools countTokens -b '{"prompt":"How long is this prompt?","systemInstruction":"Be brief."}'
```

```json
{"model":"gemini-3.8-flash","totalTokens":9,"promptTokensDetails":[{"modality":"TEXT","tokenCount":9}]}
```

### generateImage: a new image

```
mesher google-vertex-key tools generateImage -b '{"prompt":"A watercolour fox reading a map, warm light","aspectRatio":"16:9"}' -o fox.png
```

```json
{"model":"gemini-3.1-flash-image","images":[{"mimeType":"image/png","bytes":1482113}],"finishReason":"STOP","usage":{"promptTokens":12,"outputTokens":1290,"thoughtsTokens":0,"cachedTokens":0,"toolUsePromptTokens":0,"totalTokens":1302}}
```

The image follows as an image block (`-o` saved it to `fox.png`).

### generateImage: edit a local image

```
mesher google-vertex-key tools generateImage -b '{"prompt":"Make the sky a sunset","model":"gemini-3-pro-image","imageSize":"2K"}' -f image.data=./beach.png -o beach-sunset.png
```

```json
{"model":"gemini-3-pro-image","images":[{"mimeType":"image/png","bytes":3920114}],"text":"Here is the beach at sunset.","finishReason":"STOP","usage":{"promptTokens":1302,"outputTokens":1290,"thoughtsTokens":180,"cachedTokens":0,"toolUsePromptTokens":0,"totalTokens":2772}}
```

---
name: jev-questions
description: "How to use the typesafe-jev connector: which tool answers which kind of decision (yes/no, pick one, score on a rubric, where in a picture, several at once), how to send pictures and phrase questions and thresholds, and worked request/response examples for check, classify, score, locate, ask and listModels. Use before asking Jev about text, JSON or images, or when branching a workflow on its answers."
---

# Asking Jev typed questions

Jev reads a **state** (text, any JSON: a ticket, a record, a chat, and
pictures) and
answers **typed questions** about it with numbers, not prose. Use it to
route, filter, triage and gate: decisions a workflow branches on.

| You want | Tool | You get |
| --- | --- | --- |
| Is it true? | `check` | `probability` 0..1 |
| Which one? | `classify` | `choice`, `confidence`, every option's `probability` |
| How much? | `score` | `score` 0..levels-1 (fractional), `legend` |
| Where is it in this picture? | `locate` | `box` edges 0..1, `confidence`, `present` 0..1 |
| Several of these at once | `ask` | each answer under your question name |
| Which models? | `listModels` | `models[]` |

## Guidance

- Decide with thresholds: act when `probability > 0.8`; ask a human
  between 0.3 and 0.8.
- Phrase `question` / `instructions` as a question; describe options in
  `classify` when their names are not self-explanatory.
- Give `whenTrue` and `whenFalse` (both or neither) when "yes" needs a
  definition.
- `score` levels go lowest first, at most 10; `classify` takes up to 255
  options; `ask` takes any number of questions about one state in one call,
  which is cheaper than one call per question.
- Jev is weak at counting and arithmetic: use another model for those.
- A request may hold 64k tokens, a question 32k; `"longContext": true`
  raises both to 262k (same price per token, slower).
- `question`, `instructions`, option meanings, levels and `whenTrue` /
  `whenFalse` take text or JSON structure (a definition with examples, a
  taxonomy subtree, a record).
- No `model`: the connector's `default_model` input, else `jev-latest`.

## Pictures

The API takes pictures as bytes only, never as links: download one first
(with another tool) if you only have its URL.

- **One picture:** put it in `image` as base64 PNG or JPEG (a `data:` URL
  works too) and write `{{image}}` wherever it belongs: the whole `state`,
  a field in it, inside a question, or as an option's meaning. On the CLI,
  `-f image=<file>` reads the file for you:

  ```
  mesher typesafe-jev tools check -b '{"state":"{{image}}","question":"Is there a dog?"}' -f image=dog.jpg
  ```

- **More pictures:** put them in `images`, each under a reference you
  choose, such as a UUID, and write each reference where it belongs. `image`
  and `images` combine; `images` cannot also hold `{{image}}`.

Every picture must be referenced; each use adds it again to what the model
reads, so put a picture several questions use in the state once. Object
keys are not replaced. Limits: 280 to 1568 px a side, 16 MiB a file,
32 MiB a request (base64 included). Rotate pixels upright (EXIF
orientation is ignored). Pictures are a preview feature of the API:
answers and limits may change. The connector sends the
`TypeSafe-Danger-Zone-Images` header for you.

## check

```json
{"state": "I was charged twice this month, please refund one.",
 "question": "Is this message about billing?"}
```

```json
{"probability": 0.98, "model": "jev-1.14.0",
 "usage": {"inputTokens": 31, "outputTokens": 1}}
```

With a definition of yes and no:

```json
{"state": {"subject": "Invoice 2291", "body": "Please send a copy."},
 "question": "Does the customer want money back?",
 "whenTrue": "Asks for a refund, credit or chargeback",
 "whenFalse": "Anything else, including invoice copies"}
```

About a picture (base64 shortened here):

```json
{"state": {"door": "{{image}}"},
 "question": "Is there a person at `door`?",
 "image": "iVBORw0KGgoAAAANSUhEUgAAARgAAAEYCAAAAACi5bZQ…"}
```

```json
{"probability": 0.94, "model": "jev-1.14.0",
 "usage": {"inputTokens": 412, "outputTokens": 1}}
```

## classify

Options as names, or names mapped to what each means:

```json
{"state": "Where is my order?! Third time asking.",
 "options": ["billing", "shipping", "returns", "other"],
 "instructions": "Which team should handle this?"}
```

```json
{"choice": "shipping", "confidence": 0.91,
 "probabilities": {"billing": 0.02, "shipping": 0.93, "returns": 0.03, "other": 0.02},
 "model": "jev-1.14.0", "usage": {"inputTokens": 44, "outputTokens": 1}}
```

## score

```json
{"state": "Production is down for all EU customers.",
 "levels": ["Can wait", "This week", "Today", "Right now"],
 "instructions": "How urgent is this?"}
```

```json
{"score": 2.9, "confidence": 0.88,
 "probabilities": {"0": 0.0, "1": 0.01, "2": 0.08, "3": 0.91},
 "legend": {"0": "Can wait", "1": "This week", "2": "Today", "3": "Right now"},
 "model": "jev-1.14.0", "usage": {"inputTokens": 40, "outputTokens": 1}}
```

## locate

Finds one target in one picture. The box edges are fractions of the
picture's height (`top`, `bottom`) and width (`left`, `right`) from its
top-left corner: multiply by the pixel size to crop or draw. A box always
comes back, even when the target is absent, so the tool also asks whether
it is there: ignore the box when `present` is low. Describe the target so
only one thing fits ("the mug nearest the sink"); crop large pictures
before looking for small things. Needs Jev 1.14 or later (`jev-latest`).

```json
{"image": "iVBORw0KGgoAAAANSUhEUgAAARgAAAEYCAAAAACi5bZQ…",
 "target": "the coffee mug"}
```

CLI: `mesher typesafe-jev tools locate -b '{"target":"the coffee mug"}' -f image=kitchen.jpg`.

```json
{"box": {"top": 0.25, "bottom": 0.82, "left": 0.44, "right": 0.84},
 "confidence": 0.92, "present": 0.97, "model": "jev-1.14.0",
 "usage": {"inputTokens": 290, "outputTokens": 2}}
```

The target can be a picture too: `"target": "the person who matches
f1-badge"` with `"images": {"f1-badge": "<base64>"}`. `confidence` is
null when the model gives none.

## ask

Each question has a `type` (`noul` for yes/no, `choice`, `score`, `box`),
optional `instructions` and `criteria`: for `noul` `{"true": …, "false": …}`
(optional), for `choice` option name → meaning (1-255), for `score` the
levels, lowest first (1-10), for `box` none (it needs a picture in
`image` or `images`). `image`, `images` and `longContext` work as in the
other tools.

```json
{"state": "I was charged twice this month. Fix it today or I cancel.",
 "questions": {
   "billing": {"type": "noul", "instructions": "Is this about billing?"},
   "tone": {"type": "choice", "instructions": "Tone?",
            "criteria": {"angry": "Upset or hostile", "calm": "Neutral"}},
   "urgency": {"type": "score", "instructions": "How urgent?",
               "criteria": ["Can wait", "This week", "Today"]}}}
```

```json
{"answers": {
   "billing": {"type": "noul", "noul": 0.99},
   "tone": {"type": "choice", "choice": "angry", "confidence": 0.86,
            "probabilities": {"angry": 0.93, "calm": 0.07}},
   "urgency": {"type": "score", "score": 1.9, "confidence": 0.8,
               "legend": {"0": "Can wait", "1": "This week", "2": "Today"},
               "probabilities": {"0": 0.02, "1": 0.06, "2": 0.92}}},
 "model": "jev-1.14.0", "usage": {"inputTokens": 96, "outputTokens": 3}}
```

Pictures and boxes mixed with other questions:

```json
{"state": {"photo": "{{image}}"},
 "image": "iVBORw0KGgoAAAANSUhEUgAAARgAAAEYCAAAAACi5bZQ…",
 "questions": {
   "mug_visible": {"type": "noul", "instructions": "Is there a coffee mug in `photo`?"},
   "mug": {"type": "box", "instructions": "the coffee mug in `photo`"}}}
```

```json
{"answers": {
   "mug_visible": {"type": "noul", "noul": 0.97},
   "mug": {"type": "box", "box": {"top": 0.25, "bottom": 0.82, "left": 0.44, "right": 0.84},
           "confidence": 0.92}},
 "model": "jev-1.14.0", "usage": {"inputTokens": 290, "outputTokens": 2}}
```

## listModels

```json
{}
```

```json
{"models": [{"name": "jev-latest", "description": "The newest Jev", "releaseDate": "2026-10-14"}]}
```

## In a workflow

Triage an inbox: `ask` with `billing` (noul), `team` (choice) and
`urgency` (score) per message, then route on `answers.team.choice` and
page someone when `answers.urgency.score >= 2.5`. Check a camera frame:
`locate` the parcel, and crop to `box` only when `present > 0.8`. Errors come back as tool
errors that quote the API, such as `TypeSafe answered 422: ["body","state"] Field required`.

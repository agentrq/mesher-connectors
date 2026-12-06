---
name: jev-questions
description: "How to use the typesafe-jev connector: which tool answers which kind of decision (yes/no, pick one, score on a rubric, several at once), how to phrase questions and thresholds, and worked request/response examples for check, classify, score, ask and listModels. Use before asking Jev about text or JSON, or when branching a workflow on its answers."
---

# Asking Jev typed questions

Jev reads a **state** (text, or any JSON: a ticket, a record, a chat) and
answers **typed questions** about it with numbers, not prose. Use it to
route, filter, triage and gate: decisions a workflow branches on.

| You want | Tool | You get |
| --- | --- | --- |
| Is it true? | `check` | `probability` 0..1 |
| Which one? | `classify` | `choice`, `confidence`, every option's `probability` |
| How much? | `score` | `score` 0..levels-1 (fractional), `legend` |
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
- A request may hold 64k tokens, a question 32k.
- No `model`: the connector's `default_model` input, else `jev-latest`.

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

## ask

Each question has a `type` (`noul` for yes/no, `choice`, `score`), optional
`instructions` and `criteria`: for `noul` `{"true": …, "false": …}`
(optional), for `choice` option name → meaning (1-255), for `score` the
levels, lowest first (1-10).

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
page someone when `answers.urgency.score >= 2.5`. Errors come back as tool
errors that quote the API, such as `TypeSafe answered 422: ["body","state"] Field required`.

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The files a hooks repository publishes, and whether they are those files.
 *
 * A hook is a WASI command a host runs for every webhook delivery
 * (agentrq/mesher-hooks). A repository with the `mesher-hook` topic lists its
 * hooks in a `mesher-hooks.json` at its root, each by its `hook.json`: what the
 * hook prints for `<name> manifest`, with `icon` naming the icon file next to
 * it instead of a `data:` URI, plus the `group` and `category` the catalog
 * files it under and, optionally, the `setup` steps that show how to point the
 * vendor at the hook. The hook rules below are mesher's
 * (`crates/domain/src/hook/manifest.rs`, `HookManifest::check`), word for
 * word, so a hook listed here is one a host accepts; the index rules are
 * `crates/hook-file` of agentrq/mesher-hooks. When those change, this changes
 * with them.
 */

import { parseClassification, parseFilePath } from './catalog-rules.mjs'

/** The file at a repository's root that lists its hooks. */
export const HOOK_INDEX_FILE = 'mesher-hooks.json'

/** The file each hook is described by. */
export const HOOK_FILE = 'hook.json'

/** The only index version there is. */
export const HOOK_INDEX_VERSION = 1

/** The most hooks one repository lists. */
export const HOOK_INDEX_MAX = 1000

/** The keys an index holds. */
export const HOOK_INDEX_KEYS = new Set(['manifestVersion', 'hooks'])

/** The keys a `hook.json` holds. */
export const HOOK_KEYS = new Set(['abiVersion', 'name', 'version', 'description', 'group', 'category', 'icon', 'inputs', 'events', 'setup'])

/** The keys of one input, and of one event. */
export const HOOK_INPUT_KEYS = new Set(['name', 'label', 'placeholder', 'type', 'items', 'secret', 'fromProvider', 'required'])
export const HOOK_EVENT_KEYS = new Set(['name', 'description'])

/** mesher's `HookManifest` limits. */
export const ABI_VERSION = 1
export const MAX_INPUTS = 32
export const MAX_EVENTS = 64
export const MAX_TEXT = 512

/** mesher's `MAX_HOOK_FILE`: the most bytes of a `hook.json` a host reads. */
export const HOOK_FILE_MAX_BYTES = 256 * 1024

/** mesher's `MAX_ICON`: the most bytes of the `data:` URI a hook prints as its icon. */
export const HOOK_ICON_URI_MAX = 16 * 1024

/** The `data:` URI prefix a hook's icon has, by MIME type. */
const ICON_URI_PREFIX = { 'image/svg+xml': 'data:image/svg+xml;base64,', 'image/png': 'data:image/png;base64,' }

/** The keys of `setup`, and of one of its steps. */
export const HOOK_SETUP_KEYS = new Set(['vendor', 'docs', 'steps', 'sendsUnticked'])
export const HOOK_STEP_KEYS = new Set(['text', 'copy', 'events', 'input', 'template', 'language'])

/** The keys of a box in a step's `events` that says which of the hook's events it sends. */
export const HOOK_BOX_KEYS = new Set(['name', 'sends'])

/** `crates/hook-file/src/setup.rs` limits of agentrq/mesher-hooks. */
export const MAX_VENDOR = 64
export const MAX_STEPS = 12
export const MAX_TEMPLATE = 4096

const HOOK_NAME_RE = /^[a-z][a-z0-9-]{0,63}$/
const INPUT_NAME_RE = /^[a-zA-Z][a-zA-Z0-9_]{0,63}$/
const EVENT_NAME_RE = /^[a-z][a-z0-9._-]{0,63}$/
const INPUT_TYPES = new Set(['string', 'number', 'boolean', 'array'])
const ICON_FILE_RE = /^[A-Za-z0-9_-][A-Za-z0-9_.-]*\.(svg|png)$/
/** What mesher installs a release tag `<name>-v<version>` from: `crates/infrastructure/src/github_catalog/hooks.rs`. */
const TAG_VERSION_RE = /^[A-Za-z0-9.+_-]+$/

const fail = (reason) => ({ ok: false, reason })
const isPlainObject = (value) => typeof value === 'object' && value !== null && !Array.isArray(value)
const bytes = (text) => Buffer.byteLength(text, 'utf8')
const unknownKeys = (object, keys) => Object.keys(object).filter((key) => !keys.has(key))

/** Parses JSON that must be an object, or says why it is not one. */
function object(source, path) {
  if (source === null || source === undefined) return fail(`No ${path} in this repository.`)
  let doc
  try {
    doc = JSON.parse(source)
  } catch (error) {
    return fail(`${path} is not valid JSON: ${error.message}`)
  }
  return isPlainObject(doc) ? { ok: true, doc } : fail(`${path} must be a JSON object.`)
}

/**
 * Reads a repository's `mesher-hooks.json`: `{ ok, hooks: [path, …] }`, the
 * `hook.json` paths it lists, or why it lists none.
 */
export function parseHookIndex(source) {
  const read = object(source, HOOK_INDEX_FILE)
  if (!read.ok) return read
  const { doc } = read
  const bad = (why) => fail(`${HOOK_INDEX_FILE}: ${why}`)
  const unknown = unknownKeys(doc, HOOK_INDEX_KEYS)
  if (unknown.length > 0) return bad(`holds only "manifestVersion" and "hooks", not ${unknown.map((key) => `"${key}"`).join(', ')}.`)
  if (doc.manifestVersion !== HOOK_INDEX_VERSION) return bad(`"manifestVersion" must be ${HOOK_INDEX_VERSION}.`)
  if (!Array.isArray(doc.hooks) || doc.hooks.length === 0) return bad('"hooks" lists each hook as { "manifest": "hooks/<name>/hook.json" }, at least one.')
  if (doc.hooks.length > HOOK_INDEX_MAX) return bad(`lists ${doc.hooks.length} hooks, at most ${HOOK_INDEX_MAX} are allowed.`)
  const paths = []
  for (const entry of doc.hooks) {
    if (!isPlainObject(entry) || Object.keys(entry).length !== 1) return bad('each hook is { "manifest": "<path>/hook.json" } and nothing else.')
    const parsed = parseFilePath(entry.manifest)
    if (!parsed.ok) return bad(parsed.reason)
    if (!parsed.path.endsWith(`/${HOOK_FILE}`)) return bad(`"${parsed.path}" is not a ${HOOK_FILE}.`)
    if (paths.length > 0 && paths.at(-1) >= parsed.path) return bad(`"${parsed.path}" is listed twice or out of path order.`)
    paths.push(parsed.path)
  }
  return { ok: true, hooks: paths }
}

/** mesher's `HookInput::check`: null, or why `input` is refused. */
function inputProblem(input) {
  if (!isPlainObject(input)) return 'each input must be an object.'
  const unknown = unknownKeys(input, HOOK_INPUT_KEYS)
  if (unknown.length > 0) return `an input holds no ${unknown.map((key) => `"${key}"`).join(', ')}.`
  const { name } = input
  if (typeof name !== 'string' || !INPUT_NAME_RE.test(name)) {
    return `input name ${JSON.stringify(name ?? null)} must be letters, digits and _, starting with a letter, at most 64`
  }
  for (const key of ['label', 'placeholder']) {
    if (input[key] !== undefined && typeof input[key] !== 'string') return `input ${JSON.stringify(name)}: ${key} must be a string`
    if (bytes(input[key] ?? '') > MAX_TEXT) return `input ${JSON.stringify(name)}: ${key} is over ${MAX_TEXT} bytes`
  }
  if (!INPUT_TYPES.has(input.type)) return `input ${JSON.stringify(name)}: type is string, number, boolean or array`
  for (const key of ['secret', 'fromProvider', 'required']) {
    if (input[key] !== undefined && typeof input[key] !== 'boolean') return `input ${JSON.stringify(name)}: ${key} is true or false`
  }
  if (input.secret && input.type !== 'string') return `input ${JSON.stringify(name)}: only a string can be secret`
  if (input.fromProvider && !input.secret) return `input ${JSON.stringify(name)}: only a secret comes from the provider`
  if (input.type === 'array') {
    return input.items === 'string' || input.items === 'number' ? null : `input ${JSON.stringify(name)}: an array's items must be string or number`
  }
  return input.items === undefined ? null : `input ${JSON.stringify(name)}: items is for an array`
}

/** mesher's `HookManifest::check` on what the hook prints: null, or why it is refused. */
export function hookProblem(doc) {
  if (doc.abiVersion !== ABI_VERSION) return `abiVersion ${JSON.stringify(doc.abiVersion ?? null)} is not supported; want ${ABI_VERSION}`
  if (typeof doc.name !== 'string' || !HOOK_NAME_RE.test(doc.name)) {
    return `name ${JSON.stringify(doc.name ?? null)} must be lowercase letters, digits and -, starting with a letter, at most 64`
  }
  if (typeof doc.version !== 'string' || doc.version.length === 0 || bytes(doc.version) > 32) return 'version must be 1 to 32 characters'
  if (doc.description !== undefined && typeof doc.description !== 'string') return 'description must be a string'
  if (bytes(doc.description ?? '') > MAX_TEXT) return `description is over ${MAX_TEXT} bytes`
  const inputs = doc.inputs ?? []
  const events = doc.events ?? []
  if (!Array.isArray(inputs)) return 'inputs must be an array'
  if (!Array.isArray(events)) return 'events must be an array'
  if (inputs.length > MAX_INPUTS) return `more than ${MAX_INPUTS} inputs`
  if (events.length === 0 || events.length > MAX_EVENTS) return `must declare 1 to ${MAX_EVENTS} events`
  const seen = new Set()
  for (const input of inputs) {
    const problem = inputProblem(input)
    if (problem) return problem
    if (seen.has(input.name)) return `input ${JSON.stringify(input.name)} is declared twice`
    seen.add(input.name)
  }
  if (!inputs.some((input) => input.secret && input.required)) return 'must declare a required secret input, which the hook checks'
  seen.clear()
  for (const event of events) {
    if (!isPlainObject(event)) return 'each event must be an object'
    const unknown = unknownKeys(event, HOOK_EVENT_KEYS)
    if (unknown.length > 0) return `an event holds no ${unknown.map((key) => `"${key}"`).join(', ')}`
    if (typeof event.name !== 'string' || !EVENT_NAME_RE.test(event.name)) {
      return `event name ${JSON.stringify(event.name ?? null)} must be lowercase letters, digits, '.', '_' and '-', starting with a letter, at most 64`
    }
    if (seen.has(event.name)) return `event ${JSON.stringify(event.name)} is declared twice`
    seen.add(event.name)
    if (event.description !== undefined && typeof event.description !== 'string') return `event ${JSON.stringify(event.name)}: description must be a string`
    if (bytes(event.description ?? '') > MAX_TEXT) return `event ${JSON.stringify(event.name)}: description is over ${MAX_TEXT} bytes`
  }
  return null
}

const text = (value) => (typeof value === 'string' ? value : '')
const sized = (value, max) => typeof value === 'string' && value.length > 0 && bytes(value) <= max
// mesher-hooks names the first unknown key in key order (a serde_json Map).
const firstUnknown = (object, keys) => {
  const [key] = unknownKeys(object, keys).sort()
  return key === undefined ? null : `holds no ${JSON.stringify(key)}`
}

/**
 * Each `{{input.<name>}}` in `value`, which a host fills in: null, or why
 * it may not (not an input the hook declares, or a secret one).
 */
function fillsProblem(value, inputs) {
  const open = '{{input.'
  for (let at = value.indexOf(open); at !== -1; at = value.indexOf(open, at + open.length)) {
    const end = value.indexOf('}}', at + open.length)
    if (end === -1) return 'opens {{input. and never closes it'
    const name = value.slice(at + open.length, end)
    const input = inputs.find((candidate) => candidate.name === name)
    if (!input) return `fills in {{input.${name}}}, not an input the hook declares`
    if (input.secret) return `fills in {{input.${name}}}, a secret, which no step shows`
  }
  return null
}

/**
 * The names in `list`: 1 to MAX_EVENTS of the hook's `events`, each once.
 * `{ names }`, or `{ problem }`.
 */
function hookEvents(list, events) {
  const items = Array.isArray(list) ? list : []
  if (items.length === 0 || items.length > MAX_EVENTS) return { problem: `lists 1 to ${MAX_EVENTS} of the hook's events` }
  const names = []
  for (const name of items) {
    if (typeof name !== 'string' || !events.includes(name)) return { problem: `names ${JSON.stringify(name)}, not one of the hook's events` }
    if (names.includes(name)) return { problem: `names ${JSON.stringify(name)} twice` }
    names.push(name)
  }
  return { names }
}

/**
 * One step of `setup`: null, or why it is refused. Adds to `sent` each
 * event its boxes send, with the first box that sends it.
 */
function stepProblem(step, inputs, events, sent) {
  if (!isPlainObject(step)) return 'must be an object'
  const unknown = firstUnknown(step, HOOK_STEP_KEYS)
  if (unknown) return unknown
  const said = text(step.text)
  if (!/\P{White_Space}/u.test(said) || bytes(said) > MAX_TEXT) return `"text" is 1 to ${MAX_TEXT} bytes`
  if (/[<[]/.test(said)) return '"text" is markdown with bold and code only: no "<" or "["'
  if (step.copy !== undefined && !sized(step.copy, MAX_TEXT)) return `"copy" is 1 to ${MAX_TEXT} bytes`
  for (const key of ['copy', 'template']) {
    const problem = typeof step[key] === 'string' ? fillsProblem(step[key], inputs) : null
    if (problem) return `${JSON.stringify(key)} ${problem}`
  }
  if (step.events !== undefined) {
    const boxes = Array.isArray(step.events) ? step.events : []
    const wrong = `"events" lists 1 to ${MAX_EVENTS} of the vendor's event names, each a name or {"name", "sends"}`
    if (boxes.length === 0 || boxes.length > MAX_EVENTS) return wrong
    const named = []
    for (const box of boxes) {
      const mapped = isPlainObject(box)
      if (mapped) {
        const unknown = firstUnknown(box, HOOK_BOX_KEYS)
        if (unknown) return `a box ${unknown}`
      }
      const name = mapped ? box.name : box
      if (!sized(name, MAX_TEXT)) return wrong
      if (named.includes(name)) return `"events" names the box ${JSON.stringify(name)} twice`
      named.push(name)
      if (!mapped) continue
      const { names, problem } = hookEvents(box.sends, events)
      if (problem) return `the box ${JSON.stringify(name)}: "sends" ${problem}`
      for (const event of names) if (!sent.has(event)) sent.set(event, name)
    }
  }
  if (step.input !== undefined && !inputs.some((input) => input.name === text(step.input))) {
    return `"input" ${JSON.stringify(text(step.input))} is not an input the hook declares`
  }
  if (step.template === undefined && step.language === undefined) return null
  if (step.template === undefined || step.language === undefined) return '"template" and "language" go together'
  if (!sized(step.template, MAX_TEMPLATE)) return `"template" is 1 to ${MAX_TEMPLATE} bytes`
  if (!/^[a-z]+$/.test(text(step.language))) return '"language" names the template\'s language, such as "json"'
  return null
}

/**
 * agentrq/mesher-hooks' `setup::check` (`crates/hook-file/src/setup.rs`):
 * null, or why `setup` is refused, given the hook's inputs (`{ name, secret }`)
 * and the names of its events.
 *
 * A box in a step's `events` is the vendor's name, or `{ name, sends }`: the
 * hook's events ticking it makes the vendor send. `sendsUnticked` names the
 * hook's events no box sends: the vendor sends them from another of its
 * settings (an alert rule, another kind of webhook), not with nothing set
 * up. Once either says
 * anything, every event of the hook is sent by a box or named there, and
 * none is both.
 */
export function setupProblem(setup, inputs, events) {
  if (!isPlainObject(setup)) return 'must be an object'
  const unknown = firstUnknown(setup, HOOK_SETUP_KEYS)
  if (unknown) return unknown
  if (!sized(setup.vendor, MAX_VENDOR)) return `"vendor" is 1 to ${MAX_VENDOR} bytes`
  const docs = text(setup.docs)
  if (!docs.startsWith('https://') || bytes(docs) > MAX_TEXT || /\p{White_Space}/u.test(docs)) {
    return '"docs" is the https URL of the vendor\'s documentation'
  }
  const steps = Array.isArray(setup.steps) ? setup.steps : []
  if (steps.length === 0 || steps.length > MAX_STEPS) return `"steps" lists 1 to ${MAX_STEPS} steps`
  const sent = new Map()
  for (const [i, step] of steps.entries()) {
    const problem = stepProblem(step, inputs, events, sent)
    if (problem) return `step ${i + 1}: ${problem}`
  }
  let unticked = []
  if (setup.sendsUnticked !== undefined) {
    const { names, problem } = hookEvents(setup.sendsUnticked, events)
    if (problem) return `"sendsUnticked" ${problem}`
    unticked = names
  }
  const both = unticked.find((event) => sent.has(event))
  if (both) return `"sendsUnticked" names ${JSON.stringify(both)}, which the box ${JSON.stringify(sent.get(both))} sends`
  if (sent.size === 0 && unticked.length === 0) return null
  const missing = events.find((event) => !sent.has(event) && !unticked.includes(event))
  if (missing) {
    return `no box sends the event ${JSON.stringify(missing)}: name it in a box's "sends", or in "sendsUnticked" if the vendor sends it with none ticked`
  }
  return null
}

/**
 * Reads one `hook.json` at `path`: `{ ok, hook, warnings }`, what the
 * catalog row shows of it and where its icon is, or why it is not listed.
 */
export function parseHookFile(source, { path = HOOK_FILE } = {}) {
  if (typeof source === 'string' && bytes(source) > HOOK_FILE_MAX_BYTES) {
    return fail(`${path} has ${bytes(source)} bytes, and a host reads at most ${HOOK_FILE_MAX_BYTES}.`)
  }
  const read = object(source, path)
  if (!read.ok) return read
  const { doc } = read
  const unknown = unknownKeys(doc, HOOK_KEYS)
  if (unknown.length > 0) return fail(`${path}: a hook.json holds no ${unknown.map((key) => `"${key}"`).join(', ')}.`)
  const filed = parseClassification(doc.group, doc.category)
  if (!filed.ok) return fail(`${path}: ${filed.reason}`)
  if (typeof doc.icon !== 'string' || !ICON_FILE_RE.test(doc.icon)) {
    return fail(`${path}: "icon" is the name of a .svg or .png file next to it, such as "icon.svg".`)
  }
  const problem = hookProblem(doc)
  if (problem) return fail(`${path}: ${problem}.`)
  if (!TAG_VERSION_RE.test(doc.version)) {
    return fail(`${path}: version ${JSON.stringify(doc.version)} cannot name a release tag: letters, digits, '.', '+', '_' and '-' only.`)
  }
  // A setup that breaks a rule is left off the row, with a warning: it only
  // shows how to set the vendor up, so the hook is still listed (a host
  // reading a setup it cannot check drops it the same way).
  const why = doc.setup === undefined ? null : setupProblem(doc.setup, doc.inputs ?? [], doc.events.map((event) => event.name))
  const setup = why ? undefined : doc.setup
  const dir = path.slice(0, path.length - HOOK_FILE.length)
  return {
    ok: true,
    warnings: why ? [`${path}: setup: ${why}; listed without it.`] : [],
    hook: {
      name: doc.name,
      version: doc.version,
      description: doc.description ?? '',
      group: filed.group,
      category: filed.category,
      file: path,
      icon: `${dir}${doc.icon}`,
      inputs: (doc.inputs ?? []).map((input) => ({
        name: input.name,
        ...(input.label ? { label: input.label } : {}),
        ...(input.placeholder ? { placeholder: input.placeholder } : {}),
        type: input.type,
        ...(input.items ? { items: input.items } : {}),
        ...(input.secret ? { secret: true } : {}),
        ...(input.fromProvider ? { fromProvider: true } : {}),
        ...(input.required ? { required: true } : {}),
      })),
      events: doc.events.map((event) => ({ name: event.name, ...(event.description ? { description: event.description } : {}) })),
      ...(setup === undefined
        ? {}
        : {
            setup: {
              vendor: setup.vendor,
              docs: setup.docs,
              steps: setup.steps.map((step) => ({ ...step })),
              ...(setup.sendsUnticked === undefined ? {} : { sendsUnticked: setup.sendsUnticked }),
            },
          }),
    },
  }
}

/**
 * Whether a hook can print the icon file `bytes` of type `mime` as its
 * icon: its base64 `data:` URI must fit mesher's `MAX_ICON`. null, or why not.
 */
export function hookIconProblem(mime, bytes) {
  const length = ICON_URI_PREFIX[mime].length + 4 * Math.ceil(bytes.length / 3)
  return length > HOOK_ICON_URI_MAX
    ? `as a data: URI it has ${length} bytes, and a hook's icon may have at most ${HOOK_ICON_URI_MAX}`
    : null
}

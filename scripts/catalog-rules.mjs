// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The files a connector repository publishes, and whether they are those files.
 *
 * A connector is an MCP server compiled to a wasm component, attached to a
 * GitHub release and described by a `manifest.json`. A repository lists its
 * connectors in a `mesher-manifest.json` at its root, filed by group and
 * category: one category at the root, or one category index per category. An
 * index may also list remote MCP servers, each in a file shaped like a
 * `remote-connector.json`. These formats are defined by the server, in
 * `crates/domain/src/catalog/` of `agentrq/mesher` and in the SDK's
 * `mesher-manifest` crate (`taxonomy.rs`) — this module is a second reader of
 * the same documents, and every rule below is there to match a rule in
 * `index.rs`, `remote_file.rs`, `connector_id.rs`, the manifest's
 * `classification` rule, or the bundle rules of `accounts/bundle.rs`. When one
 * of those changes, this changes with it.
 *
 * ## Why a second reader is worth having
 *
 * The server reads these at browse and install time, on the person's machine,
 * and tells that one person what went wrong. Nobody else ever sees it — least of
 * all the author, who has no install of their connector that is failing. Reading
 * them here, once a day, in public, is what turns a private install failure into
 * something its author can find.
 *
 * It follows that this is stricter than the server in exactly one place, and the
 * error/warning split is how that stays honest:
 *
 * - An **error** is something the catalog will not list: a document that is
 *   not JSON, a `manifestVersion` that is not 1, a name that is not a connector
 *   id, a group or category not in the table (a server whose table lacks
 *   one, as an older server lacks a category a newer SDK added, leaves out
 *   only a root's `categories` link to it and lists the rest; here, on the
 *   newest table, it is a mistake), a path that leaves the repository — or
 *   a manifest with no `icons` or no `instructions`, or an
 *   index that does not list its connectors (or its remotes) in alphanumeric
 *   order, or an icon that is not a safe PNG or SVG. The first group the
 *   server would refuse too; the rest is the
 *   catalog's own bar, and it is deliberate: the server installs whatever it
 *   can, but the catalog lists only a connector that shows an icon, tells the
 *   model how to use it, and sits in an order a reader can scan.
 * - A **warning** is everything that depends on a version or on judgement — an
 *   unknown key (today's server refuses it, a newer one may not), a connector
 *   with no description, a repository whose licence the catalog does not
 *   accept. The row still lists; the warning rides along with it.
 *
 * ## Every rejection carries a reason, and the reason is copy
 *
 * The strings below are addressed to the person who wrote the document, and are
 * worth the same care as anything else a person reads.
 */

import { checkDataIcon, isDataUri } from './icon-rules.mjs'

/** The file at a repository's root that lists what it publishes. */
export const INDEX_FILE = 'mesher-manifest.json'

/** The file describing one connector. */
export const MANIFEST_FILE = 'manifest.json'

/** Both files carry this, and it is always 1. */
export const MANIFEST_VERSION = 1

/**
 * `index.rs`: the most connectors and remote servers one repository may list
 * over all its categories, the most bundles its root may declare, and the
 * most connectors in one bundle. These are the server's defaults; an operator
 * may change them on their own server, but the public catalog reads these.
 */
export const INDEX_MAX_CONNECTORS = 1000
export const INDEX_MAX_REMOTES = 1000
export const INDEX_MAX_BUNDLES = 20
export const INDEX_MAX_BUNDLE_CONNECTORS = 100
export const INDEX_BUNDLE_DESCRIPTION_MAX_LEN = 4096

/** `accounts/bundle.rs`: a bundle's name and title. */
export const BUNDLE_NAME_RE = /^[a-z0-9]{1,32}$/
const BUNDLE_TITLE_MAX_LEN = 32

/** `index.rs`: the keys an index may carry. */
export const INDEX_KEYS = new Set(['$schema', 'manifestVersion', 'group', 'category', 'connectors', 'remotes', 'categories', 'bundles'])

/** `index.rs`: the keys of a `categories` entry and of a bundle. */
const LINK_KEYS = ['group', 'category', 'index']
const BUNDLE_KEYS = ['name', 'title', 'description', 'icons', 'connectors']

/** `index.rs`: the longest file path an index may hold. */
const PATH_MAX_LEN = 256

/**
 * `mesher_manifest::taxonomy::GROUPS`: every group, and the categories of
 * each, in the SDK's order. A connector, a remote server and an index are
 * filed under one group and one of its own categories; nothing else is a
 * valid filing.
 */
export const GROUPS = new Map([
  ['productivity', ['documents', 'cloud-storage', 'email', 'communication', 'calendar', 'project-management', 'customer-support', 'hr', 'automation']],
  ['sales-marketing', ['crm', 'marketing']],
  ['finance', ['payments', 'finance', 'crypto']],
  ['commerce', ['ecommerce', 'local-business', 'real-estate']],
  ['ai', ['ai', 'agent-orchestration', 'video-audio', 'design', 'machine-learning']],
  ['software', ['developer-tools', 'cloud-platforms', 'databases', 'security', 'search', 'iot']],
  ['data', ['government-legal', 'health', 'education', 'news']],
  ['travel', ['travel', 'entertainment']],
  ['utilities', ['utilities']],
  ['social-media', ['social-media']],
])

/**
 * `connector_id.rs`: `^[a-z][a-z0-9-]{0,62}$`.
 *
 * It is the manifest `name`, the prefix of every command (`gmail.tools`) and the
 * name of the release asset, so it is an address rather than a label.
 */
export const CONNECTOR_ID_RE = /^[a-z][a-z0-9-]{0,62}$/

/** `manifest.rs`: the keys a connector manifest may carry. */
export const MANIFEST_KEYS = new Set([
  '$schema',
  'manifestVersion',
  'mcpVersion',
  'name',
  'group',
  'category',
  'title',
  'version',
  'description',
  'instructions',
  'websiteUrl',
  'icons',
  'tools',
  'resources',
  'resourceTemplates',
  'prompts',
  'skills',
  'auth',
  'inputs',
  'permissions',
  'limits',
  'remote',
  'workflow',
])

/** `remote_file.rs`: the keys a remote file may carry. */
export const REMOTE_KEYS = new Set(['url', 'group', 'category', 'name', 'title', 'description', 'icons', 'oauth', 'apiKey'])

/** `remote_file.rs` (`checked_icons`) and the manifest's `Icon`: a remote file's `icons`. */
export const REMOTE_ICON_KEYS = new Set(['src', 'mimeType', 'sizes', 'theme'])
export const REMOTE_ICONS_MAX = 8
export const REMOTE_ICON_SRC_MAX_CHARS = 65_536

/** `remote_file.rs`: the keys of a remote file's `oauth`, and its limits. */
export const REMOTE_OAUTH_KEYS = new Set(['scopes', 'extraAuthParams', 'clientSecretRequired'])
export const REMOTE_OAUTH_MAX_SCOPES = 64
export const REMOTE_OAUTH_MAX_PARAMS = 16
export const REMOTE_OAUTH_TEXT_MAX_CHARS = 256

/**
 * `remote_file.rs`: the keys of a remote file's `apiKey` and of its `second`
 * key, their limits, and the headers the host sets itself, so a key may not
 * be sent in them (compared ignoring case).
 */
export const REMOTE_API_KEY_KEYS = new Set(['header', 'prefix', 'label', 'help', 'docsUrl', 'second', 'check'])
export const REMOTE_API_KEY_SECOND_KEYS = new Set(['header', 'prefix', 'label', 'help'])
export const REMOTE_API_KEY_HEADER_MAX_CHARS = 64
export const REMOTE_API_KEY_PREFIX_MAX_CHARS = 32
export const REMOTE_API_KEY_LABEL_MAX_CHARS = 64
export const REMOTE_API_KEY_HELP_MAX_CHARS = 512
export const REMOTE_API_KEY_DOCS_URL_MAX_CHARS = 2048
/**
 * `remote_key.rs` and mesher-sdks' `key-check` rule: the keys of an
 * `apiKey.check`, the longest tool name, and the most bytes its `arguments`
 * take as JSON.
 */
export const REMOTE_API_KEY_CHECK_KEYS = new Set(['tool', 'arguments'])
export const REMOTE_API_KEY_CHECK_TOOL_MAX_CHARS = 128
export const REMOTE_API_KEY_CHECK_ARGUMENTS_MAX_BYTES = 4096
/**
 * The one repository whose remote files may name an `apiKey.check`: mesher
 * calls that tool with a user's key, so only a file reviewed here chooses it.
 * A file elsewhere with one is left out of the catalog.
 */
export const KEY_CHECK_REPO = 'agentrq/mesher-connectors'
export const REMOTE_API_KEY_RESERVED_HEADERS = new Set([
  'host',
  'content-length',
  'content-type',
  'transfer-encoding',
  'connection',
  'upgrade',
  'te',
  'trailer',
  'cookie',
  'accept',
  'mcp-session-id',
  'mcp-protocol-version',
  'last-event-id',
])

/**
 * The licences the public catalog accepts for a wasm connector.
 *
 * A connector is code that runs on the user's machine with whatever the manifest
 * asks for, so "may I read this, and what may I do with it" is part of the
 * decision to install, not metadata. Two permissive licences, and nothing that
 * leaves the question open.
 */
export const ACCEPTED_LICENSES = new Set([
  'Apache-2.0',
  'MIT',
])

const fail = (reason) => ({ ok: false, reason })
const str = (value) => (typeof value === 'string' ? value.trim() : '')
/**
 * Trims as Rust's `str::trim` does (Unicode White_Space): unlike JS `trim()`,
 * it keeps U+FEFF, which mesher's URL parser then refuses.
 */
const rustTrim = (value) => (typeof value === 'string' ? value.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '') : '')
const isPlainObject = (value) => Boolean(value) && typeof value === 'object' && !Array.isArray(value)
const present = (value) => value !== undefined && value !== null
/** Whether a list field lists something: an empty array, like none, does not. */
const lists = (value) => present(value) && !(Array.isArray(value) && value.length === 0)
const quoted = (keys) => keys.map((key) => `"${key}"`).join(', ')

/** Whether the catalog lists a wasm connector under this licence. */
export function isAcceptedLicense(spdxId) {
  const id = str(spdxId)
  // GitHub says NOASSERTION for a licence it cannot identify, which is the same
  // answer as none at all: nobody can tell what they are allowed to do.
  return id !== '' && id !== 'NOASSERTION' && ACCEPTED_LICENSES.has(id)
}

/** The sentence an excluded repository is listed with. */
export function licenseReason(spdxId) {
  const accepted = [...ACCEPTED_LICENSES]
  const id = str(spdxId)
  if (!id || id === 'NOASSERTION') {
    return (
      'No licence GitHub can identify. Add a LICENSE file — the catalog lists ' +
      `wasm connectors under ${accepted.join(', ')}.`
    )
  }
  return `Licensed as "${id}". The catalog lists wasm connectors under ${accepted.join(', ')}.`
}

/**
 * A group and one of its categories, or why they are not: `taxonomy.rs`'s
 * `Classification::parse`, word for word. `filed` is `<group>/<category>`,
 * as the server writes it.
 */
export function parseClassification(group, category) {
  const categories = typeof group === 'string' ? GROUPS.get(group) : undefined
  if (!categories) {
    return fail(`${JSON.stringify(group ?? null)} is not a group: use one of ${[...GROUPS.keys()].join(', ')}.`)
  }
  if (typeof category !== 'string' || !categories.includes(category)) {
    return fail(`${JSON.stringify(category ?? null)} is not a category of ${group}: use one of ${categories.join(', ')}.`)
  }
  return { ok: true, group, category, filed: `${group}/${category}` }
}

const SEMVER_RE =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-((?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?(?:\+([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/

/**
 * A semantic version, as the `semver` crate parses one, or null: a
 * manifest's `version`, and the `<version>` of a `<name>-v<version>` tag.
 */
export function parseSemver(text) {
  const match = SEMVER_RE.exec(String(text))
  if (!match) return null
  return { major: BigInt(match[1]), minor: BigInt(match[2]), patch: BigInt(match[3]), pre: match[4] ?? '', build: match[5] ?? '' }
}

/**
 * A repository-relative path an index lists — a connector's manifest, a
 * remote server's file or a category index — or why it is not one.
 * `index.rs` holds them all to the same rules (`ManifestPath`).
 */
export function parseFilePath(value) {
  const path = str(value)
  if (!path || path.length > PATH_MAX_LEN) {
    return fail(`"${path || '(empty)'}" is not a file path: 1 to ${PATH_MAX_LEN} characters.`)
  }
  if (!/^[A-Za-z0-9\-_./]+$/.test(path)) {
    return fail(`"${path}" is not a file path: letters, digits, '-', '_', '.' and '/' only.`)
  }
  if (!path.endsWith('.json')) return fail(`"${path}" is not a file path: it must end in ".json".`)

  const segments = path.split('/')
  if (segments.some((segment) => segment === '' || segment === '.' || segment === '..')) {
    // The whole of the traversal defence, and the reason the path can go into a
    // raw.githubusercontent.com URL exactly as it is written.
    return fail(`"${path}" is not a file path: no empty, "." or ".." segment.`)
  }
  return { ok: true, path }
}

/**
 * Whether `paths` are in alphanumeric (code-point) order, or the first pair
 * that is not, as the reason an index is refused.
 *
 * The index is the order the catalog reads — and publishes — the connectors
 * and remote servers in, so it is the presentation order for this repository.
 * Alphanumeric order keeps that order readable and diffable, and the linter is
 * the only thing that will ever keep it so. This is the catalog's own bar,
 * like `icons` and `instructions`: the server installs a misordered index fine,
 * but the catalog will not list it.
 */
function checkOrder(paths, what, file) {
  for (let i = 1; i < paths.length; i += 1) {
    if (paths[i] < paths[i - 1]) {
      return fail(
        `${file}: "${paths[i]}" is listed after "${paths[i - 1]}", ` +
          `but ${what} must be listed in alphanumeric order.`,
      )
    }
  }
  return { ok: true }
}

/** An index document, read: JSON, an object, version 1. */
function readIndexDocument(source, file) {
  let doc
  try {
    doc = JSON.parse(source)
  } catch (error) {
    return fail(`${file} is not valid JSON: ${error.message}`)
  }
  if (!isPlainObject(doc)) return fail(`${file} must be a JSON object.`)
  if (doc.manifestVersion !== MANIFEST_VERSION) {
    return fail(`${file}: "manifestVersion" must be ${MANIFEST_VERSION}, not ${JSON.stringify(doc.manifestVersion ?? null)}.`)
  }
  return { ok: true, doc }
}

/** The warning for keys an index carries that `index.rs` does not know. */
function unknownIndexKeys(doc, file) {
  const unknown = Object.keys(doc).filter((key) => !INDEX_KEYS.has(key))
  if (unknown.length === 0) return []
  return [`${file} has ${unknown.length > 1 ? 'keys' : 'a key'} the server does not know: ${quoted(unknown)}.`]
}

/**
 * One list of an index — `connectors` (each `{ "manifest": … }`) or
 * `remotes` (each `{ "file": … }`) — as paths, in order. `seen` holds the
 * paths already listed in this index: one path is one file, so it cannot be
 * both a manifest and a remote server, nor either twice (`index.rs`).
 */
function parseEntries(doc, { key, field, noun, max, file, seen }) {
  const raw = doc[key]
  if (!present(raw)) return { ok: true, paths: [] }
  if (!Array.isArray(raw)) return fail(`${file}: "${key}" must be an array.`)
  if (raw.length > max) return fail(`${file}: lists ${raw.length} ${noun}, at most ${max} are allowed.`)

  const paths = []
  for (const item of raw) {
    if (!isPlainObject(item)) return fail(`${file}: "${key}" holds an entry that is not an object.`)
    const unknown = Object.keys(item).filter((name) => name !== field)
    if (unknown.length > 0) {
      // `RawEntry` and `RawRemote` deny unknown fields: the server refuses the
      // whole index.
      return fail(`${file}: a "${key}" entry holds only "${field}", not ${quoted(unknown)}.`)
    }
    const parsed = parseFilePath(item[field])
    if (!parsed.ok) return fail(`${file}: ${parsed.reason}`)
    if (seen.has(parsed.path)) return fail(`${file}: "${parsed.path}" is listed twice.`)
    seen.add(parsed.path)
    paths.push(parsed.path)
  }

  const order = checkOrder(paths, key, file)
  if (!order.ok) return order
  return { ok: true, paths }
}

/**
 * What one category lists: a category index, or the root of a repository
 * with one category. It names its group and category and lists at least one
 * connector or remote server.
 */
function parseCategory(doc, file) {
  if (!present(doc.group) || !present(doc.category)) {
    return fail(`${file}: name a "group" and a "category", or link to category indexes under "categories".`)
  }
  const filed = parseClassification(doc.group, doc.category)
  if (!filed.ok) return fail(`${file}: ${filed.reason}`)
  if (!lists(doc.connectors) && !lists(doc.remotes)) {
    return fail(`${file}: ${filed.filed} lists no connector and no remote server.`)
  }

  const seen = new Set()
  const manifests = parseEntries(doc, { key: 'connectors', field: 'manifest', noun: 'connectors', max: INDEX_MAX_CONNECTORS, file, seen })
  if (!manifests.ok) return manifests
  const remotes = parseEntries(doc, { key: 'remotes', field: 'file', noun: 'remote servers', max: INDEX_MAX_REMOTES, file, seen })
  if (!remotes.ok) return remotes

  return { ok: true, category: { group: filed.group, category: filed.category, manifests: manifests.paths, remotes: remotes.paths } }
}

/** A root's `categories`: the category index of each category it files under. */
function parseLinks(raw) {
  if (!Array.isArray(raw)) return fail(`${INDEX_FILE}: "categories" must be an array.`)
  if (raw.length === 0) return fail(`${INDEX_FILE}: "categories" is empty.`)

  const filedSeen = new Set()
  const paths = new Set()
  const sections = []
  for (const item of raw) {
    if (!isPlainObject(item)) return fail(`${INDEX_FILE}: "categories" holds an entry that is not an object.`)
    const unknown = Object.keys(item).filter((key) => !LINK_KEYS.includes(key))
    if (unknown.length > 0) {
      return fail(`${INDEX_FILE}: a "categories" entry holds only "group", "category" and "index", not ${quoted(unknown)}.`)
    }
    const filed = parseClassification(item.group, item.category)
    if (!filed.ok) return fail(`${INDEX_FILE}: categories: ${filed.reason}`)
    if (filedSeen.has(filed.filed)) return fail(`${INDEX_FILE}: ${filed.filed} is listed twice.`)
    filedSeen.add(filed.filed)

    const index = parseFilePath(item.index)
    if (!index.ok) return fail(`${INDEX_FILE}: ${index.reason}`)
    if (index.path === INDEX_FILE || paths.has(index.path)) {
      return fail(`${INDEX_FILE}: "${index.path}" cannot be a category index here.`)
    }
    paths.add(index.path)
    sections.push({ group: filed.group, category: filed.category, index: index.path })
  }
  return { ok: true, sections }
}

/** A bundle's `icons`: absent, or a list of icons whose `src` is https: or data:. */
function validBundleIcons(icons) {
  if (!present(icons)) return true
  if (!Array.isArray(icons)) return false
  return icons.every((icon) => {
    const src = typeof icon?.src === 'string' ? icon.src : ''
    return src.startsWith('https://') || src.startsWith('data:')
  })
}

/** The root's `bundles`, as `index.rs` and `accounts/bundle.rs` check them. */
function parseBundles(raw) {
  if (!present(raw)) return { ok: true, bundles: [] }
  if (!Array.isArray(raw)) return fail(`${INDEX_FILE}: "bundles" must be an array.`)
  if (raw.length > INDEX_MAX_BUNDLES) {
    return fail(`${INDEX_FILE}: declares ${raw.length} bundles, at most ${INDEX_MAX_BUNDLES} are allowed.`)
  }

  const bundles = []
  const claimed = new Set()
  for (const item of raw) {
    if (!isPlainObject(item)) return fail(`${INDEX_FILE}: "bundles" holds an entry that is not a bundle.`)
    const unknown = Object.keys(item).filter((key) => !BUNDLE_KEYS.includes(key))
    if (unknown.length > 0) {
      return fail(`${INDEX_FILE}: a bundle holds only "name", "title", "description", "icons" and "connectors", not ${quoted(unknown)}.`)
    }

    const name = typeof item.name === 'string' ? item.name : ''
    if (!BUNDLE_NAME_RE.test(name)) {
      return fail(`${INDEX_FILE}: bundles: ${JSON.stringify(name)} is not a bundle name: use 1 to 32 lowercase letters and digits.`)
    }
    if (claimed.has(name)) return fail(`${INDEX_FILE}: bundle "${name}" is declared twice.`)
    const bad = (why) => fail(`${INDEX_FILE}: bundle "${name}": ${why}`)

    const rawTitle = present(item.title) ? item.title : name
    const title = typeof rawTitle === 'string' ? rawTitle.trim() : ''
    if (title === '' || [...title].length > BUNDLE_TITLE_MAX_LEN || /[\u0000-\u001f\u007f-\u009f]/.test(title)) {
      return bad(`${JSON.stringify(rawTitle)} is not a bundle title: use 1 to ${BUNDLE_TITLE_MAX_LEN} characters.`)
    }
    if (present(item.description) && typeof item.description !== 'string') return bad('its description must be text.')
    const description = str(item.description)
    if ([...(item.description ?? '')].length > INDEX_BUNDLE_DESCRIPTION_MAX_LEN) {
      return bad(`its description is too long: at most ${INDEX_BUNDLE_DESCRIPTION_MAX_LEN} characters.`)
    }
    if (!validBundleIcons(item.icons)) return bad('an icon src must be an https: URL or a data: URI.')

    const listed = Array.isArray(item.connectors) ? item.connectors : []
    if (listed.length === 0 || listed.length > INDEX_MAX_BUNDLE_CONNECTORS) {
      return bad(`list 1 to ${INDEX_MAX_BUNDLE_CONNECTORS} connectors.`)
    }
    const connectors = []
    for (const id of listed) {
      if (typeof id !== 'string' || !CONNECTOR_ID_RE.test(id)) return bad(`${JSON.stringify(id)} is not a connector name.`)
      if (connectors.includes(id)) return bad(`${id} is listed twice.`)
      connectors.push(id)
    }

    claimed.add(name)
    bundles.push({ name, title, description, connectors })
  }
  return { ok: true, bundles }
}

/**
 * Reads a repository's root `mesher-manifest.json`.
 *
 * The catalog lists a repository by its index alone: one with none, or with
 * one that breaks these rules, is not listed. A root either
 *
 * - names a `group` and a `category` and lists `connectors`, `remotes` or
 *   both (`{ "manifest": … }` and `{ "file": … }`), as one category; or
 * - links to one category index per category under `categories`
 *   (`{ "group", "category", "index" }`) and lists nothing itself.
 *
 * `bundles` are declared at the root only. `index.sections` holds each
 * category: listed (`{ group, category, manifests, remotes }`) or linked
 * (`{ group, category, index }`), whose file `parseCategoryIndex` reads.
 */
export function parseIndex(source) {
  if (!present(source)) {
    return fail(`No ${INDEX_FILE} in this repository: the catalog lists a repository by its index.`)
  }
  const read = readIndexDocument(source, INDEX_FILE)
  if (!read.ok) return read
  const { doc } = read

  const bundles = parseBundles(doc.bundles)
  if (!bundles.ok) return bundles

  let sections
  if (present(doc.categories)) {
    if (present(doc.group) || present(doc.category) || lists(doc.connectors) || lists(doc.remotes)) {
      return fail(
        `${INDEX_FILE}: an index with "categories" lists its connectors and remote servers in their category indexes, not at the root.`,
      )
    }
    const linked = parseLinks(doc.categories)
    if (!linked.ok) return linked
    sections = linked.sections
  } else {
    const listed = parseCategory(doc, INDEX_FILE)
    if (!listed.ok) return listed
    sections = [listed.category]
  }

  return { ok: true, warnings: unknownIndexKeys(doc, INDEX_FILE), index: { sections, bundles: bundles.bundles } }
}

/**
 * Reads a category index that the root links to as `group`/`category`, at
 * `path`. It has the shape of a root with one category, names the same group
 * and category as its link, and links to no categories and declares no
 * bundles. One that is missing or broken keeps the whole repository out.
 */
export function parseCategoryIndex(source, { path, group, category }) {
  const linked = `${group}/${category}`
  if (!present(source)) return fail(`${INDEX_FILE}: the category index ${path} of ${linked} does not exist.`)
  const read = readIndexDocument(source, path)
  if (!read.ok) return read
  const { doc } = read

  if (present(doc.categories) || lists(doc.bundles)) {
    return fail(`${path}: the category index of ${linked} links to no categories and declares no bundles.`)
  }
  const parsed = parseCategory(doc, path)
  if (!parsed.ok) return parsed
  if (parsed.category.group !== group || parsed.category.category !== category) {
    return fail(`${path}: the category index of ${linked} is filed under ${parsed.category.group}/${parsed.category.category}.`)
  }
  return { ok: true, warnings: unknownIndexKeys(doc, path), category: parsed.category }
}

/**
 * Checks the categories of one repository together (`CategoryIndex::together`):
 * no more connectors and remote servers in all than the limits allow, and no
 * path in two of them.
 */
export function checkTogether(categories) {
  const connectors = categories.reduce((sum, category) => sum + category.manifests.length, 0)
  if (connectors > INDEX_MAX_CONNECTORS) {
    return fail(`${INDEX_FILE}: its categories list ${connectors} connectors, at most ${INDEX_MAX_CONNECTORS} are allowed.`)
  }
  const remotes = categories.reduce((sum, category) => sum + category.remotes.length, 0)
  if (remotes > INDEX_MAX_REMOTES) {
    return fail(`${INDEX_FILE}: its categories list ${remotes} remote servers, at most ${INDEX_MAX_REMOTES} are allowed.`)
  }
  const seen = new Set()
  for (const category of categories) {
    for (const path of [...category.manifests, ...category.remotes]) {
      if (seen.has(path)) return fail(`${INDEX_FILE}: "${path}" is listed in two categories.`)
      seen.add(path)
    }
  }
  return { ok: true }
}

/**
 * Whether an icon `src` is one the server accepts.
 *
 * `validation.rs` (`icon-src`): the scheme before the first `:` must be
 * `https:` or `data:`.
 */
function isAllowedIconSrc(src) {
  const scheme = src.split(':')[0].toLowerCase()
  return scheme === 'https' || scheme === 'data'
}

/**
 * Checks every `data:` icon in `icons` as mesher does (`icon-content`):
 * `{ ok, count }`, the number of them, or why one is refused.
 */
function dataIcons(icons, path) {
  const embedded = icons.filter((icon) => isDataUri(icon?.src))
  for (const icon of embedded) {
    const checked = checkDataIcon(icon.src, typeof icon.mimeType === 'string' ? icon.mimeType : undefined)
    if (!checked.ok) return fail(`${path}: "icons": ${JSON.stringify(icon.src.slice(0, 40))} is not a safe icon: ${checked.reason}.`)
  }
  return { ok: true, count: embedded.length }
}

/** A document's `group` and `category`: both required, from the table. */
function filingOf(doc, path, what) {
  if (!present(doc.group) || !present(doc.category)) {
    return fail(`${path}: "group" and "category" are required — where the catalog files ${what}, such as "productivity" and "email".`)
  }
  const filed = parseClassification(doc.group, doc.category)
  if (!filed.ok) return fail(`${path}: ${filed.reason}`)
  return filed
}

/**
 * Reads one connector's `manifest.json`.
 *
 * Six fields are required because the server's `Manifest` makes them so
 * (`group` and `category` by the `classification` rule), and two more —
 * `icons` and `instructions` — because the catalog does: a row with no
 * icon, or with nothing to tell the model using the connector, is not listed.
 * Everything else it carries — tools, auth, inputs, permissions, limits — is
 * read for the listing but not judged here. Those are the fields that say what a
 * connector may *do*, and the screen that asks the user to agree to them is the
 * right place to check them, against the version of the host doing the asking.
 */
export function parseManifest(source, { path = MANIFEST_FILE } = {}) {
  if (source === null || source === undefined) {
    return fail(`No ${path} in this repository.`)
  }

  let doc
  try {
    doc = JSON.parse(source)
  } catch (error) {
    return fail(`${path} is not valid JSON: ${error.message}`)
  }
  if (!isPlainObject(doc)) return fail(`${path} must be a JSON object.`)

  if (doc.manifestVersion !== MANIFEST_VERSION) {
    return fail(`${path}: "manifestVersion" must be ${MANIFEST_VERSION}, not ${JSON.stringify(doc.manifestVersion ?? null)}.`)
  }

  const name = str(doc.name)
  if (!CONNECTOR_ID_RE.test(name)) {
    return fail(`${path}: "${name || '(none)'}" is not a connector name — a lowercase letter, then up to 62 lowercase letters, digits or '-'.`)
  }

  const filed = filingOf(doc, path, 'the connector')
  if (!filed.ok) return filed

  const version = str(doc.version)
  if (!version) return fail(`${path}: "version" is required, for example "0.1.0".`)

  const mcpVersion = str(doc.mcpVersion)
  if (!mcpVersion) {
    return fail(`${path}: "mcpVersion" is required — the MCP revision this was written against, such as "2026-07-28".`)
  }

  const icons = Array.isArray(doc.icons) ? doc.icons : []
  if (icons.length === 0) {
    return fail(`${path}: "icons" is required — the catalog lists a connector only with an icon to show for it.`)
  }
  if (icons.some((icon) => !isAllowedIconSrc(str(icon?.src)))) {
    return fail(`${path}: every "icons" entry needs a "src" that is an https: URL or a data: URI.`)
  }
  const embedded = dataIcons(icons, path)
  if (!embedded.ok) return embedded
  if (embedded.count === 0) {
    return fail(`${path}: "icons" needs a data: icon (PNG or SVG) — mesher does not fetch a component's https: icons.`)
  }

  const instructions = str(doc.instructions)
  if (!instructions) {
    return fail(`${path}: "instructions" is required — the catalog lists a connector only with guidance for the model using it.`)
  }

  const warnings = []
  const unknown = Object.keys(doc).filter((key) => !MANIFEST_KEYS.has(key))
  if (unknown.length > 0) {
    // The server refuses an unknown key outright. Said as a warning rather than
    // an error anyway, because "the server I know about refuses this" is a fact
    // with a date on it, and a nightly job is the wrong thing to be making that
    // call for an install it has never seen.
    warnings.push(
      `${path} has ${unknown.length > 1 ? 'keys' : 'a key'} the server does not know: ` +
        `${quoted(unknown)}. Today's server refuses a manifest with an unknown key.`,
    )
  }

  const description = str(doc.description)
  if (!description) {
    warnings.push(`${path} has no "description", so the catalog has nothing to say about ${name}.`)
  }

  const tools = Array.isArray(doc.tools) ? doc.tools : []
  const isRemote = isPlainObject(doc.remote)
  const isWorkflow = isPlainObject(doc.workflow)
  if (tools.length === 0 && !isRemote && !isWorkflow) {
    warnings.push(`${path} declares no tools, and names neither a remote server nor a workflow.`)
  }

  return {
    ok: true,
    warnings,
    manifest: {
      name,
      group: filed.group,
      category: filed.category,
      title: str(doc.title) || name,
      version,
      mcpVersion,
      description,
      instructions,
      websiteUrl: str(doc.websiteUrl),
      icons: icons.length,
      tools: tools.map((tool) => str(tool?.name)).filter(Boolean),
      skills: doc.skills === true,
      auth: isPlainObject(doc.auth) ? str(doc.auth.type) || 'yes' : '',
      inputs: Array.isArray(doc.inputs) ? doc.inputs.length : 0,
      remote: isRemote,
      workflow: isWorkflow,
    },
  }
}

/** `remote_file.rs`: the file at the root of a repository with the remote topic. */
export const REMOTE_FILE = 'remote-connector.json'

const REMOTE_TITLE_MAX_CHARS = 128
const REMOTE_DESCRIPTION_MAX_CHARS = 4096

/**
 * An optional text of a remote file: absent (undefined or null) is fine, and
 * reads as ''; present, it is a string of 1 to `max` characters once trimmed,
 * counted as the server counts them (Unicode scalar values, not UTF-16 units).
 */
function remoteText(doc, key, max, path) {
  const value = doc[key]
  if (value === undefined || value === null) return { ok: true, text: '' }
  const text = typeof value === 'string' ? value.trim() : ''
  if (text === '' || [...text].length > max) return fail(`${path}: "${key}" must be 1 to ${max} characters.`)
  return { ok: true, text }
}

/**
 * A remote file's optional `oauth`, as `RemoteOAuth::parse` checks it: how to
 * sign in where the server's own metadata is not enough. A broken one makes
 * the server refuse the whole file.
 */
export function remoteOAuth(raw, path) {
  if (!present(raw)) return { ok: true }
  const bad = (why) => fail(`${path}: "oauth" ${why}`)
  if (!isPlainObject(raw)) return bad('must be an object.')
  const unknown = Object.keys(raw).filter((key) => !REMOTE_OAUTH_KEYS.has(key))
  if (unknown.length > 0) return bad(`holds only "scopes", "extraAuthParams" and "clientSecretRequired", not ${quoted(unknown)}.`)
  const usable = (text) =>
    typeof text === 'string' && text !== '' && [...text].length <= REMOTE_OAUTH_TEXT_MAX_CHARS && !/\s/u.test(text)
  const scopes = raw.scopes ?? []
  if (!Array.isArray(scopes)) return bad('"scopes" must be an array of strings.')
  if (scopes.length > REMOTE_OAUTH_MAX_SCOPES) return bad(`asks for ${scopes.length} scopes, at most ${REMOTE_OAUTH_MAX_SCOPES} are allowed.`)
  const seen = new Set()
  for (const scope of scopes) {
    if (!usable(scope)) return bad(`scope ${JSON.stringify(scope)} must be 1 to ${REMOTE_OAUTH_TEXT_MAX_CHARS} characters without spaces.`)
    if (seen.has(scope)) return bad(`scope ${JSON.stringify(scope)} is listed twice.`)
    seen.add(scope)
  }
  const params = raw.extraAuthParams ?? {}
  if (!isPlainObject(params)) return bad('"extraAuthParams" must be an object of strings.')
  const entries = Object.entries(params)
  if (entries.length > REMOTE_OAUTH_MAX_PARAMS) return bad(`sets ${entries.length} extraAuthParams, at most ${REMOTE_OAUTH_MAX_PARAMS} are allowed.`)
  for (const [name, value] of entries) {
    if (!usable(name) || typeof value !== 'string' || value === '' || [...value].length > REMOTE_OAUTH_TEXT_MAX_CHARS) {
      return bad(`extraAuthParams ${JSON.stringify(name)} needs a name without spaces and a value of 1 to ${REMOTE_OAUTH_TEXT_MAX_CHARS} characters.`)
    }
  }
  const secret = raw.clientSecretRequired ?? false
  if (typeof secret !== 'boolean') return bad('"clientSecretRequired" must be true or false.')
  return { ok: true }
}

/** RFC 9110 `token`: the characters a header name is made of. */
const HEADER_TOKEN_RE = /^[A-Za-z0-9!#$%&'*+\-.^_`|~]+$/

/**
 * One key of a remote file's `apiKey` (the first, or its `second`): the
 * header it is sent in, an optional prefix before it, and the label and help
 * the person sees when asked for it. `where` names it in a reason.
 */
function apiKeyHeader(raw, where, path) {
  const bad = (why) => fail(`${path}: "${where}" ${why}`)
  const header = raw.header
  if (!present(header)) return bad('"header" is required: the name of the HTTP header the key is sent in.')
  if (typeof header !== 'string' || header.length > REMOTE_API_KEY_HEADER_MAX_CHARS || !HEADER_TOKEN_RE.test(header)) {
    return bad(
      `"header" ${JSON.stringify(header)} is not a header name: 1 to ${REMOTE_API_KEY_HEADER_MAX_CHARS} characters, ` +
        "each a letter, a digit or one of !#$%&'*+-.^_`|~.",
    )
  }
  if (REMOTE_API_KEY_RESERVED_HEADERS.has(header.toLowerCase())) {
    return bad(`"header" may not be ${JSON.stringify(header)}: mesher sets that header itself.`)
  }
  const prefix = raw.prefix
  if (present(prefix)) {
    if (typeof prefix !== 'string' || prefix.length > REMOTE_API_KEY_PREFIX_MAX_CHARS || !/^[\x20-\x7E]+$/.test(prefix)) {
      return bad(`"prefix" must be 1 to ${REMOTE_API_KEY_PREFIX_MAX_CHARS} printable ASCII characters.`)
    }
    if (prefix.startsWith(' ')) return bad('"prefix" may not start with a space.')
    if (/[A-Za-z0-9]$/.test(prefix)) {
      return bad('"prefix" may not end with a letter or a digit: is a space or "=" missing, as in "Bearer " or "Token token="?')
    }
  }
  const label = apiKeyText(raw.label, REMOTE_API_KEY_LABEL_MAX_CHARS)
  if (label === 'missing') return bad(`"label" is required: what the key is called, 1 to ${REMOTE_API_KEY_LABEL_MAX_CHARS} characters.`)
  if (label) return bad(`"label" ${label}`)
  if (present(raw.help)) {
    const help = apiKeyText(raw.help, REMOTE_API_KEY_HELP_MAX_CHARS)
    if (help === 'missing') return bad(`"help" must be 1 to ${REMOTE_API_KEY_HELP_MAX_CHARS} characters, or left out.`)
    if (help) return bad(`"help" ${help}`)
  }
  return { ok: true }
}

/**
 * C0 and C1 control characters (line breaks and tabs included), and the
 * bidirectional overrides and isolates that could reorder the words of the
 * prompt that asks for a key.
 */
const CONTROL_RE = /[\u0000-\u001F\u007F-\u009F\u202A-\u202E\u2066-\u2069]/

/**
 * What is wrong with a key's `label` or `help`, a line of plain text of 1 to
 * `max` characters once trimmed: `'missing'` when it is not text or blank, a
 * reason when it is too long or holds a control character, else `null`.
 */
function apiKeyText(raw, max) {
  const text = typeof raw === 'string' ? raw.trim() : ''
  if (text === '') return 'missing'
  if (CONTROL_RE.test(raw)) return 'may not hold line breaks, tabs or other control characters.'
  if ([...text].length > max) return `is longer than ${max} characters.`
  return null
}

/**
 * An `apiKey.check`, as `remote_key.rs` and mesher-sdks' `key-check` rule
 * check it: a `tool` named as MCP recommends and optional `arguments`, an
 * object short enough as JSON. A broken one makes the server refuse the whole
 * file, whichever repository it is in.
 */
function apiKeyCheck(raw, path) {
  const bad = (why) => fail(`${path}: "apiKey.check" ${why}`)
  if (!isPlainObject(raw)) return bad('must be an object: {"tool": "<a read-only tool>"}.')
  const unknown = Object.keys(raw).filter((key) => !REMOTE_API_KEY_CHECK_KEYS.has(key))
  if (unknown.length > 0) return bad(`holds only "tool" and "arguments", not ${quoted(unknown)}.`)
  const tool = raw.tool
  if (typeof tool !== 'string' || tool.length > REMOTE_API_KEY_CHECK_TOOL_MAX_CHARS || !/^[A-Za-z0-9_.-]+$/.test(tool)) {
    return bad(
      `"tool" must be the tool's name on the server: 1 to ${REMOTE_API_KEY_CHECK_TOOL_MAX_CHARS} letters, digits, '_', '-' or '.'.`,
    )
  }
  if (raw.arguments === undefined) return { ok: true }
  if (!isPlainObject(raw.arguments)) return bad('"arguments" must be an object, or left out.')
  const bytes = Buffer.byteLength(JSON.stringify(raw.arguments), 'utf8')
  if (bytes > REMOTE_API_KEY_CHECK_ARGUMENTS_MAX_BYTES) {
    return bad(`"arguments" take ${bytes} bytes as JSON, at most ${REMOTE_API_KEY_CHECK_ARGUMENTS_MAX_BYTES} are allowed.`)
  }
  return { ok: true }
}

/**
 * A remote file's optional `apiKey`, as `remote_file.rs` checks it: how to
 * send an API key in a header, for a hosted server that takes only a key and
 * no OAuth. It may name a `second` key, sent in another header, for a server
 * that takes two, and a `check`, a read-only tool mesher calls when a key is
 * saved. A broken one makes the server refuse the whole file.
 *
 * A `check` is refused unless the file is in `repo` = {@link KEY_CHECK_REPO},
 * reviewed there: it chooses which tool mesher calls with a user's key, and
 * mesher reads it from the file, not from the catalog, so dropping it here
 * would protect no one. The file is left out instead.
 */
export function remoteApiKey(raw, path, { repo = '' } = {}) {
  if (!present(raw)) return { ok: true }
  const bad = (why) => fail(`${path}: "apiKey" ${why}`)
  if (!isPlainObject(raw)) return bad('must be an object.')
  const unknown = Object.keys(raw).filter((key) => !REMOTE_API_KEY_KEYS.has(key))
  if (unknown.length > 0) {
    return bad(`holds only "header", "prefix", "label", "help", "docsUrl", "second" and "check", not ${quoted(unknown)}.`)
  }
  const first = apiKeyHeader(raw, 'apiKey', path)
  if (!first.ok) return first
  if (!present(raw.docsUrl)) return bad('"docsUrl" is required: the https: page that says where to get the key.')
  // As mesher-sdks checks `auth.keyUrl`, which it becomes: the raw string, as
  // the URL parser trims spaces, drops tabs and line breaks and escapes
  // non-ASCII, so a URL it accepts could still be refused there.
  const docsUrl = typeof raw.docsUrl === 'string' ? raw.docsUrl : ''
  let https = false
  try {
    https = new URL(docsUrl).protocol === 'https:'
  } catch {
    // Not a URL: refused below.
  }
  if (!https || docsUrl.length > REMOTE_API_KEY_DOCS_URL_MAX_CHARS || !/^[\x21-\x7E]+$/.test(docsUrl)) {
    return bad(
      `"docsUrl" must be an https: URL of at most ${REMOTE_API_KEY_DOCS_URL_MAX_CHARS} printable ASCII characters, ` +
        'with no spaces: the page that says where to get the key.',
    )
  }
  const second = raw.second
  if (present(second)) {
    const badSecond = (why) => fail(`${path}: "apiKey.second" ${why}`)
    if (!isPlainObject(second)) return badSecond('must be an object.')
    const unknownSecond = Object.keys(second).filter((key) => !REMOTE_API_KEY_SECOND_KEYS.has(key))
    if (unknownSecond.length > 0) return badSecond(`holds only "header", "prefix", "label" and "help", not ${quoted(unknownSecond)}.`)
    const checked = apiKeyHeader(second, 'apiKey.second', path)
    if (!checked.ok) return checked
    if (second.header.toLowerCase() === raw.header.toLowerCase()) {
      return badSecond(`"header" must differ from "apiKey" "header": both are ${JSON.stringify(raw.header)}, ignoring case.`)
    }
  }
  if (!present(raw.check)) return { ok: true }
  const checked = apiKeyCheck(raw.check, path)
  if (!checked.ok) return checked
  // GitHub names are case-insensitive.
  if (repo.toLowerCase() === KEY_CHECK_REPO) return { ok: true }
  return fail(
    `${path}: "apiKey.check" is allowed only in files reviewed in ${KEY_CHECK_REPO}: mesher calls that tool with ` +
      'a user\'s key and reads it from the file itself, so the catalog cannot drop it. Remove "check", or ask there to add it.',
  )
}

/**
 * A remote file's `icons`, as `RemoteFile::checked_icons` and the manifest's
 * `Icon` check them: one to eight, each with an https: URL or a data:image/
 * URI of at most 64 KiB as `src`, and each data: one a safe PNG or SVG. A
 * broken one makes the server refuse the whole file. mesher fetches the
 * https: ones at install, checks them the same way, and refuses the file if
 * none of its icons (nor the server's own) can be kept.
 */
export function remoteIcons(raw, path) {
  const bad = (why) => fail(`${path}: "icons" ${why}`)
  const each = (why) => fail(`${path}: "icons": ${why}`)
  if (!present(raw)) return bad('is required — at least one icon (an https: URL or a data: URI) for the catalog and the host to show.')
  if (!Array.isArray(raw)) return bad('must be an array of icons.')
  if (raw.length === 0) return bad('is required — at least one icon (an https: URL or a data: URI) for the catalog and the host to show.')
  if (raw.length > REMOTE_ICONS_MAX) return bad(`lists ${raw.length} icons, at most ${REMOTE_ICONS_MAX} are allowed.`)
  for (const icon of raw) {
    if (!isPlainObject(icon)) return bad('must be an array of icons.')
    const unknown = Object.keys(icon).filter((key) => !REMOTE_ICON_KEYS.has(key))
    if (unknown.length > 0) return each(`an icon holds only "src", "mimeType", "sizes" and "theme", not ${quoted(unknown)}.`)
    const src = typeof icon.src === 'string' ? icon.src : ''
    if (!(src.startsWith('https://') || src.startsWith('data:image/')) || [...src].length > REMOTE_ICON_SRC_MAX_CHARS) {
      return each(`${JSON.stringify(src.slice(0, 40))} is not an https: URL or a data:image/ URI of at most ${REMOTE_ICON_SRC_MAX_CHARS} characters.`)
    }
    if (icon.mimeType !== undefined && typeof icon.mimeType !== 'string') return each('an icon\'s "mimeType" must be a string.')
    if (icon.sizes !== undefined && !(Array.isArray(icon.sizes) && icon.sizes.every((size) => typeof size === 'string'))) {
      return each('an icon\'s "sizes" must be an array of strings.')
    }
    if (icon.theme !== undefined && icon.theme !== 'light' && icon.theme !== 'dark') return each('an icon\'s "theme" is "light" or "dark".')
  }
  const embedded = dataIcons(raw, path)
  return embedded.ok ? { ok: true } : embedded
}

/**
 * Reads a `remote-connector.json`: where a remote MCP server is, and where
 * the catalog files it.
 *
 * A remote connector is not a wasm component and has no release — the repository
 * is a pointer to somebody's hosted server. `url`, `group` and `category` are
 * required. The url must be `https:`, because the alternative is publishing a
 * catalog row that sends a user's credentials over plaintext; like the server,
 * it takes no fragment.
 *
 * `path` is where the file was read: the root `remote-connector.json` of a
 * repository with the remote topic, or a file an index lists in `remotes`,
 * which has the same shape and rules.
 */
export function parseRemoteFile(source, { path = REMOTE_FILE, repo = '' } = {}) {
  if (source === null || source === undefined) return fail(`No ${path} in this repository.`)

  let doc
  try {
    doc = JSON.parse(source)
  } catch (error) {
    return fail(`${path} is not valid JSON: ${error.message}`)
  }
  if (!isPlainObject(doc)) return fail(`${path} must be a JSON object.`)

  // Trimmed as mesher trims it before parsing, so the row's url is mesher's.
  const url = rustTrim(doc.url)
  let parsed
  try {
    parsed = new URL(url)
  } catch {
    return fail(`${path}: "url" is required — the server's Streamable HTTP endpoint.`)
  }
  if (parsed.protocol !== 'https:') {
    return fail(`${path}: "url" must be https, not "${parsed.protocol.replace(':', '')}".`)
  }
  if (url.includes('#')) return fail(`${path}: "url" must not carry a fragment ("#…").`)

  const filed = filingOf(doc, path, 'the server')
  if (!filed.ok) return filed

  const name = str(doc.name)
  if (doc.name !== undefined && doc.name !== null && !CONNECTOR_ID_RE.test(name)) {
    return fail(`${path}: "${name || '(empty)'}" is not a connector name — a lowercase letter, then lowercase letters, digits or '-'.`)
  }

  const title = remoteText(doc, 'title', REMOTE_TITLE_MAX_CHARS, path)
  if (!title.ok) return title
  const description = remoteText(doc, 'description', REMOTE_DESCRIPTION_MAX_CHARS, path)
  if (!description.ok) return description

  const icons = remoteIcons(doc.icons, path)
  if (!icons.ok) return icons
  const oauth = remoteOAuth(doc.oauth, path)
  if (!oauth.ok) return oauth
  const apiKey = remoteApiKey(doc.apiKey, path, { repo })
  if (!apiKey.ok) return apiKey
  if (present(doc.oauth) && present(doc.apiKey)) {
    return fail(
      `${path}: "apiKey" and "oauth" cannot both be given. Give one of them: "oauth" for a server that signs in ` +
        'with OAuth, "apiKey" for one that takes only a key.',
    )
  }

  const warnings = []
  const unknown = Object.keys(doc).filter((key) => !REMOTE_KEYS.has(key))
  if (unknown.length > 0) {
    warnings.push(`${path} has ${unknown.length > 1 ? 'keys' : 'a key'} the server refuses: ${quoted(unknown)}.`)
  }
  if (!description.text) warnings.push(`${path} has no "description", so the catalog has nothing to say about it.`)

  return {
    ok: true,
    warnings,
    // As mesher writes it once parsed (`https://host` → `https://host/`): the row's `remotes` must match.
    remote: { url: parsed.href, group: filed.group, category: filed.category, name, title: title.text, description: description.text },
  }
}

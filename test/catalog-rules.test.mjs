// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for the readers of a connector repository's documents.
 *
 * Every rule here exists to match one in `crates/domain/src/catalog/` of
 * `agentrq/mesher` or in the SDK's `mesher-manifest` crate, except the
 * listing bar — `icons` and `instructions` are required to be listed, and an
 * index must order its connectors and its remotes alphanumerically — which
 * is this catalog's own rule, stricter than the server on purpose. The
 * error/warning split is the module's point and is asserted directly: a
 * check being a warning and not an error is the thing that keeps a nightly
 * job from declaring a connector broken on behalf of an install it has never
 * seen.
 */

import { test } from 'node:test'
import assert from 'node:assert/strict'

import {
  ACCEPTED_LICENSES,
  BUNDLE_NAME_RE,
  CONNECTOR_ID_RE,
  GROUPS,
  INDEX_FILE,
  INDEX_KEYS,
  INDEX_MAX_BUNDLE_CONNECTORS,
  INDEX_MAX_BUNDLES,
  INDEX_MAX_CONNECTORS,
  INDEX_MAX_REMOTES,
  MANIFEST_FILE,
  MANIFEST_KEYS,
  REMOTE_FILE,
  REMOTE_KEYS,
  REMOTE_OAUTH_KEYS,
  REMOTE_OAUTH_MAX_PARAMS,
  REMOTE_OAUTH_MAX_SCOPES,
  REMOTE_OAUTH_TEXT_MAX_CHARS,
  REMOTE_API_KEY_CHECK_ARGUMENTS_MAX_BYTES,
  REMOTE_API_KEY_CHECK_KEYS,
  REMOTE_API_KEY_CHECK_TOOL_MAX_CHARS,
  REMOTE_API_KEY_DOCS_URL_MAX_CHARS,
  REMOTE_API_KEY_HEADER_MAX_CHARS,
  REMOTE_API_KEY_HELP_MAX_CHARS,
  REMOTE_API_KEY_KEYS,
  REMOTE_API_KEY_LABEL_MAX_CHARS,
  REMOTE_API_KEY_PREFIX_MAX_CHARS,
  REMOTE_API_KEY_RESERVED_HEADERS,
  REMOTE_API_KEY_SECOND_KEYS,
  checkTogether,
  isAcceptedLicense,
  licenseReason,
  parseCategoryIndex,
  parseClassification,
  parseFilePath,
  parseIndex,
  parseManifest,
  parseRemoteFile,
  remoteApiKey,
  KEY_CHECK_REPO,
  REMOTE_ICON_KEYS,
  REMOTE_ICONS_MAX,
  REMOTE_ICON_SRC_MAX_CHARS,
} from '../scripts/catalog-rules.mjs'

/** The smallest manifest the catalog lists. */
function manifest(overrides = {}) {
  return JSON.stringify({
    manifestVersion: 1,
    mcpVersion: '2026-07-28',
    name: 'gmail',
    group: 'productivity',
    category: 'email',
    version: '0.1.0',
    description: 'Reads Gmail threads.',
    instructions: 'Search threads with listThreads, then read one with getThread.',
    icons: [{ src: 'data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=', mimeType: 'image/svg+xml', sizes: ['any'] }],
    tools: [{ name: 'listThreads' }],
    ...overrides,
  })
}

const parse = (overrides) => parseManifest(manifest(overrides))

/** A root index of one category, productivity/email. */
const index = (overrides = {}) =>
  JSON.stringify({ manifestVersion: 1, group: 'productivity', category: 'email', connectors: [{ manifest: 'gmail/manifest.json' }], ...overrides })

/** A root index of category indexes. */
const linking = (categories, overrides = {}) => JSON.stringify({ manifestVersion: 1, categories, ...overrides })
const link = (group, category, path) => ({ group, category, index: path })

const listed = (source) => parseIndex(source).index.sections[0]

test('the accepted licences are MIT and Apache-2.0', () => {
  assert.deepEqual([...ACCEPTED_LICENSES].sort(), ['Apache-2.0', 'MIT'])

  for (const id of ['MIT', 'Apache-2.0']) {
    assert.equal(isAcceptedLicense(id), true, id)
  }
})

test('anything else, or nothing at all, is not accepted', () => {
  for (const id of ['GPL-3.0', 'AGPL-3.0', 'AGPL-3.0-only', 'AGPL-3.0-or-later', 'BSD-3-Clause', 'UNLICENSED', 'NOASSERTION', '', null, undefined]) {
    assert.equal(isAcceptedLicense(id), false, String(id))
  }
})

test('licenseReason tells the author what would be accepted', () => {
  assert.match(licenseReason(''), /No licence GitHub can identify/)
  assert.match(licenseReason('NOASSERTION'), /No licence GitHub can identify/)
  assert.match(licenseReason('GPL-3.0'), /Licensed as "GPL-3.0"/)
  assert.match(licenseReason('GPL-3.0'), /under Apache-2\.0, MIT\.$/)
})

test('the groups and categories are the SDK taxonomy, in its order', () => {
  assert.deepEqual([...GROUPS.keys()], ['productivity', 'sales-marketing', 'finance', 'commerce', 'ai', 'software', 'data', 'travel', 'utilities', 'social-media'])
  assert.deepEqual(GROUPS.get('productivity'), ['documents', 'cloud-storage', 'email', 'communication', 'calendar', 'project-management', 'customer-support', 'hr', 'automation'])
  assert.deepEqual(GROUPS.get('sales-marketing'), ['crm', 'marketing'])
  assert.deepEqual(GROUPS.get('finance'), ['payments', 'finance', 'crypto'])
  assert.deepEqual(GROUPS.get('commerce'), ['ecommerce', 'local-business', 'real-estate'])
  assert.deepEqual(GROUPS.get('ai'), ['ai', 'video-audio', 'design', 'machine-learning'])
  assert.deepEqual(GROUPS.get('software'), ['developer-tools', 'cloud-platforms', 'databases', 'security', 'search', 'iot'])
  assert.deepEqual(GROUPS.get('data'), ['government-legal', 'health', 'education', 'news'])
  assert.deepEqual(GROUPS.get('travel'), ['travel', 'entertainment'])
  assert.deepEqual(GROUPS.get('utilities'), ['utilities'])
  assert.deepEqual(GROUPS.get('social-media'), ['social-media'])
})

test('a classification is a group and one of its own categories, said as taxonomy.rs says it', () => {
  assert.deepEqual(parseClassification('ai', 'ai'), { ok: true, group: 'ai', category: 'ai', filed: 'ai/ai' })
  assert.equal(
    parseClassification('games', 'ai').reason,
    '"games" is not a group: use one of productivity, sales-marketing, finance, commerce, ai, software, data, travel, utilities, social-media.',
  )
  assert.equal(parseClassification('finance', 'email').reason, '"email" is not a category of finance: use one of payments, finance, crypto.')
  assert.match(parseClassification(7, 'ai').reason, /^7 is not a group/)
  assert.match(parseClassification(undefined, 'ai').reason, /^null is not a group/)
  assert.match(parseClassification('ai', null).reason, /^null is not a category of ai/)
})

test('a file path stays inside the repository', () => {
  assert.equal(parseFilePath('gmail/manifest.json').path, 'gmail/manifest.json')
  assert.equal(parseFilePath('manifest.json').path, 'manifest.json')

  for (const bad of ['../secrets.json', 'a//b.json', './a.json', 'a/../b.json', '']) {
    assert.equal(parseFilePath(bad).ok, false, bad)
  }
})

test('a file path is a path, and ends in .json', () => {
  assert.match(parseFilePath('gmail/manifest.yaml').reason, /must end in "\.json"/)
  assert.match(parseFilePath('gm ail/manifest.json').reason, /letters, digits/)
  assert.match(parseFilePath(`${'a'.repeat(260)}.json`).reason, /1 to 256 characters/)
})

test('a repository without an index is not listed', () => {
  for (const source of [null, undefined]) {
    const parsed = parseIndex(source)
    assert.equal(parsed.ok, false)
    assert.equal(parsed.reason, 'No mesher-manifest.json in this repository: the catalog lists a repository by its index.')
  }
})

test('a root of one category lists the manifests, in the order it gives them', () => {
  const parsed = parseIndex(index({ connectors: [{ manifest: 'drive/manifest.json' }, { manifest: 'gmail/manifest.json' }] }))
  assert.deepEqual(parsed.warnings, [])
  assert.deepEqual(parsed.index.sections, [
    { group: 'productivity', category: 'email', manifests: ['drive/manifest.json', 'gmail/manifest.json'], remotes: [] },
  ])
  assert.deepEqual(parsed.index.bundles, [])
})

test('a root names its group and category, from the table', () => {
  const unfiled = JSON.stringify({ manifestVersion: 1, connectors: [{ manifest: 'a.json' }] })
  assert.equal(parseIndex(unfiled).reason, 'mesher-manifest.json: name a "group" and a "category", or link to category indexes under "categories".')
  assert.match(parseIndex(index({ category: undefined })).reason, /name a "group" and a "category"/)
  assert.match(parseIndex(index({ group: 'games' })).reason, /^mesher-manifest\.json: "games" is not a group: use one of/)
  assert.match(parseIndex(index({ category: 'ai' })).reason, /^mesher-manifest\.json: "ai" is not a category of productivity/)
})

test('an index must list its connectors in alphanumeric order', () => {
  const sorted = parseIndex(index({ connectors: [{ manifest: 'drive/manifest.json' }, { manifest: 'gmail/manifest.json' }] }))
  assert.equal(sorted.ok, true)

  const reversed = parseIndex(index({ connectors: [{ manifest: 'gmail/manifest.json' }, { manifest: 'drive/manifest.json' }] }))
  assert.match(reversed.reason, /"drive\/manifest.json" is listed after "gmail\/manifest.json"/)
  assert.match(reversed.reason, /alphanumeric order/)

  // Ordering is by manifest path, code-point by code-point: the '-' in
  // "github-pat" sorts before the '/' in "github/", so "github-pat" first.
  const prefixed = parseIndex(index({ connectors: [{ manifest: 'github-pat/manifest.json' }, { manifest: 'github/manifest.json' }] }))
  assert.equal(prefixed.ok, true)
  const unprefixed = parseIndex(index({ connectors: [{ manifest: 'github/manifest.json' }, { manifest: 'github-pat/manifest.json' }] }))
  assert.match(unprefixed.reason, /alphanumeric order/)
})

test('an index must be version 1, and list at least one connector or remote server', () => {
  assert.match(parseIndex('{').reason, /not valid JSON/)
  assert.match(parseIndex('[]').reason, /must be a JSON object/)
  assert.match(parseIndex(index({ manifestVersion: 2 })).reason, /"manifestVersion" must be 1, not 2/)
  assert.match(parseIndex(JSON.stringify({ connectors: [] })).reason, /"manifestVersion" must be 1, not null/)
  assert.equal(parseIndex(index({ connectors: [] })).reason, 'mesher-manifest.json: productivity/email lists no connector and no remote server.')
  assert.match(parseIndex(index({ connectors: null, remotes: [] })).reason, /lists no connector and no remote server/)
  assert.match(parseIndex(index({ connectors: 'gmail' })).reason, /"connectors" must be an array/)
  assert.equal(parseIndex(index({ connectors: [], remotes: [{ file: 'r.json' }] })).ok, true, 'remote servers alone are enough')
})

test('a category lists at most a thousand connectors', () => {
  const connectors = Array.from({ length: INDEX_MAX_CONNECTORS + 1 }, (_, i) => ({ manifest: `c${String(i).padStart(4, '0')}/manifest.json` }))
  assert.equal(parseIndex(index({ connectors })).reason, 'mesher-manifest.json: lists 1001 connectors, at most 1000 are allowed.')
  assert.equal(parseIndex(index({ connectors: connectors.slice(0, INDEX_MAX_CONNECTORS) })).ok, true, 'a thousand is fine')
})

test('an index refuses a bad entry, a bad path, or the same path twice', () => {
  assert.match(parseIndex(index({ connectors: ['gmail/manifest.json'] })).reason, /"connectors" holds an entry that is not an object/)
  assert.match(parseIndex(index({ connectors: [{ manifest: '../x.json' }] })).reason, /no empty, "\." or "\.\." segment/)
  assert.equal(
    parseIndex(index({ connectors: [{ manifest: 'a/manifest.json' }, { manifest: 'a/manifest.json' }] })).reason,
    'mesher-manifest.json: "a/manifest.json" is listed twice.',
  )
  assert.match(
    parseIndex(index({ connectors: [{ manifest: 'a.json', wasm: 'x' }] })).reason,
    /a "connectors" entry holds only "manifest", not "wasm"/,
  )
})

test('a root of category indexes links to each, and lists nothing itself', () => {
  const parsed = parseIndex(
    linking(
      [link('ai', 'ai', 'connectors/ai/ai/mesher-manifest.json'), link('productivity', 'cloud-storage', 'remote-connectors/storage.json')],
      { $schema: 'https://mesher.sh/schemas/mesher-manifest/v1.json', bundles: [{ name: 'models', connectors: ['openai'] }] },
    ),
  )
  assert.deepEqual(parsed.warnings, [])
  assert.deepEqual(parsed.index.sections, [
    { group: 'ai', category: 'ai', index: 'connectors/ai/ai/mesher-manifest.json' },
    { group: 'productivity', category: 'cloud-storage', index: 'remote-connectors/storage.json' },
  ])
  assert.equal(parsed.index.bundles[0].name, 'models')
})

test('a root of category indexes is refused, with index.rs reasons, when it breaks the rules', () => {
  const reason = (source) => parseIndex(source).reason
  const atRoot = 'mesher-manifest.json: an index with "categories" lists its connectors and remote servers in their category indexes, not at the root.'
  const ai = [link('ai', 'ai', 'ai.json')]
  assert.equal(reason(linking([])), 'mesher-manifest.json: "categories" is empty.')
  assert.equal(reason(linking('ai.json')), 'mesher-manifest.json: "categories" must be an array.')
  assert.equal(reason(linking(ai, { group: 'ai', category: 'ai' })), atRoot)
  assert.equal(reason(linking(ai, { category: 'ai' })), atRoot)
  assert.equal(reason(linking(ai, { connectors: [{ manifest: 'a.json' }] })), atRoot)
  assert.equal(reason(linking(ai, { remotes: [{ file: 'a.json' }] })), atRoot)
  assert.equal(parseIndex(linking(ai, { connectors: [], remotes: [] })).ok, true, 'empty lists list nothing')
  assert.match(reason(linking(['ai.json'])), /"categories" holds an entry that is not an object/)
  assert.match(reason(linking([{ ...link('ai', 'ai', 'ai.json'), title: 'AI' }])), /a "categories" entry holds only "group", "category" and "index", not "title"/)
  assert.equal(reason(linking([link('ai', 'crm', 'ai.json')])), 'mesher-manifest.json: categories: "crm" is not a category of ai: use one of ai, video-audio, design, machine-learning.')
  assert.equal(reason(linking([link('ai', 'ai', 'a.json'), link('ai', 'ai', 'b.json')])), 'mesher-manifest.json: ai/ai is listed twice.')
  assert.equal(reason(linking([link('ai', 'ai', 'a.json'), link('ai', 'design', 'a.json')])), 'mesher-manifest.json: "a.json" cannot be a category index here.')
  assert.equal(reason(linking([link('ai', 'ai', 'mesher-manifest.json')])), 'mesher-manifest.json: "mesher-manifest.json" cannot be a category index here.')
  assert.match(reason(linking([link('ai', 'ai', '../a.json')])), /^mesher-manifest\.json: "\.\.\/a\.json" is not a file path/)
  assert.match(reason(linking([{ group: 'ai', category: 'ai' }])), /"\(empty\)" is not a file path/)
})

const categoryIndex = (overrides = {}) =>
  JSON.stringify({ manifestVersion: 1, group: 'ai', category: 'ai', connectors: [{ manifest: 'connectors/ai/ai/openai/manifest.json' }], ...overrides })
const AI = { path: 'connectors/ai/ai/mesher-manifest.json', group: 'ai', category: 'ai' }

test('a category index lists what is filed in its category', () => {
  const parsed = parseCategoryIndex(categoryIndex({ remotes: [{ file: 'remote-connectors/ai/ai/docs/remote-connector.json' }] }), AI)
  assert.equal(parsed.ok, true)
  assert.deepEqual(parsed.warnings, [])
  assert.deepEqual(parsed.category, {
    group: 'ai',
    category: 'ai',
    manifests: ['connectors/ai/ai/openai/manifest.json'],
    remotes: ['remote-connectors/ai/ai/docs/remote-connector.json'],
  })
  assert.deepEqual(parseCategoryIndex(categoryIndex({ bundles: [] }), AI).ok, true, 'an empty bundles list declares none')
})

test('a category index is filed as its link says, links to nothing and declares no bundles', () => {
  const reason = (source, at = AI) => parseCategoryIndex(source, at).reason
  assert.equal(reason(null), 'mesher-manifest.json: the category index connectors/ai/ai/mesher-manifest.json of ai/ai does not exist.')
  assert.equal(
    reason(categoryIndex(), { ...AI, category: 'design' }),
    'connectors/ai/ai/mesher-manifest.json: the category index of ai/design is filed under ai/ai.',
  )
  assert.match(reason(categoryIndex({ group: 'software', category: 'search' })), /is filed under software\/search\.$/)
  const linksOut = 'connectors/ai/ai/mesher-manifest.json: the category index of ai/ai links to no categories and declares no bundles.'
  assert.equal(reason(categoryIndex({ categories: [] })), linksOut)
  assert.equal(reason(categoryIndex({ bundles: [{ name: 'b', connectors: ['a'] }] })), linksOut)
  assert.match(reason('"x"'), /^connectors\/ai\/ai\/mesher-manifest\.json must be a JSON object/)
  assert.match(reason('{'), /^connectors\/ai\/ai\/mesher-manifest\.json is not valid JSON/)
  assert.match(reason(categoryIndex({ manifestVersion: 2 })), /"manifestVersion" must be 1, not 2/)
  assert.match(reason(categoryIndex({ connectors: [] })), /^connectors\/ai\/ai\/mesher-manifest\.json: ai\/ai lists no connector and no remote server/)
  assert.match(reason(categoryIndex({ group: undefined })), /name a "group" and a "category"/)
  assert.match(parseCategoryIndex(categoryIndex({ extra: 1 }), AI).warnings[0], /^connectors\/ai\/ai\/mesher-manifest\.json has a key the server does not know: "extra"/)
})

test('the categories of a repository are checked together', () => {
  const category = (prefix, connectors, remotes) => ({
    group: 'ai',
    category: prefix,
    manifests: Array.from({ length: connectors }, (_, i) => `${prefix}/c${i}.json`),
    remotes: Array.from({ length: remotes }, (_, i) => `${prefix}/r${i}.json`),
  })
  const half = INDEX_MAX_CONNECTORS / 2
  assert.deepEqual(checkTogether([category('ai', half, 1), category('design', half, 1)]), { ok: true })
  assert.equal(
    checkTogether([category('ai', half + 1, 0), category('design', half, 0)]).reason,
    'mesher-manifest.json: its categories list 1001 connectors, at most 1000 are allowed.',
  )
  assert.equal(
    checkTogether([category('ai', 0, INDEX_MAX_REMOTES / 2 + 1), category('design', 0, INDEX_MAX_REMOTES / 2)]).reason,
    'mesher-manifest.json: its categories list 1001 remote servers, at most 1000 are allowed.',
  )
  const twice = [category('ai', 2, 0), { ...category('design', 0, 0), remotes: ['ai/c1.json'] }]
  assert.equal(checkTogether(twice).reason, 'mesher-manifest.json: "ai/c1.json" is listed in two categories.')
})

test('bundles are named as a user\'s bundle is, and list the connectors in them', () => {
  const parsed = parseIndex(index({ bundles: [{ name: 'google', title: ' Google ', description: 'Mail', icons: [{ src: 'https://x.test/i.svg' }], connectors: ['gmail', 'drive'] }] }))
  assert.deepEqual(parsed.index.bundles, [{ name: 'google', title: 'Google', description: 'Mail', connectors: ['gmail', 'drive'] }])

  const untitled = parseIndex(index({ bundles: [{ name: 'google', connectors: ['gmail'] }] }))
  assert.equal(untitled.index.bundles[0].title, 'google', 'the name stands in when there is no title')
  assert.equal(untitled.index.bundles[0].description, '')
  assert.equal(BUNDLE_NAME_RE.test('aimodels2'), true)
  assert.equal(BUNDLE_NAME_RE.test('ai-models'), false)
})

test('a bundle is refused with a reason rather than dropped', () => {
  const bad = (bundles) => parseIndex(index({ bundles })).reason
  const crowd = Array.from({ length: INDEX_MAX_BUNDLE_CONNECTORS + 1 }, (_, i) => `c${i}`)
  assert.match(bad('google'), /"bundles" must be an array/)
  assert.match(bad(['google']), /not a bundle/)
  assert.equal(bad([{ name: 'Google', connectors: ['gmail'] }]), 'mesher-manifest.json: bundles: "Google" is not a bundle name: use 1 to 32 lowercase letters and digits.')
  assert.match(bad([{ name: 'ai-models', connectors: ['gmail'] }]), /"ai-models" is not a bundle name/)
  assert.match(bad([{ connectors: ['gmail'] }]), /bundles: "" is not a bundle name/)
  assert.match(bad([{ name: 'g', connectors: ['gmail'], extra: 1 }]), /a bundle holds only "name", "title", "description", "icons" and "connectors", not "extra"/)
  assert.equal(bad([{ name: 'g', connectors: ['gmail'] }, { name: 'g', connectors: ['drive'] }]), 'mesher-manifest.json: bundle "g" is declared twice.')
  assert.match(bad([{ name: 'g', title: ' ', connectors: ['gmail'] }]), /bundle "g": " " is not a bundle title: use 1 to 32 characters/)
  assert.match(bad([{ name: 'g', title: 'x'.repeat(33), connectors: ['gmail'] }]), /is not a bundle title/)
  assert.match(bad([{ name: 'g', title: 'a\nb', connectors: ['gmail'] }]), /is not a bundle title/)
  assert.match(bad([{ name: 'g', title: 7, connectors: ['gmail'] }]), /bundle "g": 7 is not a bundle title/)
  assert.match(bad([{ name: 'g', connectors: ['gmail'], description: 7 }]), /bundle "g": its description must be text/)
  assert.match(bad([{ name: 'g', connectors: ['gmail'], description: 'x'.repeat(4097) }]), /bundle "g": its description is too long/)
  assert.match(bad([{ name: 'g', connectors: ['gmail'], icons: [{ src: 'http://x.test/i.png' }] }]), /bundle "g": an icon src must be an https: URL or a data: URI/)
  assert.match(bad([{ name: 'g', connectors: ['gmail'], icons: [{}] }]), /an icon src must be/)
  assert.match(bad([{ name: 'g', connectors: ['gmail'], icons: 'x' }]), /an icon src must be/)
  assert.match(bad([{ name: 'g', connectors: [] }]), /bundle "g": list 1 to 100 connectors/)
  assert.match(bad([{ name: 'g' }]), /bundle "g": list 1 to 100 connectors/)
  assert.match(bad([{ name: 'g', connectors: crowd }]), /bundle "g": list 1 to 100 connectors/)
  assert.match(bad([{ name: 'g', connectors: ['Gmail'] }]), /bundle "g": "Gmail" is not a connector name/)
  assert.match(bad([{ name: 'g', connectors: [7] }]), /bundle "g": 7 is not a connector name/)
  assert.match(bad([{ name: 'g', connectors: ['gmail', 'gmail'] }]), /bundle "g": gmail is listed twice/)
  assert.equal(
    bad(Array.from({ length: INDEX_MAX_BUNDLES + 1 }, (_, i) => ({ name: `b${i}`, connectors: ['gmail'] }))),
    'mesher-manifest.json: declares 21 bundles, at most 20 are allowed.',
  )
  assert.equal(parseIndex(index({ bundles: [{ name: 'g', icons: [], connectors: ['gmail'], description: null, title: null }] })).ok, true)
})

test('a key the server does not know in an index is a warning', () => {
  const parsed = parseIndex(index({ extra: 1 }))
  assert.equal(parsed.ok, true)
  assert.match(parsed.warnings[0], /a key the server does not know: "extra"/)
  assert.match(parseIndex(index({ extra: 1, other: 2 })).warnings[0], /keys the server does not know: "extra", "other"/)
  assert.equal(parseIndex(index({ $schema: 'https://x' })).warnings.length, 0, 'the schema link is a known key')
})

test('the known index keys are the ones index.rs declares', () => {
  assert.deepEqual([...INDEX_KEYS].sort(), ['$schema', 'bundles', 'categories', 'category', 'connectors', 'group', 'manifestVersion', 'remotes'])
  assert.deepEqual(parseIndex(index({ remotes: [] })).warnings, [], 'remotes is no unknown key')
})

const remote = (file) => ({ file })

test('an index lists remote server files, in the order it gives them', () => {
  const parsed = parseIndex(index({ remotes: [remote('remote-connectors/a/remote-connector.json'), remote('remote-connectors/b/remote-connector.json')] }))
  assert.equal(parsed.ok, true)
  assert.deepEqual(parsed.warnings, [])
  assert.deepEqual(listed(index({ remotes: [remote('remote-connectors/a/remote-connector.json')] })).remotes, ['remote-connectors/a/remote-connector.json'])
  assert.deepEqual(parsed.index.sections[0].manifests, ['gmail/manifest.json'])
})

test('an index without remotes lists none', () => {
  assert.deepEqual(listed(index()).remotes, [])
})

test('an index must list its remotes in alphanumeric order', () => {
  const reversed = parseIndex(index({ remotes: [remote('b/remote.json'), remote('a/remote.json')] }))
  assert.equal(reversed.ok, false)
  assert.match(reversed.reason, /"a\/remote.json" is listed after "b\/remote.json", but remotes must be listed in alphanumeric order/)
  // Each list is ordered on its own: a remote may sort before a connector.
  assert.equal(parseIndex(index({ remotes: [remote('a/remote.json')] })).ok, true)
})

test('a category lists at most a thousand remote servers', () => {
  const remotes = Array.from({ length: INDEX_MAX_REMOTES + 1 }, (_, i) => remote(`r${String(i).padStart(4, '0')}/remote.json`))
  assert.equal(parseIndex(index({ remotes })).reason, 'mesher-manifest.json: lists 1001 remote servers, at most 1000 are allowed.')
  assert.equal(parseIndex(index({ remotes: remotes.slice(0, INDEX_MAX_REMOTES) })).ok, true, 'a thousand is fine')
})

test('an index refuses a bad remotes list, a bad entry or a bad path', () => {
  const bad = (remotes) => parseIndex(index({ remotes })).reason
  assert.match(bad('r.json'), /"remotes" must be an array/)
  assert.match(bad(['r.json']), /"remotes" holds an entry that is not an object/)
  assert.match(bad([{}]), /"\(empty\)" is not a file path/)
  assert.match(bad([remote('../r.json')]), /"\.\.\/r\.json" is not a file path: no empty, "\." or "\.\." segment/)
  assert.match(bad([remote('r.yaml')]), /must end in "\.json"/)
  assert.match(bad([remote('r r.json')]), /letters, digits/)
})

test('a remotes entry holds only "file"', () => {
  const reason = parseIndex(index({ remotes: [{ file: 'r.json', url: 'https://x.test' }] })).reason
  assert.match(reason, /a "remotes" entry holds only "file", not "url"/)
  const two = parseIndex(index({ remotes: [{ file: 'r.json', url: 'x', name: 'y' }] })).reason
  assert.match(two, /not "url", "name"/)
})

test('an index lists no path twice, across connectors and remotes together', () => {
  assert.match(parseIndex(index({ remotes: [remote('r.json'), remote('r.json')] })).reason, /"r\.json" is listed twice/)
  assert.match(parseIndex(index({ remotes: [remote('gmail/manifest.json')] })).reason, /"gmail\/manifest\.json" is listed twice/)
})

test('a minimal manifest parses, and is reduced to what the catalog shows', () => {
  const parsed = parse()
  assert.equal(parsed.ok, true)
  assert.deepEqual(parsed.warnings, [])
  assert.equal(parsed.manifest.name, 'gmail')
  assert.equal(parsed.manifest.group, 'productivity')
  assert.equal(parsed.manifest.category, 'email')
  assert.equal(parsed.manifest.title, 'gmail', 'the name stands in when there is no title')
  assert.deepEqual(parsed.manifest.tools, ['listThreads'])
  assert.equal(parsed.manifest.icons, 1)
  assert.equal(parsed.manifest.skills, false)
  assert.equal(parsed.manifest.auth, '')
})

test('a manifest carries the fields a row shows', () => {
  const parsed = parse({
    title: 'Gmail',
    websiteUrl: 'https://mail.google.com',
    skills: true,
    auth: { type: 'oauth2' },
    inputs: [{ name: 'label' }],
  })
  assert.equal(parsed.manifest.title, 'Gmail')
  assert.equal(parsed.manifest.websiteUrl, 'https://mail.google.com')
  assert.equal(parsed.manifest.skills, true)
  assert.equal(parsed.manifest.auth, 'oauth2')
  assert.equal(parsed.manifest.inputs, 1)
})

test('an auth block with no type still says the connector authenticates', () => {
  assert.equal(parse({ auth: {} }).manifest.auth, 'yes')
})

test('a missing manifest is reported by the path it was looked for at', () => {
  assert.match(parseManifest(null).reason, new RegExp(`No ${MANIFEST_FILE}`))
  assert.match(parseManifest(undefined, { path: 'gmail/manifest.json' }).reason, /No gmail\/manifest.json/)
})

test('the fields the server requires are errors when missing', () => {
  assert.match(parseManifest('{').reason, /not valid JSON/)
  assert.match(parseManifest('7').reason, /must be a JSON object/)
  assert.match(parse({ manifestVersion: 2 }).reason, /"manifestVersion" must be 1, not 2/)
  assert.match(parse({ name: 'Gmail' }).reason, /is not a connector name/)
  assert.match(parse({ name: undefined }).reason, /"\(none\)" is not a connector name/)
  assert.match(parse({ version: '' }).reason, /"version" is required/)
  assert.match(parse({ mcpVersion: undefined }).reason, /"mcpVersion" is required/)
})

test('a manifest is filed under a group and one of its categories (the classification rule)', () => {
  assert.match(parse({ group: undefined }).reason, /^manifest\.json: "group" and "category" are required/)
  assert.match(parse({ category: null }).reason, /"group" and "category" are required/)
  assert.match(parse({ group: 'games' }).reason, /^manifest\.json: "games" is not a group: use one of productivity/)
  assert.match(parse({ category: 'ai' }).reason, /^manifest\.json: "ai" is not a category of productivity/)
  assert.deepEqual(parse({ group: 'ai', category: 'video-audio' }).manifest.category, 'video-audio')
})

test('a connector name is an address, as connector_id.rs defines it', () => {
  for (const name of ['g', 'gmail', 'gmail-2', `a${'b'.repeat(62)}`]) {
    assert.equal(CONNECTOR_ID_RE.test(name), true, name)
  }
  for (const name of ['', '2gmail', '-gmail', 'Gmail', 'gmail_2', `a${'b'.repeat(63)}`]) {
    assert.equal(CONNECTOR_ID_RE.test(name), false, name)
  }
})

test('an unknown manifest key is a warning, although the server refuses it today', () => {
  const parsed = parse({ surfaces: ['panel'] })
  assert.equal(parsed.ok, true, 'a nightly job is the wrong thing to be making that call for an install it has never seen')
  assert.match(parsed.warnings[0], /a key the server does not know: "surfaces"/)
  assert.match(parsed.warnings[0], /Today's server refuses/)
  assert.match(parse({ a: 1, b: 2 }).warnings[0], /keys the server does not know: "a", "b"/)
})

test('the known manifest keys are the ones manifest.rs declares', () => {
  for (const key of ['$schema', 'manifestVersion', 'mcpVersion', 'name', 'group', 'category', 'title', 'version', 'description', 'instructions', 'websiteUrl', 'icons', 'tools', 'resources', 'resourceTemplates', 'prompts', 'skills', 'auth', 'inputs', 'permissions', 'limits', 'remote', 'workflow']) {
    assert.equal(MANIFEST_KEYS.has(key), true, key)
  }
  assert.equal(MANIFEST_KEYS.size, 23)
})

test('a connector with no icon is not listed', () => {
  assert.match(parse({ icons: [] }).reason, /"icons" is required/)
  assert.match(parse({ icons: undefined }).reason, /"icons" is required/)
  assert.match(parse({ icons: [{ mimeType: 'image/svg+xml' }] }).reason, /every "icons" entry needs a "src"/)
  assert.match(parse({ icons: [{ src: 'https://x.test/i.png' }] }).reason, /"icons" needs a data: icon \(PNG or SVG\) — mesher does not fetch a component's https: icons/)
  assert.match(
    parse({ icons: [{ src: 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg" onload="x()"/>' }] }).reason,
    /"icons": "data:image\/svg\+xml,<svg xmlns=\\"http:\/\/ww" is not a safe icon: an SVG icon may not use the attribute onload \(on <svg>\)\.$/,
  )
  assert.match(parse({ icons: [{ src: 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg"/>', mimeType: 'image/png' }] }).reason, /mimeType "image\/png" is not the data: URI's "image\/svg\+xml"/)
})

test('a connector with no instructions is not listed', () => {
  assert.match(parse({ instructions: '' }).reason, /"instructions" is required/)
  assert.match(parse({ instructions: undefined }).reason, /"instructions" is required/)
})

test('a thin listing is warned about, not refused', () => {
  const parsed = parseManifest(
    JSON.stringify({
      manifestVersion: 1,
      mcpVersion: '2026-07-28',
      name: 'gmail',
      group: 'productivity',
      category: 'email',
      version: '0.1.0',
      icons: [{ src: 'data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=', mimeType: 'image/svg+xml', sizes: ['any'] }],
      instructions: 'Do gmail things.',
    }),
  )
  assert.equal(parsed.ok, true)
  const text = parsed.warnings.join('\n')
  assert.match(text, /no "description"/)
  assert.match(text, /declares no tools/)
})

test('a connector with no tools is fine when it is a remote or a workflow', () => {
  for (const extra of [{ remote: { url: 'https://x.test/mcp' } }, { workflow: { steps: [] } }]) {
    const parsed = parse({ tools: [], ...extra })
    assert.doesNotMatch(parsed.warnings.join('\n'), /declares no tools/)
  }
  assert.equal(parse({ remote: { url: 'https://x.test/mcp' } }).manifest.remote, true)
  assert.equal(parse({ workflow: { steps: [] } }).manifest.workflow, true)
})

/** A remote file, filed under productivity/cloud-storage. */
const remoteDoc = (overrides = {}) => JSON.stringify({ url: 'https://x.test', group: 'productivity', category: 'cloud-storage', icons: [{ src: 'https://x.test/icon.png' }], ...overrides })

test('a remote file needs an https url and its filing, and nothing else', () => {
  const parsed = parseRemoteFile(remoteDoc({ url: 'https://mcp.example.com/mcp', name: 'example', title: 'Example', description: 'Does things.' }))
  assert.equal(parsed.ok, true)
  assert.deepEqual(parsed.warnings, [])
  assert.deepEqual(parsed.remote, {
    url: 'https://mcp.example.com/mcp',
    group: 'productivity',
    category: 'cloud-storage',
    name: 'example',
    title: 'Example',
    description: 'Does things.',
  })

  const bare = parseRemoteFile(remoteDoc({ url: 'https://mcp.example.com/mcp' }))
  assert.equal(bare.ok, true)
  assert.match(bare.warnings.join('\n'), /no "description"/)
  assert.deepEqual([...REMOTE_KEYS], ['url', 'group', 'category', 'name', 'title', 'description', 'icons', 'oauth', 'apiKey'])
})

test('a remote file\'s url is written as mesher reads it, so the row offers it', () => {
  // mesher parses the url, then looks it up in the row's `remotes`.
  const url = (written) => parseRemoteFile(remoteDoc({ url: written })).remote.url
  assert.equal(url('https://mcp.betterstack.com'), 'https://mcp.betterstack.com/')
  assert.equal(url('https://MCP.Example.com:443/mcp'), 'https://mcp.example.com/mcp')
  assert.equal(url('https://mcp.example.com/mcp/?toolsets=core'), 'https://mcp.example.com/mcp/?toolsets=core')
  // Trimmed as Rust trims (White_Space), then parsed as the url crate parses.
  assert.equal(url(' https://x.test/a\n'), 'https://x.test/a')
  assert.equal(url('https://x.test/a﻿'), 'https://x.test/a%EF%BB%BF')
  assert.equal(parseRemoteFile(remoteDoc({ url: '﻿https://x.test/a' })).ok, false)
})

test('a remote file may say how to sign in, as mesher reads its oauth', () => {
  const oauth = { scopes: ['mail.read', 'mail.send'], extraAuthParams: { access_type: 'offline' }, clientSecretRequired: true }
  const parsed = parseRemoteFile(remoteDoc({ oauth }))
  assert.equal(parsed.ok, true)
  assert.deepEqual(parsed.warnings.filter((w) => /refuses/.test(w)), [])
  assert.equal('oauth' in parsed.remote, false, 'the row keeps its shape')
  assert.equal(parseRemoteFile(remoteDoc({ oauth: {} })).ok, true)
  assert.equal(parseRemoteFile(remoteDoc({ oauth: null })).ok, true)
  assert.deepEqual([...REMOTE_OAUTH_KEYS], ['scopes', 'extraAuthParams', 'clientSecretRequired'])

  const reason = (value) => parseRemoteFile(remoteDoc({ oauth: value })).reason
  const many = (n) => Array.from({ length: n }, (_, i) => String(i))
  const cases = [
    ['x', /"oauth" must be an object\.$/],
    [{ scope: [] }, /"oauth" holds only "scopes", "extraAuthParams" and "clientSecretRequired", not "scope"\.$/],
    [{ scopes: 'a' }, /"scopes" must be an array of strings/],
    [{ scopes: many(REMOTE_OAUTH_MAX_SCOPES + 1) }, /asks for 65 scopes, at most 64 are allowed/],
    [{ scopes: ['a b'] }, /scope "a b" must be 1 to 256 characters without spaces/],
    [{ scopes: [''] }, /scope "" must be/],
    [{ scopes: [7] }, /scope 7 must be/],
    [{ scopes: ['x'.repeat(REMOTE_OAUTH_TEXT_MAX_CHARS + 1)] }, /without spaces/],
    [{ scopes: ['a', 'a'] }, /scope "a" is listed twice/],
    [{ extraAuthParams: [] }, /"extraAuthParams" must be an object of strings/],
    [{ extraAuthParams: Object.fromEntries(many(REMOTE_OAUTH_MAX_PARAMS + 1).map((k) => [k, 'v'])) }, /sets 17 extraAuthParams, at most 16 are allowed/],
    [{ extraAuthParams: { 'a b': 'v' } }, /extraAuthParams "a b" needs a name without spaces/],
    [{ extraAuthParams: { a: '' } }, /extraAuthParams "a" needs/],
    [{ extraAuthParams: { a: 1 } }, /extraAuthParams "a" needs/],
    [{ extraAuthParams: { a: 'v'.repeat(REMOTE_OAUTH_TEXT_MAX_CHARS + 1) } }, /extraAuthParams "a" needs/],
    [{ clientSecretRequired: 'yes' }, /"clientSecretRequired" must be true or false/],
  ]
  for (const [value, expected] of cases) assert.match(reason(value), expected, JSON.stringify(value))
})

/** A remote file's `apiKey`, as the README's example gives it. */
const apiKeyDoc = (overrides = {}) => ({
  header: 'X-Api-Key',
  label: 'Monitor API key',
  help: 'Organization Settings › API Keys.',
  docsUrl: 'https://docs.monitor.example/account_management/api-app-keys/',
  ...overrides,
})

test('a remote file may say how to send an API key, as mesher reads its apiKey', () => {
  const apiKey = apiKeyDoc({ prefix: 'Bearer ', second: { header: 'X-App-Key', prefix: 'Key ', label: 'Monitor application key', help: 'Same page.' } })
  const parsed = parseRemoteFile(remoteDoc({ apiKey }))
  assert.equal(parsed.ok, true, parsed.reason)
  assert.deepEqual(parsed.warnings.filter((w) => /refuses/.test(w)), [])
  assert.equal('apiKey' in parsed.remote, false, 'the row keeps its shape')
  assert.deepEqual(remoteApiKey(apiKey, 'x.json'), { ok: true, apiKey, warnings: [] })
  assert.deepEqual(remoteApiKey(undefined, 'x.json'), { ok: true, warnings: [] })
  assert.deepEqual(parsed.apiKey, apiKey, 'the copy sits beside the row')
  assert.equal('apiKey' in parseRemoteFile(remoteDoc()), false)
  assert.equal(parseRemoteFile(remoteDoc({ apiKey: null })).ok, true)
  assert.equal(parseRemoteFile(remoteDoc({ apiKey: null, oauth: {} })).ok, true, 'a null apiKey is not given')
  assert.equal(parseRemoteFile(remoteDoc({ apiKey, oauth: null })).ok, true, 'a null oauth is not given')
  assert.deepEqual([...REMOTE_API_KEY_KEYS], ['header', 'prefix', 'label', 'help', 'docsUrl', 'second', 'check'])
  assert.deepEqual([...REMOTE_API_KEY_SECOND_KEYS], ['header', 'prefix', 'label', 'help'])
  assert.deepEqual(
    [...REMOTE_API_KEY_RESERVED_HEADERS],
    ['host', 'content-length', 'content-type', 'transfer-encoding', 'connection', 'upgrade', 'te', 'trailer', 'cookie', 'accept', 'mcp-session-id', 'mcp-protocol-version', 'last-event-id'],
  )

  const ok = (overrides) => {
    const result = parseRemoteFile(remoteDoc({ apiKey: apiKeyDoc(overrides) }))
    assert.equal(result.ok, true, `${JSON.stringify(overrides).slice(0, 80)}: ${result.reason}`)
  }
  ok({ header: 'H'.repeat(REMOTE_API_KEY_HEADER_MAX_CHARS) })
  ok({ header: "a!#$%&'*+-.^_`|~Z9" })
  ok({ header: 'Authorization' })
  ok({ prefix: 'p'.repeat(REMOTE_API_KEY_PREFIX_MAX_CHARS - 1) + '=' })
  ok({ prefix: 'Token token=' })
  ok({ prefix: '~' })
  ok({ prefix: null })
  ok({ label: '  ' + 'l'.repeat(REMOTE_API_KEY_LABEL_MAX_CHARS) + '  ' })
  ok({ label: '€'.repeat(REMOTE_API_KEY_LABEL_MAX_CHARS) })
  ok({ help: 'h'.repeat(REMOTE_API_KEY_HELP_MAX_CHARS) })
  ok({ help: '😀'.repeat(REMOTE_API_KEY_HELP_MAX_CHARS) })
  ok({ help: null })
  ok({ help: undefined })
  ok({ docsUrl: `https://a.test/${'d'.repeat(REMOTE_API_KEY_DOCS_URL_MAX_CHARS - 'https://a.test/'.length)}` })
  ok({ docsUrl: 'https://docs.example.com/keys#create' })
  ok({ second: null })
  ok({ second: { header: 'X-Second', label: 'Second key' } })

  const reason = (value) => parseRemoteFile(remoteDoc({ apiKey: value })).reason
  const cases = [
    ['x', /"apiKey" must be an object\.$/],
    [[], /"apiKey" must be an object\.$/],
    [apiKeyDoc({ headers: 'x', docs: 'y' }), /"apiKey" holds only "header", "prefix", "label", "help", "docsUrl", "second" and "check", not "headers", "docs"\.$/],
    [apiKeyDoc({ header: undefined }), /"apiKey" "header" is required: the name of the HTTP header the key is sent in\.$/],
    [apiKeyDoc({ header: null }), /"apiKey" "header" is required/],
    [apiKeyDoc({ header: 7 }), /"apiKey" "header" 7 is not a header name: 1 to 64 characters, each a letter, a digit or one of !#\$%&'\*\+-\.\^_`\|~\.$/],
    [apiKeyDoc({ header: '' }), /"apiKey" "header" "" is not a header name/],
    [apiKeyDoc({ header: 'H'.repeat(REMOTE_API_KEY_HEADER_MAX_CHARS + 1) }), /"apiKey" "header" "H+" is not a header name/],
    [apiKeyDoc({ header: 'X Key' }), /"apiKey" "header" "X Key" is not a header name/],
    [apiKeyDoc({ header: 'X-Key:' }), /"header" "X-Key:" is not a header name/],
    [apiKeyDoc({ header: 'X-Key\r\nX-Other' }), /is not a header name/],
    [apiKeyDoc({ header: 'X-Kéy' }), /"header" "X-Kéy" is not a header name/],
    [apiKeyDoc({ prefix: '' }), /"apiKey" "prefix" must be 1 to 32 printable ASCII characters\.$/],
    [apiKeyDoc({ prefix: 1 }), /"prefix" must be 1 to 32 printable ASCII/],
    [apiKeyDoc({ prefix: 'p'.repeat(REMOTE_API_KEY_PREFIX_MAX_CHARS) + ' ' }), /"prefix" must be 1 to 32 printable ASCII/],
    [apiKeyDoc({ prefix: 'Bearer\t' }), /"prefix" must be 1 to 32 printable ASCII/],
    [apiKeyDoc({ prefix: 'Bearer\u007f' }), /"prefix" must be 1 to 32 printable ASCII/],
    [apiKeyDoc({ prefix: 'Clé ' }), /"prefix" must be 1 to 32 printable ASCII/],
    [apiKeyDoc({ prefix: ' Bearer ' }), /"apiKey" "prefix" may not start with a space\.$/],
    [apiKeyDoc({ prefix: 'Bearer' }), /"apiKey" "prefix" may not end with a letter or a digit: is a space or "=" missing, as in "Bearer " or "Token token="\?$/],
    [apiKeyDoc({ prefix: 'v2' }), /"prefix" may not end with a letter or a digit/],
    [apiKeyDoc({ label: undefined }), /"apiKey" "label" is required: what the key is called, 1 to 64 characters\.$/],
    [apiKeyDoc({ label: '   ' }), /"apiKey" "label" is required/],
    [apiKeyDoc({ label: 3 }), /"apiKey" "label" is required/],
    [apiKeyDoc({ label: 'l'.repeat(REMOTE_API_KEY_LABEL_MAX_CHARS + 1) }), /"apiKey" "label" is longer than 64 characters\.$/],
    [apiKeyDoc({ label: 'Monitor\nAPI key' }), /"apiKey" "label" may not hold line breaks, tabs or other control characters\.$/],
    [apiKeyDoc({ label: 'Monitor API key\n' }), /"label" may not hold line breaks/],
    [apiKeyDoc({ label: 'Monitor\tkey' }), /"label" may not hold line breaks/],
    [apiKeyDoc({ label: 'Monitor\u007fkey' }), /"label" may not hold line breaks/],
    [apiKeyDoc({ label: 'Monitor\u0085key' }), /"label" may not hold line breaks/],
    [apiKeyDoc({ label: 'Monitor API key\u202Eyek' }), /"label" may not hold line breaks/],
    [apiKeyDoc({ help: '\u2066Settings\u2069' }), /"help" may not hold line breaks/],
    [apiKeyDoc({ help: '' }), /"apiKey" "help" must be 1 to 512 characters, or left out\.$/],
    [apiKeyDoc({ help: ' ' }), /"apiKey" "help" must be 1 to 512 characters/],
    [apiKeyDoc({ help: false }), /"apiKey" "help" must be 1 to 512 characters/],
    [apiKeyDoc({ help: 'h'.repeat(REMOTE_API_KEY_HELP_MAX_CHARS + 1) }), /"apiKey" "help" is longer than 512 characters\.$/],
    [apiKeyDoc({ help: 'Settings.\r\nThen API Keys.' }), /"apiKey" "help" may not hold line breaks, tabs or other control characters\.$/],
    [apiKeyDoc({ docsUrl: undefined }), /"apiKey" "docsUrl" is required: the https: page that says where to get the key\.$/],
    [apiKeyDoc({ docsUrl: 3 }), /"apiKey" "docsUrl" must be an https: URL of at most 2048 printable ASCII characters, with no spaces: the page that says where to get the key\.$/],
    [apiKeyDoc({ docsUrl: 'https://docs.example.com/keys\n' }), /"docsUrl" must be an https: URL/],
    [apiKeyDoc({ docsUrl: ' https://docs.example.com/keys' }), /"docsUrl" must be an https: URL/],
    [apiKeyDoc({ docsUrl: 'https://docs.example.com/api\tkeys' }), /"docsUrl" must be an https: URL/],
    [apiKeyDoc({ docsUrl: 'https://docs.example.com/api keys' }), /"docsUrl" must be an https: URL/],
    [apiKeyDoc({ docsUrl: 'https://docs.example.com/clés' }), /"docsUrl" must be an https: URL/],
    [apiKeyDoc({ docsUrl: 'http://docs.example.com/keys' }), /"apiKey" "docsUrl" must be an https: URL/],
    [apiKeyDoc({ docsUrl: 'not a url' }), /"apiKey" "docsUrl" must be an https: URL/],
    [apiKeyDoc({ docsUrl: 'mailto:keys@example.com' }), /"apiKey" "docsUrl" must be an https: URL/],
    [apiKeyDoc({ docsUrl: `https://a.test/${'d'.repeat(REMOTE_API_KEY_DOCS_URL_MAX_CHARS + 1 - 'https://a.test/'.length)}` }), /"apiKey" "docsUrl" must be an https: URL/],
    [apiKeyDoc({ second: 'x' }), /"apiKey\.second" must be an object\.$/],
    [apiKeyDoc({ second: { header: 'X-Second', label: 'Second', docsUrl: 'https://a.test' } }), /"apiKey\.second" holds only "header", "prefix", "label" and "help", not "docsUrl"\.$/],
    [apiKeyDoc({ second: { label: 'Second' } }), /"apiKey\.second" "header" is required/],
    [apiKeyDoc({ second: { header: 'X Second', label: 'Second' } }), /"apiKey\.second" "header" "X Second" is not a header name/],
    [apiKeyDoc({ second: { header: 'Cookie', label: 'Second' } }), /"apiKey\.second" "header" may not be "Cookie": mesher sets that header itself\.$/],
    [apiKeyDoc({ second: { header: 'X-Second', prefix: 'Bearer', label: 'Second' } }), /"apiKey\.second" "prefix" may not end with a letter or a digit/],
    [apiKeyDoc({ second: { header: 'X-Second', label: '' } }), /"apiKey\.second" "label" is required/],
    [apiKeyDoc({ second: { header: 'X-Second', label: 'Second', help: '' } }), /"apiKey\.second" "help" must be 1 to 512 characters/],
    [apiKeyDoc({ second: { header: 'x-api-key', label: 'Second' } }), /"apiKey\.second" "header" must differ from "apiKey" "header": both are "X-Api-Key", ignoring case\.$/],
  ]
  for (const [value, expected] of cases) assert.match(reason(value), expected, JSON.stringify(value).slice(0, 120))

  // The host owns these headers, in any case.
  for (const header of REMOTE_API_KEY_RESERVED_HEADERS) {
    const upper = header.toUpperCase()
    const mixed = header.replace(/(^|-)([a-z])/g, (_, dash, letter) => dash + letter.toUpperCase())
    for (const name of [header, upper, mixed]) {
      assert.match(reason(apiKeyDoc({ header: name })), new RegExp(`"apiKey" "header" may not be "${name}": mesher sets that header itself\\.$`), name)
    }
  }
})

test('an apiKey.check is kept only from a file reviewed in agentrq/mesher-connectors', () => {
  const check = { tool: 'list_workspaces', arguments: { limit: 1 } }
  const apiKey = apiKeyDoc({ prefix: 'Bearer ', check })
  const own = parseRemoteFile(remoteDoc({ apiKey }), { repo: KEY_CHECK_REPO })
  assert.equal(own.ok, true, own.reason)
  assert.deepEqual(own.apiKey, apiKey, 'the check is copied')
  assert.deepEqual(own.warnings.filter((w) => /check/.test(w)), [])
  assert.equal('apiKey' in own.remote, false, 'the row keeps its shape')
  // GitHub names are case-insensitive.
  assert.deepEqual(remoteApiKey(apiKey, 'x.json', { repo: 'AgentRQ/Mesher-Connectors' }).apiKey.check, check)
  assert.equal(KEY_CHECK_REPO, 'agentrq/mesher-connectors')

  const { check: _, ...withoutCheck } = apiKey
  for (const repo of ['someone/their-servers', 'agentrq/mesher-connectors-fork', 'agentrq/mesher', '']) {
    const other = parseRemoteFile(remoteDoc({ apiKey }), { path: 'servers/x.json', repo })
    assert.equal(other.ok, true, `${repo}: ${other.reason}`)
    assert.deepEqual(other.apiKey, withoutCheck, `${repo}: the check is dropped`)
    assert.deepEqual(
      other.warnings.filter((w) => /check/.test(w)),
      [
        'servers/x.json: "apiKey.check" is dropped: mesher calls a key check with a user\'s key, so only a file reviewed in ' +
          'agentrq/mesher-connectors may name one. Ask there to add it.',
      ],
      repo,
    )
  }
  // A null check is no check, anywhere.
  const none = remoteApiKey(apiKeyDoc({ check: null }), 'x.json', { repo: 'someone/else' })
  assert.deepEqual(none, { ok: true, apiKey: withoutCheckOf(apiKeyDoc({ check: null })), warnings: [] })
})

/** `apiKey` without its `check`. */
function withoutCheckOf({ check: _, ...rest }) {
  return rest
}

test('an apiKey.check follows mesher-sdks\' key-check limits, in any repository', () => {
  const ok = (check) => {
    for (const repo of [KEY_CHECK_REPO, 'someone/else']) {
      const result = remoteApiKey(apiKeyDoc({ check }), 'x.json', { repo })
      assert.equal(result.ok, true, `${JSON.stringify(check).slice(0, 80)}: ${result.reason}`)
    }
  }
  ok({ tool: 't'.repeat(REMOTE_API_KEY_CHECK_TOOL_MAX_CHARS) })
  ok({ tool: 'Aa0_.-' })
  ok({ tool: 'whoami', arguments: {} })
  // 4096 bytes exactly: {"a":"…"} is 8 bytes around the value.
  ok({ tool: 'whoami', arguments: { a: 'x'.repeat(REMOTE_API_KEY_CHECK_ARGUMENTS_MAX_BYTES - 8) } })
  assert.deepEqual([...REMOTE_API_KEY_CHECK_KEYS], ['tool', 'arguments'])
  assert.equal(REMOTE_API_KEY_CHECK_TOOL_MAX_CHARS, 128)
  assert.equal(REMOTE_API_KEY_CHECK_ARGUMENTS_MAX_BYTES, 4096)

  const reason = (check, repo = 'someone/else') => remoteApiKey(apiKeyDoc({ check }), 'x.json', { repo }).reason
  const tool = /"apiKey\.check" "tool" must be the tool's name on the server: 1 to 128 letters, digits, '_', '-' or '\.'\.$/
  const cases = [
    ['list_workspaces', /"apiKey\.check" must be an object: \{"tool": "<a read-only tool>"\}\.$/],
    [[], /"apiKey\.check" must be an object/],
    [{ tool: 'a', args: {} }, /"apiKey\.check" holds only "tool" and "arguments", not "args"\.$/],
    [{}, tool],
    [{ tool: '' }, tool],
    [{ tool: 7 }, tool],
    [{ tool: 't'.repeat(REMOTE_API_KEY_CHECK_TOOL_MAX_CHARS + 1) }, tool],
    [{ tool: 'list workspaces' }, tool],
    [{ tool: 'list/workspaces' }, tool],
    [{ tool: 'liste_é' }, tool],
    [{ tool: 'a', arguments: null }, /"apiKey\.check" "arguments" must be an object, or left out\.$/],
    [{ tool: 'a', arguments: [1] }, /"arguments" must be an object/],
    [{ tool: 'a', arguments: 'x' }, /"arguments" must be an object/],
    [{ tool: 'a', arguments: { a: 'x'.repeat(REMOTE_API_KEY_CHECK_ARGUMENTS_MAX_BYTES - 7) } }, /"apiKey\.check" "arguments" take 4097 bytes as JSON, at most 4096 are allowed\.$/],
    // Bytes, not characters: é is two.
    [{ tool: 'a', arguments: { a: 'é'.repeat(2045) } }, /take 4098 bytes/],
  ]
  for (const [check, expected] of cases) {
    assert.match(reason(check), expected, JSON.stringify(check).slice(0, 80))
    assert.match(reason(check, KEY_CHECK_REPO), expected, 'refused in this repository too')
  }
  // The whole file is refused, as mesher refuses it.
  const parsed = parseRemoteFile(remoteDoc({ apiKey: apiKeyDoc({ check: { tool: '' } }) }), { repo: KEY_CHECK_REPO })
  assert.equal(parsed.ok, false)
})

test('a remote file gives an apiKey or an oauth, not both', () => {
  assert.match(
    parseRemoteFile(remoteDoc({ apiKey: apiKeyDoc(), oauth: {} })).reason,
    /^remote-connector\.json: "apiKey" and "oauth" cannot both be given\. Give one of them: "oauth" for a server that signs in with OAuth, "apiKey" for one that takes only a key\.$/,
  )
  // Each is checked on its own first.
  assert.match(parseRemoteFile(remoteDoc({ apiKey: 'x', oauth: {} })).reason, /"apiKey" must be an object/)
  assert.match(parseRemoteFile(remoteDoc({ apiKey: apiKeyDoc(), oauth: 'x' })).reason, /"oauth" must be an object/)
})

test('a remote file carries icons, as mesher reads them', () => {
  const icons = [
    { src: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAGUlEQVR42mM4ISf3nxLMMGrAqAGjBgwXAwAG2gMfkOrhWAAAAABJRU5ErkJggg==', mimeType: 'image/png', sizes: ['16x16'] },
    { src: 'https://example.com/icon.svg', theme: 'dark' },
  ]
  const parsed = parseRemoteFile(remoteDoc({ icons }))
  assert.equal(parsed.ok, true)
  assert.deepEqual(parsed.warnings.filter((w) => /refuses/.test(w)), [])
  assert.equal('icons' in parsed.remote, false, 'the row keeps its shape')
  assert.deepEqual([...REMOTE_ICON_KEYS], ['src', 'mimeType', 'sizes', 'theme'])

  const reason = (value) => parseRemoteFile(remoteDoc({ icons: value })).reason
  const icon = { src: 'https://a.test/i.png' }
  const cases = [
    [null, /"icons" is required — at least one icon/],
    [[], /"icons" is required/],
    [[{ src: 'data:image/png;base64,AA==' }], /"icons": "data:image\/png;base64,AA==" is not a safe icon: not a PNG: its signature is wrong\.$/],
    [[icon, { src: 'data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg"><script/></svg>' }], /is not a safe icon: an SVG icon may not use <script>/],
    [{}, /"icons" must be an array of icons\.$/],
    [['x'], /"icons" must be an array of icons\.$/],
    [Array(REMOTE_ICONS_MAX + 1).fill(icon), /"icons" lists 9 icons, at most 8 are allowed/],
    [[{ ...icon, size: '1' }], /"icons": an icon holds only "src", "mimeType", "sizes" and "theme", not "size"/],
    [[{ src: 'http://a.test/i.png' }], /"icons": "http:\/\/a\.test\/i\.png" is not an https: URL or a data:image\/ URI/],
    [[{ src: 'data:text/html,x' }], /is not an https: URL or a data:image\/ URI/],
    [[{}], /"" is not an https: URL/],
    [[{ src: `data:image/png;base64,${'A'.repeat(REMOTE_ICON_SRC_MAX_CHARS)}` }], /of at most 65536 characters/],
    [[{ ...icon, mimeType: 1 }], /"mimeType" must be a string/],
    [[{ ...icon, sizes: '64x64' }], /"sizes" must be an array of strings/],
    [[{ ...icon, sizes: [64] }], /"sizes" must be an array of strings/],
    [[{ ...icon, theme: 'blue' }], /"theme" is "light" or "dark"/],
  ]
  for (const [value, expected] of cases) assert.match(reason(value), expected, JSON.stringify(value).slice(0, 80))
})

test('a remote file is filed under a group and one of its categories', () => {
  assert.match(parseRemoteFile(JSON.stringify({ url: 'https://x.test' })).reason, /^remote-connector\.json: "group" and "category" are required/)
  assert.match(parseRemoteFile(remoteDoc({ group: 'games' })).reason, /"games" is not a group/)
  assert.match(parseRemoteFile(remoteDoc({ category: 'crm' })).reason, /"crm" is not a category of productivity/)
})

test('a remote file over plaintext is refused', () => {
  // Listing it would be publishing a row that sends a user's credentials in the
  // clear.
  assert.match(parseRemoteFile(remoteDoc({ url: 'http://mcp.example.com/mcp' })).reason, /must be https, not "http"/)
})

test('a remote file is refused with a reason rather than dropped', () => {
  assert.match(parseRemoteFile(null).reason, new RegExp(`No ${REMOTE_FILE}`))
  assert.match(parseRemoteFile('{').reason, /not valid JSON/)
  assert.match(parseRemoteFile('[]').reason, /must be a JSON object/)
  assert.match(parseRemoteFile('{}').reason, /"url" is required/)
  assert.match(parseRemoteFile(remoteDoc({ url: 'not a url' })).reason, /"url" is required/)
  assert.match(parseRemoteFile(remoteDoc({ name: 'Example' })).reason, /not a connector name/)
  assert.match(parseRemoteFile(remoteDoc({ title: 'x'.repeat(129) })).reason, /"title" must be 1 to 128 characters/)
  assert.match(parseRemoteFile(remoteDoc({ description: 'x'.repeat(4097) })).reason, /"description" must be 1 to 4096 characters/)
})

test('a remote file holds remote_file.rs rules: no fragment, no empty name or text', () => {
  const bad = (overrides) => parseRemoteFile(remoteDoc(overrides)).reason
  assert.match(bad({ url: 'https://x.test/mcp#top' }), /"url" must not carry a fragment/)
  assert.match(bad({ url: 'https://x.test/mcp#' }), /must not carry a fragment/)
  assert.match(bad({ name: '' }), /"\(empty\)" is not a connector name/)
  assert.match(bad({ title: '  ' }), /"title" must be 1 to 128 characters/)
  assert.match(bad({ title: 7 }), /"title" must be 1 to 128 characters/)
  assert.match(bad({ description: '' }), /"description" must be 1 to 4096 characters/)

  // Absent and null are the same: the field is optional.
  const nulls = parseRemoteFile(remoteDoc({ name: null, title: null, description: null }))
  assert.equal(nulls.ok, true)
  assert.deepEqual(nulls.remote, { url: 'https://x.test/', group: 'productivity', category: 'cloud-storage', name: '', title: '', description: '' })

  // The limits count characters, as the server does, not UTF-16 units.
  assert.equal(parseRemoteFile(remoteDoc({ title: '😀'.repeat(128) })).ok, true)
  assert.equal(parseRemoteFile(remoteDoc({ title: ' Example ' })).remote.title, 'Example')
})

test('a remote file an index lists is reported by its path', () => {
  const path = 'remote-connectors/x/remote-connector.json'
  assert.match(parseRemoteFile(null, { path }).reason, /^No remote-connectors\/x\/remote-connector\.json in this repository\.$/)
  assert.match(parseRemoteFile('{', { path }).reason, /^remote-connectors\/x\/remote-connector\.json is not valid JSON/)
  assert.match(parseRemoteFile(remoteDoc({ url: 'http://x.test' }), { path }).reason, /^remote-connectors\/x\/remote-connector\.json: "url" must be https/)
  const parsed = parseRemoteFile(remoteDoc({ extra: 1 }), { path })
  assert.match(parsed.warnings.join('\n'), /^remote-connectors\/x\/remote-connector\.json has a key the server refuses/m)
})

test('an unknown key in a remote file is a warning', () => {
  const parsed = parseRemoteFile(remoteDoc({ description: 'x', extra: 1 }))
  assert.equal(parsed.ok, true)
  assert.match(parsed.warnings[0], /a key the server refuses: "extra"/)
  assert.match(parseRemoteFile(remoteDoc({ description: 'x', a: 1, b: 2 })).warnings[0], /keys the server refuses: "a", "b"/)
})

test('the index file and the manifest file are named as the server names them', () => {
  assert.equal(INDEX_FILE, 'mesher-manifest.json')
  assert.equal(MANIFEST_FILE, 'manifest.json')
  assert.equal(REMOTE_FILE, 'remote-connector.json')
})

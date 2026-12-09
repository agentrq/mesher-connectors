// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for the catalog builder.
 *
 * Nothing here touches the network, and the few tests that touch the disk
 * use a temporary directory: `buildCatalog` and `main` take
 * every side effect as an argument, which is the only reason the two-topic
 * search, the release checks and the rate-limit handling are testable at all.
 *
 * The first test is the important one. `repositories` is a compatibility
 * contract with `PublicList` in `crates/infrastructure/src/github_catalog.rs`
 * of `agentrq/mesher`, and a change that breaks it would otherwise only show
 * up as a server that cannot read the file.
 */

import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdtemp, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { execPath } from 'node:process'
import { fileURLToPath } from 'node:url'

import {
  CATALOG_FILE,
  CATALOG_TOPIC,
  EXCLUDED_FILE,
  INDEX_FILE,
  LEGACY_TOPICS,
  MANIFEST_FILE,
  REMOTE_FILE,
  RELEASE_CHECKS_AT_ONCE,
  REMOTE_TOPIC,
  SCHEMA_VERSION,
  SEARCHED_TOPICS,
  STAR_BUCKETS,
  TOPICS,
  WEIGHTS,
  buildCatalog,
  buildQuery,
  completeness,
  createFetchers,
  describeFailure,
  dropDuplicateServers,
  excludedFile,
  flagNameConflicts,
  freshness,
  isUnchanged,
  latestReleaseUrl,
  listedBundles,
  main,
  matchingTagsUrl,
  newestOwnTag,
  parseSemver,
  popularity,
  rank,
  rawUrl,
  readConnectors,
  releaseByTagUrl,
  repoWarnings,
  scoreEntry,
  searchRepos,
  searchUrl,
  serialize,
  serverKey,
  toEntry,
  toRepo,
  toRow,
  verifyReleases,
  withAliases,
} from '../scripts/build-catalog.mjs'

const SCRIPT_PATH = fileURLToPath(new URL('../scripts/build-catalog.mjs', import.meta.url))

const NOW = Date.parse('2026-10-10T00:00:00.000Z')
const daysAgo = (days) => new Date(NOW - days * 86_400_000).toISOString()

/** A search result item as GitHub returns one. */
function item(overrides = {}) {
  return {
    full_name: 'acme/gmail',
    name: 'gmail',
    owner: { login: 'acme', avatar_url: 'https://avatars.test/acme' },
    description: 'Gmail for agents',
    license: { spdx_id: 'MIT' },
    topics: [CATALOG_TOPIC, 'gmail'],
    stargazers_count: 10,
    archived: false,
    pushed_at: daysAgo(1),
    default_branch: 'main',
    html_url: 'https://github.com/acme/gmail',
    private: false,
    ...overrides,
  }
}

function manifestFor(name = 'gmail', overrides = {}) {
  return JSON.stringify({
    manifestVersion: 1,
    mcpVersion: '2026-07-28',
    name,
    group: 'productivity',
    category: 'email',
    title: name,
    version: '0.1.0',
    description: `Does ${name} things.`,
    instructions: `Use the ${name} tools to do ${name} things.`,
    icons: [{ src: 'data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=', mimeType: 'image/svg+xml', sizes: ['any'] }],
    tools: [{ name: 'list' }],
    ...overrides,
  })
}

function releaseFor(names = ['gmail'], overrides = {}) {
  return {
    tag_name: 'v0.1.0',
    prerelease: false,
    published_at: daysAgo(2),
    assets: names.map((name) => ({ name: `${name}.wasm`, size: 2048, digest: `sha256:${'a'.repeat(64)}` })),
    ...overrides,
  }
}

/** A connector's own release: tag `<name>-v<version>`, asset `<name>.wasm`. */
const ownRelease = (name, version = '0.1.0', overrides = {}) => releaseFor([name], { tag_name: `${name}-v${version}`, ...overrides })

/** An entry as `toEntry` returns one, for the scoring functions. */
function entry(overrides = {}) {
  return {
    ok: true,
    warnings: [],
    fullName: 'acme/gmail',
    stars: 10,
    pushedAt: daysAgo(1),
    description: 'Gmail for agents',
    topics: [CATALOG_TOPIC, 'gmail'],
    archived: false,
    connectors: [{ name: 'gmail', description: 'Does things.', icons: 1 }],
    bundles: [],
    ...overrides,
  }
}

/**
 * A GitHub whose searches, files, tags and releases are described per URL.
 *
 * `totals` says how many results a query claims, which is the only way to
 * express the case that never shows up in a fixture taken from a live response:
 * a total above the 1000-result cap. `releases` holds each repository's
 * latest release, `tags` its tag names and `tagged` the release of a tag.
 */
function fakeGitHub({ totals = {}, itemsFor = () => [], files = {}, releases = {}, tags = {}, tagged = {} } = {}) {
  const calls = []
  const has = (object, key) => Object.prototype.hasOwnProperty.call(object, key)
  async function fetchJson(url) {
    const text = String(url)
    const fullName = text.split('/repos/')[1]?.split('/').slice(0, 2).join('/')
    if (text.includes('/releases/latest')) {
      calls.push({ url })
      return has(releases, fullName) ? releases[fullName] : null
    }
    if (text.includes('/git/matching-refs/tags/')) {
      calls.push({ url })
      const prefix = text.split('/git/matching-refs/tags/')[1]
      return (tags[fullName] ?? []).filter((tag) => tag.startsWith(prefix)).map((tag) => ({ ref: `refs/tags/${tag}` }))
    }
    if (text.includes('/releases/tags/')) {
      calls.push({ url })
      const tag = decodeURIComponent(text.split('/releases/tags/')[1])
      return tagged[fullName]?.[tag] ?? null
    }
    const parsed = new URL(url)
    const query = parsed.searchParams.get('q')
    const page = Number(parsed.searchParams.get('page'))
    calls.push({ query, page })
    return { total_count: totals[query] ?? itemsFor(query, page).length, items: itemsFor(query, page) }
  }
  async function fetchText(url) {
    calls.push({ url })
    return has(files, url) ? files[url] : null
  }
  return { fetchJson, fetchText, calls }
}

const fileAt = (fullName, path, branch = 'main') => `https://raw.githubusercontent.com/${fullName}/${branch}/${path}`
const repoOf = (overrides) => toRepo(item(overrides))

/**
 * The files of a repository whose root index files `names` under
 * productivity/email, each at `<name>/manifest.json`, and `extra` besides
 * (paths to bodies; an index key in `index` is added to the root's).
 */
function repoFiles(fullName = 'acme/gmail', names = ['gmail'], { index = {}, extra = {} } = {}) {
  return {
    [fileAt(fullName, INDEX_FILE)]: JSON.stringify({
      manifestVersion: 1,
      group: 'productivity',
      category: 'email',
      connectors: [...names].sort().map((name) => ({ manifest: `${name}/manifest.json` })),
      ...index,
    }),
    ...Object.fromEntries(names.map((name) => [fileAt(fullName, `${name}/manifest.json`), manifestFor(name)])),
    ...Object.fromEntries(Object.entries(extra).map(([path, body]) => [fileAt(fullName, path), body])),
  }
}

test('a published row carries exactly the fields the server deserialises', () => {
  // The contract with PublicList/Repository in github_catalog.rs. Everything
  // after `private` is an extra key the server ignores, and anything that moves
  // above this line changes what the server reads.
  const row = toRow({ ...entry(), rank: 1, score: 50, repo: repoOf().repo })

  assert.deepEqual(Object.keys(row).slice(0, 9), [
    'full_name',
    'description',
    'stargazers_count',
    'html_url',
    'owner',
    'license',
    'pushed_at',
    'topics',
    'private',
  ])
  assert.deepEqual(row.owner, { avatar_url: 'https://avatars.test/acme' })
  assert.deepEqual(row.license, { spdx_id: 'MIT' })
  assert.equal(row.private, false)
})

test('a row for a remote connector carries its server instead of a release', () => {
  const row = toRow({ ...entry({ remote: { url: 'https://x.test/mcp', name: 'x' }, connectors: [] }), rank: 1, score: 1, repo: repoOf().repo })
  assert.equal(row.remote.url, 'https://x.test/mcp')
  assert.equal('release' in row, false)
})

test('a row names the repositories it collides with, only when it does', () => {
  const plain = toRow({ ...entry(), rank: 1, score: 1, repo: repoOf().repo })
  assert.equal('nameConflict' in plain, false)

  const contested = toRow({ ...entry({ nameConflict: ['other/gmail'] }), rank: 1, score: 1, repo: repoOf().repo })
  assert.deepEqual(contested.nameConflict, ['other/gmail'])
})

test('a row carries its bundles only when the repository declares some', () => {
  const bundles = [{ name: 'google', title: 'Google', description: '', connectors: ['gmail'] }]
  assert.deepEqual(toRow({ ...entry({ bundles }), rank: 1, score: 1, repo: repoOf().repo }).bundles, bundles)
})

test('a row carries the remote servers its index lists, only when it lists some', () => {
  const remotes = [{ url: 'https://mcp.acme.test/mcp', name: 'docs', title: 'Docs', description: 'Search the docs.' }]
  const row = toRow({ ...entry({ remotes }), rank: 1, score: 1, repo: repoOf().repo })
  assert.deepEqual(row.remotes, remotes)
  assert.deepEqual(Object.keys(row.remotes[0]), ['url', 'name', 'title', 'description'])
  assert.equal(row.release, undefined, 'the entry under test has none; a row from toEntry does')
  assert.equal('remote' in row, false, 'remotes of a wasm repository are not the remote of a remote-only one')

  assert.equal('remotes' in toRow({ ...entry({ remotes: [] }), rank: 1, score: 1, repo: repoOf().repo }), false)
  assert.equal('remotes' in toRow({ ...entry(), rank: 1, score: 1, repo: repoOf().repo }), false)
})

test('buildQuery searches public repositories only, by topic or by slice', () => {
  assert.equal(buildQuery(CATALOG_TOPIC), `topic:${CATALOG_TOPIC} is:public`)
  assert.equal(buildQuery(REMOTE_TOPIC, '10..49'), `topic:${REMOTE_TOPIC} is:public stars:10..49`)
  assert.deepEqual(TOPICS, [CATALOG_TOPIC, REMOTE_TOPIC])
})

// The topics' names before the rename, spelled out so a typo in the module
// cannot hide behind the constant.
const OLD_CATALOG_TOPIC = 'meshersh-connector'
const OLD_REMOTE_TOPIC = 'meshersh-remote-connector'
const EVERY_TOPIC = [CATALOG_TOPIC, REMOTE_TOPIC, OLD_CATALOG_TOPIC, OLD_REMOTE_TOPIC].sort()

test('the topics are the mesher names, and the former names map onto them', () => {
  assert.equal(CATALOG_TOPIC, 'mesher-connector')
  assert.equal(REMOTE_TOPIC, 'mesher-remote-connector')
  assert.deepEqual([...LEGACY_TOPICS], [[OLD_CATALOG_TOPIC, CATALOG_TOPIC], [OLD_REMOTE_TOPIC, REMOTE_TOPIC]])
  assert.deepEqual(SEARCHED_TOPICS, [CATALOG_TOPIC, REMOTE_TOPIC, OLD_CATALOG_TOPIC, OLD_REMOTE_TOPIC])
})

test('withAliases carries each catalog topic under both names, whichever the repository holds', () => {
  assert.deepEqual(withAliases([OLD_CATALOG_TOPIC, 'gmail']), [CATALOG_TOPIC, OLD_CATALOG_TOPIC, 'gmail'].sort())
  assert.deepEqual(withAliases([REMOTE_TOPIC]), [REMOTE_TOPIC, OLD_REMOTE_TOPIC].sort())
  assert.deepEqual(withAliases([REMOTE_TOPIC, OLD_REMOTE_TOPIC, 'x', 'x']), [REMOTE_TOPIC, OLD_REMOTE_TOPIC, 'x'].sort())
  assert.deepEqual(withAliases(['zeta', 'alpha']), ['alpha', 'zeta'], 'other topics are only sorted')
  assert.deepEqual(withAliases([]), [])
})

test('searchUrl asks for full pages, most starred first', () => {
  const url = new URL(searchUrl('topic:x', 3))
  assert.equal(url.origin + url.pathname, 'https://api.github.com/search/repositories')
  assert.equal(url.searchParams.get('per_page'), '100')
  assert.equal(url.searchParams.get('page'), '3')
  assert.equal(url.searchParams.get('sort'), 'stars')
})

test('rawUrl and latestReleaseUrl point at the default branch and the newest release', () => {
  assert.equal(rawUrl({ fullName: 'acme/gmail', defaultBranch: 'trunk' }, 'a/b.json'), 'https://raw.githubusercontent.com/acme/gmail/trunk/a/b.json')
  assert.equal(latestReleaseUrl('acme/gmail'), 'https://api.github.com/repos/acme/gmail/releases/latest')
})

test('toRepo keeps what the catalog shows and what it ranks on', () => {
  const repo = repoOf()
  assert.equal(repo.fullName, 'acme/gmail')
  assert.equal(repo.owner, 'acme')
  assert.equal(repo.license, 'MIT')
  assert.equal(repo.stars, 10)
  assert.equal(repo.defaultBranch, 'main')
  assert.equal(repo.isRemote, false)
  assert.deepEqual(repo.topics, [CATALOG_TOPIC, OLD_CATALOG_TOPIC, 'gmail'].sort())
  assert.deepEqual(repo.repo.topics, repo.topics, 'the row a server reads carries both names')
})

test('toRepo fills in what a sparse search result leaves out', () => {
  const { repo, ...flat } = toRepo({ full_name: 'acme/bare' })
  assert.equal(flat.name, 'bare')
  assert.equal(flat.stars, 0)
  assert.equal(flat.defaultBranch, 'main')
  assert.equal(repo.description, null, 'the server reads a missing description as null, not ""')
  assert.equal(repo.owner, null)
  assert.equal(repo.license, null)
  assert.equal(repo.pushed_at, null)
  assert.equal(repo.html_url, 'https://github.com/acme/bare')
})

test('toRepo drops a licence GitHub could not identify', () => {
  assert.equal(repoOf({ license: { spdx_id: 'NOASSERTION' } }).license, '')
  assert.equal(repoOf({ license: null }).license, '')
})

test('toRepo survives a result with nothing in it at all', () => {
  assert.equal(toRepo(undefined).fullName, '')
})

test('a repository with only the remote topic is a remote connector', () => {
  assert.equal(repoOf({ topics: [REMOTE_TOPIC] }).isRemote, true)
  assert.equal(repoOf({ topics: [REMOTE_TOPIC, CATALOG_TOPIC] }).isRemote, false, 'a repository that ships a component is one')
  assert.equal(repoOf({ topics: [OLD_REMOTE_TOPIC] }).isRemote, true, 'the former name still counts')
  assert.equal(repoOf({ topics: [OLD_REMOTE_TOPIC, OLD_CATALOG_TOPIC] }).isRemote, false)
})

test('searchRepos runs one query per topic when everything fits under the cap', async () => {
  const github = fakeGitHub({ itemsFor: (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? [item()] : []) })
  const { repos, truncated } = await searchRepos(github.fetchJson)

  assert.equal(repos.length, 1)
  assert.equal(truncated, false)
  assert.deepEqual(
    github.calls.map((c) => c.query),
    [buildQuery(CATALOG_TOPIC), buildQuery(REMOTE_TOPIC), buildQuery(OLD_CATALOG_TOPIC), buildQuery(OLD_REMOTE_TOPIC)],
  )
})

test('searchRepos still finds a repository tagged only with a former topic name', async () => {
  const github = fakeGitHub({
    itemsFor: (query) => (query.startsWith(`topic:${OLD_CATALOG_TOPIC} `) ? [item({ topics: [OLD_CATALOG_TOPIC] })] : []),
  })
  const { repos } = await searchRepos(github.fetchJson)

  assert.equal(repos.length, 1)
  assert.deepEqual(repos[0].repo.topics, [CATALOG_TOPIC, OLD_CATALOG_TOPIC].sort())
  assert.equal(repos[0].isRemote, false)
})

test('searchRepos pages through a topic, reusing the response that counted it', async () => {
  const totals = { [buildQuery(CATALOG_TOPIC)]: 150 }
  const github = fakeGitHub({
    totals,
    itemsFor: (query, page) =>
      query.startsWith(`topic:${CATALOG_TOPIC}`)
        ? Array.from({ length: page === 1 ? 100 : 50 }, (_, i) => item({ full_name: `acme/c${page}-${i}` }))
        : [],
  })

  const { repos } = await searchRepos(github.fetchJson)
  assert.equal(repos.length, 150)
})

test('searchRepos partitions a topic by stars once it outgrows the cap', async () => {
  const totals = { [buildQuery(CATALOG_TOPIC)]: 4000 }
  for (const bucket of STAR_BUCKETS) totals[buildQuery(CATALOG_TOPIC, bucket)] = 1
  const github = fakeGitHub({
    totals,
    itemsFor: (query) => (query.includes('stars:') ? [item({ full_name: `acme/${query.slice(-3)}` })] : []),
  })

  const { repos, truncated } = await searchRepos(github.fetchJson)
  assert.equal(truncated, false)
  assert.equal(repos.length, STAR_BUCKETS.length)
})

test('searchRepos reports truncation rather than hiding it', async () => {
  const totals = { [buildQuery(CATALOG_TOPIC)]: 40_000, [buildQuery(CATALOG_TOPIC, '0')]: 2000 }
  for (const bucket of STAR_BUCKETS) totals[buildQuery(CATALOG_TOPIC, bucket)] ??= 0
  const github = fakeGitHub({ totals, itemsFor: (query, page) => (query.endsWith('stars:0') ? [item({ full_name: `acme/z${page}` })] : []) })

  const { repos, truncated } = await searchRepos(github.fetchJson)
  assert.equal(truncated, true)
  assert.equal(repos.length, 10, 'only the reachable thousand, in ten pages of one')
})

test('searchRepos keeps one row for a repository carrying both topics', async () => {
  const github = fakeGitHub({ itemsFor: () => [item({ topics: [CATALOG_TOPIC, REMOTE_TOPIC] })] })
  const { repos } = await searchRepos(github.fetchJson)

  assert.equal(repos.length, 1)
  assert.deepEqual(repos[0].topics, EVERY_TOPIC)
  assert.equal(repos[0].isRemote, false)
})

test('searchRepos unions the topics when the two searches disagree', async () => {
  // A repository seen as remote-only in one pass and as a component in the
  // other must end up as both, or whichever search ran last decides what it is.
  const github = fakeGitHub({
    itemsFor: (query) =>
      query.startsWith(`topic:${CATALOG_TOPIC}`) ? [item({ topics: [CATALOG_TOPIC] })] : [item({ topics: [REMOTE_TOPIC] })],
  })
  const { repos } = await searchRepos(github.fetchJson)

  assert.equal(repos.length, 1)
  assert.deepEqual(repos[0].topics, EVERY_TOPIC)
  assert.equal(repos[0].isRemote, false)
})

test('searchRepos leaves out a private repository GitHub returned anyway', async () => {
  const github = fakeGitHub({ itemsFor: () => [item({ private: true }), item({ full_name: 'acme/public' })] })
  const { repos } = await searchRepos(github.fetchJson)
  assert.deepEqual(repos.map((r) => r.fullName), ['acme/public'])
})

test('searchRepos treats a response with no body as no results', async () => {
  const { repos } = await searchRepos(async () => null)
  assert.deepEqual(repos, [])
})

test('readConnectors needs an index: a repository without one is not listed', async () => {
  const github = fakeGitHub({ files: { [fileAt('acme/gmail', MANIFEST_FILE)]: manifestFor('gmail') } })
  const read = await readConnectors(repoOf(), github.fetchText)
  assert.equal(read.ok, false)
  assert.match(read.reason, /^No mesher-manifest\.json in this repository/)
})

test('readConnectors follows a root of one category', async () => {
  const github = fakeGitHub({ files: repoFiles('acme/gmail', ['gmail', 'drive'], { index: { bundles: [{ name: 'google', connectors: ['gmail', 'drive'] }] } }) })
  const read = await readConnectors(repoOf(), github.fetchText)

  assert.equal(read.ok, true)
  assert.deepEqual(read.connectors.map((c) => [c.name, c.group, c.category, c.path]), [
    ['drive', 'productivity', 'email', 'drive/manifest.json'],
    ['gmail', 'productivity', 'email', 'gmail/manifest.json'],
  ])
  assert.deepEqual(read.bundles[0].connectors, ['gmail', 'drive'])
  assert.deepEqual(read.remotes, [])
  assert.deepEqual(read.warnings, [])
})

const remoteFile = (overrides = {}) =>
  JSON.stringify({
    url: 'https://mcp.acme.test/mcp',
    group: 'productivity',
    category: 'email',
    name: 'docs',
    title: 'Docs',
    description: 'Search the docs.',
    icons: [{ src: 'https://mcp.acme.test/icon.png' }],
    ...overrides,
  })

/** A root linking an ai/ai category index of one connector and a productivity/cloud-storage one of one remote. */
function suiteOfCategories(overrides = {}) {
  const at = (path) => fileAt('acme/suite', path)
  return {
    [at(INDEX_FILE)]: JSON.stringify({
      manifestVersion: 1,
      categories: [
        { group: 'ai', category: 'ai', index: 'connectors/ai/ai/mesher-manifest.json' },
        { group: 'productivity', category: 'cloud-storage', index: 'remote-connectors/productivity/cloud-storage/mesher-manifest.json' },
      ],
    }),
    [at('connectors/ai/ai/mesher-manifest.json')]: JSON.stringify({
      manifestVersion: 1,
      group: 'ai',
      category: 'ai',
      connectors: [{ manifest: 'connectors/ai/ai/openai/manifest.json' }],
    }),
    [at('connectors/ai/ai/openai/manifest.json')]: manifestFor('openai', { group: 'ai', category: 'ai' }),
    [at('remote-connectors/productivity/cloud-storage/mesher-manifest.json')]: JSON.stringify({
      manifestVersion: 1,
      group: 'productivity',
      category: 'cloud-storage',
      remotes: [{ file: 'remote-connectors/productivity/cloud-storage/tmphost/remote-connector.json' }],
    }),
    [at('remote-connectors/productivity/cloud-storage/tmphost/remote-connector.json')]: remoteFile({ name: 'tmphost', category: 'cloud-storage' }),
    ...Object.fromEntries(Object.entries(overrides).map(([path, body]) => [at(path), body])),
  }
}
const suite = () => repoOf({ full_name: 'acme/suite', name: 'suite' })

test('readConnectors follows a root of category indexes', async () => {
  const read = await readConnectors(suite(), fakeGitHub({ files: suiteOfCategories() }).fetchText)

  assert.equal(read.ok, true)
  assert.deepEqual(read.connectors.map((c) => [c.name, c.group, c.category]), [['openai', 'ai', 'ai']])
  assert.deepEqual(read.remotes.map((r) => [r.name, r.group, r.category]), [['tmphost', 'productivity', 'cloud-storage']])
  assert.deepEqual(read.warnings, [])
})

test('readConnectors keeps a repository out when a category index is missing or broken', async () => {
  const reason = async (overrides) => (await readConnectors(suite(), fakeGitHub({ files: suiteOfCategories(overrides) }).fetchText)).reason
  const ai = 'connectors/ai/ai/mesher-manifest.json'

  const files = suiteOfCategories()
  delete files[fileAt('acme/suite', ai)]
  assert.match((await readConnectors(suite(), fakeGitHub({ files }).fetchText)).reason, /the category index connectors\/ai\/ai\/mesher-manifest\.json of ai\/ai does not exist/)

  const misfiled = JSON.stringify({ manifestVersion: 1, group: 'ai', category: 'design', connectors: [{ manifest: 'x.json' }] })
  assert.match(await reason({ [ai]: misfiled }), /the category index of ai\/ai is filed under ai\/design/)

  const twice = JSON.stringify({
    manifestVersion: 1,
    group: 'ai',
    category: 'ai',
    connectors: [{ manifest: 'remote-connectors/productivity/cloud-storage/tmphost/remote-connector.json' }],
  })
  assert.match(await reason({ [ai]: twice }), /"remote-connectors\/productivity\/cloud-storage\/tmphost\/remote-connector\.json" is listed in two categories/)
  assert.match(await reason({ [INDEX_FILE]: '{' }), /mesher-manifest\.json is not valid JSON/)
})

test('readConnectors carries the warnings of the root and of each category index', async () => {
  const ai = JSON.stringify({ manifestVersion: 1, group: 'ai', category: 'ai', connectors: [{ manifest: 'connectors/ai/ai/openai/manifest.json' }], extra: 1 })
  const read = await readConnectors(suite(), fakeGitHub({ files: suiteOfCategories({ 'connectors/ai/ai/mesher-manifest.json': ai }) }).fetchText)
  assert.match(read.warnings.join('\n'), /connectors\/ai\/ai\/mesher-manifest\.json has a key the server does not know: "extra"/)
})

test('readConnectors leaves out a manifest filed elsewhere than its index, and lists the rest', async () => {
  const github = fakeGitHub({
    files: repoFiles('acme/gmail', ['gmail', 'drive'], { extra: { 'drive/manifest.json': manifestFor('drive', { group: 'ai', category: 'ai' }) } }),
  })
  const read = await readConnectors(repoOf(), github.fetchText)

  assert.equal(read.ok, true)
  assert.deepEqual(read.connectors.map((c) => c.name), ['gmail'])
  assert.deepEqual(read.warnings, ['Left out of the catalog: drive/manifest.json: it is filed under ai/ai, its index under productivity/email.'])
})

test('readConnectors leaves out a missing or broken manifest, and lists the rest', async () => {
  const files = repoFiles('acme/gmail', ['gmail', 'drive', 'docs'], { extra: { 'docs/manifest.json': manifestFor('docs', { icons: [] }) } })
  delete files[fileAt('acme/gmail', 'drive/manifest.json')]
  const read = await readConnectors(repoOf(), fakeGitHub({ files }).fetchText)

  assert.deepEqual(read.connectors.map((c) => c.name), ['gmail'])
  assert.match(read.warnings[0], /^Left out of the catalog: docs\/manifest\.json: "icons" is required/)
  assert.equal(read.warnings[1], 'Left out of the catalog: No drive/manifest.json in this repository.')
})

test('readConnectors leaves out the second of two manifests claiming one name', async () => {
  const github = fakeGitHub({
    files: repoFiles('acme/gmail', ['a', 'b'], { extra: { 'a/manifest.json': manifestFor('gmail'), 'b/manifest.json': manifestFor('gmail') } }),
  })
  const read = await readConnectors(repoOf(), github.fetchText)
  assert.deepEqual(read.connectors.map((c) => c.path), ['a/manifest.json'])
  assert.deepEqual(read.warnings, ['Left out of the catalog: b/manifest.json: "gmail" is the name of a connector listed before it.'])
})

test('readConnectors refuses a repository whose every listed document is left out, with every reason', async () => {
  const github = fakeGitHub({
    files: repoFiles('acme/gmail', ['a', 'b'], {
      index: { remotes: [{ file: 'remote/a.json' }] },
      extra: { 'a/manifest.json': manifestFor('a', { icons: [] }), 'b/manifest.json': manifestFor('b', { instructions: '' }) },
    }),
  })
  const read = await readConnectors(repoOf(), github.fetchText)
  assert.equal(read.ok, false)
  assert.match(read.reason, /a\/manifest\.json: "icons" is required.* b\/manifest\.json: "instructions" is required.* No remote\/a\.json/)
})

/** A repository whose index lists one connector and the remote files given. */
function suiteWithRemotes(remotes, files = {}) {
  return fakeGitHub({
    files: repoFiles('acme/gmail', ['gmail'], { index: { remotes: remotes.map((file) => ({ file })) }, extra: files }),
    releases: { 'acme/gmail': releaseFor(['gmail']) },
  })
}

test('readConnectors reads every remote server file the index lists', async () => {
  const github = suiteWithRemotes(['remote/a.json', 'remote/b.json'], {
    'remote/a.json': remoteFile(),
    'remote/b.json': remoteFile({ url: 'https://mcp.other.test/mcp', name: undefined, title: undefined, description: undefined }),
  })
  const read = await readConnectors(repoOf(), github.fetchText)

  assert.equal(read.ok, true)
  assert.deepEqual(read.connectors.map((c) => c.name), ['gmail'])
  assert.deepEqual(read.remotes, [
    { url: 'https://mcp.acme.test/mcp', group: 'productivity', category: 'email', name: 'docs', title: 'Docs', description: 'Search the docs.' },
    { url: 'https://mcp.other.test/mcp', group: 'productivity', category: 'email', name: '', title: '', description: '' },
  ])
  assert.match(read.warnings.join('\n'), /remote\/b\.json has no "description"/, 'a remote file\'s warnings ride along')
})

test('a remote file with an apiKey.check is listed only from agentrq/mesher-connectors, by index or at the root', async () => {
  const apiKey = {
    header: 'Authorization',
    prefix: 'Bearer ',
    label: 'Docs API key',
    docsUrl: 'https://docs.acme.test/keys',
    check: { tool: 'list_workspaces' },
  }
  const refused = /remote\/a\.json: "apiKey\.check" is allowed only in files reviewed in agentrq\/mesher-connectors/
  // Listed by a third party's index: that server is left out, its author told.
  const theirs = suiteWithRemotes(['remote/a.json'], { 'remote/a.json': remoteFile({ apiKey }) })
  const read = await readConnectors(repoOf(), theirs.fetchText)
  assert.equal(read.ok, true)
  assert.deepEqual(read.remotes, [])
  assert.match(read.warnings.join('\n'), refused)
  // Listed by this repository's index: kept, nothing to say.
  const ours = 'agentrq/mesher-connectors'
  const reviewed = fakeGitHub({
    files: repoFiles(ours, ['gmail'], { index: { remotes: [{ file: 'remote/a.json' }] }, extra: { 'remote/a.json': remoteFile({ apiKey }) } }),
  })
  const own = await readConnectors(repoOf({ full_name: ours }), reviewed.fetchText)
  assert.equal(own.ok, true)
  assert.equal(own.remotes.length, 1)
  assert.doesNotMatch(own.warnings.join('\n'), /apiKey\.check/)
  // A repository with the remote topic, its file at the root: left out.
  const root = fakeGitHub({ files: { [fileAt('acme/gmail', REMOTE_FILE)]: remoteFile({ apiKey }) } })
  const entry = await toEntry(repoOf({ topics: [REMOTE_TOPIC] }), root)
  assert.equal(entry.ok, false)
  assert.match(entry.reason, new RegExp(`^${REMOTE_FILE.replace('.', '\\.')}: "apiKey\\.check" is allowed only`))
})

test('readConnectors reads no remote server when the index lists none', async () => {
  assert.deepEqual((await readConnectors(repoOf(), suiteWithRemotes([]).fetchText)).remotes, [])
})

test('readConnectors leaves out a listed remote file that is missing, invalid or filed elsewhere', async () => {
  const leftOutOf = async (files) => {
    const read = await readConnectors(repoOf(), suiteWithRemotes(['remote/a.json'], files).fetchText)
    assert.equal(read.ok, true)
    assert.deepEqual(read.remotes, [])
    return read.warnings.join('\n')
  }
  assert.match(await leftOutOf({}), /Left out of the catalog: No remote\/a\.json in this repository/)
  assert.match(await leftOutOf({ 'remote/a.json': remoteFile({ url: 'http://x.test' }) }), /remote\/a\.json: "url" must be https/)
  assert.match(await leftOutOf({ 'remote/a.json': '{' }), /remote\/a\.json is not valid JSON/)
  assert.match(
    await leftOutOf({ 'remote/a.json': remoteFile({ category: 'cloud-storage' }) }),
    /remote\/a\.json: it is filed under productivity\/cloud-storage, its index under productivity\/email\./,
  )
})

test('readConnectors leaves out a remote server named like a connector or server listed before it', async () => {
  const like = await readConnectors(repoOf(), suiteWithRemotes(['remote/a.json'], { 'remote/a.json': remoteFile({ name: 'gmail' }) }).fetchText)
  assert.deepEqual(like.remotes, [])
  assert.match(like.warnings.join('\n'), /remote\/a\.json: the remote server is named "gmail", like a connector or server listed before it/)

  const twice = suiteWithRemotes(['remote/a.json', 'remote/b.json'], {
    'remote/a.json': remoteFile(),
    'remote/b.json': remoteFile({ url: 'https://mcp.other.test/mcp' }),
  })
  const read = await readConnectors(repoOf(), twice.fetchText)
  assert.deepEqual(read.remotes.map((r) => r.url), ['https://mcp.acme.test/mcp'])
  assert.match(read.warnings.join('\n'), /remote\/b\.json: the remote server is named "docs"/)

  const unnamed = suiteWithRemotes(['remote/a.json', 'remote/b.json'], {
    'remote/a.json': remoteFile({ name: undefined }),
    'remote/b.json': remoteFile({ name: undefined }),
  })
  assert.equal((await readConnectors(repoOf(), unnamed.fetchText)).remotes.length, 2)
})

test('readConnectors passes on an index whose remotes are refused', async () => {
  const github = fakeGitHub({ files: repoFiles('acme/gmail', ['gmail'], { index: { remotes: [{ file: 'gmail/manifest.json' }] } }) })
  assert.match((await readConnectors(repoOf(), github.fetchText)).reason, /"gmail\/manifest\.json" is listed twice/)
})

test('listedBundles keeps the connectors a repository publishes, and drops a bundle left with none', () => {
  const bundles = [
    { name: 'google', title: 'Google', description: '', connectors: ['gmail', 'drive'] },
    { name: 'docs', title: 'Docs', description: '', connectors: ['docs'] },
  ]
  const listed = listedBundles(bundles, [{ name: 'gmail' }])
  assert.deepEqual(listed.bundles, [{ name: 'google', title: 'Google', description: '', connectors: ['gmail'] }])
  assert.deepEqual(listed.warnings, [
    'mesher-manifest.json: the bundle "google" lists drive, which this repository does not publish.',
    'mesher-manifest.json: the bundle "docs" lists docs, which this repository does not publish.',
  ])
})

test('listedBundles counts remote servers by the name their file gives them', () => {
  const bundles = [
    { name: 'googleworkspace', title: 'Google Workspace', description: '', connectors: ['google-gmail', 'google-drive', 'drive'] },
    { name: 'servers', title: 'Servers', description: '', connectors: ['google-gmail'] },
  ]
  const remotes = [{ url: 'https://gmail.test/mcp', name: 'google-gmail' }, { url: 'https://drive.test/mcp', name: 'google-drive' }, { url: 'https://bare.test/mcp' }]
  const listed = listedBundles(bundles, [], remotes)
  assert.deepEqual(listed.bundles.map((bundle) => bundle.connectors), [['google-gmail', 'google-drive'], ['google-gmail']])
  assert.deepEqual(listed.warnings, ['mesher-manifest.json: the bundle "googleworkspace" lists drive, which this repository does not publish.'])
})

test('parseSemver reads a semantic version as the semver crate does', () => {
  assert.deepEqual(parseSemver('1.2.3'), { major: 1n, minor: 2n, patch: 3n, pre: '', build: '' })
  assert.deepEqual(parseSemver('0.3.0-beta.1+build.5'), { major: 0n, minor: 3n, patch: 0n, pre: 'beta.1', build: 'build.5' })
  for (const bad of ['1.2', '01.2.3', 'v1.2.3', '1.2.3-', '1.2.3-01', 'ertex-v1.0.0', '']) {
    assert.equal(parseSemver(bad), null, bad)
  }
})

test('newestOwnTag takes the newest <name>-v<semver> tag that is not a pre-release', () => {
  const refs = [
    'gmail-v0.1.0',
    'gmail-v0.10.0',
    'gmail-v0.9.0',
    'gmail-v1.0.0-rc.1',
    'gmail-vertex-v9.0.0',
    'gmail-vx',
    'gmail-v0.10.0+b',
  ].map((tag) => ({ ref: `refs/tags/${tag}` }))
  assert.equal(newestOwnTag(refs, 'gmail'), 'gmail-v0.10.0+b', 'equal versions are ordered by their build')
  assert.equal(newestOwnTag(refs.slice(0, 3), 'gmail'), 'gmail-v0.10.0')
  assert.equal(newestOwnTag([{ ref: 'refs/tags/gmail-v1.0.0' }, { ref: 'refs/tags/gmail-v0.2.0' }], 'gmail'), 'gmail-v1.0.0')
  assert.equal(newestOwnTag([{ ref: 'refs/tags/gmail-v2.0.0' }, { ref: 'refs/tags/gmail-v2.1.0' }], 'gmail'), 'gmail-v2.1.0')
  assert.equal(newestOwnTag([{ ref: 'refs/tags/gmail-v1.0.0-rc.1' }, { ref: 'refs/heads/gmail-v1.0.0' }, {}, null], 'gmail'), null)
  assert.equal(newestOwnTag(null, 'gmail'), null, 'a repository GitHub no longer has')
})

test('matchingTagsUrl and releaseByTagUrl ask for a connector\'s own release as mesher does', () => {
  assert.equal(matchingTagsUrl('acme/suite', 'gmail-v'), 'https://api.github.com/repos/acme/suite/git/matching-refs/tags/gmail-v')
  assert.equal(releaseByTagUrl('acme/suite', 'gmail-v1.0.0+b'), 'https://api.github.com/repos/acme/suite/releases/tags/gmail-v1.0.0%2Bb')
})

test('verifyReleases takes a connector from the release of its own newest tag', async () => {
  const github = fakeGitHub({
    tags: { 'acme/gmail': ['gmail-v0.1.0', 'gmail-v0.2.0', 'gmail-v1.0.0-rc.1'] },
    tagged: { 'acme/gmail': { 'gmail-v0.2.0': ownRelease('gmail', '0.2.0') } },
    releases: { 'acme/gmail': releaseFor(['other']) },
  })
  const result = await verifyReleases(repoOf(), [{ name: 'gmail' }], github.fetchJson)

  assert.deepEqual(result.reasons, [])
  assert.deepEqual(result.warnings, [])
  assert.deepEqual(result.connectors[0].release, {
    tag: 'gmail-v0.2.0',
    publishedAt: daysAgo(2),
    asset: { name: 'gmail.wasm', size: 2048, digest: `sha256:${'a'.repeat(64)}` },
  })
  assert.equal(github.calls.some((call) => String(call.url).endsWith('/releases/latest')), false, 'the latest release is not asked for')
})

test('verifyReleases leaves out a connector whose own release has no component for it', async () => {
  const github = fakeGitHub({
    tags: { 'acme/gmail': ['gmail-v0.2.0'] },
    tagged: { 'acme/gmail': { 'gmail-v0.2.0': ownRelease('gmail', '0.2.0', { assets: [{ name: 'other.wasm' }] }) } },
  })
  const result = await verifyReleases(repoOf(), [{ name: 'gmail' }], github.fetchJson)
  assert.deepEqual(result.connectors, [])
  assert.deepEqual(result.reasons, ['Release "gmail-v0.2.0" has no "gmail.wasm" asset.'])

  const untagged = fakeGitHub({
    tags: { 'acme/gmail': ['gmail-v0.2.0'] },
    tagged: { 'acme/gmail': { 'gmail-v0.2.0': { assets: [] } } },
  })
  assert.deepEqual((await verifyReleases(repoOf(), [{ name: 'gmail' }], untagged.fetchJson)).reasons, ['Release "gmail-v0.2.0" has no "gmail.wasm" asset.'])
})

test('verifyReleases falls back to the latest release without an own tag, or when the tag has no release', async () => {
  for (const tags of [{}, { 'acme/gmail': ['gmail-v0.2.0'] }]) {
    const github = fakeGitHub({ tags, releases: { 'acme/gmail': releaseFor(['gmail']) } })
    const result = await verifyReleases(repoOf(), [{ name: 'gmail' }], github.fetchJson)
    assert.equal(result.connectors[0].release.tag, 'v0.1.0')
  }
})

test('verifyReleases leaves out a connector with no release at all, or no component in the latest', async () => {
  const none = await verifyReleases(repoOf(), [{ name: 'gmail' }], fakeGitHub().fetchJson)
  assert.deepEqual(none.reasons, ['"gmail" has no release: no gmail-v<version> tag and no published release, so there is no component to install.'])

  const empty = fakeGitHub({ releases: { 'acme/gmail': releaseFor([], { assets: [{ name: 'notes.txt' }] }) } })
  assert.deepEqual((await verifyReleases(repoOf(), [{ name: 'gmail' }], empty.fetchJson)).reasons, ['Release "v0.1.0" has no .wasm asset for "gmail".'])

  const untagged = fakeGitHub({ releases: { 'acme/gmail': { assets: [] } } })
  assert.match((await verifyReleases(repoOf(), [{ name: 'gmail' }], untagged.fetchJson)).reasons[0], /Release "\(untagged\)"/)
})

test('verifyReleases asks the latest release once, and needs an asset named after each of several connectors', async () => {
  const github = fakeGitHub({ releases: { 'acme/gmail': releaseFor(['gmail']) } })
  const result = await verifyReleases(repoOf(), [{ name: 'gmail' }, { name: 'drive' }], github.fetchJson)

  assert.deepEqual(result.connectors.map((c) => c.name), ['gmail'])
  assert.match(result.reasons[0], /^Release "v0\.1\.0" has no "drive\.wasm", and "drive" has no drive-v<version> tag\./)
  assert.equal(github.calls.filter((call) => String(call.url).endsWith('/releases/latest')).length, 1)
})

test('verifyReleases takes any component name for a single connector, but not from several components', async () => {
  const one = fakeGitHub({ releases: { 'acme/gmail': releaseFor([], { assets: [{ name: 'anything.wasm', digest: 'sha256:x' }] }) } })
  assert.equal((await verifyReleases(repoOf(), [{ name: 'gmail' }], one.fetchJson)).connectors[0].release.asset.name, 'anything.wasm')

  const two = fakeGitHub({ releases: { 'acme/gmail': releaseFor(['a', 'b']) } })
  assert.equal((await verifyReleases(repoOf(), [{ name: 'gmail' }], two.fetchJson)).connectors.length, 0)
})

test('verifyReleases warns about an asset an install cannot verify, and a pre-release', async () => {
  const github = fakeGitHub({ releases: { 'acme/gmail': releaseFor([], { assets: [{ name: 'gmail.wasm' }], prerelease: true, published_at: undefined }) } })
  const result = await verifyReleases(repoOf(), [{ name: 'gmail' }], github.fetchJson)

  assert.equal(result.connectors.length, 1)
  assert.deepEqual(result.connectors[0].release, { tag: 'v0.1.0', publishedAt: '', asset: { name: 'gmail.wasm', size: 0, digest: '' } })
  assert.deepEqual(result.warnings, [
    'GitHub publishes no digest for "gmail.wasm" of release "v0.1.0", so an install cannot verify it.',
    'Release "v0.1.0", which "gmail" installs from, is marked as a pre-release.',
  ])
})

test('verifyReleases downgrades a failed check to a warning', async () => {
  // A timeout says nothing about the release. Dropping a working connector out
  // of the catalog on a bad network day would be the worse answer.
  const result = await verifyReleases(repoOf(), [{ name: 'gmail' }], async () => {
    throw new Error('fetch failed')
  })

  assert.deepEqual(result.connectors, [{ name: 'gmail', release: null }])
  assert.deepEqual(result.warnings, ['Could not check the release of "gmail": fetch failed'])
})

test('verifyReleases checks a few connectors at a time', async () => {
  let inFlight = 0
  let peak = 0
  const fetchJson = async (url) => {
    inFlight += 1
    peak = Math.max(peak, inFlight)
    await new Promise((resolve) => setImmediate(resolve))
    inFlight -= 1
    return String(url).endsWith('/releases/latest') ? releaseFor(names) : []
  }
  const names = Array.from({ length: 10 }, (_, i) => `c${i}`)
  const result = await verifyReleases(repoOf(), names.map((name) => ({ name })), fetchJson)
  assert.equal(result.connectors.length, 10)
  assert.ok(peak <= RELEASE_CHECKS_AT_ONCE, `expected at most ${RELEASE_CHECKS_AT_ONCE} concurrent checks, saw ${peak}`)
})

test('repoWarnings says when a repository is archived or says nothing about itself', () => {
  assert.deepEqual(repoWarnings({ archived: false, description: 'x' }), [])
  assert.match(repoWarnings({ archived: true, description: 'x' })[0], /archived/)
  assert.match(repoWarnings({ archived: false, description: '' })[0], /no description/)
})

test('toEntry publishes a wasm connector whose documents and release check out', async () => {
  const github = fakeGitHub({ files: repoFiles(), releases: { 'acme/gmail': releaseFor(['gmail']) } })
  const result = await toEntry(repoOf(), github)

  assert.equal(result.ok, true)
  assert.deepEqual(result.warnings, [])
  assert.equal(result.connectors[0].title, 'gmail')
  assert.equal(result.connectors[0].release.tag, 'v0.1.0')
})

test('toEntry excludes a wasm connector the catalog does not accept the licence of', async () => {
  const github = fakeGitHub({ files: repoFiles() })
  for (const license of [{ spdx_id: 'GPL-3.0' }, { spdx_id: 'AGPL-3.0' }, null]) {
    const result = await toEntry(repoOf({ license }), github)
    assert.equal(result.ok, false)
    assert.match(result.reason, /catalog lists wasm connectors under/)
  }
})

test('toEntry accepts every licence the policy names', async () => {
  const github = fakeGitHub({ files: repoFiles(), releases: { 'acme/gmail': releaseFor(['gmail']) } })
  for (const id of ['MIT', 'Apache-2.0']) {
    const result = await toEntry(repoOf({ license: { spdx_id: id } }), github)
    assert.equal(result.ok, true, id)
  }
})

test('the licence policy does not apply to a remote MCP server', async () => {
  // There is no code to be licensed: the repository is a pointer to somebody's
  // hosted server, and refusing it over its own licence would be refusing to
  // list the service.
  const github = fakeGitHub({ files: { [fileAt('acme/gmail', REMOTE_FILE)]: remoteFile({ name: 'acme', description: 'x' }) } })
  const result = await toEntry(repoOf({ topics: [REMOTE_TOPIC], license: { spdx_id: 'GPL-3.0' } }), github)

  assert.equal(result.ok, true)
  assert.equal(result.remote.url, 'https://mcp.acme.test/mcp')
  assert.equal(result.remote.category, 'email')
  assert.deepEqual(result.connectors, [])
})

test('toEntry excludes a remote repository with no remote file, or one filed nowhere', async () => {
  const none = await toEntry(repoOf({ topics: [REMOTE_TOPIC] }), fakeGitHub({ files: {} }))
  assert.equal(none.ok, false)
  assert.match(none.reason, new RegExp(`No ${REMOTE_FILE}`))

  const unfiled = fakeGitHub({ files: { [fileAt('acme/gmail', REMOTE_FILE)]: JSON.stringify({ url: 'https://mcp.acme.test/mcp' }) } })
  assert.match((await toEntry(repoOf({ topics: [REMOTE_TOPIC] }), unfiled)).reason, /"group" and "category" are required/)
})

test('toEntry keeps what it managed to read when the release is the problem', async () => {
  const github = fakeGitHub({ files: repoFiles(), releases: {} })
  const result = await toEntry(repoOf(), github)

  assert.equal(result.ok, false)
  assert.match(result.reason, /"gmail" has no release/)
  assert.equal(result.connectors[0].name, 'gmail', 'so the author can see what was read of theirs')
})

test('toEntry lists the connectors that have a component, leaves out the rest, and trims its bundles', async () => {
  const github = fakeGitHub({
    files: repoFiles('acme/gmail', ['gmail', 'drive'], { index: { bundles: [{ name: 'google', connectors: ['gmail', 'drive'] }, { name: 'files', connectors: ['drive'] }] } }),
    tags: { 'acme/gmail': ['gmail-v0.1.0'] },
    tagged: { 'acme/gmail': { 'gmail-v0.1.0': ownRelease('gmail') } },
  })
  const result = await toEntry(repoOf(), github)

  assert.equal(result.ok, true)
  assert.deepEqual(result.connectors.map((c) => [c.name, c.release.tag]), [['gmail', 'gmail-v0.1.0']])
  assert.deepEqual(result.bundles.map((b) => [b.name, b.connectors]), [['google', ['gmail']]])
  const text = result.warnings.join('\n')
  assert.match(text, /Left out of the catalog: "drive" has no release/)
  assert.match(text, /the bundle "google" lists drive/)
  assert.match(text, /the bundle "files" lists drive/)
})

test('toEntry lists a wasm repository with its remote servers, even when no connector has a release', async () => {
  const good = await toEntry(repoOf(), suiteWithRemotes(['remote/a.json'], { 'remote/a.json': remoteFile() }))
  assert.equal(good.ok, true)
  assert.deepEqual(good.remotes.map((r) => r.name), ['docs'])
  assert.equal(good.connectors[0].release.tag, 'v0.1.0')

  const github = fakeGitHub({ files: repoFiles('acme/gmail', ['gmail'], { index: { remotes: [{ file: 'remote/a.json' }] }, extra: { 'remote/a.json': remoteFile() } }) })
  const remotesOnly = await toEntry(repoOf(), github)
  assert.equal(remotesOnly.ok, true)
  assert.deepEqual(remotesOnly.connectors, [])
  assert.match(remotesOnly.warnings.join('\n'), /Left out of the catalog: "gmail" has no release/)
})

test('toEntry excludes a connector with no icon or no instructions, naming the rule', async () => {
  const noIcons = fakeGitHub({
    files: repoFiles('acme/gmail', ['gmail'], { extra: { 'gmail/manifest.json': manifestFor('gmail', { icons: [] }) } }),
    releases: { 'acme/gmail': releaseFor(['gmail']) },
  })
  const withoutIcons = await toEntry(repoOf(), noIcons)
  assert.equal(withoutIcons.ok, false)
  assert.match(withoutIcons.reason, /"icons" is required/)

  const noInstructions = fakeGitHub({
    files: repoFiles('acme/gmail', ['gmail'], { extra: { 'gmail/manifest.json': manifestFor('gmail', { instructions: '' }) } }),
    releases: { 'acme/gmail': releaseFor(['gmail']) },
  })
  const withoutInstructions = await toEntry(repoOf(), noInstructions)
  assert.equal(withoutInstructions.ok, false)
  assert.match(withoutInstructions.reason, /"instructions" is required/)
})

test('toEntry reports every connector that fails the listing bar, not just the first', async () => {
  const github = fakeGitHub({
    files: repoFiles('acme/suite', ['a', 'b'], { extra: { 'a/manifest.json': manifestFor('gmail', { icons: [] }), 'b/manifest.json': manifestFor('drive', { instructions: '' }) } }),
    releases: { 'acme/suite': releaseFor(['gmail', 'drive']) },
  })
  const result = await toEntry(suite(), github)

  assert.equal(result.ok, false)
  assert.match(result.reason, /a\/manifest\.json.*"icons" is required/)
  assert.match(result.reason, /b\/manifest\.json.*"instructions" is required/)
})

test('toEntry gathers warnings from the documents and the repository', async () => {
  const github = fakeGitHub({
    files: repoFiles('acme/gmail', ['gmail'], { extra: { 'gmail/manifest.json': manifestFor('gmail', { extra: 1 }) } }),
    releases: { 'acme/gmail': releaseFor([], { assets: [{ name: 'gmail.wasm' }] }) },
  })
  const result = await toEntry(repoOf({ archived: true }), github)

  const text = result.warnings.join('\n')
  assert.equal(result.ok, true)
  assert.match(text, /a key the server does not know/)
  assert.match(text, /no digest/)
  assert.match(text, /archived/)
})

test('this repository\'s own index and documents pass the rules the catalog reads it by', async () => {
  const root = new URL('..', import.meta.url).pathname
  const fetchText = async (url) => {
    const path = String(url).split('/main/')[1]
    return existsSync(join(root, path)) ? readFile(join(root, path), 'utf8') : null
  }
  const read = await readConnectors(repoOf({ full_name: 'agentrq/mesher-connectors' }), fetchText)
  assert.equal(read.ok, true, read.reason)
  assert.deepEqual(read.warnings, [])
  assert.ok(read.connectors.length > 0)
  assert.ok(read.remotes.length > 0)
  assert.deepEqual(listedBundles(read.bundles, read.connectors, read.remotes).warnings, [])
})

test('popularity is a log curve, flattening past the ceiling', () => {
  assert.equal(popularity(0), 0)
  assert.equal(popularity(10_000), 1)
  assert.equal(popularity(50_000), 1)
  assert.equal(popularity(undefined), 0)
  assert.ok(popularity(50) - popularity(0) > popularity(10_000) - popularity(5000))
})

test('freshness halves over the half-life', () => {
  assert.equal(Math.round(freshness(daysAgo(0), NOW) * 100) / 100, 1)
  assert.equal(Math.round(freshness(daysAgo(90), NOW) * 100) / 100, 0.5)
  assert.equal(freshness('', NOW), 0)
  assert.equal(freshness(daysAgo(-30), NOW), 1)
})

test('completeness rewards a row that introduces itself', () => {
  assert.equal(completeness(entry()), 1)
  assert.equal(
    completeness(entry({ warnings: ['x'], description: '', topics: [CATALOG_TOPIC], archived: true, connectors: [{ name: 'g', description: '', icons: 0 }] })),
    0,
  )
})

test('completeness counts a remote server as having both a description and an icon', () => {
  const remote = entry({ connectors: [], remote: { url: 'https://x.test', description: 'x' } })
  assert.equal(completeness(remote), 1)
})

test('scoreEntry sums the weights into a readable percent', () => {
  assert.equal(scoreEntry(entry({ stars: 10_000, pushedAt: daysAgo(0) }), NOW), 100)
  assert.deepEqual(WEIGHTS, { popularity: 60, freshness: 30, completeness: 10 })
})

test('rank numbers the catalog, and breaks ties the same way every run', () => {
  const entries = [entry({ fullName: 'z/one' }), entry({ fullName: 'a/one' }), entry({ fullName: 'b/two', stars: 500 })]
  const ranked = rank(entries, NOW)

  assert.deepEqual(ranked.map((e) => e.fullName), ['b/two', 'a/one', 'z/one'])
  assert.deepEqual(ranked.map((e) => e.rank), [1, 2, 3])
  assert.deepEqual(rank([...entries].reverse(), NOW).map((e) => e.fullName), ['b/two', 'a/one', 'z/one'])
})

test('flagNameConflicts names both claimants and drops neither', () => {
  const entries = [
    entry({ fullName: 'acme/gmail' }),
    entry({ fullName: 'other/gmail' }),
    entry({ fullName: 'acme/drive', connectors: [{ name: 'drive' }] }),
    entry({ fullName: 'acme/broken', ok: false, connectors: [] }),
  ]
  const flagged = flagNameConflicts(entries)

  assert.deepEqual(flagged[0].nameConflict, ['other/gmail'])
  assert.match(flagged[0].warnings[0], /The name "gmail" is also claimed by other\/gmail/)
  assert.equal(flagged[2].nameConflict, undefined)
  assert.equal(flagged[3].nameConflict, undefined, 'a repository publishing nothing claims no name')
  assert.equal(flagged.length, 4)
})

test('flagNameConflicts reports every contested name of a repository publishing several', () => {
  const entries = [
    entry({ fullName: 'acme/suite', connectors: [{ name: 'gmail' }, { name: 'drive' }] }),
    entry({ fullName: 'other/gmail', connectors: [{ name: 'gmail' }] }),
    entry({ fullName: 'other/drive', connectors: [{ name: 'drive' }] }),
  ]
  const flagged = flagNameConflicts(entries)

  assert.deepEqual(flagged[0].nameConflict, ['other/gmail', 'other/drive'])
  assert.match(flagged[0].warnings[0], /The names "gmail", "drive" are also claimed/)
})

test('flagNameConflicts counts a remote connector by the name it installs as', () => {
  const entries = [
    entry({ fullName: 'acme/gmail' }),
    entry({ fullName: 'other/remote', connectors: [], remote: { url: 'https://x.test', name: 'gmail' } }),
  ]
  assert.deepEqual(flagNameConflicts(entries)[1].nameConflict, ['acme/gmail'])
})

test('flagNameConflicts counts the named remote servers a wasm repository lists', () => {
  const entries = [
    entry({ fullName: 'acme/suite', remotes: [{ url: 'https://x.test', name: 'docs' }, { url: 'https://y.test', name: '' }] }),
    entry({ fullName: 'other/docs', connectors: [{ name: 'docs' }] }),
  ]
  const flagged = flagNameConflicts(entries)
  assert.deepEqual(flagged[0].nameConflict, ['other/docs'])
  assert.match(flagged[0].warnings[0], /The name "docs" is also claimed by other\/docs/)
  assert.deepEqual(flagged[1].nameConflict, ['acme/suite'])
})

test('serverKey spells one server one way, and keeps a string it cannot parse', () => {
  assert.equal(serverKey('https://MCP.Acme.test:443/mcp/'), 'https://mcp.acme.test/mcp')
  assert.equal(serverKey('https://mcp.acme.test'), 'https://mcp.acme.test')
  assert.equal(serverKey('https://mcp.acme.test/MCP'), 'https://mcp.acme.test/MCP', 'a path is case-sensitive')
  assert.equal(serverKey('not a url'), 'not a url')
})

test('dropDuplicateServers keeps a server on the row with the most stars, wherever it ranks', () => {
  const server = { url: 'https://mcp.acme.test/mcp', name: 'docs' }
  const fresh = entry({ fullName: 'new/docs', stars: 2, connectors: [], remote: server })
  const popular = entry({ fullName: 'old/docs', stars: 90, connectors: [], remote: { ...server, url: 'https://MCP.acme.test/mcp/' } })
  const { kept, dropped } = dropDuplicateServers([fresh, popular])

  assert.deepEqual(kept, [popular])
  assert.equal(dropped.length, 1)
  assert.equal(dropped[0].fullName, 'new/docs')
  assert.equal(dropped[0].ok, false)
  assert.equal(
    dropped[0].reason,
    'It serves only remote MCP servers a repository with more stars or a higher rank lists: https://mcp.acme.test/mcp (listed by old/docs).',
  )
})

test('dropDuplicateServers breaks a tie on stars by rank: the first row keeps the server', () => {
  const server = { url: 'https://mcp.acme.test/mcp', name: 'docs' }
  const first = entry({ fullName: 'z/first', stars: 0, connectors: [], remote: server })
  const second = entry({ fullName: 'a/second', stars: 0, connectors: [], remote: server })
  const { kept, dropped } = dropDuplicateServers([first, second])
  assert.deepEqual(kept, [first])
  assert.deepEqual(dropped.map((e) => e.fullName), ['a/second'])
})

test('dropDuplicateServers trims an index to the servers no more popular row lists', () => {
  const shared = { url: 'https://mcp.shared.test/mcp', name: 'shared' }
  const own = { url: 'https://mcp.own.test/mcp', name: 'own' }
  const owner = entry({ fullName: 'shared/shared', stars: 50, connectors: [], remote: shared })
  const suite = entry({ fullName: 'acme/suite', stars: 5, remotes: [shared, own] })
  const other = { url: 'https://mcp.other.test/mcp', name: 'other' }
  const remotesOnly = entry({ fullName: 'acme/remotes', stars: 5, connectors: [], remotes: [other, shared, own] })
  const duplicatesOnly = entry({ fullName: 'acme/copies', stars: 1, connectors: [], remotes: [shared] })
  const withConnectors = entry({ fullName: 'acme/gmail', stars: 1, remotes: [shared] })
  const { kept, dropped } = dropDuplicateServers([owner, suite, remotesOnly, duplicatesOnly, withConnectors])

  assert.deepEqual(kept.map((e) => e.fullName), ['shared/shared', 'acme/suite', 'acme/remotes', 'acme/gmail'])
  assert.deepEqual(kept[1].remotes, [own], 'its own server stays, the shared one goes')
  assert.deepEqual(kept[1].warnings, [
    'Left out remote MCP servers a repository with more stars or a higher rank lists: https://mcp.shared.test/mcp (listed by shared/shared).',
  ])
  assert.deepEqual(kept[2].remotes, [other], 'own stays on acme/suite: as many stars, ranked above it')
  assert.match(kept[2].warnings[0], /https:\/\/mcp\.shared\.test\/mcp \(listed by shared\/shared\), https:\/\/mcp\.own\.test\/mcp \(listed by acme\/suite\)\.$/)
  assert.deepEqual(kept[3].remotes, [], 'a repository with connectors stays listed with no remote servers')
  assert.equal(kept[3].connectors.length, 1)
  assert.deepEqual(dropped.map((e) => e.fullName), ['acme/copies'])
  assert.match(dropped[0].reason, /^It serves only remote MCP servers a repository with more stars or a higher rank lists: https:\/\/mcp\.shared\.test\/mcp \(listed by shared\/shared\)\.$/)
})

test('dropDuplicateServers takes a server another row keeps out of this row\'s bundles too', () => {
  const shared = { url: 'https://mcp.shared.test/mcp', name: 'shared' }
  const own = { url: 'https://mcp.own.test/mcp', name: 'own' }
  const owner = entry({ fullName: 'shared/shared', stars: 50, connectors: [], remote: shared })
  const suite = entry({
    fullName: 'acme/suite',
    stars: 5,
    remotes: [shared, own],
    bundles: [
      { name: 'mixed', title: 'Mixed', description: '', connectors: ['gmail', 'shared', 'own'] },
      { name: 'lost', title: 'Lost', description: '', connectors: ['shared'] },
    ],
  })
  const unbundled = entry({ fullName: 'acme/plain', stars: 1, remotes: [shared] })
  delete unbundled.bundles
  const { kept } = dropDuplicateServers([owner, suite, unbundled])
  assert.deepEqual(kept[1].bundles, [{ name: 'mixed', title: 'Mixed', description: '', connectors: ['gmail', 'own'] }])
  assert.deepEqual(kept[2].bundles, [])
})

test('dropDuplicateServers leaves alone rows serving no server or distinct ones', () => {
  const rows = [
    entry(),
    entry({ fullName: 'a/one', connectors: [], remote: { url: 'https://one.test/mcp' } }),
    entry({ fullName: 'a/two', remotes: [{ url: 'https://two.test/mcp' }] }),
  ]
  assert.deepEqual(dropDuplicateServers(rows), { kept: rows, dropped: [] })
})

test('buildCatalog lists a remote server once, on the more popular repository, and excludes the copy', async () => {
  const copy = item({ full_name: 'fan/docs', name: 'docs', topics: [REMOTE_TOPIC], stargazers_count: 0, html_url: 'https://github.com/fan/docs' })
  const files = {
    ...repoFiles('acme/gmail', ['gmail'], { index: { remotes: [{ file: 'remote/a.json' }] }, extra: { 'remote/a.json': remoteFile() } }),
    [fileAt('fan/docs', REMOTE_FILE)]: remoteFile({ url: 'https://MCP.acme.test/mcp/', name: 'fandocs' }) }
  const search = (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? [item()] : query.startsWith(`topic:${REMOTE_TOPIC}`) ? [copy] : [])
  const fake = fakeGitHub({ itemsFor: search, files, releases: { 'acme/gmail': releaseFor(['gmail']) } })
  const { catalog, excluded } = await buildCatalog({ ...fake, now: () => NOW })

  assert.deepEqual(catalog.repositories.map((r) => [r.rank, r.full_name]), [[1, 'acme/gmail']])
  assert.equal(catalog.repositories[0].remotes[0].url, 'https://mcp.acme.test/mcp')
  assert.deepEqual(catalog.counts, { found: 2, listed: 1, excluded: 1, warned: 0 })
  assert.deepEqual(excluded, [
    {
      full_name: 'fan/docs',
      html_url: 'https://github.com/fan/docs',
      license: 'MIT',
      reason: 'It serves only remote MCP servers a repository with more stars or a higher rank lists: https://mcp.acme.test/mcp/ (listed by acme/gmail).',
    },
  ])
})

test('buildCatalog publishes what the server reads, and what it ignores', async () => {
  const repos = [item(), item({ full_name: 'acme/drive', name: 'drive', stargazers_count: 500 })]
  const github = fakeGitHub({
    itemsFor: (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? repos : []),
    files: { ...repoFiles('acme/gmail', ['gmail']), ...repoFiles('acme/drive', ['drive']) },
    releases: { 'acme/gmail': releaseFor(['gmail']), 'acme/drive': releaseFor(['drive']) },
  })

  const { catalog: index, excluded } = await buildCatalog({ ...github, now: () => NOW, concurrency: 1 })
  assert.equal(index.schemaVersion, SCHEMA_VERSION)
  assert.equal(index.generatedAt, '2026-10-10T00:00:00.000Z')
  assert.deepEqual(index.topics, TOPICS)
  assert.deepEqual(index.counts, { found: 2, listed: 2, excluded: 0, warned: 0 })
  assert.deepEqual(index.repositories.map((r) => r.full_name), ['acme/drive', 'acme/gmail'])
  assert.equal(index.excluded, EXCLUDED_FILE, 'the catalog points at the companion file, it does not carry the rows')
  assert.deepEqual(excluded, [])
  assert.match(index.$comment, /do not edit/)
})

test('buildCatalog publishes the remote servers a wasm repository lists, on its row', async () => {
  const github = suiteWithRemotes(['remote/a.json'], { 'remote/a.json': remoteFile() })
  const search = (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? [item()] : [])
  const { catalog, excluded } = await buildCatalog({ ...github, fetchJson: fakeGitHub({ itemsFor: search, releases: { 'acme/gmail': releaseFor(['gmail']) } }).fetchJson, now: () => NOW })

  assert.deepEqual(excluded, [])
  const [row] = catalog.repositories
  assert.deepEqual(row.connectors.map((c) => c.name), ['gmail'])
  assert.deepEqual(row.remotes, [
    { url: 'https://mcp.acme.test/mcp', group: 'productivity', category: 'email', name: 'docs', title: 'Docs', description: 'Search the docs.' },
  ])
  assert.equal(row.connectors[0].release.tag, 'v0.1.0', 'each connector carries its own release')
  assert.equal('release' in row, false)
})

test('the catalog and its companion are catalog.json and catalog-excluded.json', () => {
  assert.equal(CATALOG_FILE, 'catalog.json')
  assert.equal(EXCLUDED_FILE, 'catalog-excluded.json')
  assert.equal(INDEX_FILE, 'mesher-manifest.json')
})

test('buildCatalog lists an excluded repository with the reason, outside the catalog', async () => {
  const github = fakeGitHub({
    itemsFor: (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? [item({ license: { spdx_id: 'GPL-3.0' } })] : []),
  })
  const { catalog: index, excluded } = await buildCatalog({ ...github, now: () => NOW })

  assert.deepEqual(index.repositories, [], 'the server must not offer a row it cannot install')
  assert.equal(index.excluded, EXCLUDED_FILE)
  assert.equal(index.counts.excluded, 1)
  assert.deepEqual(excluded[0].full_name, 'acme/gmail')
  assert.equal(excluded[0].license, 'GPL-3.0')
  assert.match(excluded[0].reason, /Licensed as "GPL-3.0"/)
})

test('buildCatalog counts the rows carrying a warning', async () => {
  const github = fakeGitHub({
    itemsFor: (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? [item({ archived: true })] : []),
    files: repoFiles(),
    releases: { 'acme/gmail': releaseFor(['gmail']) },
  })
  const { catalog: index } = await buildCatalog({ ...github, now: () => NOW })

  assert.equal(index.counts.listed, 1)
  assert.equal(index.counts.warned, 1)
  assert.match(index.repositories[0].warnings[0], /archived/)
})

test('buildCatalog works through a long list in bounded batches', async () => {
  const repos = Array.from({ length: 13 }, (_, i) => item({ full_name: `acme/c${i}`, name: `c${i}` }))
  const github = fakeGitHub({ itemsFor: (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? repos : []) })
  let inFlight = 0
  let peak = 0

  const { catalog: index } = await buildCatalog({
    fetchJson: github.fetchJson,
    fetchText: async (url) => {
      inFlight += 1
      peak = Math.max(peak, inFlight)
      await new Promise((resolve) => setImmediate(resolve))
      inFlight -= 1
      const name = url.split('/')[4]
      if (url.endsWith(INDEX_FILE)) return JSON.stringify({ manifestVersion: 1, group: 'productivity', category: 'email', connectors: [{ manifest: MANIFEST_FILE }] })
      return url.endsWith(MANIFEST_FILE) ? manifestFor(name) : null
    },
    now: () => NOW,
    concurrency: 4,
  })

  assert.equal(index.counts.found, 13)
  assert.ok(peak <= 4, `expected at most 4 concurrent reads, saw ${peak}`)
})

test('buildCatalog carries truncation through to the published file', async () => {
  const totals = { [buildQuery(CATALOG_TOPIC)]: 40_000, [buildQuery(CATALOG_TOPIC, '0')]: 2000 }
  for (const bucket of STAR_BUCKETS) totals[buildQuery(CATALOG_TOPIC, bucket)] ??= 0
  const github = fakeGitHub({ totals, itemsFor: () => [] })

  assert.equal((await buildCatalog({ ...github, now: () => NOW })).catalog.truncated, true)
})

test('isUnchanged ignores the timestamp, and nothing else', () => {
  const index = { generatedAt: 'a', counts: { listed: 1 }, repositories: [] }
  assert.equal(isUnchanged({ ...index, generatedAt: 'b' }, index), true)
  assert.equal(isUnchanged({ ...index, counts: { listed: 2 } }, index), false)
  assert.equal(isUnchanged(null, index), false)
})

test('serialize writes a readable file that ends in a newline', () => {
  assert.equal(serialize({ count: 0 }), '{\n  "count": 0\n}\n')
})

test('describeFailure finds a message in whatever it is handed', () => {
  assert.equal(describeFailure(new Error('boom')), 'boom')
  assert.equal(describeFailure('boom'), 'boom')
  assert.equal(describeFailure(null), 'Unknown error')
})

test('createFetchers sends the token and the API version', async () => {
  const seen = []
  const fetchImpl = async (url, options) => {
    seen.push({ url, headers: options.headers })
    return { ok: true, status: 200, json: async () => ({ total_count: 0 }), text: async () => 'body' }
  }
  const { fetchJson, fetchText } = createFetchers('tok', fetchImpl)

  assert.deepEqual(await fetchJson('https://api.github.com/x'), { total_count: 0 })
  assert.equal(await fetchText('https://raw.githubusercontent.com/x'), 'body')
  assert.equal(seen[0].headers.authorization, 'Bearer tok')
  assert.equal(seen[0].headers['x-github-api-version'], '2022-11-28')
  assert.equal(seen[1].headers.accept, 'text/plain')
})

test('createFetchers sends no authorization header without a token', async () => {
  let headers
  await createFetchers('', async (url, options) => {
    headers = options.headers
    return { ok: true, status: 200, json: async () => ({}) }
  }).fetchJson('https://api.github.com/x')
  assert.equal('authorization' in headers, false)
})

test('createFetchers reads a 404 as absence, not failure', async () => {
  const fetchImpl = async () => ({ ok: false, status: 404, statusText: 'Not Found' })
  const { fetchJson, fetchText, fetchBytes } = createFetchers('tok', fetchImpl)
  assert.equal(await fetchJson('https://api.github.com/x'), null)
  assert.equal(await fetchText('https://raw.githubusercontent.com/x'), null)
  assert.equal(await fetchBytes('https://raw.githubusercontent.com/x'), null)
})

test('createFetchers reads a file as bytes, for an icon', async () => {
  let accept
  const fetchImpl = async (url, options) => {
    accept = options.headers.accept
    return { ok: true, status: 200, arrayBuffer: async () => new Uint8Array([0x89, 0x50]).buffer }
  }
  assert.deepEqual(await createFetchers('', fetchImpl).fetchBytes('https://raw.githubusercontent.com/x'), Buffer.from([0x89, 0x50]))
  assert.equal(accept, 'application/octet-stream')
})

test('createFetchers throws on anything else, naming the status and the url', async () => {
  const fetchImpl = async () => ({ ok: false, status: 403, statusText: 'rate limit exceeded' })
  await assert.rejects(
    () => createFetchers('tok', fetchImpl).fetchJson('https://api.github.com/x'),
    /403 rate limit exceeded for https:\/\/api.github.com\/x/,
  )
})

test('main writes the catalog and reports the change', async () => {
  const github = fakeGitHub({ itemsFor: (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? [item()] : []) })
  const written = []
  const outputs = []
  const logs = []

  const { changed, catalog: index, excluded } = await main({
    fetchers: { ...github, now: () => NOW },
    readPrevious: async () => {
      throw new Error('ENOENT')
    },
    readPreviousExcluded: async () => {
      throw new Error('ENOENT')
    },
    write: async (contents) => written.push(contents),
    writeExcluded: async (contents) => written.push(contents),
    setOutput: async (value) => outputs.push(value),
    log: (line) => logs.push(line),
  })

  assert.equal(changed, true)
  assert.equal(written.length, 2, 'the catalog and its companion are written together')
  const catalog = JSON.parse(written[0])
  const companion = JSON.parse(written[1])
  assert.equal(catalog.counts.excluded, 1)
  assert.equal(catalog.excluded, EXCLUDED_FILE)
  assert.equal(companion.excluded.length, 1)
  assert.equal(companion.generatedAt, catalog.generatedAt, 'the two files are one build')
  assert.deepEqual(outputs, [true])
  assert.match(logs[0], /0 listed \(0 with warnings\), 1 excluded/)
  assert.equal(index.counts.found, 1)
  assert.equal(excluded.length, 1)
})

test('main leaves the file alone when nothing moved', async () => {
  const github = fakeGitHub({ itemsFor: (query) => (query.startsWith(`topic:${CATALOG_TOPIC}`) ? [item()] : []) })
  const fetchers = { ...github, now: () => NOW }
  const first = await main({
    fetchers,
    readPrevious: async () => '',
    readPreviousExcluded: async () => '',
    write: async () => {},
    writeExcluded: async () => {},
    setOutput: async () => {},
    log: () => {},
  })

  const written = []
  const writtenExcluded = []
  const logs = []
  const { changed } = await main({
    fetchers,
    // A day later: the same catalog, a new timestamp, and nothing to commit.
    readPrevious: async () => serialize({ ...first.catalog, generatedAt: '2026-10-09T00:00:00.000Z' }),
    readPreviousExcluded: async () => serialize(excludedFile(first.excluded, '2026-10-09T00:00:00.000Z')),
    write: async (contents) => written.push(contents),
    writeExcluded: async (contents) => writtenExcluded.push(contents),
    setOutput: async () => {},
    log: (line) => logs.push(line),
  })

  assert.equal(changed, false)
  assert.deepEqual(written, [], 'a rewritten file would be a commit saying nothing happened')
  assert.deepEqual(writtenExcluded, [], 'same for the companion file')
  assert.match(logs[0], /No change/)
})

test('main says so out loud when the catalog is incomplete', async () => {
  const totals = { [buildQuery(CATALOG_TOPIC)]: 40_000, [buildQuery(CATALOG_TOPIC, '0')]: 2000 }
  for (const bucket of STAR_BUCKETS) totals[buildQuery(CATALOG_TOPIC, bucket)] ??= 0
  const github = fakeGitHub({ totals, itemsFor: () => [] })
  const logs = []

  await main({
    fetchers: { ...github, now: () => NOW },
    readPrevious: async () => '',
    readPreviousExcluded: async () => '',
    write: async () => {},
    writeExcluded: async () => {},
    setOutput: async () => {},
    log: (line) => logs.push(line),
  })
  assert.match(logs[0], /incomplete/)
})

test('main hands the result to the Actions step that decides whether to commit', async () => {
  const github = fakeGitHub({ itemsFor: () => [] })
  const outputPath = join(await mkdtemp(join(tmpdir(), 'catalog-')), 'github-output')
  process.env.GITHUB_OUTPUT = outputPath
  try {
    await main({
      fetchers: { ...github, now: () => NOW },
      readPrevious: async () => '',
      readPreviousExcluded: async () => '',
      write: async () => {},
      writeExcluded: async () => {},
      log: () => {},
    })
    assert.equal(await readFile(outputPath, 'utf8'), 'changed=true\n')
  } finally {
    delete process.env.GITHUB_OUTPUT
  }
})

test('main writes nothing to an Actions output when it is not running in one', async () => {
  const github = fakeGitHub({ itemsFor: () => [] })
  delete process.env.GITHUB_OUTPUT
  const { changed } = await main({
    fetchers: { ...github, now: () => NOW },
    readPrevious: async () => '',
    readPreviousExcluded: async () => '',
    write: async () => {},
    writeExcluded: async () => {},
    log: () => {},
  })
  assert.equal(changed, true)
})

/** Runs the file as the program it becomes on the runner, with no network. */
function runCli(cwd, env = {}) {
  return new Promise((resolve) => {
    const child = spawn(
      execPath,
      ['--import', fileURLToPath(new URL('./fixtures/offline-github.mjs', import.meta.url)), SCRIPT_PATH],
      { cwd, env: { ...process.env, GITHUB_OUTPUT: '', ...env } },
    )
    let out = ''
    child.stdout.on('data', (chunk) => (out += chunk))
    child.stderr.on('data', (chunk) => (out += chunk))
    child.on('close', (code) => resolve({ code, out }))
  })
}

test('run as a program, it writes catalog.json into the working directory', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'catalog-cli-'))
  const { code, out } = await runCli(cwd)

  assert.equal(code, 0, out)
  const index = JSON.parse(await readFile(join(cwd, 'catalog.json'), 'utf8'))
  assert.deepEqual(index.topics, TOPICS)
  assert.deepEqual(index.repositories, [])
  assert.equal(index.excluded, EXCLUDED_FILE)
  const companion = JSON.parse(await readFile(join(cwd, 'catalog-excluded.json'), 'utf8'))
  assert.deepEqual(companion.excluded, [])
  assert.equal(companion.generatedAt, index.generatedAt, 'the two files are one build')
})

test('run as a program, it fails loudly when GitHub cannot be reached', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'catalog-cli-'))
  const { code, out } = await runCli(cwd, { OFFLINE_GITHUB_FAIL: '1' })

  assert.equal(code, 1, 'a schedule that cannot reach GitHub has to go red')
  assert.match(out, /fetch failed/)
})

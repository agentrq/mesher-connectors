// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/build-hooks-catalog.mjs: what makes a hook listable
 * (index, hook.json, a safe icon, its own release with `<name>.wasm`), what
 * leaves it or its repository out, and the file written.
 */

import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { execPath } from 'node:process'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import {
  HOOKS_CATALOG_FILE,
  HOOK_TOPIC,
  buildHooksCatalog,
  hookCompleteness,
  main,
  rankHooks,
  readHook,
  toHookEntry,
  toHookRow,
} from '../scripts/build-hooks-catalog.mjs'
import { hookDoc } from './fixtures/hooks.mjs'

const SVG = '<svg xmlns="http://www.w3.org/2000/svg"/>'
const NOW = Date.parse('2026-12-08T00:00:00Z')

const repoOf = (fullName = 'acme/hooks', overrides = {}) => ({
  fullName,
  owner: fullName.split('/')[0],
  name: fullName.split('/')[1],
  description: 'Hooks.',
  license: 'Apache-2.0',
  topics: [HOOK_TOPIC, 'webhooks'],
  stars: 5,
  archived: false,
  pushedAt: '2026-12-01T00:00:00Z',
  defaultBranch: 'main',
  url: `https://github.com/${fullName}`,
  repo: { full_name: fullName, html_url: `https://github.com/${fullName}` },
  ...overrides,
})

const raw = (fullName, path) => `https://raw.githubusercontent.com/${fullName}/main/${path}`
const atTag = (fullName, tag, path) => `https://raw.githubusercontent.com/${fullName}/refs/tags/${tag}/${path}`
const tagUrl = (fullName, tag) => `https://api.github.com/repos/${fullName}/releases/tags/${tag}`

/**
 * Fetchers over one repository holding `names` as hooks, each released,
 * with `extra` URLs overriding (null for a 404, an Error to throw).
 */
function fetchersFor(fullName, names, extra = {}) {
  const urls = new Map()
  urls.set(raw(fullName, 'mesher-hooks.json'), JSON.stringify({ manifestVersion: 1, hooks: names.map((name) => ({ manifest: `hooks/${name}/hook.json` })) }))
  for (const name of names) {
    const tag = `${name}-v1.0.0`
    for (const url of [raw(fullName, `hooks/${name}/hook.json`), atTag(fullName, tag, `hooks/${name}/hook.json`)]) {
      urls.set(url, JSON.stringify(hookDoc({ name })))
    }
    urls.set(atTag(fullName, tag, `hooks/${name}/icon.svg`), Buffer.from(SVG))
    urls.set(tagUrl(fullName, tag), {
      tag_name: tag,
      published_at: '2026-12-02T00:00:00Z',
      assets: [{ name: `${name}.wasm`, size: 10, digest: 'sha256:ab' }, { name: `${name}.wasm.sha256`, size: 78 }],
    })
  }
  for (const [url, value] of Object.entries(extra)) urls.set(url, value)
  const get = async (url) => {
    const value = urls.has(url) ? urls.get(url) : null
    if (value instanceof Error) throw value
    return value
  }
  return { fetchJson: get, fetchText: get, fetchBytes: get, urls }
}

test('a hook with a safe icon and its own release is listed, with where to install it from', async () => {
  const fetchers = fetchersFor('acme/hooks', ['demo'])
  const read = await readHook(repoOf(), 'hooks/demo/hook.json', fetchers)
  assert.deepEqual(read.warnings, [])
  assert.deepEqual(read.hook.release, {
    tag: 'demo-v1.0.0',
    publishedAt: '2026-12-02T00:00:00Z',
    asset: { name: 'demo.wasm', size: 10, digest: 'sha256:ab' },
    checksum: 'demo.wasm.sha256',
  })
  assert.equal(read.hook.icon, atTag('acme/hooks', 'demo-v1.0.0', 'hooks/demo/icon.svg'))
  assert.equal(read.hook.group, 'software')
})

test('the row is the hook.json and icon at the release tag, which a host installs, not the default branch', async () => {
  const path = 'hooks/demo/hook.json'
  // main moved on without a new release: other events, another icon.
  const fetchers = fetchersFor('acme/hooks', ['demo'], {
    [raw('acme/hooks', path)]: JSON.stringify(hookDoc({ events: [{ name: 'demo.renamed' }], icon: 'other.svg' })),
    [raw('acme/hooks', 'hooks/demo/other.svg')]: Buffer.from(SVG),
  })
  const read = await readHook(repoOf(), path, fetchers)
  assert.deepEqual(read.hook.events, [{ name: 'demo.happened', description: 'Something happened.' }])
  assert.equal(read.hook.icon, atTag('acme/hooks', 'demo-v1.0.0', 'hooks/demo/icon.svg'))
})

test('a hook whose icon, release or tagged hook.json is missing or wrong is not listed', async () => {
  const path = 'hooks/demo/hook.json'
  const tag = 'demo-v1.0.0'
  const reason = async (extra) => (await readHook(repoOf(), path, fetchersFor('acme/hooks', ['demo'], extra))).reason
  assert.equal(await reason({ [raw('acme/hooks', path)]: '{' }).then((r) => r.startsWith('hooks/demo/hook.json is not valid JSON')), true)
  assert.equal(await reason({ [atTag('acme/hooks', tag, 'hooks/demo/icon.svg')]: null }), 'hooks/demo/hook.json: its icon hooks/demo/icon.svg is not in demo-v1.0.0.')
  assert.equal(
    await reason({ [atTag('acme/hooks', tag, 'hooks/demo/icon.svg')]: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"><script/></svg>') }),
    'hooks/demo/icon.svg: not a safe icon: an SVG icon may not use <script>.',
  )
  const pngDoc = JSON.stringify(hookDoc({ icon: 'icon.png' }))
  const png = fetchersFor('acme/hooks', ['demo'], { [raw('acme/hooks', path)]: pngDoc, [atTag('acme/hooks', tag, path)]: pngDoc, [atTag('acme/hooks', tag, 'hooks/demo/icon.png')]: Buffer.from('GIF') })
  assert.equal((await readHook(repoOf(), path, png)).reason, 'hooks/demo/icon.png: not a safe icon: not a PNG: its signature is wrong.')
  // A safe icon too big for the data: URI a hook prints (mesher's MAX_ICON).
  const big = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg"><desc>${'x'.repeat(13 * 1024)}</desc></svg>`)
  assert.match(await reason({ [atTag('acme/hooks', tag, 'hooks/demo/icon.svg')]: big }), /^hooks\/demo\/icon\.svg: as a data: URI it has \d+ bytes, and a hook's icon may have at most 16384\.$/)
  assert.equal(await reason({ [tagUrl('acme/hooks', tag)]: null }), '"demo" 1.0.0 has no release demo-v1.0.0, so there is no component to install.')
  assert.equal(await reason({ [tagUrl('acme/hooks', tag)]: { assets: [{ name: 'other.wasm' }] } }), 'Release "demo-v1.0.0" has no "demo.wasm" asset.')
  assert.equal(await reason({ [tagUrl('acme/hooks', tag)]: {} }), 'Release "demo-v1.0.0" has no "demo.wasm" asset.')
  assert.equal(
    await reason({ [tagUrl('acme/hooks', tag)]: { assets: [{ name: 'demo.wasm', digest: 'sha256:ab' }] } }),
    'Release "demo-v1.0.0" has no "demo.wasm.sha256" asset, which a host checks "demo.wasm" against.',
  )
  assert.equal(await reason({ [atTag('acme/hooks', tag, path)]: null }), 'At demo-v1.0.0: No hooks/demo/hook.json in this repository.')
  assert.equal(
    await reason({ [atTag('acme/hooks', tag, path)]: JSON.stringify(hookDoc({ version: '0.9.0' })) }),
    'hooks/demo/hook.json at demo-v1.0.0 is "demo" 0.9.0, not "demo" 1.0.0.',
  )
  assert.equal(
    await reason({ [atTag('acme/hooks', tag, path)]: JSON.stringify(hookDoc({ name: 'other' })) }),
    'hooks/demo/hook.json at demo-v1.0.0 is "other" 1.0.0, not "demo" 1.0.0.',
  )

  const bare = await readHook(
    repoOf(),
    path,
    fetchersFor('acme/hooks', ['demo'], { [tagUrl('acme/hooks', tag)]: { prerelease: true, assets: [{ name: 'demo.wasm' }, { name: 'demo.wasm.sha256' }] } }),
  )
  assert.deepEqual(bare.warnings, [
    'GitHub publishes no digest for "demo.wasm" of release "demo-v1.0.0"; a host checks it against "demo.wasm.sha256" alone.',
    'Release "demo-v1.0.0", which "demo" installs from, is marked as a pre-release.',
  ])
  assert.deepEqual(bare.hook.release, { tag, publishedAt: '', asset: { name: 'demo.wasm', size: 0, digest: '' }, checksum: 'demo.wasm.sha256' })
})

test('a repository lists the hooks that check out, and says why it left the others out', async () => {
  const fullName = 'acme/hooks'
  const fetchers = fetchersFor(fullName, ['alpha', 'beta', 'gamma', 'zeta'], {
    [tagUrl(fullName, 'beta-v1.0.0')]: null,
    [raw(fullName, 'hooks/gamma/hook.json')]: new Error('timeout'),
    // Two files claiming one name: the second is left out.
    [raw(fullName, 'hooks/zeta/hook.json')]: JSON.stringify(hookDoc({ name: 'alpha' })),
    [atTag(fullName, 'alpha-v1.0.0', 'hooks/zeta/hook.json')]: JSON.stringify(hookDoc({ name: 'alpha' })),
    [atTag(fullName, 'alpha-v1.0.0', 'hooks/zeta/icon.svg')]: Buffer.from(SVG),
  })
  const entry = await toHookEntry(repoOf(fullName), fetchers, { concurrency: 2 })
  assert.equal(entry.ok, true)
  assert.deepEqual(entry.hooks.map((hook) => hook.name), ['alpha'])
  assert.deepEqual(entry.warnings, [
    'Left out of the catalog: "beta" 1.0.0 has no release beta-v1.0.0, so there is no component to install.',
    'Left out of the catalog: hooks/gamma/hook.json could not be read: timeout',
    'Left out of the catalog: hooks/zeta/hook.json: another hook of this repository is already named "alpha".',
  ])
})

test('a read that fails keeps what the last catalog listed, rather than delisting a working hook', async () => {
  const fullName = 'acme/hooks'
  const listedBefore = (await toHookEntry(repoOf(fullName), fetchersFor(fullName, ['alpha', 'gamma']))).hooks
  const previous = { full_name: fullName, hooks: listedBefore }

  // A 502 on one hook's release lookup: that hook stays, as it was.
  const flaky = fetchersFor(fullName, ['alpha', 'gamma'], { [tagUrl(fullName, 'gamma-v1.0.0')]: new Error('502 Bad Gateway') })
  const one = await toHookEntry(repoOf(fullName), flaky, { previous })
  assert.deepEqual(one.hooks, listedBefore)
  assert.deepEqual(one.warnings, ['hooks/gamma/hook.json could not be read: 502 Bad Gateway; listed as the last catalog had it.'])

  // The index itself: the whole row stays.
  const down = fetchersFor(fullName, ['alpha', 'gamma'], { [raw(fullName, 'mesher-hooks.json')]: new Error('503 Service Unavailable') })
  const row = await toHookEntry(repoOf(fullName), down, { previous })
  assert.equal(row.ok, true)
  assert.deepEqual(row.hooks, listedBefore)
  assert.deepEqual(row.warnings, ['mesher-hooks.json could not be read: 503 Service Unavailable; listed as the last catalog had it.'])

  // Nothing listed before: left out with the reason, not a failed build.
  const fresh = await toHookEntry(repoOf(fullName), down)
  assert.equal(fresh.ok, false)
  assert.equal(fresh.reason, 'mesher-hooks.json could not be read: 503 Service Unavailable')

  // Through the whole build, with the last catalog's row.
  const catalog = await buildHooksCatalog({ ...searching([item(fullName)], down), now: () => NOW, previous: { repositories: [previous, null] } })
  assert.deepEqual(catalog.repositories[0].hooks, listedBefore)
  const broken = await buildHooksCatalog({ ...searching([item(fullName)], down), now: () => NOW, previous: { repositories: 'nope' } })
  assert.equal(broken.counts.excluded, 1)
})

test('a repository with no accepted licence, no index or no listable hook is excluded', async () => {
  const gpl = await toHookEntry(repoOf('acme/gpl', { license: 'GPL-3.0' }), fetchersFor('acme/gpl', ['demo']))
  assert.equal(gpl.ok, false)
  assert.match(gpl.reason, /GPL-3\.0/)
  const noIndex = await toHookEntry(repoOf('acme/none'), fetchersFor('acme/other', ['demo']))
  assert.equal(noIndex.reason, 'No mesher-hooks.json in this repository.')
  const none = await toHookEntry(repoOf(), fetchersFor('acme/hooks', ['a', 'b'], { [tagUrl('acme/hooks', 'a-v1.0.0')]: null, [tagUrl('acme/hooks', 'b-v1.0.0')]: null }))
  assert.equal(none.ok, false)
  assert.equal(none.reason, '"a" 1.0.0 has no release a-v1.0.0, so there is no component to install. "b" 1.0.0 has no release b-v1.0.0, so there is no component to install.')
})

test('rows are ranked, and a hook name two repositories use is flagged on both', () => {
  const hook = (name, description = 'x') => ({ name, description })
  const entries = [
    { ...repoOf('a/one', { stars: 1 }), ok: true, warnings: [], hooks: [hook('shared'), hook('own')] },
    { ...repoOf('b/two', { stars: 500 }), ok: true, warnings: ['w'], hooks: [hook('shared', '')] },
  ]
  const ranked = rankHooks(entries, NOW)
  assert.deepEqual(ranked.map((entry) => [entry.rank, entry.fullName]), [[1, 'b/two'], [2, 'a/one']])
  assert.deepEqual(ranked[0].nameConflicts, [{ name: 'shared', with: ['a/one'] }])
  assert.deepEqual(ranked[1].nameConflicts, [{ name: 'shared', with: ['b/two'] }])
  const row = toHookRow(ranked[0])
  assert.deepEqual(Object.keys(row), ['full_name', 'html_url', 'rank', 'score', 'warnings', 'nameConflicts', 'hooks'])
  assert.equal('nameConflicts' in toHookRow(rankHooks([entries[0]], NOW)[0]), false)
  assert.equal(hookCompleteness({ ...entries[1], description: '', topics: [HOOK_TOPIC], archived: true }), 0)
  assert.equal(hookCompleteness(entries[0]), 1)
  // Equal scores fall back to stars, then the name.
  const tied = rankHooks([{ ...entries[0], fullName: 'z/z' }, { ...entries[0], fullName: 'a/a' }], NOW)
  assert.deepEqual(tied.map((entry) => entry.fullName), ['a/a', 'z/z'])
})

/** Search results for `items` under the hook topic, then every other URL from `fetchers`. */
function searching(items, fetchers) {
  const fetchJson = async (url) => {
    if (url.startsWith('https://api.github.com/search/repositories?')) {
      assert.match(url, /q=topic%3Amesher-hook\+is%3Apublic|q=topic:mesher-hook\+is:public/)
      return { total_count: items.length, items }
    }
    return fetchers.fetchJson(url)
  }
  return { ...fetchers, fetchJson }
}

const item = (fullName, license = 'Apache-2.0') => ({
  full_name: fullName,
  name: fullName.split('/')[1],
  owner: { login: fullName.split('/')[0] },
  description: 'Hooks.',
  license: { spdx_id: license },
  topics: [HOOK_TOPIC],
  stargazers_count: 3,
  pushed_at: '2026-12-01T00:00:00Z',
  default_branch: 'main',
  html_url: `https://github.com/${fullName}`,
})

test('the hooks catalog lists, counts and excludes', async () => {
  const fetchers = fetchersFor('acme/hooks', ['demo'])
  const catalog = await buildHooksCatalog({ ...searching([item('acme/hooks'), item('acme/gpl', 'GPL-3.0')], fetchers), now: () => NOW })
  assert.equal(catalog.generatedAt, '2026-12-08T00:00:00.000Z')
  assert.equal(catalog.topic, 'mesher-hook')
  assert.deepEqual(catalog.counts, { found: 2, listed: 1, hooks: 1, excluded: 1, warned: 0 })
  assert.equal(catalog.repositories[0].full_name, 'acme/hooks')
  assert.equal(catalog.repositories[0].hooks[0].name, 'demo')
  assert.deepEqual(catalog.excluded.map((row) => [row.full_name, row.license]), [['acme/gpl', 'GPL-3.0']])
  assert.equal(catalog.truncated, false)
})

test('main writes hooks-catalog.json only when something changed', async () => {
  const fetchers = searching([item('acme/hooks')], fetchersFor('acme/hooks', ['demo']))
  const written = []
  const logs = []
  const outputs = []
  const run = (previous) =>
    main({
      fetchers,
      log: (line) => logs.push(line),
      readPrevious: async () => previous,
      write: async (contents) => written.push(contents),
      setOutput: async (changed) => outputs.push(changed),
    })
  const first = await run('not json')
  assert.equal(first.changed, true)
  assert.equal(written.length, 1)
  assert.match(logs[0], /^1 hooks in 1 repositories \(0 with warnings\), 0 excluded\. Hooks catalog updated\.$/)
  const again = await run(written[0])
  assert.equal(again.changed, false)
  assert.equal(written.length, 1)
  assert.match(logs[1], /No change\.$/)
  assert.deepEqual(outputs, [true, false])
  assert.equal(HOOKS_CATALOG_FILE, 'hooks-catalog.json')
})

test('main tells the Actions step whether to commit', async () => {
  const outputPath = join(await mkdtemp(join(tmpdir(), 'hooks-catalog-')), 'github-output')
  process.env.GITHUB_OUTPUT = outputPath
  try {
    await main({ fetchers: searching([], fetchersFor('acme/hooks', [])), readPrevious: async () => '', write: async () => {}, log: () => {} })
    assert.equal(await readFile(outputPath, 'utf8'), 'changed=true\n')
  } finally {
    delete process.env.GITHUB_OUTPUT
  }
  const { changed } = await main({ fetchers: searching([], fetchersFor('acme/hooks', [])), readPrevious: async () => '', write: async () => {}, log: () => {} })
  assert.equal(changed, true)
})

/** Runs the file as the program it becomes on the runner, with no network. */
function runCli(cwd, env = {}) {
  return new Promise((resolve) => {
    const child = spawn(
      execPath,
      ['--import', fileURLToPath(new URL('./fixtures/offline-github.mjs', import.meta.url)), fileURLToPath(new URL('../scripts/build-hooks-catalog.mjs', import.meta.url))],
      { cwd, env: { ...process.env, GITHUB_OUTPUT: '', ...env } },
    )
    let out = ''
    child.stdout.on('data', (chunk) => (out += chunk))
    child.stderr.on('data', (chunk) => (out += chunk))
    child.on('close', (code) => resolve({ code, out }))
  })
}

test('run as a program, it writes hooks-catalog.json, and fails loudly offline', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'hooks-catalog-cli-'))
  const { code, out } = await runCli(cwd)
  assert.equal(code, 0, out)
  const catalog = JSON.parse(await readFile(join(cwd, HOOKS_CATALOG_FILE), 'utf8'))
  assert.deepEqual(catalog.repositories, [])
  const failed = await runCli(cwd, { OFFLINE_GITHUB_FAIL: '1' })
  assert.equal(failed.code, 1)
  assert.match(failed.out, /fetch failed/)
})

test('main warns when the search was cut short', async () => {
  const full = async (url) => (url.startsWith('https://api.github.com/search/') ? { total_count: 1001, items: [] } : null)
  const logs = []
  const { catalog } = await main({
    fetchers: { fetchJson: full, fetchText: full, fetchBytes: full },
    log: (line) => logs.push(line),
    readPrevious: async () => '',
    write: async () => {},
    setOutput: async () => {},
  })
  assert.equal(catalog.truncated, true)
  assert.equal(logs[0], 'Warning: the search found more repositories than GitHub returns; the hooks catalog is incomplete.')
})

test('a setup breaking a rule is left off the row with a warning, and the hook is still listed', async () => {
  const path = 'hooks/demo/hook.json'
  // A newer setup the rules here do not know yet, on main and at the tag.
  const newer = JSON.stringify(hookDoc({ setup: { vendor: 'Demo', docs: 'https://demo.example', steps: [{ text: 'Do it.', link: 'x' }] } }))
  const fetchers = fetchersFor('acme/hooks', ['demo'], { [raw('acme/hooks', path)]: newer, [atTag('acme/hooks', 'demo-v1.0.0', path)]: newer })
  const read = await readHook(repoOf(), path, fetchers)
  assert.equal(read.ok, true)
  assert.equal('setup' in read.hook, false)
  assert.deepEqual(read.warnings, ['hooks/demo/hook.json: setup: step 1: holds no "link"; listed without it.'])
})

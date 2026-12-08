// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/release-plan.mjs (which connectors a Release run
 * releases, each as `<name>-v<version>`) and scripts/release-assets.sh
 * (which copies their components to dist/<name>.wasm). Both run against a
 * throwaway git repository shaped like this one.
 */

import { test } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { indexedConnectors, parseArgs, run, select, tagExists, tagOf } from '../scripts/release-plan.mjs'

const scripts = new URL('../scripts/', import.meta.url).pathname

const cargo = (name) => `[package]\nname = "${name}"\nversion = "0.1.0"\n`
const manifest = (name, version = '0.1.0') => JSON.stringify({ name, version })
const categoryIndex = (group, category, names) =>
  JSON.stringify({
    manifestVersion: 1,
    group,
    category,
    connectors: names.map((name) => ({ manifest: `connectors/${group}/${category}/${name}/manifest.json` })),
  })

/** The files of a repository like this one: two categories, three connectors. */
function files(overrides = {}) {
  return {
    'Cargo.toml': '[workspace]\nmembers = ["crates/kit", "connectors/*/*/*"]\n',
    'README.md': '# connectors\n',
    'crates/kit/Cargo.toml': cargo('mesher-connectors-kit'),
    'mesher-manifest.json': JSON.stringify({
      manifestVersion: 1,
      categories: [
        { group: 'ai', category: 'ai', index: 'connectors/ai/ai/mesher-manifest.json' },
        { group: 'software', category: 'search', index: 'connectors/software/search/mesher-manifest.json' },
      ],
    }),
    'connectors/ai/ai/mesher-manifest.json': categoryIndex('ai', 'ai', ['anthropic', 'openai']),
    'connectors/ai/ai/anthropic/Cargo.toml': cargo('anthropic'),
    'connectors/ai/ai/anthropic/manifest.json': manifest('anthropic', '0.2.0'),
    'connectors/ai/ai/openai/Cargo.toml': cargo('openai'),
    'connectors/ai/ai/openai/manifest.json': manifest('openai'),
    'connectors/software/search/mesher-manifest.json': categoryIndex('software', 'search', ['brave-search']),
    'connectors/software/search/brave-search/Cargo.toml': cargo('brave-search'),
    'connectors/software/search/brave-search/manifest.json': manifest('brave-search', '1.0.0-beta.1'),
    ...overrides,
  }
}

/** Writes `contents` ({ path: text, or null to leave out }) under a new temporary directory. */
function tree(contents) {
  const root = mkdtempSync(join(tmpdir(), 'release-plan-'))
  for (const [path, text] of Object.entries(contents)) {
    if (text === null) continue
    mkdirSync(join(root, path, '..'), { recursive: true })
    writeFileSync(join(root, path), text)
  }
  return root
}

const git = (cwd, ...args) => execFileSync('git', args, { cwd, encoding: 'utf8' })
const commit = (cwd, message) => {
  git(cwd, 'add', '-A')
  git(cwd, '-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '-q', '--allow-empty', '-m', message)
}

/** A git repository of `files()`, with the scripts, main committed. */
function repository(overrides = {}) {
  const root = tree(files(overrides))
  mkdirSync(join(root, 'scripts'))
  for (const script of ['affected.mjs', 'catalog-rules.mjs', 'icon-rules.mjs', 'release-plan.mjs', 'release-assets.sh']) {
    copyFileSync(join(scripts, script), join(root, 'scripts', script))
  }
  git(root, 'init', '-q', '-b', 'main')
  commit(root, 'main')
  return root
}

const within = (root, check) => {
  try {
    return check(root)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
}

const EVERY = [
  { name: 'anthropic', version: '0.2.0', tag: 'anthropic-v0.2.0', dir: 'connectors/ai/ai/anthropic', crate: 'anthropic' },
  { name: 'openai', version: '0.1.0', tag: 'openai-v0.1.0', dir: 'connectors/ai/ai/openai', crate: 'openai' },
  { name: 'brave-search', version: '1.0.0-beta.1', tag: 'brave-search-v1.0.0-beta.1', dir: 'connectors/software/search/brave-search', crate: 'brave-search' },
]

test('a connector is released under the tag <name>-v<version>', () => {
  assert.equal(tagOf('openai', '0.3.1'), 'openai-v0.3.1')
})

test('indexedConnectors lists every connector the indexes list, in their order', () => {
  within(tree(files()), (root) => assert.deepEqual(indexedConnectors(root), EVERY))

  const oneCategory = {
    'mesher-manifest.json': categoryIndex('ai', 'ai', ['openai']),
    'connectors/ai/ai/mesher-manifest.json': null,
    'connectors/software/search/mesher-manifest.json': null,
  }
  within(tree(files(oneCategory)), (root) => assert.deepEqual(indexedConnectors(root), [EVERY[1]]))
})

test('indexedConnectors refuses an index the catalog would refuse, or a connector it cannot release', () => {
  const refuses = (overrides, error) => within(tree(files(overrides)), (root) => assert.throws(() => indexedConnectors(root), error))
  refuses({ 'mesher-manifest.json': null }, /No mesher-manifest\.json in this repository/)
  refuses({ 'connectors/software/search/mesher-manifest.json': null }, /the category index connectors\/software\/search\/mesher-manifest\.json of software\/search does not exist/)
  refuses({ 'connectors/software/search/mesher-manifest.json': categoryIndex('software', 'search', []) }, /lists no connector/)
  refuses(
    {
      'connectors/software/search/mesher-manifest.json': JSON.stringify({
        manifestVersion: 1,
        group: 'software',
        category: 'search',
        connectors: [{ manifest: 'connectors/ai/ai/openai/manifest.json' }],
      }),
    },
    /"connectors\/ai\/ai\/openai\/manifest\.json" is listed in two categories/,
  )
  refuses({ 'connectors/ai/ai/openai/manifest.json': manifest('OpenAI') }, /openai\/manifest\.json: "OpenAI" is not a connector name/)
  refuses({ 'connectors/ai/ai/openai/manifest.json': null }, /openai\/manifest\.json: null is not a connector name/)
  refuses({ 'connectors/ai/ai/openai/manifest.json': manifest('openai', 'latest') }, /openai\/manifest\.json: "latest" is not a semantic version/)
  refuses({ 'connectors/ai/ai/openai/manifest.json': JSON.stringify({ name: 'openai' }) }, /null is not a semantic version/)
  refuses({ 'connectors/ai/ai/openai/Cargo.toml': null }, /connectors\/ai\/ai\/openai\/Cargo\.toml: no valid package name/)
  refuses({ 'connectors/ai/ai/openai/Cargo.toml': cargo('$(x)') }, /no valid package name/)
})

test('tagExists says whether the repository has the tag', () => {
  within(repository(), (root) => {
    assert.equal(tagExists(root, 'openai-v0.1.0'), false)
    git(root, 'tag', 'openai-v0.1.0')
    assert.equal(tagExists(root, 'openai-v0.1.0'), true)
    assert.equal(tagExists(root, 'openai-v0.1'), false)
  })
})

test('parseArgs takes one of --base, --all or --connector, and --github', () => {
  assert.deepEqual(parseArgs(['--base', 'HEAD^']), { all: false, github: false, base: 'HEAD^' })
  assert.deepEqual(parseArgs(['--all', '--github']), { all: true, github: true })
  assert.deepEqual(parseArgs(['--connector', 'openai']), { all: false, github: false, connector: 'openai' })
  for (const [argv, error] of [
    [[], /give --base <ref>, --all or --connector <name>/],
    [['--all', '--base', 'main'], /give --base/],
    [['--all', '--connector', 'openai'], /give --base/],
    [['--base'], /incomplete argument: --base/],
    [['--connector'], /incomplete argument: --connector/],
    [['--all', '-p'], /unknown or incomplete argument: -p/],
  ]) {
    assert.throws(() => parseArgs(argv), error, argv.join(' '))
  }
})

test('select picks every connector, one by name, or the ones a change touched', () => {
  within(repository(), (root) => {
    assert.deepEqual(select({ all: true }, EVERY, root), EVERY)
    assert.deepEqual(select({ connector: 'openai' }, EVERY, root), [EVERY[1]])
    assert.throws(() => select({ connector: 'gmail' }, EVERY, root), /no connector named "gmail" in mesher-manifest\.json/)

    writeFileSync(join(root, 'README.md'), '# changed')
    writeFileSync(join(root, 'connectors/ai/ai/mesher-manifest.json'), categoryIndex('ai', 'ai', ['anthropic', 'openai']) + '\n')
    commit(root, 'docs and an index')
    assert.deepEqual(select({ base: 'HEAD^' }, EVERY, root), [], 'an index or the docs release nothing')

    writeFileSync(join(root, 'connectors/software/search/brave-search/src.rs'), '// changed')
    writeFileSync(join(root, 'connectors/ai/ai/openai/manifest.json'), manifest('openai', '0.1.1'))
    commit(root, 'two connectors')
    assert.deepEqual(select({ base: 'HEAD^' }, EVERY, root).map((connector) => connector.name), ['openai', 'brave-search'])

    writeFileSync(join(root, 'crates/kit/lib.rs'), '// changed')
    commit(root, 'the kit')
    assert.deepEqual(select({ base: 'HEAD^' }, EVERY, root), EVERY, 'a shared crate makes every connector a candidate')
  })
})

/** Runs the command line with GitHub's output files, and reads them back. */
function github(root, argv, exists) {
  const out = join(root, '.out')
  const summary = join(root, '.summary')
  writeFileSync(out, '')
  writeFileSync(summary, '')
  const result = run([...argv, '--github'], root, { GITHUB_OUTPUT: out, GITHUB_STEP_SUMMARY: summary }, exists)
  const outputs = Object.fromEntries(
    readFileSync(out, 'utf8').trim().split('\n').map((line) => [line.slice(0, line.indexOf('=')), line.slice(line.indexOf('=') + 1)]),
  )
  return { result, outputs, summary: readFileSync(summary, 'utf8') }
}

test('run releases the connectors whose tag does not exist yet, and writes the GitHub outputs', () => {
  within(repository(), (root) => {
    git(root, 'tag', 'anthropic-v0.2.0')
    const { result, outputs, summary } = github(root, ['--all'])
    assert.deepEqual(result.release.map((connector) => connector.name), ['openai', 'brave-search'])
    assert.deepEqual(result.skip.map((connector) => connector.name), ['anthropic'])
    assert.deepEqual(outputs, {
      any: 'true',
      packages: '-p openai -p brave-search',
      releases: JSON.stringify([
        { name: 'openai', version: '0.1.0', tag: 'openai-v0.1.0' },
        { name: 'brave-search', version: '1.0.0-beta.1', tag: 'brave-search-v1.0.0-beta.1' },
      ]),
    })
    assert.match(summary, /\| openai \| 0\.1\.0 \| `openai-v0\.1\.0` \| released \|/)
    assert.match(summary, /\| anthropic \| 0\.2\.0 \| `anthropic-v0\.2\.0` \| skipped: the tag exists, bump the version to release \|/)
  })
})

test('run releases nothing when nothing changed or every tag exists', () => {
  within(repository(), (root) => {
    writeFileSync(join(root, 'README.md'), '# changed')
    commit(root, 'docs')
    const docs = github(root, ['--base', 'HEAD^'])
    assert.deepEqual(docs.outputs, { any: 'false', packages: '', releases: '[]' })
    assert.match(docs.summary, /No connector changed\./)

    const released = github(root, ['--connector', 'openai'], () => true)
    assert.equal(released.outputs.any, 'false')
    assert.match(released.summary, /\| openai \|.*skipped/)

    // Without a step summary file (a local --github run), only the outputs are written.
    const out = join(root, '.out')
    run(['--connector', 'openai', '--github'], root, { GITHUB_OUTPUT: out }, () => false)
    assert.match(readFileSync(out, 'utf8'), /any=true\npackages=-p openai\n/)
    assert.deepEqual(run(['--connector', 'openai'], root, {}, () => false).release.map((connector) => connector.tag), ['openai-v0.1.0'])
  })
})

test('the command line prints the releases, says what it skips, and exits 2 on a bad call', () => {
  within(repository(), (root) => {
    git(root, 'tag', 'openai-v0.1.0')
    const cli = (...args) => spawnSync(process.execPath, [join(root, 'scripts/release-plan.mjs'), ...args], { cwd: tmpdir(), encoding: 'utf8' })

    const all = cli('--all')
    assert.equal(all.status, 0)
    assert.equal(all.stdout, 'anthropic anthropic-v0.2.0\nbrave-search brave-search-v1.0.0-beta.1\n')
    assert.equal(all.stderr, 'skip openai: openai-v0.1.0 exists\n')

    const bad = cli('--connector', 'gmail')
    assert.equal(bad.status, 2)
    assert.match(bad.stderr, /^release-plan: no connector named "gmail"/)
  })
})

test('release-assets.sh copies the named connectors, or all, to dist/<name>.wasm', () => {
  within(repository(), (root) => {
    const target = join(root, 'out')
    mkdirSync(join(target, 'wasm32-wasip2/release'), { recursive: true })
    for (const crate of ['anthropic', 'openai', 'brave_search']) writeFileSync(join(target, 'wasm32-wasip2/release', `${crate}.wasm`), crate)
    const assets = (...names) =>
      spawnSync('bash', [join(root, 'scripts/release-assets.sh'), ...names], { cwd: tmpdir(), encoding: 'utf8', env: { ...process.env, CARGO_TARGET_DIR: target } })

    const one = assets('brave-search')
    assert.equal(one.status, 0, one.stderr)
    assert.equal(one.stdout, 'dist/brave-search.wasm\n')
    assert.equal(readFileSync(join(root, 'dist/brave-search.wasm'), 'utf8'), 'brave_search', 'the crate\'s file, under the connector\'s name')
    assert.equal(existsSync(join(root, 'dist/openai.wasm')), false)

    const every = assets()
    assert.equal(every.stdout, 'dist/anthropic.wasm\ndist/openai.wasm\ndist/brave-search.wasm\n')

    const unknown = assets('gmail')
    assert.notEqual(unknown.status, 0)
    assert.match(unknown.stderr, /no connector named "gmail"/)
  })
})

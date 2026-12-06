// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/affected.mjs: which packages a change is checked on, and
 * how they are split into CI job groups. The command line runs against a
 * throwaway git repository shaped like this one.
 */

import { test } from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import {
  MAX_JOBS,
  PER_JOB,
  WORKSPACE_FILES,
  affected,
  changedFiles,
  flags,
  groups,
  parseArgs,
  run,
  workspacePackages,
} from '../scripts/affected.mjs'

const script = new URL('../scripts/affected.mjs', import.meta.url).pathname

const pkg = (group, name) => ({ name, dir: group === 'crates' ? `crates/${name}` : `connectors/${group}/${name}`, group })
const kit = { name: 'mesher-connectors-kit', dir: 'crates/kit', group: 'crates' }
const PACKAGES = [kit, pkg('ai/ai', 'anthropic'), pkg('ai/ai', 'openai'), pkg('software/search', 'brave')]

/** `n` connectors named <category>-<i> in `group` (`<group>/<category>`). */
const many = (group, n) => Array.from({ length: n }, (_, i) => pkg(group, `${group.split('/').pop()}-${String(i).padStart(4, '0')}`))

/** Writes `files` ({ path: text }) under a new temporary directory. */
function tree(files) {
  const root = mkdtempSync(join(tmpdir(), 'affected-'))
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(join(root, path, '..'), { recursive: true })
    writeFileSync(join(root, path), text)
  }
  return root
}

const cargo = (name) => `[package]\nname = "${name}"\nversion = "0.1.0"\n\n[lib]\nname = "other"\n`

/** A git repository like this one, with main committed and a branch `pr` checked out. */
function repository() {
  const root = tree({
    'Cargo.toml': '[workspace]\nmembers = ["crates/kit", "connectors/*/*/*"]\n',
    'README.md': '# connectors\n',
    'crates/kit/Cargo.toml': cargo('mesher-connectors-kit'),
    'crates/kit/src/lib.rs': '',
    'connectors/ai/ai/openai/Cargo.toml': cargo('openai'),
    'connectors/ai/ai/openai/src/lib.rs': '',
    'connectors/ai/ai/anthropic/Cargo.toml': cargo('anthropic'),
    'connectors/ai/ai/anthropic/src/lib.rs': '',
    'connectors/software/search/brave/Cargo.toml': cargo('brave'),
    'connectors/software/search/brave/src/lib.rs': '',
  })
  mkdirSync(join(root, 'scripts'))
  copyFileSync(script, join(root, 'scripts/affected.mjs'))
  git(root, 'init', '-q', '-b', 'main')
  commit(root, 'main')
  git(root, 'checkout', '-q', '-b', 'pr')
  return root
}

const git = (cwd, ...args) => execFileSync('git', args, { cwd, encoding: 'utf8' })
const commit = (cwd, message) => {
  git(cwd, 'add', '-A')
  git(cwd, '-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '-q', '--allow-empty', '-m', message)
}

/** Runs the command line with GitHub's output files, and reads them back. */
function github(root, argv) {
  const out = join(root, '.out')
  const summary = join(root, '.summary')
  writeFileSync(out, '')
  writeFileSync(summary, '')
  const result = run([...argv, '--github'], root, { GITHUB_OUTPUT: out, GITHUB_STEP_SUMMARY: summary })
  const outputs = Object.fromEntries(
    readFileSync(out, 'utf8').trim().split('\n').map((line) => [line.slice(0, line.indexOf('=')), line.slice(line.indexOf('=') + 1)])
  )
  return { result, outputs, summary: readFileSync(summary, 'utf8') }
}

test('workspacePackages lists crates/, then connectors/<group>/<category>/<name>, in path order', () => {
  const root = tree({
    'crates/kit/Cargo.toml': cargo('mesher-connectors-kit'),
    'crates/notes/README.md': 'not a crate',
    'connectors/software/search/brave/Cargo.toml': cargo('brave'),
    'connectors/ai/ai/openai/Cargo.toml': cargo('openai'),
    'connectors/ai/ai/anthropic/Cargo.toml': cargo('anthropic'),
  })
  try {
    assert.deepEqual(workspacePackages(root), PACKAGES)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('workspacePackages takes a repository without connectors/ or crates/', () => {
  const root = tree({ 'README.md': '' })
  try {
    assert.deepEqual(workspacePackages(root), [])
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('workspacePackages refuses a package name that is no cargo name', () => {
  for (const text of ['[package]\nversion = "1.0.0"\n', cargo('$(touch x)'), cargo('')]) {
    const root = tree({ 'connectors/ai/ai/bad/Cargo.toml': text })
    try {
      assert.throws(() => workspacePackages(root), /connectors\/ai\/ai\/bad\/Cargo\.toml: no valid package name/)
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  }
})

test('a change under a connector checks that connector, once, in path order', () => {
  const files = [
    'connectors/ai/ai/openai/src/lib.rs',
    'connectors/software/search/brave/manifest.json',
    'connectors/ai/ai/openai/skills/openai-models/SKILL.md',
    'connectors/ai/ai/openai/Cargo.toml',
  ]
  assert.deepEqual(affected(files, PACKAGES), { workspace: false, packages: [pkg('ai/ai', 'openai'), pkg('software/search', 'brave')] })
})

test('a change to crates/, a workspace file or the CI checks every package', () => {
  const files = [...WORKSPACE_FILES, 'crates/kit/src/lib.rs', 'crates/new/Cargo.toml', '.cargo/config.toml']
  for (const file of files) {
    assert.deepEqual(affected(['README.md', file], PACKAGES), { workspace: true, packages: PACKAGES }, file)
  }
})

test('docs, tests, deleted connectors and stray files check nothing', () => {
  const files = [
    'README.md',
    'AGENTS.md',
    'test/repository.test.mjs',
    'mesher-manifest.json',
    '.github/workflows/release.yml',
    'scripts/release-assets.sh',
    'connectors/ai/README.md',
    'connectors/ai/ai/mesher-manifest.json',
    'connectors/ai/ai/gone/src/lib.rs',
    'docs/Cargo.toml',
  ]
  assert.deepEqual(affected(files, PACKAGES), { workspace: false, packages: [] })
  assert.deepEqual(affected([], PACKAGES), { workspace: false, packages: [] })
})

test('flags spells packages as cargo arguments', () => {
  assert.equal(flags([pkg('ai/ai', 'openai'), pkg('software/search', 'brave')]), '-p openai -p brave')
  assert.equal(flags([]), '')
})

test('no package makes no group, a few make one', () => {
  assert.deepEqual(groups({ workspace: false, packages: [] }), [])
  assert.deepEqual(groups({ workspace: true, packages: PACKAGES }), [{ name: 'workspace', packages: '--workspace' }])
  assert.deepEqual(groups({ workspace: false, packages: PACKAGES.slice(1, 3) }), [
    { name: 'affected', packages: '-p anthropic -p openai' },
  ])
  const most = many('ai/ai', PER_JOB)
  assert.deepEqual(groups({ workspace: false, packages: most }), [{ name: 'affected', packages: flags(most) }])
})

test('many packages split by category, a big category in near-equal chunks', () => {
  const packages = [kit, ...many('ai/ai', 61), ...many('software/search', 2)]
  assert.deepEqual(groups({ workspace: true, packages }), [
    { name: 'crates', packages: '-p mesher-connectors-kit' },
    { name: 'ai/ai-1', packages: flags(packages.slice(1, 22)) },
    { name: 'ai/ai-2', packages: flags(packages.slice(22, 43)) },
    { name: 'ai/ai-3', packages: flags(packages.slice(43, 62)) },
    { name: 'software/search', packages: '-p search-0000 -p search-0001' },
  ])
  const affectedOnly = groups({ workspace: false, packages: packages.slice(1) }, 40)
  assert.deepEqual(affectedOnly.map((group) => group.name), ['ai/ai-1', 'ai/ai-2', 'software/search'])
  assert.equal(affectedOnly[0].packages.split(' -p ').length, 31)
})

test('more categories than one matrix may run fall back to equal parts in path order', () => {
  const packages = Array.from({ length: 6 }, (_, i) => many(`c${i}`, 1)[0])
  const parts = groups({ workspace: false, packages }, 1, 4)
  assert.deepEqual(parts, [
    { name: 'part-1', packages: flags(packages.slice(0, 2)) },
    { name: 'part-2', packages: flags(packages.slice(2, 4)) },
    { name: 'part-3', packages: flags(packages.slice(4, 6)) },
  ])
  assert.equal(MAX_JOBS, 256)
  const thousands = Array.from({ length: 300 }, (_, i) => many(`c${i}`, 10)).flat()
  const capped = groups({ workspace: true, packages: thousands })
  assert.equal(capped.length, 250) // 3,000 packages in parts of 12
  assert.deepEqual(capped.flatMap((group) => group.packages.split(' ')).filter((arg) => arg !== '-p'), thousands.map((p) => p.name))
})

test('parseArgs takes --base or --all, --github and --per-job', () => {
  assert.deepEqual(parseArgs(['--base', 'origin/main']), { all: false, github: false, perJob: PER_JOB, base: 'origin/main' })
  assert.deepEqual(parseArgs(['--all', '--github', '--per-job', '5']), { all: true, github: true, perJob: 5 })
  for (const [argv, error] of [
    [[], /give --base <ref> or --all/],
    [['--all', '--base', 'main'], /give --base <ref> or --all/],
    [['--base'], /incomplete argument: --base/],
    [['--all', '--per-job', '0'], /incomplete argument: --per-job/],
    [['--all', '--per-job', 'x'], /incomplete argument: --per-job/],
    [['--all', '--per-job'], /incomplete argument: --per-job/],
    [['--all', '-p'], /unknown or incomplete argument: -p/],
  ]) {
    assert.throws(() => parseArgs(argv), error, argv.join(' '))
  }
})

test('run checks the connectors a branch changed, and writes the GitHub outputs', () => {
  const root = repository()
  try {
    writeFileSync(join(root, 'connectors/software/search/brave/src/lib.rs'), '// changed')
    writeFileSync(join(root, 'connectors/ai/ai/openai/src/lib.rs'), '// changed')
    writeFileSync(join(root, 'README.md'), '# changed')
    commit(root, 'change two connectors')
    const { result, outputs, summary } = github(root, ['--base', 'main'])
    assert.equal(result.line, '-p openai -p brave')
    assert.deepEqual(outputs, {
      any: 'true',
      packages: '-p openai -p brave',
      matrix: JSON.stringify([{ name: 'affected', packages: '-p openai -p brave' }]),
    })
    assert.match(summary, /Checking 2 affected package\(s\) in 1 group\(s\)\./)
    assert.match(summary, /\| affected \| `-p openai -p brave` \|/)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('run checks nothing for a docs change, and everything for --all or a kit change', () => {
  const root = repository()
  try {
    writeFileSync(join(root, 'README.md'), '# changed')
    commit(root, 'docs')
    const docs = github(root, ['--base', 'main'])
    assert.equal(docs.result.line, '')
    assert.deepEqual(docs.outputs, { any: 'false', packages: '', matrix: '[]' })
    assert.match(docs.summary, /None: no Rust check needed/)

    const all = github(root, ['--all'])
    assert.equal(all.result.line, '--workspace')
    assert.equal(all.outputs.matrix, JSON.stringify([{ name: 'workspace', packages: '--workspace' }]))
    assert.match(all.summary, /Checking the whole workspace \(4 packages\) in 1 group\(s\)\./)

    writeFileSync(join(root, 'crates/kit/src/lib.rs'), '// changed')
    commit(root, 'kit')
    const split = github(root, ['--base', 'main', '--per-job', '2'])
    assert.equal(split.result.line, '--workspace')
    assert.deepEqual(JSON.parse(split.outputs.matrix).map((group) => group.name), ['crates', 'ai/ai', 'software/search'])

    // Without a step summary file (a local --github run), only the outputs are written.
    const out = join(root, '.out')
    run(['--all', '--github'], root, { GITHUB_OUTPUT: out })
    assert.match(readFileSync(out, 'utf8'), /any=true\npackages=--workspace\n/)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('changedFiles lists a renamed connector as gone and new', () => {
  const root = repository()
  try {
    renameSync(join(root, 'connectors/ai/ai/anthropic'), join(root, 'connectors/ai/ai/claude'))
    writeFileSync(join(root, 'connectors/ai/ai/claude/Cargo.toml'), cargo('claude'))
    commit(root, 'rename')
    assert.deepEqual(changedFiles('main', root), [
      'connectors/ai/ai/anthropic/Cargo.toml',
      'connectors/ai/ai/anthropic/src/lib.rs',
      'connectors/ai/ai/claude/Cargo.toml',
      'connectors/ai/ai/claude/src/lib.rs',
    ])
    assert.equal(run(['--base', 'main'], root).line, '-p claude')
    assert.throws(() => changedFiles('no-such-ref', root), /unknown revision/)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('the command line prints the cargo arguments, and exits 2 on a bad call', () => {
  const root = repository()
  try {
    writeFileSync(join(root, 'connectors/ai/ai/openai/src/lib.rs'), '// changed')
    commit(root, 'openai')
    const cli = (...args) => spawnSync(process.execPath, [join(root, 'scripts/affected.mjs'), ...args], { cwd: tmpdir(), encoding: 'utf8' })

    const ok = cli('--base', 'main')
    assert.equal(ok.status, 0)
    assert.equal(ok.stdout, '-p openai\n')

    git(root, 'checkout', '-q', 'main')
    const none = cli('--base', 'main')
    assert.equal(none.status, 0)
    assert.equal(none.stdout, '')

    const bad = cli('--nope')
    assert.equal(bad.status, 2)
    assert.match(bad.stderr, /^affected: unknown or incomplete argument: --nope/)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

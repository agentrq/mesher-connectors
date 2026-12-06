// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The cargo packages a change has to be checked on, so a pull request runs
 * clippy, the tests, coverage and the wasm build for what it touched and not
 * for every connector in the repository.
 *
 *   node scripts/affected.mjs --base <ref> [--github] [--per-job <n>]
 *   node scripts/affected.mjs --all [--github] [--per-job <n>]
 *
 * --base takes the files `git diff --name-only <ref>...HEAD` lists:
 *
 * - a file under connectors/<group>/<category>/<name>/ → that connector's package;
 * - a file under crates/ or .cargo/, or a workspace file (Cargo.toml,
 *   Cargo.lock, rust-toolchain.toml, clippy.toml, deny.toml, rustfmt.toml)
 *   or a file that decides what CI checks (scripts/ci.sh,
 *   scripts/check-coverage.mjs, this script, .github/workflows/ci.yml) →
 *   the whole workspace;
 * - anything else (docs, test/, an index, the release workflow) → no
 *   package: the repository tests (scripts/ci.sh node) run on every change
 *   anyway.
 *
 * --all takes the whole workspace, for main, the nightly run and a dispatch.
 *
 * It prints the packages as cargo arguments, the value scripts/ci.sh reads
 * from CI_PACKAGES: `--workspace`, `-p anthropic -p openai`, or nothing.
 * With --github it also writes the step outputs ci.yml runs its jobs on:
 * `any` (true or false), `packages` (the same arguments) and `matrix`, the
 * packages split into job groups (see groups()).
 *
 * The rule leans on one property of the repository: no connector depends on
 * another (test/repository.test.mjs checks it), so a connector's change
 * cannot break any package but its own.
 */

import { execFileSync } from 'node:child_process'
import { appendFileSync, existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

/** Files whose change can alter how every package builds, lints or is checked. */
export const WORKSPACE_FILES = new Set([
  'Cargo.toml',
  'Cargo.lock',
  'rust-toolchain.toml',
  'clippy.toml',
  'deny.toml',
  'rustfmt.toml',
  '.rustfmt.toml',
  'scripts/ci.sh',
  'scripts/check-coverage.mjs',
  'scripts/affected.mjs',
  '.github/workflows/ci.yml',
])

/** Directories likewise: the crates every connector shares, cargo's config. */
export const WORKSPACE_DIRS = ['crates/', '.cargo/']

/** Up to this many packages run as one job group. */
export const PER_JOB = 30

/** GitHub runs at most 256 jobs from one matrix. */
export const MAX_JOBS = 256

/** A package name cargo accepts, and nothing a shell could read as more. */
const NAME_RE = /^[A-Za-z0-9][A-Za-z0-9_-]*$/

/** A connector's directory, connectors/<group>/<category>/<name>, from any path inside it. */
const CONNECTOR_RE = /^(connectors\/[^/]+\/[^/]+\/[^/]+)\//

const subdirs = (root, path) =>
  existsSync(join(root, path))
    ? readdirSync(join(root, path), { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => entry.name)
        .sort()
    : []

/**
 * The workspace's packages, in path order: crates/<crate> in group `crates`,
 * then connectors/<group>/<category>/<name> in group `<group>/<category>`.
 *
 * @returns {Array<{ name: string, dir: string, group: string }>}
 */
export function workspacePackages(root) {
  const packages = []
  const add = (dir, group) => {
    const manifest = join(root, dir, 'Cargo.toml')
    if (!existsSync(manifest)) return
    const name = readFileSync(manifest, 'utf8').match(/^name\s*=\s*"([^"]*)"/m)?.[1]
    if (!name || !NAME_RE.test(name)) throw new Error(`${dir}/Cargo.toml: no valid package name`)
    packages.push({ name, dir, group })
  }
  for (const crate of subdirs(root, 'crates')) add(`crates/${crate}`, 'crates')
  for (const group of subdirs(root, 'connectors')) {
    for (const category of subdirs(root, `connectors/${group}`)) {
      const dir = `connectors/${group}/${category}`
      for (const name of subdirs(root, dir)) add(`${dir}/${name}`, `${group}/${category}`)
    }
  }
  return packages
}

/**
 * What a change touches: the whole workspace, or the packages of the
 * connectors it changed, in path order. A deleted connector has no package
 * left to check.
 *
 * @param files the changed paths, relative to the repository root.
 * @param packages workspacePackages().
 * @returns {{ workspace: boolean, packages: Array }}
 */
export function affected(files, packages) {
  const byDir = new Map(packages.map((pkg) => [pkg.dir, pkg]))
  const hit = new Set()
  for (const file of files) {
    if (WORKSPACE_FILES.has(file) || WORKSPACE_DIRS.some((dir) => file.startsWith(dir))) {
      return { workspace: true, packages }
    }
    const dir = CONNECTOR_RE.exec(file)?.[1]
    if (byDir.has(dir)) hit.add(dir)
  }
  return { workspace: false, packages: packages.filter((pkg) => hit.has(pkg.dir)) }
}

/** Packages as cargo arguments: `-p a -p b`. */
export const flags = (packages) => packages.map((pkg) => `-p ${pkg.name}`).join(' ')

/** `list` in `n` runs of near-equal length, in order. */
function split(list, n) {
  const size = Math.ceil(list.length / n)
  return Array.from({ length: n }, (_, i) => list.slice(i * size, (i + 1) * size)).filter((part) => part.length > 0)
}

/**
 * The job groups ci.yml runs check and coverage in, as matrix entries
 * `{ name, packages }`:
 *
 * - no package: no group;
 * - up to perJob packages: one group, `workspace` (`--workspace`) or
 *   `affected` (`-p …`);
 * - more: one group per category (`<group>/<category>`; `crates` for
 *   crates/), a category of more than perJob packages in near-equal chunks
 *   `<group>/<category>-<i>`. Should that
 *   make more than maxJobs groups, the packages are cut, in path order, into
 *   maxJobs groups `part-<i>` instead.
 */
export function groups({ workspace, packages }, perJob = PER_JOB, maxJobs = MAX_JOBS) {
  if (packages.length === 0) return []
  if (packages.length <= perJob) {
    return [workspace ? { name: 'workspace', packages: '--workspace' } : { name: 'affected', packages: flags(packages) }]
  }
  const byGroup = new Map()
  for (const pkg of packages) {
    if (!byGroup.has(pkg.group)) byGroup.set(pkg.group, [])
    byGroup.get(pkg.group).push(pkg)
  }
  const out = []
  for (const [group, list] of byGroup) {
    const parts = split(list, Math.ceil(list.length / perJob))
    parts.forEach((part, i) => out.push({ name: parts.length === 1 ? group : `${group}-${i + 1}`, packages: flags(part) }))
  }
  if (out.length <= maxJobs) return out
  return split(packages, maxJobs).map((part, i) => ({ name: `part-${i + 1}`, packages: flags(part) }))
}

/**
 * The command line: `--base <ref>` or `--all`, `--github`, `--per-job <n>`.
 *
 * @returns {{ base?: string, all: boolean, github: boolean, perJob: number }}
 */
export function parseArgs(argv) {
  const options = { all: false, github: false, perJob: PER_JOB }
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (arg === '--all') options.all = true
    else if (arg === '--github') options.github = true
    else if (arg === '--base' && argv[i + 1]) options.base = argv[++i]
    else if (arg === '--per-job' && /^[1-9][0-9]*$/.test(argv[i + 1] ?? '')) options.perJob = Number(argv[++i])
    else throw new Error(`unknown or incomplete argument: ${arg}`)
  }
  if (options.all === (options.base !== undefined)) throw new Error('give --base <ref> or --all')
  return options
}

/** The paths `git diff --name-only <base>...HEAD` lists, renames as a deletion and an addition. */
export function changedFiles(base, cwd) {
  // stderr is piped, so git's reason ends up in the error's message.
  const out = execFileSync('git', ['diff', '--name-only', '--no-renames', '-z', `${base}...HEAD`], {
    cwd,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  return out.split('\0').filter(Boolean)
}

/**
 * Runs the command line on the repository at `root` (the CLI's is the one
 * holding this script): works out the groups, and with --github writes the
 * step outputs and a summary.
 *
 * @returns {{ workspace: boolean, packages: Array, groups: Array, line: string }}
 */
export function run(argv, root, env = process.env) {
  const options = parseArgs(argv)
  const all = workspacePackages(root)
  const change = options.all ? { workspace: true, packages: all } : affected(changedFiles(options.base, root), all)
  const matrix = groups(change, options.perJob)
  const line = matrix.length === 0 ? '' : change.workspace ? '--workspace' : flags(change.packages)

  if (options.github) {
    appendFileSync(env.GITHUB_OUTPUT, `any=${matrix.length > 0}\npackages=${line}\nmatrix=${JSON.stringify(matrix)}\n`)
    if (env.GITHUB_STEP_SUMMARY) {
      const what = change.workspace
        ? `the whole workspace (${change.packages.length} packages)`
        : `${change.packages.length} affected package(s)`
      const rows = matrix.map((group) => `| ${group.name} | \`${group.packages}\` |`).join('\n')
      appendFileSync(
        env.GITHUB_STEP_SUMMARY,
        matrix.length === 0
          ? '### Affected packages\n\nNone: no Rust check needed for this change.\n'
          : `### Affected packages\n\nChecking ${what} in ${matrix.length} group(s).\n\n| Group | Packages |\n| --- | --- |\n${rows}\n`
      )
    }
  }
  return { ...change, groups: matrix, line }
}

// Only run when invoked directly; the test suite imports the functions.
if (import.meta.url === `file://${process.argv[1]}`) {
  try {
    const { line } = run(process.argv.slice(2), new URL('..', import.meta.url).pathname)
    if (line) console.log(line)
  } catch (error) {
    console.error(`affected: ${error.message}`)
    process.exit(2)
  }
}

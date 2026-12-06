// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The connectors a run of the Release workflow releases, each on its own.
 *
 *   node scripts/release-plan.mjs --base <ref> [--github]
 *   node scripts/release-plan.mjs --all [--github]
 *   node scripts/release-plan.mjs --connector <name> [--github]
 *
 * A connector is released as a GitHub release of its own, tagged
 * `<name>-v<version>` (the version in its manifest.json) with the single
 * asset `<name>.wasm`: mesher's catalog installs a connector from its newest
 * such tag, so one connector of thousands releases without the others.
 *
 * --base takes the connectors scripts/affected.mjs finds in the changes
 * since <ref>: a connector's own files release it; crates/, a workspace file
 * or a CI file are candidates to release every connector. --all takes every
 * connector, --connector one by its name. Of those, a connector whose tag
 * already exists is skipped: its version must be bumped for it to be
 * released again.
 *
 * It prints one line per connector to release, `<name> <tag>`, and each one
 * skipped on stderr. With --github it also writes the step outputs
 * release.yml runs on: `any` (true or false), `packages` (their cargo
 * packages, `-p a -p b`, as scripts/ci.sh reads CI_PACKAGES) and `releases`
 * (JSON: `[{ name, version, tag }]`), and a summary.
 *
 * Every connector the repository's indexes list is read from disk (see
 * indexedConnectors), so the names and versions it writes are ones the
 * repository tests and the SDK's build checks have accepted.
 */

import { execFileSync } from 'node:child_process'
import { appendFileSync, existsSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

import { affected, changedFiles, workspacePackages } from './affected.mjs'
import { CONNECTOR_ID_RE, INDEX_FILE, checkTogether, parseCategoryIndex, parseIndex, parseSemver } from './catalog-rules.mjs'

/** The tag a connector's release carries. */
export const tagOf = (name, version) => `${name}-v${version}`

/**
 * Every connector the repository's indexes list, in the order they list
 * them: `{ name, version, tag, dir, crate }`. The root index and each
 * category index must pass the catalog's rules, each manifest must name a
 * connector and a semantic version, and its folder must hold the crate: a
 * release never goes out from an index the catalog would refuse.
 */
export function indexedConnectors(root) {
  const read = (path) => (existsSync(join(root, path)) ? readFileSync(join(root, path), 'utf8') : null)
  const index = parseIndex(read(INDEX_FILE))
  if (!index.ok) throw new Error(index.reason)

  const categories = index.index.sections.map((section) => {
    if (!('index' in section)) return section
    const parsed = parseCategoryIndex(read(section.index), { path: section.index, group: section.group, category: section.category })
    if (!parsed.ok) throw new Error(parsed.reason)
    return parsed.category
  })
  const together = checkTogether(categories)
  if (!together.ok) throw new Error(together.reason)

  return categories.flatMap((category) =>
    category.manifests.map((path) => {
      const manifest = JSON.parse(read(path) ?? 'null') ?? {}
      const { name, version } = manifest
      if (typeof name !== 'string' || !CONNECTOR_ID_RE.test(name)) throw new Error(`${path}: ${JSON.stringify(name ?? null)} is not a connector name`)
      if (typeof version !== 'string' || !parseSemver(version)) throw new Error(`${path}: ${JSON.stringify(version ?? null)} is not a semantic version`)
      const dir = dirname(path)
      const crate = (read(`${dir}/Cargo.toml`) ?? '').match(/^name\s*=\s*"([A-Za-z0-9][A-Za-z0-9_-]*)"/m)?.[1]
      if (!crate) throw new Error(`${dir}/Cargo.toml: no valid package name`)
      return { name, version, tag: tagOf(name, version), dir, crate }
    }),
  )
}

/** Whether `tag` is a tag of the repository at `root`. */
export function tagExists(root, tag) {
  try {
    execFileSync('git', ['rev-parse', '--quiet', '--verify', `refs/tags/${tag}`], { cwd: root, stdio: 'ignore' })
    return true
  } catch {
    return false
  }
}

/**
 * The command line: one of `--base <ref>`, `--all` or `--connector <name>`,
 * and `--github`.
 *
 * @returns {{ base?: string, all: boolean, connector?: string, github: boolean }}
 */
export function parseArgs(argv) {
  const options = { all: false, github: false }
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (arg === '--all') options.all = true
    else if (arg === '--github') options.github = true
    else if (arg === '--base' && argv[i + 1]) options.base = argv[++i]
    else if (arg === '--connector' && argv[i + 1]) options.connector = argv[++i]
    else throw new Error(`unknown or incomplete argument: ${arg}`)
  }
  if ([options.all, options.base !== undefined, options.connector !== undefined].filter(Boolean).length !== 1) {
    throw new Error('give --base <ref>, --all or --connector <name>')
  }
  return options
}

/** The connectors `options` picks from `connectors`, in index order. */
export function select(options, connectors, root) {
  if (options.all) return connectors
  if (options.connector !== undefined) {
    const one = connectors.filter((connector) => connector.name === options.connector)
    if (one.length === 0) throw new Error(`no connector named ${JSON.stringify(options.connector)} in ${INDEX_FILE}`)
    return one
  }
  const change = affected(changedFiles(options.base, root), workspacePackages(root))
  if (change.workspace) return connectors
  const dirs = new Set(change.packages.map((pkg) => pkg.dir))
  return connectors.filter((connector) => dirs.has(connector.dir))
}

/**
 * Runs the command line on the repository at `root`: picks the
 * connectors, splits off those already released, and with --github writes
 * the step outputs and a summary.
 *
 * @returns {{ release: Array, skip: Array }}
 */
export function run(argv, root, env = process.env, exists = (tag) => tagExists(root, tag)) {
  const options = parseArgs(argv)
  const picked = select(options, indexedConnectors(root), root)
  const released = new Set(picked.filter((connector) => exists(connector.tag)))
  const release = picked.filter((connector) => !released.has(connector))
  const skip = picked.filter((connector) => released.has(connector))

  if (options.github) {
    const packages = release.map((connector) => `-p ${connector.crate}`).join(' ')
    const releases = release.map(({ name, version, tag }) => ({ name, version, tag }))
    appendFileSync(env.GITHUB_OUTPUT, `any=${release.length > 0}\npackages=${packages}\nreleases=${JSON.stringify(releases)}\n`)
    if (env.GITHUB_STEP_SUMMARY) {
      const rows = [
        ...release.map((connector) => `| ${connector.name} | ${connector.version} | \`${connector.tag}\` | released |`),
        ...skip.map((connector) => `| ${connector.name} | ${connector.version} | \`${connector.tag}\` | skipped: the tag exists, bump the version to release |`),
      ]
      appendFileSync(
        env.GITHUB_STEP_SUMMARY,
        rows.length === 0
          ? '### Connector releases\n\nNo connector changed.\n'
          : `### Connector releases\n\n| Connector | Version | Tag | |\n| --- | --- | --- | --- |\n${rows.join('\n')}\n`,
      )
    }
  }
  return { release, skip }
}

// Only run when invoked directly; the test suite imports the functions.
if (import.meta.url === `file://${process.argv[1]}`) {
  try {
    const { release, skip } = run(process.argv.slice(2), new URL('..', import.meta.url).pathname)
    for (const connector of skip) console.error(`skip ${connector.name}: ${connector.tag} exists`)
    for (const connector of release) console.log(`${connector.name} ${connector.tag}`)
  } catch (error) {
    console.error(`release-plan: ${error.message}`)
    process.exit(2)
  }
}

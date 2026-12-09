// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The repository's own rules, the ones no single crate can check:
 *
 * - every connector sits in connectors/<group>/<category>/<name>/, filed in
 *   its manifest under that group and category (from the SDK's table) and
 *   named after its folder; nothing else sits under connectors/ but each
 *   category's mesher-manifest.json;
 * - every remote MCP server sits in remote-connectors/<group>/<category>/<name>/
 *   as a remote-connector.json that mesher's catalog accepts, filed and named
 *   after its folders;
 * - the root mesher-manifest.json links one category index per category on
 *   disk, in path order, and each category index lists exactly the
 *   connectors and remote servers of its category, in path order; its
 *   bundles name only connectors and remote servers it lists;
 * - each connector's manifest.json agrees with its Cargo.toml (name,
 *   version), carries what the catalog and agents need (icons,
 *   instructions naming its skills, an example, an output schema and every
 *   annotation on each tool) and allows the API it calls;
 * - every source file carries the copyright notice.
 */

import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'

import { GROUPS, INDEX_FILE, checkTogether, parseCategoryIndex, parseIndex, remoteApiKey, remoteIcons, remoteOAuth } from '../scripts/catalog-rules.mjs'

const root = new URL('..', import.meta.url).pathname
const read = (path) => readFileSync(join(root, path), 'utf8')
const json = (path) => JSON.parse(read(path))

const subdirs = (path) =>
  readdirSync(join(root, path), { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort()

/** Every `<group>/<category>` folder under `top`. */
const categoriesUnder = (top) =>
  existsSync(join(root, top)) ? subdirs(top).flatMap((group) => subdirs(`${top}/${group}`).map((category) => `${group}/${category}`)) : []

/** Every `<group>/<category>/<name>` folder under `top` holding `file`, in path order. */
const leavesUnder = (top, file) =>
  categoriesUnder(top)
    .flatMap((category) => subdirs(`${top}/${category}`).map((name) => `${category}/${name}`))
    .filter((dir) => existsSync(join(root, top, dir, file)))

/** Every connector, as `<group>/<category>/<name>`. */
const connectors = leavesUnder('connectors', 'manifest.json')

/** Every remote MCP server, as `<group>/<category>/<name>`. */
const remotes = leavesUnder('remote-connectors', 'remote-connector.json')

const manifestPath = (dir) => `connectors/${dir}/manifest.json`
const remotePath = (dir) => `remote-connectors/${dir}/remote-connector.json`
const inCategory = (category) => (dir) => dir.startsWith(`${category}/`)

/** Every category something is filed under, as `<group>/<category>`. */
const categories = [...new Set([...connectors, ...remotes].map((dir) => dir.split('/').slice(0, 2).join('/')))].sort()

/**
 * Where a category's index lives: with its connectors, or with its remote
 * servers when it has no connector.
 */
const categoryIndexPath = (category) =>
  connectors.some(inCategory(category)) ? `connectors/${category}/${INDEX_FILE}` : `remote-connectors/${category}/${INDEX_FILE}`

/** The first `key = "value"` of Cargo.toml's [package] table. */
function cargoField (dir, key) {
  const match = read(`connectors/${dir}/Cargo.toml`).match(new RegExp(`^${key} = "([^"]*)"`, 'm'))
  return match?.[1]
}

/** Checks `top`'s folders, when it exists: groups, then their categories, from the SDK's table, then `leaves`. */
function checkFolders (top, leaves) {
  if (!existsSync(join(root, top))) return
  for (const group of subdirs(top)) {
    assert.ok(GROUPS.has(group), `${top}/${group} is a group`)
    const loose = readdirSync(join(root, top, group)).filter((entry) => !subdirs(`${top}/${group}`).includes(entry))
    assert.deepEqual(loose, [], `no files directly under ${top}/${group}/`)
    for (const category of subdirs(`${top}/${group}`)) {
      assert.ok(GROUPS.get(group).includes(category), `${top}/${group}/${category} is a category of ${group}`)
      const names = readdirSync(join(root, top, group, category)).filter((entry) => entry !== INDEX_FILE)
      assert.ok(names.length > 0, `${top}/${group}/${category} is not empty`)
      for (const name of names) {
        assert.ok(leaves.includes(`${group}/${category}/${name}`), `${top}/${group}/${category}/${name} is a connector folder`)
      }
    }
  }
  const loose = readdirSync(join(root, top)).filter((entry) => !subdirs(top).includes(entry))
  assert.deepEqual(loose, [], `no files directly under ${top}/`)
}

test('every connector sits in connectors/<group>/<category>/<name>/, and nothing else does', () => {
  checkFolders('connectors', connectors)
  assert.ok(connectors.length > 0)
})

test('every remote server sits in remote-connectors/<group>/<category>/<name>/, and nothing else does', () => {
  checkFolders('remote-connectors', remotes)
  for (const dir of remotes) {
    assert.deepEqual(readdirSync(join(root, 'remote-connectors', dir)).sort(), ['icon.png', 'remote-connector.json'])
  }
})

test('a category index lives only where its category has something to list', () => {
  for (const top of ['connectors', 'remote-connectors']) {
    for (const category of categoriesUnder(top)) {
      const has = existsSync(join(root, top, category, INDEX_FILE))
      assert.equal(has, categoryIndexPath(category) === `${top}/${category}/${INDEX_FILE}`, `${top}/${category}/${INDEX_FILE}`)
    }
  }
})

test('mesher-manifest.json links one category index per category, in path order', () => {
  const index = json(INDEX_FILE)
  assert.equal(index.$schema, 'https://mesher.sh/schemas/mesher-manifest/v1.json')
  assert.equal(index.manifestVersion, 1)
  for (const key of ['group', 'category', 'connectors', 'remotes']) assert.equal(key in index, false, `the root lists no ${key}`)
  const links = categories
    .map((category) => {
      const [group, name] = category.split('/')
      return { group, category: name, index: categoryIndexPath(category) }
    })
    .sort((a, b) => (a.index < b.index ? -1 : 1))
  assert.deepEqual(index.categories, links)
})

for (const category of categories) {
  test(`${category}: its category index lists exactly what is filed there, in path order`, () => {
    const [group, name] = category.split('/')
    const index = json(categoryIndexPath(category))
    assert.deepEqual(Object.keys(index).filter((key) => !['connectors', 'remotes'].includes(key)), ['$schema', 'manifestVersion', 'group', 'category'])
    assert.equal(index.$schema, 'https://mesher.sh/schemas/mesher-manifest/v1.json')
    assert.equal(index.manifestVersion, 1)
    assert.equal(index.group, group)
    assert.equal(index.category, name)
    // Path order is code-point order of the whole path, as the catalog checks
    // it: "google-vertex-key/" sorts before "google-vertex/".
    assert.deepEqual((index.connectors ?? []).map((entry) => entry.manifest), connectors.filter(inCategory(category)).map(manifestPath).sort())
    assert.deepEqual((index.remotes ?? []).map((entry) => entry.file), remotes.filter(inCategory(category)).map(remotePath).sort())
    for (const entry of index.connectors ?? []) assert.deepEqual(Object.keys(entry), ['manifest'])
    for (const entry of index.remotes ?? []) assert.deepEqual(Object.keys(entry), ['file'])
  })
}

test('the indexes pass the rules mesher\'s catalog reads them by', () => {
  const index = parseIndex(read(INDEX_FILE))
  assert.equal(index.ok, true, index.reason)
  assert.deepEqual(index.warnings, [])
  const parsed = index.index.sections.map((section) => parseCategoryIndex(read(section.index), { path: section.index, group: section.group, category: section.category }))
  for (const category of parsed) {
    assert.equal(category.ok, true, category.reason)
    assert.deepEqual(category.warnings, [])
  }
  assert.deepEqual(checkTogether(parsed.map((category) => category.category)), { ok: true })
})

test('connector names are unique across categories', () => {
  const names = connectors.map((dir) => dir.split('/')[2])
  assert.equal(new Set(names).size, names.length)
})

// The rules of mesher's catalog for the file (crates/domain/src/catalog/remote_file.rs),
// plus this repository's: a name, a title and a description, all given.
for (const dir of remotes) {
  test(`${dir}: remote-connector.json is one the catalog lists`, () => {
    const [group, category, name] = dir.split('/')
    const file = json(remotePath(dir))
    const keys = Object.keys(file).filter((key) => key !== 'oauth' && key !== 'apiKey').sort()
    assert.deepEqual(keys, ['category', 'description', 'group', 'icons', 'name', 'title', 'url'])
    assert.deepEqual(remoteOAuth(file.oauth, remotePath(dir)), { ok: true }, 'oauth is one mesher takes')
    // Read as the catalog reads this repository's files: a `check` is taken.
    assert.deepEqual(remoteApiKey(file.apiKey, remotePath(dir), { repo: 'agentrq/mesher-connectors' }), { ok: true }, 'apiKey is one mesher takes')
    assert.ok(!(file.oauth && file.apiKey), 'oauth or apiKey, not both')
    assert.deepEqual(remoteIcons(file.icons, remotePath(dir)), { ok: true }, 'icons are ones mesher takes')
    // Most servers declare no icon of their own: the one beside the file, as
    // a connector's manifest points at its icon.svg.
    assert.deepEqual(
      file.icons.map((icon) => icon.src),
      [`https://raw.githubusercontent.com/agentrq/mesher-connectors/main/remote-connectors/${dir}/icon.png`],
    )
    const url = new URL(file.url)
    assert.equal(url.protocol, 'https:')
    assert.equal(url.hash, '')
    assert.equal(file.name, name, 'the directory is named after the server')
    assert.equal(file.group, group, 'the server is filed under its group folder')
    assert.equal(file.category, category, 'the server is filed under its category folder')
    assert.match(file.name, /^[a-z][a-z0-9-]{0,62}$/)
    assert.ok(file.title.trim() && [...file.title.trim()].length <= 128, 'title')
    assert.ok(file.description.trim() && [...file.description.trim()].length <= 4096, 'description')
  })
}

test('the README\'s apiKey examples are files mesher takes', () => {
  const blocks = [...read('README.md').matchAll(/```json\n("apiKey": \{[\s\S]*?\n\})\n```/g)].map((match) => match[1])
  assert.equal(blocks.length, 2, 'a bearer token and a pair of keys')
  const keys = blocks.map((block) => JSON.parse(`{${block}}`).apiKey)
  for (const apiKey of keys) {
    // Third parties copy these: they must pass in any repository.
    assert.deepEqual(remoteApiKey(apiKey, 'README.md', { repo: 'someone/servers' }), { ok: true }, JSON.stringify(apiKey))
  }
  assert.deepEqual([keys[0].header, keys[0].prefix, keys[0].second], ['Authorization', 'Bearer ', undefined])
  assert.deepEqual([keys[1].header, keys[1].prefix, keys[1].second.header], ['X-Api-Key', undefined, 'X-App-Key'])
  // The key check example, its own block: taken here, refused elsewhere.
  const [check] = [...read('README.md').matchAll(/```json\n *("check": \{[^\n]*\})\n *```/g)].map((match) => JSON.parse(`{${match[1]}}`).check)
  assert.deepEqual(check, { tool: 'list_monitors' })
  const withCheck = { ...keys[0], check }
  assert.deepEqual(remoteApiKey(withCheck, 'README.md', { repo: 'agentrq/mesher-connectors' }), { ok: true })
  assert.equal(remoteApiKey(withCheck, 'README.md', { repo: 'someone/servers' }).ok, false)
})

test('remote server names are unique, and none is a connector name', () => {
  const names = remotes.map((dir) => dir.split('/')[2])
  assert.equal(new Set(names).size, names.length)
  const connectorNames = new Set(connectors.map((dir) => dir.split('/')[2]))
  assert.deepEqual(names.filter((name) => connectorNames.has(name)), [])
})

test('bundles name only listed connectors and remote servers', () => {
  const index = json(INDEX_FILE)
  const names = new Set([
    ...connectors.map((dir) => json(manifestPath(dir)).name),
    ...remotes.map((dir) => json(remotePath(dir)).name),
  ])
  for (const bundle of index.bundles ?? []) {
    assert.match(bundle.name, /^[a-z0-9]{1,32}$/)
    for (const name of bundle.connectors) assert.ok(names.has(name), `${bundle.name}: ${name}`)
  }
})

for (const dir of connectors) {
  test(`${dir}: manifest.json agrees with Cargo.toml and serves agents`, () => {
    const [group, category, name] = dir.split('/')
    const manifest = json(manifestPath(dir))
    assert.equal(manifest.name, name, 'the directory is named after the connector')
    assert.equal(manifest.group, group, 'the connector is filed under its group folder')
    assert.equal(manifest.category, category, 'the connector is filed under its category folder')
    assert.deepEqual(Object.keys(manifest).slice(Object.keys(manifest).indexOf('name'), Object.keys(manifest).indexOf('name') + 3), ['name', 'group', 'category'])
    assert.equal(cargoField(dir, 'name'), manifest.name, 'the crate is named after the connector')
    assert.equal(cargoField(dir, 'version'), manifest.version)
    assert.ok(manifest.icons?.length > 0, 'icons')
    assert.ok(manifest.instructions?.trim(), 'instructions')

    const skillsDir = join(root, 'connectors', dir, 'skills')
    const skills = existsSync(skillsDir) ? readdirSync(skillsDir).filter((s) => statSync(join(skillsDir, s)).isDirectory()) : []
    assert.equal(manifest.skills === true, skills.length > 0, 'skills: true exactly when there are skills')
    for (const skill of skills) {
      assert.ok(existsSync(join(skillsDir, skill, 'SKILL.md')), `${skill}/SKILL.md`)
      assert.ok(manifest.instructions.includes(`skill://${manifest.name}/${skill}/SKILL.md`), `instructions name ${skill}`)
    }

    const baseUrl = manifest.inputs?.find((input) => input.name === 'base_url')?.default
    assert.ok(baseUrl, 'a base_url input with a default')
    assert.ok(
      manifest.permissions.http.allow.some((origin) => baseUrl.startsWith(origin)),
      'the default base URL is allowed'
    )

    for (const tool of manifest.tools) {
      assert.ok(tool.title && tool.description, `${tool.name}: title and description`)
      assert.ok(tool.inputSchema.examples?.length > 0, `${tool.name}: an input example`)
      assert.ok(tool.outputSchema?.examples?.length > 0, `${tool.name}: an output schema with an example`)
      for (const hint of ['readOnlyHint', 'destructiveHint', 'idempotentHint', 'openWorldHint']) {
        assert.equal(typeof tool.annotations?.[hint], 'boolean', `${tool.name}: ${hint}`)
      }
    }
  })
}

/** The packages a Cargo.toml depends on, in any dependency table, renames resolved. */
function cargoDependencies (dir) {
  const deps = new Set()
  let table = null // 'deps' in a dependency table, 'dep' in a [dependencies.<name>] one
  for (const line of read(`connectors/${dir}/Cargo.toml`).split('\n')) {
    const header = line.match(/^\s*\[([^\]]+)\]/)?.[1]
    if (header) {
      // [dependencies], [dev-dependencies], [target.'cfg(…)'.build-dependencies], [dependencies.foo]
      const named = header.match(/(?:^|\.)(?:dev-|build-)?dependencies\.([A-Za-z0-9_-]+)$/)?.[1]
      if (named) deps.add(named)
      table = named ? 'dep' : /(?:^|\.)(?:dev-|build-)?dependencies$/.test(header) ? 'deps' : null
      continue
    }
    const renamed = line.match(/package\s*=\s*"([^"]+)"/)?.[1]
    const key = table === 'deps' && line.match(/^\s*([A-Za-z0-9_-]+)\s*[.=]/)?.[1]
    if (key) deps.add(renamed ?? key)
    if (table === 'dep' && renamed) deps.add(renamed)
  }
  return deps
}

// scripts/affected.mjs checks a connector's change on that connector alone,
// which is right only while no other package depends on it.
test('no connector depends on another connector', () => {
  const names = new Set(connectors.map((dir) => cargoField(dir, 'name')))
  for (const dir of connectors) {
    const others = [...cargoDependencies(dir)].filter((dep) => names.has(dep))
    assert.deepEqual(others, [], `connectors/${dir}/Cargo.toml depends on another connector`)
  }
})

test('every source file carries the copyright notice', () => {
  const notice = 'Copyright 2026 Contextual, Inc. https://mesher.sh'
  const skip = new Set(['.git', 'target', 'dist', 'node_modules'])
  const sources = /\.(rs|mjs|sh|yml)$/
  const missing = []
  const walk = (dir) => {
    for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
      const path = join(dir, entry.name)
      if (entry.isDirectory()) {
        if (!skip.has(entry.name)) walk(path)
      } else if (sources.test(entry.name)) {
        if (!read(path).split('\n', 6).some((line) => line.includes(notice))) missing.push(path)
      }
    }
  }
  walk('.')
  assert.deepEqual(missing, [])
})

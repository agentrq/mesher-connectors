// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The repository's own rules, the ones no single crate can check:
 *
 * - every connector sits in a category folder, connectors/<category>/<name>/,
 *   and nothing else sits under connectors/;
 * - mesher-manifest.json lists every connector, in path order, and its
 *   bundles name only connectors it lists;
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

const root = new URL('..', import.meta.url).pathname
const read = (path) => readFileSync(join(root, path), 'utf8')
const json = (path) => JSON.parse(read(path))

const subdirs = (path) =>
  readdirSync(join(root, path), { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort()

const categories = subdirs('connectors')

/** Every connector, as `<category>/<name>`, in path order. */
const connectors = categories
  .flatMap((category) => subdirs(`connectors/${category}`).map((name) => `${category}/${name}`))
  .filter((dir) => existsSync(join(root, 'connectors', dir, 'manifest.json')))

/** The first `key = "value"` of Cargo.toml's [package] table. */
function cargoField (dir, key) {
  const match = read(`connectors/${dir}/Cargo.toml`).match(new RegExp(`^${key} = "([^"]*)"`, 'm'))
  return match?.[1]
}

test('every connector sits in a category folder, and nothing else does', () => {
  const loose = readdirSync(join(root, 'connectors')).filter((entry) => !categories.includes(entry))
  assert.deepEqual(loose, [], 'no files directly under connectors/')
  for (const category of categories) {
    assert.match(category, /^[a-z0-9][a-z0-9-]*$/, `category ${category}`)
    assert.ok(!existsSync(join(root, 'connectors', category, 'manifest.json')), `${category} is a category, not a connector`)
    const names = readdirSync(join(root, 'connectors', category))
    assert.ok(names.length > 0, `${category} is not empty`)
    for (const name of names) {
      assert.ok(connectors.includes(`${category}/${name}`), `connectors/${category}/${name} is a connector`)
    }
  }
})

test('mesher-manifest.json lists every connector, in path order', () => {
  const index = json('mesher-manifest.json')
  assert.equal(index.manifestVersion, 1)
  assert.deepEqual(
    index.connectors.map((entry) => entry.manifest),
    connectors.map((dir) => `connectors/${dir}/manifest.json`)
  )
})

test('connector names are unique across categories', () => {
  const names = connectors.map((dir) => dir.split('/')[1])
  assert.equal(new Set(names).size, names.length)
})

test('bundles name only listed connectors', () => {
  const index = json('mesher-manifest.json')
  const names = new Set(connectors.map((dir) => json(`connectors/${dir}/manifest.json`).name))
  for (const bundle of index.bundles ?? []) {
    assert.match(bundle.name, /^[a-z0-9]{1,32}$/)
    for (const name of bundle.connectors) assert.ok(names.has(name), `${bundle.name}: ${name}`)
  }
})

for (const dir of connectors) {
  test(`${dir}: manifest.json agrees with Cargo.toml and serves agents`, () => {
    const manifest = json(`connectors/${dir}/manifest.json`)
    assert.equal(manifest.name, dir.split('/')[1], 'the directory is named after the connector')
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

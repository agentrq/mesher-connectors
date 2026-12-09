// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The public connector catalog, and how it is built.
 *
 * A connector is an MCP server compiled to a wasm component, published by adding
 * the `mesher-connector` topic to a GitHub repository and attaching the
 * component to a release. A remote MCP server is published the same way under
 * `mesher-remote-connector`. Anyone may publish either; there is no registry to
 * run and nobody arbitrating a namespace, which is why a row carries an owner, a
 * star count and a licence rather than a badge. **Discovery is not endorsement.**
 *
 * ## What this file is, exactly
 *
 * `catalog.json` is what mesher reads for public discovery: by default from
 * this repository's main branch on raw.githubusercontent.com, or from wherever
 * `MESHER_PUBLIC_CATALOG_URL` points. Its `repositories` array is the shape
 * `PublicList` deserialises in `crates/infrastructure/src/github_catalog.rs` of
 * `agentrq/mesher`, field for field — **that is a compatibility contract, and
 * the one thing here that cannot change freely.**
 *
 * Everything else this publishes — the ranking, the warnings, the connectors
 * and remote servers each repository declares — rides along as extra keys.
 * `PublicList` and `Repository` do not use `deny_unknown_fields`, so a server
 * reading this file ignores every one of them, except a wasm row's `remotes`:
 * mesher offers only those servers of its index (see `dropDuplicateServers`). That is what makes the catalog richer than the
 * list it replaces without the server needing to know.
 *
 * ## Why a file, rather than the search
 *
 * GitHub allows ten search requests a minute unauthenticated, thirty with a
 * token, and caps any one search at 1000 results. A server searching for itself
 * spends that budget on whoever opens Discover first. Here the search runs once
 * a day, on one machine, with a token, and every install reads one static file
 * off a CDN. It also makes the catalog reviewable: a connector appearing,
 * moving or being excluded is a commit, not something that happens silently
 * inside somebody's server.
 */

import { writeFile, readFile } from 'node:fs/promises'
import { argv, env, exit } from 'node:process'

import {
  INDEX_FILE,
  MANIFEST_FILE,
  REMOTE_FILE,
  ACCEPTED_LICENSES,
  checkTogether,
  isAcceptedLicense,
  licenseReason,
  parseCategoryIndex,
  parseIndex,
  parseManifest,
  parseRemoteFile,
  parseSemver,
} from './catalog-rules.mjs'

export { INDEX_FILE, MANIFEST_FILE, REMOTE_FILE, ACCEPTED_LICENSES, parseSemver }

/** The topic that makes a repository findable as a wasm connector. */
export const CATALOG_TOPIC = 'mesher-connector'

/** The topic for a repository that publishes a remote MCP server instead. */
export const REMOTE_TOPIC = 'mesher-remote-connector'

export const TOPICS = [CATALOG_TOPIC, REMOTE_TOPIC]

/**
 * The topics' former names, each mapped to the name that replaced it.
 *
 * Searched for one release so no repository drops out of the catalog before
 * its owner retags it, and written into each row beside the new name (see
 * `withAliases`): a server still reading the old names lists the same rows as
 * one reading the new. Remove after that release, and the aliases with it.
 */
export const LEGACY_TOPICS = new Map([
  ['meshersh-connector', CATALOG_TOPIC],
  ['meshersh-remote-connector', REMOTE_TOPIC],
])

/** Every topic the search covers: the current names, then the former ones. */
export const SEARCHED_TOPICS = [...TOPICS, ...LEGACY_TOPICS.keys()]

/**
 * `topics`, sorted and without repeats, carrying each catalog topic under
 * both its current and its former name, whichever the repository holds.
 */
export function withAliases(topics) {
  const all = new Set(topics)
  for (const [legacy, current] of LEGACY_TOPICS) {
    if (all.has(legacy) || all.has(current)) {
      all.add(legacy)
      all.add(current)
    }
  }
  return [...all].sort()
}

/** GitHub's maximum page size, and its hard ceiling on any single search. */
export const SEARCH_PAGE_SIZE = 100
export const SEARCH_RESULT_CAP = 1000

/**
 * Star ranges a search is split across when one query cannot reach everything.
 *
 * Split by stars rather than by date because the distribution is extreme — the
 * overwhelming majority of repositories have none — so the buckets get finer at
 * the bottom, where the crowd is. Each is a disjoint range, so a repository
 * appears in exactly one and no result is counted twice.
 */
export const STAR_BUCKETS = ['>=1000', '200..999', '50..199', '10..49', '3..9', '1..2', '0']

/**
 * Bumped when the shape below changes in a way a reader has to know about.
 * 5: each connector carries its own `release`, and a row carries none.
 */
export const SCHEMA_VERSION = 5

/** Files of one repository read at once: mesher's `READS_AT_ONCE`. */
export const READS_AT_ONCE = 16

/** Release lookups of one repository at once: API calls, so fewer. */
export const RELEASE_CHECKS_AT_ONCE = 4

/**
 * The catalog's companion file: the repositories the search found but the
 * catalog cannot offer, each with the reason. It lives apart from the file
 * every install reads so that file stays small; the catalog points at it.
 */
export const EXCLUDED_FILE = 'catalog-excluded.json'

/** The catalog itself, at this repository's root. */
export const CATALOG_FILE = 'catalog.json'

export const COMMENT = 'Generated by scripts/build-catalog.mjs every day at 00:00 UTC; do not edit.'

/** The search for public repositories with `topic`, or one slice of it. */
export function buildQuery(topic, starRange = '') {
  return starRange ? `topic:${topic} is:public stars:${starRange}` : `topic:${topic} is:public`
}

export function searchUrl(query, page) {
  const params = new URLSearchParams({
    q: query,
    per_page: String(SEARCH_PAGE_SIZE),
    page: String(page),
    sort: 'stars',
    order: 'desc',
  })
  return `https://api.github.com/search/repositories?${params}`
}

/** A file at a repository's root, or anywhere else its index points. */
export function rawUrl({ fullName, defaultBranch }, path) {
  return `https://raw.githubusercontent.com/${fullName}/${defaultBranch}/${path}`
}

/** The repository's newest published release. */
export function latestReleaseUrl(fullName) {
  return `https://api.github.com/repos/${fullName}/releases/latest`
}

/** The repository's tags that start with `prefix`, as mesher asks for them. */
export function matchingTagsUrl(fullName, prefix) {
  return `https://api.github.com/repos/${fullName}/git/matching-refs/tags/${prefix}`
}

/** The release of one tag. */
export function releaseByTagUrl(fullName, tag) {
  return `https://api.github.com/repos/${fullName}/releases/tags/${encodeURIComponent(tag)}`
}

/**
 * The fields of a search result the catalog publishes.
 *
 * `repo` holds what the server reads, spelled exactly as `Repository`
 * deserialises it — snake_case, nullable, GitHub's own names. The flat fields
 * beside it are for everything here that would rather not write
 * `item.stargazers_count` all day.
 */
export function toRepo(item) {
  const fullName = item?.full_name ?? ''
  const description = item?.description ?? ''
  const spdxId = item?.license?.spdx_id ?? ''
  const topics = withAliases(item?.topics ?? [])

  return {
    fullName,
    owner: item?.owner?.login ?? fullName.split('/')[0] ?? '',
    name: item?.name ?? fullName.split('/')[1] ?? '',
    description,
    license: spdxId === 'NOASSERTION' ? '' : spdxId,
    topics,
    stars: item?.stargazers_count ?? 0,
    archived: Boolean(item?.archived),
    pushedAt: item?.pushed_at ?? '',
    defaultBranch: item?.default_branch || 'main',
    url: item?.html_url ?? `https://github.com/${fullName}`,
    isRemote: topics.includes(REMOTE_TOPIC) && !topics.includes(CATALOG_TOPIC),
    repo: {
      full_name: fullName,
      description: description || null,
      stargazers_count: item?.stargazers_count ?? 0,
      html_url: item?.html_url ?? `https://github.com/${fullName}`,
      owner: item?.owner?.avatar_url ? { avatar_url: item.owner.avatar_url } : null,
      license: spdxId ? { spdx_id: spdxId } : null,
      pushed_at: item?.pushed_at ?? null,
      topics,
      private: false,
    },
  }
}

/**
 * Every public repository with any topic searched, across as many searches as it takes.
 *
 * Reports `truncated` when the 1000-result ceiling genuinely could not be worked
 * around — a single star bucket of a single topic holding more than a thousand
 * repositories. Reported rather than hidden: a catalog quietly missing entries
 * is worse than one that says it is incomplete, because from the outside the two
 * look identical.
 */
export async function searchRepos(fetchJson, topics = SEARCHED_TOPICS) {
  const seen = new Map()
  let truncated = false

  for (const topic of topics) {
    const first = await fetchJson(searchUrl(buildQuery(topic), 1))
    const total = first?.total_count ?? 0

    if (total <= SEARCH_RESULT_CAP) {
      for (const repo of await drainPages(fetchJson, buildQuery(topic), total, first)) {
        merge(seen, repo)
      }
      continue
    }

    for (const bucket of STAR_BUCKETS) {
      const query = buildQuery(topic, bucket)
      const head = await fetchJson(searchUrl(query, 1))
      const count = head?.total_count ?? 0
      if (count > SEARCH_RESULT_CAP) truncated = true
      for (const repo of await drainPages(fetchJson, query, count, head)) {
        merge(seen, repo)
      }
    }
  }
  return { repos: [...seen.values()], truncated }
}

/**
 * Keeps one entry per repository, with both topics if it carries both.
 *
 * A repository can hold both topics, and every search for one returns it again.
 * Taking the second blindly would lose nothing today, but a repository seen as
 * remote-only in one pass and as a wasm connector in the other must end up
 * listed as both, or whichever search ran last decides what it is.
 */
function merge(seen, repo) {
  const existing = seen.get(repo.fullName)
  if (!existing) {
    seen.set(repo.fullName, repo)
    return
  }
  const topics = [...new Set([...existing.topics, ...repo.topics])].sort()
  seen.set(repo.fullName, {
    ...repo,
    topics,
    isRemote: topics.includes(REMOTE_TOPIC) && !topics.includes(CATALOG_TOPIC),
    repo: { ...repo.repo, topics },
  })
}

/** Pages through one query, reusing the response that told us how many there are. */
async function drainPages(fetchJson, query, total, first) {
  const reachable = Math.min(total, SEARCH_RESULT_CAP)
  const pages = Math.ceil(reachable / SEARCH_PAGE_SIZE)
  const repos = (first?.items ?? []).filter((item) => !item?.private).map(toRepo)

  for (let page = 2; page <= pages; page += 1) {
    const body = await fetchJson(searchUrl(query, page))
    repos.push(...(body?.items ?? []).filter((item) => !item?.private).map(toRepo))
  }
  return repos.slice(0, reachable)
}

/** Turns a failure into something worth putting in front of a person. */
export function describeFailure(error) {
  return String(error?.message ?? error ?? 'Unknown error')
}

/** The warning a document left out of the catalog is listed with. */
const leftOut = (reason) => `Left out of the catalog: ${reason}`

/**
 * The categories a root index lists or links to, each category index read
 * and checked (`READS_AT_ONCE` at a time), then all of them together. A
 * category index that is missing or broken fails the repository, as an
 * index that breaks the rules does.
 */
async function readCategories(repo, sections, fetchText) {
  const read = await pooled(sections, READS_AT_ONCE, async (section) => {
    if (!('index' in section)) return { ok: true, warnings: [], category: section }
    const source = await fetchText(rawUrl(repo, section.index))
    return parseCategoryIndex(source, { path: section.index, group: section.group, category: section.category })
  })
  const broken = read.find((category) => !category.ok)
  if (broken) return broken
  const categories = read.map((category) => category.category)
  const together = checkTogether(categories)
  if (!together.ok) return together
  return { ok: true, categories, warnings: read.flatMap((category) => category.warnings) }
}

/** Why a document an index files under `index` is filed elsewhere, or ''. */
function elsewhere(path, own, index) {
  if (own.group === index.group && own.category === index.category) return ''
  return `${path}: it is filed under ${own.group}/${own.category}, its index under ${index.group}/${index.category}.`
}

/**
 * The connectors and remote servers a wasm repository publishes, read from its
 * own documents.
 *
 * The repository's `mesher-manifest.json` is read first: a repository without
 * one, or with one that breaks the rules — or a category index that is missing
 * or broken — is not listed. Then every manifest and remote server file its
 * categories list, as mesher reads them: one that is missing or invalid, filed
 * under another category than its index, or that reuses the name of a
 * connector or server listed before it is left out, with a warning, and the
 * rest are listed. One bad connector of a thousand does not hide the others.
 * A repository left with nothing to list is not listed, with every reason.
 */
export async function readConnectors(repo, fetchText) {
  const index = parseIndex(await fetchText(rawUrl(repo, INDEX_FILE)))
  if (!index.ok) return { ok: false, reason: index.reason }

  const read = await readCategories(repo, index.index.sections, fetchText)
  if (!read.ok) return { ok: false, reason: read.reason }

  const warnings = [...index.warnings, ...read.warnings]
  const reasons = []
  const names = new Set()
  const listed = (kind) => read.categories.flatMap((category) => category[kind].map((path) => ({ path, filed: category })))
  const fetchAll = (entries) => pooled(entries, READS_AT_ONCE, ({ path }) => fetchText(rawUrl(repo, path)))

  const manifests = listed('manifests')
  const manifestSources = await fetchAll(manifests)
  const connectors = []
  manifests.forEach(({ path, filed }, i) => {
    const parsed = parseManifest(manifestSources[i], { path })
    const { name } = parsed.manifest ?? {}
    const reason = !parsed.ok
      ? parsed.reason
      : elsewhere(path, parsed.manifest, filed) ||
        (names.has(name) ? `${path}: "${name}" is the name of a connector listed before it.` : '')
    if (reason) {
      reasons.push(reason)
      return
    }
    names.add(name)
    warnings.push(...parsed.warnings)
    connectors.push({ ...parsed.manifest, path })
  })

  const remoteFiles = listed('remotes')
  const remoteSources = await fetchAll(remoteFiles)
  const remotes = []
  remoteFiles.forEach(({ path, filed }, i) => {
    const parsed = parseRemoteFile(remoteSources[i], { path, repo: repo.fullName })
    const { name } = parsed.remote ?? {}
    const reason = !parsed.ok
      ? parsed.reason
      : elsewhere(path, parsed.remote, filed) ||
        (name && names.has(name) ? `${path}: the remote server is named "${name}", like a connector or server listed before it.` : '')
    if (reason) {
      reasons.push(reason)
      return
    }
    if (name) names.add(name)
    warnings.push(...parsed.warnings)
    remotes.push(parsed.remote)
  })

  if (connectors.length === 0 && remotes.length === 0) return { ok: false, reason: reasons.join(' ') }
  warnings.push(...reasons.map(leftOut))
  return { ok: true, warnings, connectors, remotes, bundles: index.index.bundles }
}

/**
 * `bundles` as a row lists them, as mesher does: each keeps only the
 * connectors and remote servers the repository really publishes (a server by
 * the name its file gives it), and a bundle left with none is not listed.
 * Either way the author is told.
 */
export function listedBundles(bundles, connectors, remotes = []) {
  const published = new Set([...connectors, ...remotes].map((member) => member.name).filter(Boolean))
  const warnings = []
  const listed = []
  for (const bundle of bundles) {
    const missing = bundle.connectors.filter((name) => !published.has(name))
    if (missing.length > 0) {
      warnings.push(`${INDEX_FILE}: the bundle "${bundle.name}" lists ${missing.join(', ')}, which this repository does not publish.`)
    }
    const kept = bundle.connectors.filter((name) => published.has(name))
    if (kept.length > 0) listed.push({ ...bundle, connectors: kept })
  }
  return { bundles: listed, warnings }
}

/** Orders two release versions (no pre-release): numbers first, then build. */
function compareVersions(a, b) {
  for (const key of ['major', 'minor', 'patch']) {
    if (a[key] !== b[key]) return a[key] < b[key] ? -1 : 1
  }
  return a.build < b.build ? -1 : a.build > b.build ? 1 : 0
}

/**
 * The newest `<name>-v<semver>` tag that is not a pre-release, among the refs
 * `git/matching-refs/tags/<name>-v` answered, or null: mesher's `own_release`.
 */
export function newestOwnTag(refs, name) {
  const prefix = `${name}-v`
  let newest = null
  for (const ref of Array.isArray(refs) ? refs : []) {
    const full = typeof ref?.ref === 'string' ? ref.ref : ''
    if (!full.startsWith(`refs/tags/${prefix}`)) continue
    const tag = full.slice('refs/tags/'.length)
    const version = parseSemver(tag.slice(prefix.length))
    if (!version || version.pre) continue
    if (!newest || compareVersions(version, newest.version) > 0) newest = { tag, version }
  }
  return newest?.tag ?? null
}

const wasmAssets = (release) => (release.assets ?? []).filter((asset) => str(asset?.name).endsWith('.wasm'))

/**
 * Where a connector installs from, as mesher finds it: the release of its
 * newest `<name>-v<semver>` tag that is not a pre-release, with the asset
 * `<name>.wasm`; or, when it has no such tag (or the tag no release), the
 * repository's latest release, whose asset must be named `<name>.wasm` too
 * unless it is the only component of a repository with one connector.
 */
async function releaseOf(repo, connector, { fetchJson, latest, several }) {
  const { name } = connector
  const wanted = `${name}.wasm`
  const tag = newestOwnTag(await fetchJson(matchingTagsUrl(repo.fullName, `${name}-v`)), name)
  const own = tag ? await fetchJson(releaseByTagUrl(repo.fullName, tag)) : null

  let release
  let asset
  if (own) {
    release = own
    asset = wasmAssets(own).find((candidate) => candidate.name === wanted)
    if (!asset) return { ok: false, reason: `Release "${own.tag_name ?? tag}" has no "${wanted}" asset.` }
  } else {
    release = await latest()
    if (release === null) {
      return { ok: false, reason: `"${name}" has no release: no ${name}-v<version> tag and no published release, so there is no component to install.` }
    }
    const assets = wasmAssets(release)
    const tagName = release.tag_name ?? '(untagged)'
    if (assets.length === 0) return { ok: false, reason: `Release "${tagName}" has no .wasm asset for "${name}".` }
    asset = assets.length === 1 && !several ? assets[0] : assets.find((candidate) => candidate.name === wanted)
    if (!asset) {
      return {
        ok: false,
        reason:
          `Release "${tagName}" has no "${wanted}", and "${name}" has no ${name}-v<version> tag. ` +
          'A release with several components, or of a repository with several connectors, names each asset after its connector.',
      }
    }
  }

  const releaseTag = release.tag_name ?? tag ?? ''
  const warnings = []
  if (!asset.digest) {
    // The server checks the component against the digest GitHub publishes. One
    // that has none is installable but unverifiable, and the author is the only
    // person who can do anything about that.
    warnings.push(`GitHub publishes no digest for "${asset.name}" of release "${releaseTag}", so an install cannot verify it.`)
  }
  if (release.prerelease) warnings.push(`Release "${releaseTag}", which "${name}" installs from, is marked as a pre-release.`)
  return {
    ok: true,
    warnings,
    release: {
      tag: releaseTag,
      publishedAt: release.published_at ?? '',
      asset: { name: asset.name, size: asset.size ?? 0, digest: asset.digest ?? '' },
    },
  }
}

/**
 * Whether each connector's release really carries its component.
 *
 * This is the check that leaves the documents, and the reason the catalog can
 * claim anything at all. Everything else says the manifests are well-formed;
 * this says the thing they promise is there to install. Each connector is
 * released on its own (see `releaseOf`), so each is checked on its own: one
 * whose component is missing is left out, and the others are listed.
 *
 * A request that *failed* is not the same as a release that is *absent*: a
 * timeout says nothing about the release, so it warns rather than leaving a
 * working connector out of the catalog on a bad network day.
 */
export async function verifyReleases(repo, connectors, fetchJson, { concurrency = RELEASE_CHECKS_AT_ONCE } = {}) {
  let latestRelease
  // Asked once, and only for a connector without a release of its own.
  const latest = () => (latestRelease ??= fetchJson(latestReleaseUrl(repo.fullName)))
  const several = connectors.length > 1

  const results = await pooled(connectors, concurrency, async (connector) => {
    try {
      return await releaseOf(repo, connector, { fetchJson, latest, several })
    } catch (error) {
      return { ok: true, warnings: [`Could not check the release of "${connector.name}": ${describeFailure(error)}`], release: null }
    }
  })

  const listed = []
  const warnings = []
  const reasons = []
  results.forEach((result, i) => {
    if (!result.ok) {
      reasons.push(result.reason)
      return
    }
    warnings.push(...result.warnings)
    listed.push({ ...connectors[i], release: result.release })
  })
  return { connectors: listed, warnings, reasons }
}

const str = (value) => (typeof value === 'string' ? value.trim() : '')

/**
 * Warnings about the repository rather than the documents in it.
 *
 * A manifest can be perfect and the row still be worth a caveat. These are the
 * ones a reader would want before installing, and that the author can fix.
 */
export function repoWarnings(repo) {
  const warnings = []
  if (repo.archived) warnings.push('This repository is archived, so it is not being maintained.')
  if (!repo.description) warnings.push('The repository has no description, so search has less to match on.')
  return warnings
}

/**
 * One row: a repository, what it publishes, and the reason if it publishes nothing.
 *
 * The licence is checked first, and only for a wasm connector. A connector is
 * code that runs on the user's machine with whatever its manifest asks for, so
 * the terms it is offered under are part of the decision to install it rather
 * than metadata. A remote connector is a pointer to somebody's hosted server —
 * there is no code to be licensed — so the same rule applied there would be
 * refusing to list a service over the licence of the repository that names it.
 */
export async function toEntry(repo, { fetchJson, fetchText }) {
  if (!repo.isRemote && !isAcceptedLicense(repo.license)) {
    return { ...repo, ok: false, warnings: [], reason: licenseReason(repo.license) }
  }

  if (repo.isRemote) {
    const parsed = parseRemoteFile(await fetchText(rawUrl(repo, REMOTE_FILE)), { repo: repo.fullName })
    if (!parsed.ok) return { ...repo, ok: false, warnings: [], reason: parsed.reason }
    return { ...repo, ok: true, remote: parsed.remote, connectors: [], bundles: [], warnings: [...parsed.warnings, ...repoWarnings(repo)] }
  }

  const read = await readConnectors(repo, fetchText)
  if (!read.ok) return { ...repo, ok: false, warnings: [], reason: read.reason }

  const released = await verifyReleases(repo, read.connectors, fetchJson)
  if (released.connectors.length === 0 && read.remotes.length === 0) {
    return { ...repo, ok: false, warnings: read.warnings, connectors: read.connectors, reason: released.reasons.join(' ') }
  }

  const bundles = listedBundles(read.bundles, released.connectors, read.remotes)
  return {
    ...repo,
    ok: true,
    connectors: released.connectors,
    remotes: read.remotes,
    bundles: bundles.bundles,
    warnings: [
      ...read.warnings,
      ...released.warnings,
      ...released.reasons.map(leftOut),
      ...bundles.warnings,
      ...repoWarnings(repo),
    ],
  }
}

/**
 * How much each signal is worth. They sum to 100, so a score reads as a percent.
 *
 * The weights encode an opinion worth stating plainly: popularity is the loudest
 * signal but not the only one, because a brand-new connector with no stars would
 * otherwise be unrankable and unfindable, and the catalog would calcify into
 * whatever was published first. Freshness is the counterweight — a connector
 * still being maintained outranks a more popular one abandoned two years ago,
 * which is the judgement a person browsing would make themselves.
 */
export const WEIGHTS = { popularity: 60, freshness: 30, completeness: 10 }

/** Where the star curve flattens out. Beyond this, more stars barely move a rank. */
export const STAR_CEILING = 10_000

/** Days after which a repository that stopped being pushed to has lost half its freshness. */
export const FRESHNESS_HALF_LIFE_DAYS = 90

/**
 * Stars, on a log curve.
 *
 * Linear would make the whole catalog a footnote to whichever connector
 * happened to trend once: the distance from 0 to 50 stars is the meaningful one,
 * and linearly it is invisible next to 5,000 to 10,000.
 */
export function popularity(stars) {
  return clamp01(Math.log10(Math.max(0, Number(stars) || 0) + 1) / Math.log10(STAR_CEILING + 1))
}

/** Half-life decay on the last push. Unknown dates score as nothing, future as today. */
export function freshness(pushedAt, now) {
  const at = Date.parse(pushedAt ?? '')
  if (Number.isNaN(at)) return 0
  return clamp01(2 ** (-Math.max(0, (now - at) / 86_400_000) / FRESHNESS_HALF_LIFE_DAYS))
}

/**
 * Whether the row is worth reading, which is the part an author controls.
 *
 * Unlike the other two this is not a measure of the project but of how well it
 * introduces itself — and it is the one signal a new connector can max out on
 * day one. That is the point: it gives an author something to do about their
 * rank other than wait for stars.
 */
export function completeness(entry) {
  const checks = [
    entry.warnings.length === 0,
    Boolean(entry.description),
    Boolean(entry.connectors?.some((connector) => connector.description) || entry.remote?.description),
    Boolean(entry.connectors?.some((connector) => connector.icons > 0) || entry.remote),
    entry.topics.length > 1,
    !entry.archived,
  ]
  return checks.filter(Boolean).length / checks.length
}

/** The published score: 0-100, two decimals, so a tie is a real tie. */
export function scoreEntry(entry, now) {
  const raw =
    WEIGHTS.popularity * popularity(entry.stars) +
    WEIGHTS.freshness * freshness(entry.pushedAt, now) +
    WEIGHTS.completeness * completeness(entry)
  return Math.round(raw * 100) / 100
}

function clamp01(value) {
  return Math.min(1, Math.max(0, value))
}

/**
 * Orders the catalog and numbers it.
 *
 * The server shows this order as it is given, so this is the ranking a person
 * sees in Discover. The last tiebreak is the full name, which is arbitrary but
 * *stable* — without it two equally-scored connectors could swap places on every
 * nightly run, and every one of those runs would be a commit saying nothing.
 */
export function rank(entries, now) {
  return entries
    .map((entry) => ({ ...entry, score: scoreEntry(entry, now) }))
    .sort((a, b) => b.score - a.score || b.stars - a.stars || a.fullName.localeCompare(b.fullName))
    .map((entry, i) => ({ rank: i + 1, ...entry }))
}

/**
 * Flags connectors that claim a name another repository also claims.
 *
 * The name is the install directory, the registry key and the prefix of every
 * command, so two repositories answering to one is a collision rather than a
 * coincidence. It is *not* grounds for dropping either: the catalog has no way
 * to tell the original from the impostor, and quietly hiding one would be it
 * taking a side it cannot defend. Both are listed, both say who they collide
 * with, and the person reading decides.
 */
export function flagNameConflicts(entries) {
  const byName = new Map()
  for (const entry of entries) {
    for (const name of namesOf(entry)) {
      byName.set(name, [...(byName.get(name) ?? []), entry.fullName])
    }
  }

  return entries.map((entry) => {
    const contested = namesOf(entry).filter((name) => byName.get(name).length > 1)
    if (contested.length === 0) return entry

    const others = [...new Set(contested.flatMap((name) => byName.get(name)))].filter((full) => full !== entry.fullName)
    return {
      ...entry,
      nameConflict: others,
      warnings: [
        ...entry.warnings,
        `${contested.length > 1 ? 'The names' : 'The name'} ${contested.map((n) => `"${n}"`).join(', ')} ` +
          `${contested.length > 1 ? 'are' : 'is'} also claimed by ${others.join(', ')}.`,
      ],
    }
  })
}

/** The connector names a row claims: its connectors', and its named remote servers'. */
function namesOf(entry) {
  if (!entry.ok) return []
  if (entry.remote) return [entry.remote.name].filter(Boolean)
  return [...entry.connectors.map((connector) => connector.name), ...(entry.remotes ?? []).map((remote) => remote.name).filter(Boolean)]
}

/**
 * The key two rows serving one remote MCP server share: its URL as the URL
 * parser spells it (host lowercased, default port dropped), without a
 * trailing slash. A string the parser refuses is its own key.
 */
export function serverKey(url) {
  try {
    return new URL(url).href.replace(/\/+$/, '')
  } catch {
    return url
  }
}

/**
 * Lists each remote MCP server once, on the most popular row serving it.
 *
 * Unlike a name, a server URL is not a claim that can be contested: two rows
 * pointing at one URL offer the very same server, so Discover would show it
 * twice. It stays on the row with the most stars, the better-ranked one on a
 * tie (`entries` come in rank order). A remote-only row left serving nothing
 * is excluded, with the reason; a wasm repository's index keeps its other
 * servers and connectors, and says which servers it was left without.
 *
 * @returns {{ kept: object[], dropped: object[] }}
 */
export function dropDuplicateServers(entries) {
  const owners = new Map()
  for (const entry of entries) {
    for (const server of serversOf(entry)) {
      const key = serverKey(server.url)
      const owner = owners.get(key)
      if (!owner || entry.stars > owner.stars) owners.set(key, entry)
    }
  }

  const kept = []
  const dropped = []
  for (const entry of entries) {
    const servers = serversOf(entry)
    const elsewhere = servers.filter((server) => owners.get(serverKey(server.url)) !== entry)
    if (elsewhere.length === 0) {
      kept.push(entry)
      continue
    }
    const lines = elsewhere.map((server) => `${server.url} (listed by ${owners.get(serverKey(server.url)).fullName})`)
    if (entry.remote || (elsewhere.length === servers.length && entry.connectors.length === 0)) {
      dropped.push({
        ...entry,
        ok: false,
        reason: `It serves only remote MCP servers a repository with more stars or a higher rank lists: ${lines.join(', ')}.`,
      })
      continue
    }
    // A server offered on another row leaves this row's bundles too.
    const gone = new Set(elsewhere.map((server) => server.name).filter(Boolean))
    const bundles = (entry.bundles ?? [])
      .map((bundle) => ({ ...bundle, connectors: bundle.connectors.filter((name) => !gone.has(name)) }))
      .filter((bundle) => bundle.connectors.length > 0)
    kept.push({
      ...entry,
      bundles,
      remotes: entry.remotes.filter((server) => !elsewhere.includes(server)),
      warnings: [...entry.warnings, `Left out remote MCP servers a repository with more stars or a higher rank lists: ${lines.join(', ')}.`],
    })
  }
  return { kept, dropped }
}

/** The remote MCP servers a row offers: its own, or those its index lists. */
function serversOf(entry) {
  return entry.remote ? [entry.remote] : (entry.remotes ?? [])
}

/** Runs `worker` over `items`, a few at a time, to stay under the burst limits. */
export async function pooled(items, limit, worker) {
  const out = []
  for (let i = 0; i < items.length; i += limit) {
    out.push(...(await Promise.all(items.slice(i, i + limit).map(worker))))
  }
  return out
}

/**
 * The published row: the fields the server reads, then everything else.
 *
 * The server's half comes first and is spelled its way; the rest are extra keys
 * it ignores, because neither `PublicList` nor `Repository` denies unknown
 * fields. Anything added here must stay on the second half of that line.
 */
export function toRow(entry) {
  return {
    ...entry.repo,
    rank: entry.rank,
    score: entry.score,
    warnings: entry.warnings,
    ...(entry.nameConflict ? { nameConflict: entry.nameConflict } : {}),
    ...(entry.remote
      ? { remote: entry.remote }
      : {
          connectors: entry.connectors,
          ...(entry.remotes?.length > 0 ? { remotes: entry.remotes } : {}),
          ...(entry.bundles.length > 0 ? { bundles: entry.bundles } : {}),
        }),
  }
}

/**
 * The whole catalog: search, read what each repository publishes, rank.
 *
 * @param {object} deps
 * @param {(url: string) => Promise<any>} deps.fetchJson   Resolves null on 404.
 * @param {(url: string) => Promise<string|null>} deps.fetchText  Resolves null on 404.
 * @param {() => number} [deps.now]
 * @param {number} [deps.concurrency]
 */
export async function buildCatalog({ fetchJson, fetchText, now = () => Date.now(), concurrency = 6 }) {
  const at = now()
  const found = await searchRepos(fetchJson)

  const entries = await pooled(found.repos, concurrency, (repo) => toEntry(repo, { fetchJson, fetchText }))
  // Ranked once to break ties between rows serving one remote server, then
  // again without the duplicates, which would otherwise flag the names they
  // share and push rank numbers past the rows really listed.
  const { kept, dropped } = dropDuplicateServers(rank(entries.filter((entry) => entry.ok), at))
  const ranked = rank(flagNameConflicts(kept.map(({ rank: _rank, score: _score, ...entry }) => entry)), at)

  // Excluded rows keep the order the search gave them — by stars — because there
  // is nothing to rank: they publish nothing the catalog can offer. Rows left
  // serving only duplicates follow, in rank order.
  const excluded = [...entries.filter((entry) => !entry.ok), ...dropped]
    .map((entry) => ({ full_name: entry.fullName, html_url: entry.url, license: entry.license || null, reason: entry.reason }))

  return {
    catalog: {
      $comment: COMMENT,
      schemaVersion: SCHEMA_VERSION,
      generatedAt: new Date(at).toISOString(),
      topics: TOPICS,
      acceptedLicenses: [...ACCEPTED_LICENSES],
      weights: WEIGHTS,
      truncated: found.truncated,
      counts: {
        found: entries.length,
        listed: ranked.length,
        excluded: excluded.length,
        warned: ranked.filter((entry) => entry.warnings.length > 0).length,
      },
      repositories: ranked.map(toRow),
      // A reference, not the rows: the file every install reads stays small,
      // and the reasons live in the companion file sitting next to it.
      excluded: EXCLUDED_FILE,
    },
    excluded,
  }
}

/**
 * The companion file's payload: the same envelope as the catalog, but the
 * rows are the repositories the catalog found and cannot offer.
 */
export function excludedFile(excluded, generatedAt) {
  return {
    $comment: COMMENT,
    schemaVersion: SCHEMA_VERSION,
    generatedAt,
    excluded,
  }
}

/**
 * Whether two catalogs differ in anything a reader would care about.
 *
 * `generatedAt` changes on every run by definition. Committing on that alone
 * would put a commit a day into the history forever, and the one day something
 * actually changed would be indistinguishable from the 364 that did not.
 */
export function isUnchanged(previous, next) {
  const strip = ({ generatedAt, ...rest }) => JSON.stringify(rest)
  return Boolean(previous) && strip(previous) === strip(next)
}

/** A trailing newline, so the file is a well-formed text file and diffs cleanly. */
export function serialize(catalog) {
  return `${JSON.stringify(catalog, null, 2)}\n`
}

/** GitHub's API, with the token Actions already has. */
export function createFetchers(token = '', fetchImpl = fetch) {
  const headers = {
    accept: 'application/vnd.github+json',
    'x-github-api-version': '2022-11-28',
    'user-agent': 'mesher-connectors-catalog',
    ...(token ? { authorization: `Bearer ${token}` } : {}),
  }

  async function get(url, accept) {
    const response = await fetchImpl(url, { headers: { ...headers, ...(accept ? { accept } : {}) } })
    if (response.status === 404) return null
    if (!response.ok) throw new Error(`${response.status} ${response.statusText} for ${url}`)
    return response
  }

  return {
    fetchJson: async (url) => (await get(url))?.json() ?? null,
    fetchText: async (url) => (await get(url, 'text/plain'))?.text() ?? null,
    fetchBytes: async (url) => {
      const response = await get(url, 'application/octet-stream')
      return response ? Buffer.from(await response.arrayBuffer()) : null
    },
  }
}

/**
 * Writes the catalog and its excluded companion, and says whether anything moved.
 *
 * Exits 0 either way. A day on which no connector changed is a successful run,
 * not a failure, and a red cross on the schedule for it would train everyone to
 * ignore the one that means something.
 */
export async function main({
  path = CATALOG_FILE,
  excludedPath = EXCLUDED_FILE,
  token = env.GITHUB_TOKEN ?? '',
  log = console.log,
  fetchers = createFetchers(token),
  readPrevious = () => readFile(path, 'utf8'),
  readPreviousExcluded = () => readFile(excludedPath, 'utf8'),
  write = (contents) => writeFile(path, contents),
  writeExcluded = (contents) => writeFile(excludedPath, contents),
  setOutput = async (changed) => {
    if (env.GITHUB_OUTPUT) await writeFile(env.GITHUB_OUTPUT, `changed=${changed}\n`, { flag: 'a' })
  },
} = {}) {
  const { catalog, excluded } = await buildCatalog(fetchers)
  // The companion shares the catalog's timestamp: the two files are one build.
  const excludedPayload = excludedFile(excluded, catalog.generatedAt)

  let previous = null
  try {
    previous = JSON.parse(await readPrevious())
  } catch {
    // No catalog yet, or one we cannot read. Either way this run writes one.
  }
  let previousExcluded = null
  try {
    previousExcluded = JSON.parse(await readPreviousExcluded())
  } catch {
    // No companion file yet, or one we cannot read. Same treatment.
  }

  if (catalog.truncated) {
    log('warning: a single star bucket holds more than 1000 repositories; the catalog is incomplete.')
  }

  const catalogChanged = !isUnchanged(previous, catalog)
  const excludedChanged = !isUnchanged(previousExcluded, excludedPayload)
  const changed = catalogChanged || excludedChanged
  if (catalogChanged) await write(serialize(catalog))
  if (excludedChanged) await writeExcluded(serialize(excludedPayload))
  log(
    `${catalog.counts.listed} listed (${catalog.counts.warned} with warnings), ` +
      `${catalog.counts.excluded} excluded. ${changed ? 'Catalog updated.' : 'No change.'}`,
  )
  await setOutput(changed)
  return { changed, catalog, excluded }
}

const invokedDirectly = argv[1] && import.meta.url === new URL(`file://${argv[1]}`).href

if (invokedDirectly) {
  main().catch((error) => {
    console.error(describeFailure(error))
    exit(1)
  })
}

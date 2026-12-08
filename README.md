# mesher-connectors

[mesher.sh](https://mesher.sh) connectors for AI model APIs. Each one is a
Rust `wasm32-wasip2` component built on
[mesher-sdk](https://crates.io/crates/mesher-sdk), and the `mesher` host
serves it as an MCP server and as a CLI app. Your API key stays with the host,
which adds it to each request after the request leaves the component.

### AI models (`connectors/ai/ai/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`anthropic`](connectors/ai/ai/anthropic) | `x-api-key` | `createMessage` (text, or JSON matching a schema; effort and adaptive thinking), `countTokens`, `listModels` |
| [`google-vertex`](connectors/ai/ai/google-vertex) | Google sign-in (OAuth 2.0) | `generateContent`, `countTokens` (Gemini or Claude, token lists), `embed`, `generateImage` (Gemini or Imagen), `editImage`, `upscaleImage`, `speak` (Gemini TTS), `generateVideo` + `getVideo` (Veo), `chatCompletions` (partner and open models), `createClaudeMessage`, `models`, `batches`, `caches`, `tunings` |
| [`google-vertex-key`](connectors/ai/ai/google-vertex-key) | `x-goog-api-key` | `generateContent` (Gemini on Vertex AI: text, or JSON matching a schema; files by `gs://` URI or base64, Google Search grounding, code execution, function calling, thinking), `countTokens`, `generateImage` (Gemini image models) |
| [`openai`](connectors/ai/ai/openai) | `Authorization: Bearer` | `createResponse` (Responses API: text, or JSON matching a schema; reasoning effort), `createEmbeddings`, `moderate`, `listModels` |
| [`typesafe-jev`](connectors/ai/ai/typesafe-jev) | `Authorization: Bearer` | `check` (yes/no probability), `classify` (pick one option), `score` (grade on a rubric), `ask` (several typed questions in one call), `listModels` |

The `aimodels` bundle in [mesher-manifest.json](mesher-manifest.json)
installs the four API-key connectors at once (all but `google-vertex`, which
signs in with Google).

### Remote MCP servers (`remote-connectors/productivity/cloud-storage/`)

Hosted MCP servers that the catalog lists next to the components. Nothing is
built or downloaded: adding one points the host at its URL, and the host
signs in with the server's own OAuth.

| Server | URL | What it does |
| --- | --- | --- |
| [`permahost`](remote-connectors/productivity/cloud-storage/permahost/remote-connector.json) | `https://mcp.permahost.io/mcp` | Permanent file hosting: publish sites, reports, images and files at public URLs that stay up |
| [`tmphost`](remote-connectors/productivity/cloud-storage/tmphost/remote-connector.json) | `https://mcp.tmphost.io/mcp` | Ephemeral file hosting: publish HTML, images and files to a temporary URL that expires on its own |

Every tool comes with:

- an input example;
- an `outputSchema` with an example, so a workflow can chain on the answer;
- MCP annotations.

Every connector comes with:

- a skill of worked requests and responses, served over MCP at
  `skill://<connector>/<skill>/SKILL.md`, or with
  `mesher skills export <connector> <dir>`;
- instructions that point the agent to that skill.

API errors come back as tool errors that quote the provider, for example
`Anthropic answered 401: invalid x-api-key`.

## Install

A remote server: from Discover › **Remote MCP** in the mesher web UI, or
`mesher install https://mcp.tmphost.io/mcp`. It needs a mesher whose catalog
reads category indexes and per-connector releases (group and category in
every manifest, mesher-sdk 0.2); an older one cannot read this repository's
index at all.

A component: from Discover in the mesher web UI (search for the connector or the
`aimodels` bundle), or with the CLI from the asset of its own release (tag
`<name>-v<version>`, see [Release](#release)):

```sh
gh release list -R agentrq/mesher-connectors | grep anthropic-v   # its releases
gh release download anthropic-v0.2.0 -R agentrq/mesher-connectors -p anthropic.wasm
mesher install ./anthropic.wasm
mesher anthropic tools auth          # paste the API key
mesher anthropic tools createMessage -b '{"prompt":"Say hi"}'
```

Inputs that every connector takes:

- `default_model`: the model used when a call names none. If it is empty,
  `anthropic` picks the newest Sonnet, `openai` picks the newest `gpt-N`, and
  `typesafe-jev` uses `jev-latest`.
- `base_url`: for a proxy or gateway. It must also be allowed in the
  manifest's `permissions.http.allow`.

`openai` also takes `organization` and `project`.

OpenAI is API-key only for now. "Sign in with ChatGPT" registers a client for
each user and works only on its own local callback, so manifest OAuth can't
use it.

## Layout

```
mesher-manifest.json                  the repository index: links the category indexes, declares the bundles
connectors/
  ai/ai/                              group ai, category ai
    mesher-manifest.json              the category index
    anthropic/                        one connector: Cargo.toml, manifest.json, icon.svg, skills/, src/
    google-vertex/
    google-vertex-key/
    openai/
    typesafe-jev/
remote-connectors/
  productivity/cloud-storage/         group productivity, category cloud-storage
    mesher-manifest.json              the category index
    permahost/remote-connector.json   one remote MCP server
    tmphost/remote-connector.json
crates/kit/                           what every connector shares: transport and settings traits (with fakes), error bodies, queries
crates/vertex/                        what the Vertex AI connectors share
scripts/                              ci.sh (every CI job), check-coverage.mjs, affected.mjs, release-plan.mjs,
                                      release-assets.sh, build-catalog.mjs, catalog-rules.mjs
test/                                 the repository rules below, and the scripts' tests
catalog.json                          the public connector catalog (generated, see Catalog)
catalog-excluded.json                 the repositories the catalog left out, and why
```

The rules, which `test/repository.test.mjs` checks:

- A connector lives in `connectors/<group>/<category>/<name>/` and a remote
  MCP server in `remote-connectors/<group>/<category>/<name>/`. The group
  and category are the ones in its manifest (or `remote-connector.json`),
  from mesher's fixed table, and `<name>` is its name.
- Each category has one index, `mesher-manifest.json`, that lists everything
  filed there, connectors and remote servers alike, in path order. It lives in
  the category's `connectors/` folder, or in its `remote-connectors/` folder
  when the category has only remote servers (as `productivity/cloud-storage`
  does today).
- The root `mesher-manifest.json` lists nothing itself: it links each
  category index and declares the bundles.

## Develop

The toolchain is in rust-toolchain.toml (Rust 1.100 with the wasm32-wasip2
target). `scripts/ci.sh` runs what CI runs:

```sh
scripts/ci.sh                 # fmt, clippy (host + wasm), test, coverage, build, node
scripts/ci.sh test coverage   # some jobs
scripts/ci.sh licenses        # cargo deny check licenses
```

Coverage needs `cargo install --locked cargo-llvm-cov`. The gate requires
100% lines, functions and regions. Read [AGENTS.md](AGENTS.md) before adding a
connector or a tool.

clippy, test, coverage and build check the whole workspace, or the packages
in `CI_PACKAGES`. On a pull request CI checks only what the branch touched,
as `scripts/affected.mjs` works it out: a connector's files check that
connector; `crates/`, a workspace file (Cargo.toml, Cargo.lock,
rust-toolchain.toml, clippy.toml, deny.toml) or a CI file checks everything;
docs alone check no package. The same locally:

```sh
node scripts/affected.mjs --base origin/main      # -p openai, --workspace or nothing
CI_PACKAGES="-p openai" scripts/ci.sh clippy test coverage
```

Pushes to `main`, a nightly run and a manual run check the whole workspace.
fmt and the repository tests (`scripts/ci.sh node`) always cover everything.

## Release

Each connector is released on its own: a GitHub release tagged
`<name>-v<version>` (the version in its manifest.json), such as
`openai-v0.2.0`, whose one asset is `<name>.wasm`. mesher installs a
connector from the release of its newest such tag that is not a pre-release,
so one connector releases without the others, and none of them is the
repository's "latest" release.

A push to `main` releases the connectors it changed: a connector's own files
make it a candidate, and so do `crates/` and the workspace files for every
connector (`scripts/release-plan.mjs`, using `scripts/affected.mjs`). A
connector whose tag already exists is skipped, so bump its version (in
manifest.json and Cargo.toml) to release a change. The Release workflow can
also be run by hand for one connector by name, or `all`. Discover lists the
repository through its `mesher-connector` topic.

```sh
node scripts/release-plan.mjs --base origin/main   # what a merge would release
node scripts/release-plan.mjs --all                # every connector not yet released
```

## Catalog

[catalog.json](catalog.json) is the public connector catalog: every public
GitHub repository with the `mesher-connector` or `mesher-remote-connector`
topic (or the former `meshersh-connector` and `meshersh-remote-connector`)
that passes the listing rules, ranked. mesher's public discovery reads it from

```
https://raw.githubusercontent.com/agentrq/mesher-connectors/main/catalog.json
```

unless `MESHER_PUBLIC_CATALOG_URL` points elsewhere. mesher reads nine of
GitHub's fields per row of `repositories` (`full_name`, `description`,
`stargazers_count`, `html_url`, `owner.avatar_url`, `license.spdx_id`,
`pushed_at`, `topics`, `private`). Everything else on a row (rank, score,
warnings, the connectors, remote servers, bundles and release it publishes) is
extra keys that mesher ignores, with one exception: on a row with
`connectors`, mesher offers only the remote servers whose `url` is in the
row's `remotes` (none without it), so a server listed once stays listed once. The repositories found but not listed are in
[catalog-excluded.json](catalog-excluded.json), each with the reason.

The [Update catalog](.github/workflows/update-catalog.yml) workflow rebuilds
both files every day at 00:00 UTC, and whenever the builder changes on `main`.
It commits them only when something besides the timestamp changed. Build them
locally with `npm run build:catalog` (set `GITHUB_TOKEN` for the higher rate
limit).

A repository is listed when:

- a wasm repository (`mesher-connector`) is licensed MIT or Apache-2.0, and
  has a valid `mesher-manifest.json` at its root (none: not listed). The
  index files everything under a group and one of its categories, from
  mesher's fixed table: a root names a `group` and `category` and lists
  `connectors` and `remotes`, or links one category index per category under
  `categories` and lists nothing itself; `bundles` go at the root only. Each
  list is in alphanumeric path order; up to 1000 connectors and 1000 remote
  servers over all categories, 20 bundles of 1 to 100 connectors;
- each listed manifest has a `group` and `category` matching its index, plus
  `icons` and `instructions`; each remote file (`url` over https, `group`,
  `category`, optional `name`, `title`, `description`) is filed as its index
  says. One that is missing, invalid, filed elsewhere or reuses an earlier
  name is left out, with a warning, and the rest are listed;
- each connector has a component: the asset `<name>.wasm` of its newest
  `<name>-v<semver>` release that is not a pre-release, or else of the
  latest release (any `.wasm` for a repository's only connector). One
  without is left out; a repository left with nothing is not listed;
- a remote-only repository (`mesher-remote-connector`) has a valid root
  `remote-connector.json`. The licence rule doesn't apply to it;
- each remote MCP server is listed once: when several repositories point at
  the same server URL, it stays on the one with the most stars (on a tie,
  the one ranked higher). A remote-only repository whose server another
  repository keeps is not listed; an index just leaves that server out, with
  a warning, and keeps the rest.

Problems that don't keep a repository out, such as unknown keys, a missing
description or a connector left out, are listed in its row's `warnings`.
Each connector on a row carries its `release` (tag and asset).

## License

Apache-2.0

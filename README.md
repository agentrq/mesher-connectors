# mesher-connectors

[mesher.sh](https://mesher.sh) connectors for AI model APIs. Each one is a
Rust `wasm32-wasip2` component built on
[mesher-sdk](https://crates.io/crates/mesher-sdk), and the `mesher` host
serves it as an MCP server and as a CLI app. Your API key stays with the host,
which adds it to each request after the request leaves the component.

### AI models (`connectors/ai/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`anthropic`](connectors/ai/anthropic) | `x-api-key` | `createMessage` (text, or JSON matching a schema; effort and adaptive thinking), `countTokens`, `listModels` |
| [`google-vertex`](connectors/ai/google-vertex) | Google sign-in (OAuth 2.0) | `generateContent`, `countTokens` (Gemini or Claude, token lists), `embed`, `generateImage` (Gemini or Imagen), `editImage`, `upscaleImage`, `speak` (Gemini TTS), `generateVideo` + `getVideo` (Veo), `chatCompletions` (partner and open models), `createClaudeMessage`, `models`, `batches`, `caches`, `tunings` |
| [`google-vertex-key`](connectors/ai/google-vertex-key) | `x-goog-api-key` | `generateContent` (Gemini on Vertex AI: text, or JSON matching a schema; files by `gs://` URI or base64, Google Search grounding, code execution, function calling, thinking), `countTokens`, `generateImage` (Gemini image models) |
| [`openai`](connectors/ai/openai) | `Authorization: Bearer` | `createResponse` (Responses API: text, or JSON matching a schema; reasoning effort), `createEmbeddings`, `moderate`, `listModels` |
| [`typesafe-jev`](connectors/ai/typesafe-jev) | `Authorization: Bearer` | `check` (yes/no probability), `classify` (pick one option), `score` (grade on a rubric), `ask` (several typed questions in one call), `listModels` |

The `aimodels` bundle in [mesher-manifest.json](mesher-manifest.json)
installs all four at once.

### Remote MCP servers (`remote-connectors/`)

Hosted MCP servers that the catalog lists next to the components. Nothing is
built or downloaded: adding one points the host at its URL, and the host
signs in with the server's own OAuth.

| Server | URL | What it does |
| --- | --- | --- |
| [`permahost`](remote-connectors/file-hosting/permahost/remote-connector.json) | `https://mcp.permahost.io/mcp` | Permanent file hosting: publish sites, reports, images and files at public URLs that stay up |
| [`tmphost`](remote-connectors/file-hosting/tmphost/remote-connector.json) | `https://mcp.tmphost.io/mcp` | Ephemeral file hosting: publish HTML, images and files to a temporary URL that expires on its own |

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
reads `remotes` in `mesher-manifest.json` (agentrq/mesher#59); an older
one cannot read this repository's index at all.

A component: from Discover in the mesher web UI (search for the connector or the
`aimodels` bundle), or with the CLI from a downloaded release asset:

```sh
gh release download -R agentrq/mesher-connectors -p anthropic.wasm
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
connectors/<category>/<name>/
                     one connector: Cargo.toml, manifest.json, icon.svg,
                     skills/, src/. Categories are lowercase, such as ai/
remote-connectors/<category>/<name>/remote-connector.json
                     one remote MCP server: its url, name, title and
                     description, as mesher's catalog reads it
crates/kit/          what every connector shares: the transport and settings
                     traits (with fakes for tests), error-body reading,
                     query building
crates/vertex/       what the Vertex AI connectors share: the conversation
                     and files, generateContent and countTokens, Gemini
                     answer reading and Gemini images
scripts/             ci.sh (every CI job), check-coverage.mjs (the 100% gate),
                     affected.mjs (the packages a change touches),
                     release-assets.sh, build-catalog.mjs (builds
                     catalog.json) and catalog-rules.mjs (the listing rules
                     it checks each repository's documents against)
test/                repository rules: mesher-manifest.json vs connectors/
                     and remote-connectors/,
                     manifests vs Cargo.toml, no connector depending on
                     another, copyright notices; the scripts' tests
catalog.json         the public connector catalog (generated daily, see Catalog)
catalog-excluded.json
                     the repositories it found and left out, with the reasons
```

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

Each push to `main` that changes code builds every connector and publishes
one release, tagged `v<date>-<commit>`, with `<name>.wasm` for each connector.
A `v*` tag pushed by hand releases too. Discover lists the repository through
its `mesher-connector` topic.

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
extra keys that mesher ignores. The repositories found but not listed are in
[catalog-excluded.json](catalog-excluded.json), each with the reason.

The [Update catalog](.github/workflows/update-catalog.yml) workflow rebuilds
both files every day at 00:00 UTC, and whenever the builder changes on `main`.
It commits them only when something besides the timestamp changed. Build them
locally with `npm run build:catalog` (set `GITHUB_TOKEN` for the higher rate
limit).

A repository is listed when:

- a wasm repository (`mesher-connector`) is licensed MIT or Apache-2.0, and
  its latest release has a `.wasm` asset (one `<name>.wasm` per connector
  when it publishes several);
- its connectors are in a root `manifest.json`, or listed in a
  `mesher-manifest.json` index, in alphanumeric path order. Each manifest
  needs `icons` and `instructions`;
- the index may also list up to 100 remote MCP servers in `remotes`
  (`[{ "file": "<path>.json" }]`, also in alphanumeric order). Each file has
  the shape of a `remote-connector.json` (`url` over https, optional `name`,
  `title`, `description`). A remote file that is missing or invalid, or a
  remote `name` already taken in the repository, keeps the repository out;
- a remote-only repository (`mesher-remote-connector`) has a valid root
  `remote-connector.json`. The licence rule doesn't apply to it.

Problems that don't keep a repository out, such as unknown keys or a missing
description, are listed in its row's `warnings`.

## License

Apache-2.0

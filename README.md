# mesher-connectors

[mesher.sh](https://mesher.sh) connectors for AI model APIs. Each one is a
Rust `wasm32-wasip2` component built on
[mesher-sdk](https://github.com/agentrq/mesher-sdks), and the `mesher` host
serves it as an MCP server and as a CLI app. Your API key stays with the host,
which adds it to each request after the request leaves the component.

### AI models (`connectors/ai/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`anthropic`](connectors/ai/anthropic) | `x-api-key` | `createMessage` (text, or JSON matching a schema; effort and adaptive thinking), `countTokens`, `listModels` |
| [`openai`](connectors/ai/openai) | `Authorization: Bearer` | `createResponse` (Responses API: text, or JSON matching a schema; reasoning effort), `createEmbeddings`, `moderate`, `listModels` |
| [`typesafe-jev`](connectors/ai/typesafe-jev) | `Authorization: Bearer` | `check` (yes/no probability), `classify` (pick one option), `score` (grade on a rubric), `ask` (several typed questions in one call), `listModels` |

The `aimodels` bundle in [mesher-manifest.json](mesher-manifest.json)
installs all three at once.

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

From Discover in the mesher web UI (search for the connector or the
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
crates/kit/          what every connector shares: the transport and settings
                     traits (with fakes for tests), error-body reading,
                     query building
scripts/             ci.sh (every CI job), check-coverage.mjs (the 100% gate),
                     affected.mjs (the packages a change touches),
                     release-assets.sh
test/                repository rules: mesher-manifest.json vs connectors/,
                     manifests vs Cargo.toml, no connector depending on
                     another, copyright notices; the scripts' tests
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

## License

Apache-2.0

<!-- probe -->

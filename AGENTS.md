# AGENTS.md

Conventions for working in this repository (mesher-connectors). Keep it short
and durable: add an entry only when a future session needs to know it.

## Tool design (critical)
- Design tools for the agent, not as a 1:1 copy of the API: each tool should
  finish a task in one call. If two API calls give the agent a better answer,
  make them inside one tool. For example, `createMessage` lists the models to
  pick one when the call names none.
- Prefer fewer, task-shaped tools. Add a low-level tool only when agents
  genuinely need that primitive.
- Every tool in manifest.json has:
  - a `title`, and a short `description` (one sentence);
  - an `inputSchema` with `examples` at its root (the host's help renders
    them), plus per-field `examples` where a field is not obvious;
  - an `outputSchema` with `examples`, matching exactly what the tool returns
    as structured content, so a workflow can chain on it;
  - all four `annotations`: readOnlyHint, destructiveHint, idempotentHint and
    openWorldHint. A call that generates something is not idempotent.
- Every connector has at least one skill under `skills/<skill>/SKILL.md`.
  The skill has frontmatter `name` and a quoted `description` that says when
  to use it, a "you want → tool" table, guidance, and a worked request and
  response for every tool. The manifest has `"skills": true`. Its
  `instructions` name the skill's URI, `skill://<connector>/<skill>/SKILL.md`,
  and say how to read it (MCP skills/get or resources/read; CLI
  `mesher skills export <connector>`).
- Tool errors quote the provider (`<Provider> answered <status>: <message>`,
  from `kit::fetch`). Input the API would refuse is refused before anything
  is sent, as `ConnectorError::InvalidInput`.

## Verify against the provider's docs (critical)
- Never build against API behavior you assumed. Before writing code, check
  every endpoint, field, header, version and error shape against the
  provider's official docs. When docs and reality differ, the real API wins:
  test with a dummy key through the real host (below), which shows the error
  body the API really sends.

## Rust
- Read https://github.com/leonardomso/rust-skills/blob/master/SKILL.md before
  writing or refactoring Rust.
- One workspace with shared lints (Cargo.toml): clippy all = deny,
  pedantic = warn, and CI passes `-D warnings`. `unsafe_code` is deny, not
  forbid, because the SDK's export macros allow it on the bindings they
  generate. Suppress a lint with `#[expect(lint, reason = "…")]`, never
  `allow`.
- Name tools with an enum that implements `FromStr` (no string matching
  outside it). Parse inputs into structs with
  `#[serde(deny_unknown_fields)]`, named in camelCase as in the manifest.
  `#[serde(flatten)]` does not work together with `deny_unknown_fields` on
  deserialize, so write the fields out (flatten is fine on output structs).
- Tools take a `&mut impl Transport` and an `&impl Settings` from
  `mesher-connectors-kit`. Tests use `FakeTransport` and `FakeSettings`
  (feature `test-util`), so no test touches the network.
- No `unwrap` in library code. `expect` only for a documented invariant,
  such as `Api::post` encoding a derived `Serialize` body (with a `# Panics`
  doc saying why it cannot).
- serde_json has `preserve_order`: options, questions and keys reach the API
  in the order the agent wrote them.

## Coverage (mandatory)
- 100% lines, functions and regions for the kit and every connector
  (`scripts/ci.sh coverage`). A region that truly cannot be covered gets a
  `// coverage: exclude — <reason>` note. The reason is required, and the
  gate rejects a note that has gone stale. Prefer a test over a note.
- The file totals count, for each generic function, only its best-covered
  instantiation, not the union of all of them. So a check inside a generic
  function counts as covered only if one instantiation runs every branch.
  Move such checks into a non-generic function (as `typesafe-jev`'s
  `validate`), or test every instantiation.

## Repository
- Every connector is filed under one group and one of its categories, from
  the SDK's fixed table (`mesher_manifest::taxonomy::GROUPS`, also
  `GROUPS` in `scripts/catalog-rules.mjs`): its manifest has `"group"` and
  `"category"` right after `"name"`, and it lives in
  `connectors/<group>/<category>/<name>/`. Pick the category of its kind;
  the table is fixed, so never invent one. Nothing else lives under
  `connectors/` but each category's `mesher-manifest.json`.
- A remote MCP server lives in `remote-connectors/<group>/<category>/<name>/`
  as a single `remote-connector.json` (`url` https, `group`, `category`,
  `name` = the folder, `title`, `description`, `icons`, and optional
  `oauth` or `apiKey`, never both; no other key) and its `icon.png`, nothing else. `icons` points
  at that file by its raw URL on main
  (`https://raw.githubusercontent.com/agentrq/mesher-connectors/main/remote-connectors/<group>/<category>/<name>/icon.png`),
  as a connector's manifest points at its icon: the product's own logo,
  48x48 (the size mesher stores icons at), metadata stripped (`convert
  in.png -strip -resize 48x48 -define png:exclude-chunks=all icon.png`).
  Most servers declare no icon of their own. Its name must not be a connector's. Probe the URL first (it
  should answer MCP, or 401 with OAuth metadata, or list openly and serve
  RFC 9728 metadata at `/.well-known/oauth-protected-resource<path>`). Give
  it `oauth` (`scopes`, `extraAuthParams`, `clientSecretRequired`) when its
  authorization server registers no clients (Google) or its metadata lists
  far more scopes than its tools need. A server that takes an API key, with
  no OAuth or beside it (`oauth` + `apiKey`: the user picks one way, OAuth
  first; mesher#104 and later), gets `apiKey` (README, "Servers that take
  an API key"): `header` (required; 1 to 64 RFC 9110 token
  characters; not a header mesher sets, such as `Host`, `Content-Type`,
  `Cookie`, `Accept` or `Mcp-Session-Id`, in any case), `prefix` (optional;
  1 to 32 printable ASCII, no leading space, must not end with a letter or
  digit: `"Bearer "`), `label` (required, 1 to 64), `help` (optional, 1 to
  512; neither with control characters), `docsUrl` (required, https, at most
  2048 printable ASCII, no spaces), `second` (optional;
  only `header`, `prefix`, `label`, `help`, same rules, its header unlike
  the first in any case), `check` (optional; `{tool, arguments?}`: a tool
  that only reads, 1 to 128 letters, digits, `_`, `-` or `.`, arguments an
  object of at most 4096 bytes as JSON; for a server that lists its tools
  for any key). `catalog-rules.mjs` `remoteApiKey` takes `check` only in
  files in agentrq/mesher-connectors itself: mesher reads each listed file
  live, not a copy in `catalog.json`, so the catalog cannot drop a `check`;
  a file in any other repository with one is left out of the catalog.
  This keeps third-party files out only at build time: a file changed after
  the build is read as it is now, until mesher itself drops `check` from
  other repositories. Review a `check` here like code:
  the tool must read, never write. A mesher host older than
  agentrq/mesher#84 refuses a file with `check`.
  A server whose OAuth mesher can use needs no key. A mesher host older
  than the one that reads `apiKey` (agentrq/mesher#80) refuses such a file
  and leaves just that server out of its list. A bundle may name remote servers too.
- The root `mesher-manifest.json` lists nothing itself: it links one category
  index per category under `categories` (`{ group, category, index }`, in
  index path order) and declares the `bundles`. A category's index is
  `connectors/<group>/<category>/mesher-manifest.json`, or
  `remote-connectors/<group>/<category>/mesher-manifest.json` when the
  category has no connector; it names its group and category and lists
  every connector (`connectors`) and remote server (`remotes`) filed there,
  in code-point path order (`google-vertex-key/` before `google-vertex/`).
  Add a new category's index and link together.
- A connector's directory, crate name and manifest `name` are the same, and
  the crate version equals the manifest version. `test/repository.test.mjs`
  checks these rules, the indexes against the folders, and the copyright
  notice.
- Each connector is released on its own: tag `<name>-v<version>`, asset
  `<name>.wasm` (`.github/workflows/release.yml`, `scripts/release-plan.mjs`).
  A push to main releases the connectors it changed whose tag does not exist
  yet, so bump the version (manifest and Cargo.toml) to release a change.
  A shared crate's change releases nothing until the connectors' versions
  are bumped.
- Every source file starts with the notice: `Copyright 2026 Contextual, Inc.
  https://mesher.sh`, `This notice may not be modified or removed.` and
  `SPDX-License-Identifier: Apache-2.0`.
- A connector depends on the kit and on outside crates, never on another
  connector (the repository test checks it): CI checks a connector's change
  on that connector alone (`scripts/affected.mjs`). Code two connectors share
  goes into `crates/`, whose change checks every connector.
- CI jobs run `scripts/ci.sh <job>`, for the packages in `CI_PACKAGES`
  (unset or empty: the whole workspace). `node scripts/affected.mjs --base
  origin/main` prints a branch's packages; when it prints nothing, no Rust
  check is needed. Keep the job names `fmt`, `check`, `coverage` and `node`:
  branch rules and auto-merge wait for them.
- `hooks-catalog.json` is generated by `scripts/build-hooks-catalog.mjs` in the same
  run; `scripts/hook-rules.mjs` mirrors mesher's `crates/domain/src/hook/manifest.rs`
  and agentrq/mesher-hooks' `crates/hook-file`. Never edit it by hand.
- `catalog.json` and `catalog-excluded.json` are generated by
  `scripts/build-catalog.mjs` (the daily Update catalog workflow, or
  `npm run build:catalog`). Never edit them by hand. The rules in
  `scripts/catalog-rules.mjs` and the builder mirror mesher's
  `crates/domain/src/catalog/` (index.rs, remote_file.rs), the SDK's
  manifest rules (`classification`) and icon check (`icon.rs`, mirrored in
  `scripts/icon-rules.mjs`), the per-connector release lookup in
  `crates/infrastructure/src/github_catalog.rs` (`own_release`) and the row
  shape `PublicList` reads. When those change, change these with them.
- Connectors build against the real `mesher-sdk` from agentrq/mesher-sdks,
  pinned by Cargo.lock. Never vendor or stub the SDK.
- Try a build in the real host before opening a PR:
  `cargo build --release --target wasm32-wasip2 -p <name>`, then
  `scripts/release-assets.sh <name>`, then `MESHER_DATA_DIR=<tmp> mesher install
  dist/<name>.wasm`, `mesher <name> tools <tool> help` and a call with a
  dummy key (`echo x | mesher <name> tools auth login`). Delete the data dir
  afterwards.

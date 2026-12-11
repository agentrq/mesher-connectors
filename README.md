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
| [`openai-decisions`](connectors/ai/ai/openai-decisions) | `Authorization: Bearer` | OpenAI's Decisions API: `check` (probability a statement is true), `classify` (pick one choice), `score` (rate on ordered levels), `ask` (up to 400 typed questions in one call); text, conversations, JSON and images as input |
| [`typesafe-jev`](connectors/ai/ai/typesafe-jev) | `Authorization: Bearer` | `check` (yes/no probability), `classify` (pick one option), `score` (grade on a rubric), `ask` (several typed questions in one call), `listModels` |

The `aimodels` bundle in [mesher-manifest.json](mesher-manifest.json)
installs four API-key connectors at once: `anthropic`, `google-vertex-key`,
`openai` and `typesafe-jev` (not `google-vertex`, which signs in with Google,
nor `openai-decisions`).

### Remote MCP servers (`remote-connectors/`)

Hosted MCP servers that the catalog lists next to the components. Nothing is
built or downloaded: adding one points the host at its URL, and the host
signs in with the server's own OAuth (or sends an API key, for a server
whose file has an `apiKey`: see below).

| Server | Filed under | URL | What it does |
| --- | --- | --- | --- |
| [`stripe`](remote-connectors/finance/payments/stripe/remote-connector.json) | finance/payments | `https://mcp.stripe.com` | Stripe API (payments, invoices, subscriptions, disputes), analytics, docs search |
| [`google-calendar`](remote-connectors/productivity/calendar/google-calendar/remote-connector.json) | productivity/calendar | `https://calendarmcp.googleapis.com/mcp/v1self` | Calendars, events, free/busy |
| [`google-drive`](remote-connectors/productivity/cloud-storage/google-drive/remote-connector.json) | productivity/cloud-storage | `https://drivemcp.googleapis.com/mcp/v1self` | Search, read, create and organise Drive files |
| [`google-chat`](remote-connectors/productivity/communication/google-chat/remote-connector.json) | productivity/communication | `https://chatmcp.googleapis.com/mcp/v1self` | Chat spaces, members and messages |
| [`google-people`](remote-connectors/productivity/communication/google-people/remote-connector.json) | productivity/communication | `https://people.googleapis.com/mcp/v1` | Profile, contacts and directory (Developer Preview) |
| [`google-docs`](remote-connectors/productivity/documents/google-docs/remote-connector.json) | productivity/documents | `https://docsmcp.googleapis.com/mcp/v1self` | Read and update Docs |
| [`google-sheets`](remote-connectors/productivity/documents/google-sheets/remote-connector.json) | productivity/documents | `https://sheetsmcp.googleapis.com/mcp/v1self` | Read and write Sheets |
| [`google-slides`](remote-connectors/productivity/documents/google-slides/remote-connector.json) | productivity/documents | `https://slidesmcp.googleapis.com/mcp/v1self` | Read and update Slides |
| [`gmail`](remote-connectors/productivity/email/gmail/remote-connector.json) | productivity/email | `https://gmailmcp.googleapis.com/mcp/v1self` | Threads, messages, drafts, labels, filters |
| [`atlassian`](remote-connectors/productivity/project-management/atlassian/remote-connector.json) | productivity/project-management | `https://mcp.atlassian.com/v2/mcp` | Jira, Confluence, Jira Service Management, Bitbucket and Loom (Rovo) |
| [`google-tasks`](remote-connectors/productivity/project-management/google-tasks/remote-connector.json) | productivity/project-management | `https://tasksmcp.googleapis.com/mcp/v1self` | Task lists and tasks |
| [`linear`](remote-connectors/productivity/project-management/linear/remote-connector.json) | productivity/project-management | `https://mcp.linear.app/mcp` | Issues, projects and comments |
| [`aiven`](remote-connectors/software/databases/aiven/remote-connector.json) | software/databases | `https://mcp.aiven.live/mcp` | Aiven services: PostgreSQL, Kafka and OpenSearch, metrics and logs |
| [`clickhouse`](remote-connectors/software/databases/clickhouse/remote-connector.json) | software/databases | `https://mcp.clickhouse.cloud/mcp` | ClickHouse Cloud, read-only: SQL, schemas, services, backups, ClickPipes |
| [`cockroachdb`](remote-connectors/software/databases/cockroachdb/remote-connector.json) | software/databases | `https://cockroachlabs.cloud/mcp` | CockroachDB Cloud clusters, schemas and SQL |
| [`neon`](remote-connectors/software/databases/neon/remote-connector.json) | software/databases | `https://mcp.neon.tech/mcp` | Neon Postgres projects, branches, SQL and schemas |
| [`planetscale`](remote-connectors/software/databases/planetscale/remote-connector.json) | software/databases | `https://mcp.pscale.dev/mcp/planetscale` | PlanetScale Vitess (MySQL) and Postgres: databases, branches, queries, Insights |
| [`prisma-postgres`](remote-connectors/software/databases/prisma-postgres/remote-connector.json) | software/databases | `https://mcp.prisma.io/mcp` | Prisma Postgres databases, SQL, backups and Prisma Compute |
| [`xata`](remote-connectors/software/databases/xata/remote-connector.json) | software/databases | `https://api.xata.tech/mcp` | Xata Postgres: API operations, SQL and schemas |
| [`betterstack`](remote-connectors/software/developer-tools/betterstack/remote-connector.json) | software/developer-tools | `https://mcp.betterstack.com` | Incidents, on-call, logs and telemetry |
| [`bugsnag`](remote-connectors/software/developer-tools/bugsnag/remote-connector.json) | software/developer-tools | `https://bugsnag.mcp.smartbear.com/mcp` | Errors, events, stack traces, performance traces and releases |
| [`buildkite`](remote-connectors/software/developer-tools/buildkite/remote-connector.json) | software/developer-tools | `https://mcp.buildkite.com/mcp` | Pipelines, builds, jobs, logs and Test Engine data |
| [`checkly`](remote-connectors/software/developer-tools/checkly/remote-connector.json) | software/developer-tools | `https://api.checklyhq.com/mcp` | Checks, results, test sessions, status pages and their incidents (API key) |
| [`circleci`](remote-connectors/software/developer-tools/circleci/remote-connector.json) | software/developer-tools | `https://mcp.circleci.com/v1/mcp` | Pipeline runs, workflows, jobs, logs, test results and artifacts |
| [`cloudflare`](remote-connectors/software/developer-tools/cloudflare/remote-connector.json) | software/developer-tools | `https://mcp.cloudflare.com/mcp` | The whole Cloudflare API and its developer docs (Code Mode) |
| [`datadog-eu`](remote-connectors/software/developer-tools/datadog-eu/remote-connector.json) | software/developer-tools | `https://mcp.datadoghq.eu/v1/mcp` | Datadog (EU): the EU1 site |
| [`datadog`](remote-connectors/software/developer-tools/datadog/remote-connector.json) | software/developer-tools | `https://mcp.datadoghq.com/v1/mcp` | Datadog (US1): metrics, logs, traces, monitors and dashboards (other sites in its description) |
| [`fly-io`](remote-connectors/software/developer-tools/fly-io/remote-connector.json) | software/developer-tools | `https://mcp.fly.io` | Machines, volumes, app secrets, Managed Postgres and Sprites |
| [`github`](remote-connectors/software/developer-tools/github/remote-connector.json) | software/developer-tools | `https://api.githubcopilot.com/mcp/` | Repositories, issues, pull requests, code search, users and teams |
| [`gitlab`](remote-connectors/software/developer-tools/gitlab/remote-connector.json) | software/developer-tools | `https://gitlab.com/api/v4/mcp` | Projects, issues, merge requests, work items, CI |
| [`grafana`](remote-connectors/software/developer-tools/grafana/remote-connector.json) | software/developer-tools | `https://mcp.grafana.com/mcp` | Metrics, logs, traces, alerts and incidents in a Grafana Cloud stack |
| [`hcp-terraform`](remote-connectors/software/developer-tools/hcp-terraform/remote-connector.json) | software/developer-tools | `https://mcp.terraform.io/mcp` | HCP Terraform workspaces, runs and variables, Terraform Registry (US organizations; API token) |
| [`heroku`](remote-connectors/software/developer-tools/heroku/remote-connector.json) | software/developer-tools | `https://mcp.heroku.com/mcp` | Work on the apps in your Heroku account |
| [`honeycomb-eu`](remote-connectors/software/developer-tools/honeycomb-eu/remote-connector.json) | software/developer-tools | `https://mcp.eu1.honeycomb.io/mcp` | Honeycomb (EU): the EU region |
| [`honeycomb`](remote-connectors/software/developer-tools/honeycomb/remote-connector.json) | software/developer-tools | `https://mcp.honeycomb.io/mcp` | Honeycomb (US): query and explore telemetry |
| [`incident-io`](remote-connectors/software/developer-tools/incident-io/remote-connector.json) | software/developer-tools | `https://mcp.incident.io/mcp` | Incidents, alerts and on-call |
| [`launchdarkly`](remote-connectors/software/developer-tools/launchdarkly/remote-connector.json) | software/developer-tools | `https://mcp.launchdarkly.com/mcp` | Feature flags, approvals, AgentControl configs, experiments, releases and observability |
| [`netlify`](remote-connectors/software/developer-tools/netlify/remote-connector.json) | software/developer-tools | `https://mcp.netlify.com/mcp` | Netlify expertise and the Netlify CLI: deploys and projects |
| [`newrelic-eu`](remote-connectors/software/developer-tools/newrelic-eu/remote-connector.json) | software/developer-tools | `https://mcp.eu.newrelic.com/mcp/` | New Relic (EU): the EU region |
| [`newrelic`](remote-connectors/software/developer-tools/newrelic/remote-connector.json) | software/developer-tools | `https://mcp.newrelic.com/mcp/` | New Relic (US): NRQL, alerts and deployments (JP in its description) |
| [`pagerduty-eu`](remote-connectors/software/developer-tools/pagerduty-eu/remote-connector.json) | software/developer-tools | `https://mcp.eu.pagerduty.com/mcp` | PagerDuty (EU): the EU service region |
| [`pagerduty`](remote-connectors/software/developer-tools/pagerduty/remote-connector.json) | software/developer-tools | `https://mcp.pagerduty.com/mcp` | PagerDuty (US): incidents, on-call, services, escalation policies, change events |
| [`railway`](remote-connectors/software/developer-tools/railway/remote-connector.json) | software/developer-tools | `https://mcp.railway.com` | Projects, services, deployments, databases, feature flags, observability and automations |
| [`render`](remote-connectors/software/developer-tools/render/remote-connector.json) | software/developer-tools | `https://mcp.render.com/mcp` | Services, deploys, logs, metrics, Postgres and Key Value (API key) |
| [`rootly`](remote-connectors/software/developer-tools/rootly/remote-connector.json) | software/developer-tools | `https://mcp.rootly.com/mcp` | Incidents, alerts, on-call, workflows, status pages |
| [`sentry`](remote-connectors/software/developer-tools/sentry/remote-connector.json) | software/developer-tools | `https://mcp.sentry.dev/mcp` | Errors, performance, issue triage, projects |
| [`sonarqube-cloud-us`](remote-connectors/software/developer-tools/sonarqube-cloud-us/remote-connector.json) | software/developer-tools | `https://api.sonarqube.us/mcp` | SonarQube Cloud (US): the US region (API key) |
| [`sonarqube-cloud`](remote-connectors/software/developer-tools/sonarqube-cloud/remote-connector.json) | software/developer-tools | `https://api.sonarcloud.io/mcp` | SonarQube Cloud (EU): projects, issues, quality gates, measures, security hotspots (API key; the AU region in its description) |
| [`supabase`](remote-connectors/software/developer-tools/supabase/remote-connector.json) | software/developer-tools | `https://mcp.supabase.com/mcp` | Tables, SQL, migrations, logs, Edge Functions, projects and branches |
| [`google-workspace-search`](remote-connectors/software/search/google-workspace-search/remote-connector.json) | software/search | `https://workspacemcp.googleapis.com/mcp/v1self` | Search across Gmail, Drive, Calendar and Chat (Developer Preview) |
| [`snyk-evo`](remote-connectors/software/security/snyk-evo/remote-connector.json) | software/security | `https://evo.snyk.io/mcp` | Evo by Snyk AI governance: read data, change policies |

The `gmail` and `google-*` servers are Google's own Workspace MCP servers
([list](https://docs.cloud.google.com/mcp/supported-products)), on their
`/mcp/v1self` endpoints: those leave out the tools that need form
elicitation (Gmail's send, reply and forward, for example), which mesher
does not answer. Google registers no OAuth clients on the fly, so each file's
`oauth` names the scopes from Google's setup guides, asks for offline access
and the client secret: create a Web application client in the Google Cloud
console (tick "Use this client for an AI-powered agent", add mesher's
callback as its redirect URI) in a project with each product's API and MCP
API enabled. The `googleworkspace` bundle installs all ten and asks for that
client once; each server then signs in on its own. Their `icons` are
Google's product logos (from `gstatic.com/images/branding/product`; the
Google "G" for Workspace search and the bundle), 48x48, in an `icon.png`
beside each file, because the servers declare none.

The `buildkite`, `datadog`, `datadog-eu`, `heroku`, `honeycomb`,
`honeycomb-eu`, `netlify`, `newrelic` and `newrelic-eu` servers are each
vendor's own hosted MCP server. They register mesher as an
OAuth client on the fly, so they need no `oauth` key: adding one asks you to
sign in with your account there. Datadog, Honeycomb and New Relic run one
server per region or site, and an account works only on its own. A person
in Simple mode cannot type a URL, so each EU server is an entry of its own,
with the same logo, and both entries name their region in the title:
"Datadog (US1)" and "Datadog (EU)", "Honeycomb (US)" and "Honeycomb (EU)",
"New Relic (US)" and "New Relic (EU)". The other sites (Datadog US3, US5,
AP1, AP2 and UK1, New Relic JP) are named in the descriptions, to add by URL
in Advanced mode. Their `icons` are the logos the hooks in
agentrq/mesher-hooks use (Netlify's from its own site, a white mark on a
dark tile that stays visible on dark backgrounds), 48x48.

The incident and on-call servers are each vendor's own hosted MCP server
([Better Stack](https://betterstack.com/docs/getting-started/integrations/mcp/),
[Grafana Cloud](https://grafana.com/docs/grafana-cloud/ai-tools/mcp-servers/cloud-mcp/),
[incident.io](https://docs.incident.io/ai/remote-mcp),
[PagerDuty](https://docs.pagerduty.com/ai-automation/advance/pagerduty-mcp-server),
[Rootly](https://docs.rootly.com/integrations/mcp-server)). All but PagerDuty
register mesher as a client on the fly; PagerDuty does not, so its file asks
for the client ID and secret of a Scoped OAuth app you register in PagerDuty
with mesher's redirect URL (`<your mesher URL>/oauth/callback`), in the
account's own service region: `pagerduty` ("PagerDuty (US)") and
`pagerduty-eu` ("PagerDuty (EU)") are entries of their own. Each
description names what must be set up first (incident.io: an admin enables
MCP and allows mesher's redirect domain; Grafana Cloud: the MCP server
enabled on the stack, Grafana Assistant, the stack URL at sign-in) and the
other URLs (Rootly Code Mode and toolsets, Better Stack
read-only, Grafana per-stack). Their icons are the vendors' own logos, 48x48.

The `atlassian`, `circleci`, `gitlab`, `linear`, `sentry`, `snyk-evo` and
`supabase` servers are the vendors' own hosted MCP servers, and their
authorization servers register clients on the fly, so they need no setup in
mesher. GitHub

`stripe` servers are the vendors' own hosted MCP servers, and their authorization

The `atlassian`, `circleci`, `cloudflare`, `gitlab`, `linear`, `sentry` and `snyk-evo`

The `atlassian`, `bugsnag`, `circleci`, `gitlab`, `linear`, `sentry` and
`snyk-evo` servers are the vendors' own hosted MCP servers (`bugsnag` is
SmartBear's, for BugSnag), and their authorization servers register clients
on the fly, so they need no setup in mesher. GitHub

The `launchdarkly` server is LaunchDarkly's own hosted MCP server
([docs](https://launchdarkly.com/docs/home/getting-started/mcp-hosted)). Its authorization
server registers clients on the fly, so the file needs no `oauth` key; it acts with the
permissions of the member who signs in. It is not available on LaunchDarkly's EU instance or in
federal environments, which LaunchDarkly points to its local server instead. Its icon is the
LaunchDarkly mark from its documentation site, 48x48.

The `atlassian`, `circleci`, `gitlab`, `linear`, `sentry` and `snyk-evo`
servers are the vendors' own hosted MCP servers, and their authorization
servers register clients on the fly, so they need no setup in mesher. GitHub
registers no OAuth clients on the fly: `github`'s `oauth` asks for a client
and its secret (a GitHub OAuth App with `<your mesher address>/oauth/callback`
as its Authorization callback URL) and only the `repo` and `read:org` scopes
its default toolsets use, not the ten GitHub's metadata lists. `github`
also takes a key: a classic or fine-grained personal access token, sent as
`Authorization: Bearer <token>`, for those who would rather not make an
OAuth App (a wrong token is refused at `initialize`, so no key check).
Cloudflare's
server asks only for read access to your user and accounts (`user:read
account:read`, its sign-in challenge); its consent screen lets you pick a
broader access preset or edit the scopes. Their `icons` are
the products' own logos, 48x48, in an `icon.png` beside each file.

The `fly-io` server is Fly.io's own hosted MCP server
([setup](https://docs.fly.io/model-context-protocol/setup-agent),
[guide](https://mcp.fly.io/guide.md)), reached over Streamable HTTP at
`https://mcp.fly.io`. Its authorization server (`https://fly.io/mcp/oauth`)
registers mesher as a client on the fly, and Fly.io's consent screen chooses
the organizations, apps, products and operations the connection gets, so its
file has no `oauth`. Its icon is the Fly.io logo from Simple Icons, 48x48.

The `railway` server is Railway's own hosted MCP server
([MCP server](https://docs.railway.com/ai/mcp-server)), which OAuth clients
reach directly at `https://mcp.railway.com` over Streamable HTTP. Its
authorization server registers mesher as a client on the fly, and the
consent screen lets you pick the workspaces and projects it reaches. Its
access tokens last an hour, and Railway issues a refresh token only when the
sign-in asks for `offline_access` with `prompt=consent`
([Login & tokens](https://docs.railway.com/integrations/oauth/login-and-tokens)),
so its `oauth` asks for `workspace:member` (the scope the server names) and
`offline_access`, with `prompt=consent`. Its icon is the logo of the
`railway` hook in agentrq/mesher-hooks, 48x48.

The `aiven`, `clickhouse`, `cockroachdb`, `neon`, `planetscale`,
`prisma-postgres` and `xata` servers are the database vendors' own hosted MCP servers
([Aiven](https://aiven.io/docs/tools/mcp-server),
[ClickHouse Cloud](https://clickhouse.com/docs/products/cloud/features/ai-ml/remote-mcp),
[CockroachDB Cloud](https://www.cockroachlabs.com/docs/cockroachcloud/connect-to-the-cockroachdb-cloud-mcp-server),
[Neon](https://neon.com/docs/ai/neon-mcp-server),
[PlanetScale](https://planetscale.com/docs/mcp-server),
[Prisma](https://www.prisma.io/docs/ai/tools/mcp-server),
[Xata](https://xata.io/docs/platform/mcp)). Their authorization servers
register mesher as a client on the fly, and their consent screens pick what
the connection reaches (read-only or read and write, organizations,
databases or workspaces), so their files have no `oauth`; mesher asks for
the scopes each server names (none for Neon and PlanetScale). Each
description names what must be set up first (Aiven: an admin allows MCP
connections; ClickHouse Cloud: MCP turned on per service; CockroachDB Cloud: a cluster role, and maybe the callback URL
allowed under Governance › OAuth apps) and the URL options that narrow it
(Aiven `services_scope` and `read_only`, Neon `readonly` and `projectId`,
PlanetScale's insights-only server). MongoDB Atlas hosts one too
(`https://mcp.mongodb.com`), but its authorization server registers no
clients on the fly (Client ID Metadata Documents only) and takes no static
key, so mesher cannot sign in to it yet. Their icons are the vendors' own
marks, 48x48.

#### Servers that take an API key (`apiKey`)

Some hosted servers have no OAuth and take only an API key; others take a
key beside their OAuth sign-in. Their file says how to send it, in `apiKey`.
A server that takes a bearer token:

```json
"apiKey": {
  "header": "Authorization",
  "prefix": "Bearer ",
  "label": "Monitor API token",
  "help": "Account Settings › API Tokens. A read-only token is enough.",
  "docsUrl": "https://docs.monitor.example/api/tokens/"
}
```

A server that takes two keys, each in a header of its own, with no prefix:

```json
"apiKey": {
  "header": "X-Api-Key",
  "label": "Monitor API key",
  "help": "Organization Settings › API Keys. Any key of the organization works.",
  "docsUrl": "https://docs.monitor.example/account/api-keys/",
  "second": {
    "header": "X-App-Key",
    "label": "Monitor application key",
    "help": "Personal Settings › Application Keys. It acts with your permissions."
  }
}
```

- `header` (required): the header the key goes in. 1 to 64 letters, digits
  or ``!#$%&'*+-.^_`|~``. Not one mesher sets itself (any case): `Host`,
  `Content-Length`, `Content-Type`, `Transfer-Encoding`, `Connection`,
  `Upgrade`, `TE`, `Trailer`, `Cookie`, `Accept`, `Mcp-Session-Id`,
  `Mcp-Protocol-Version`, `Last-Event-ID`.
- `prefix` (optional): text sent before the key, as is. 1 to 32 printable
  ASCII characters. It may not start with a space, and may not end with a
  letter or digit: write `"Bearer "` or `"Token token="`, not `"Bearer"`.
- `label` (required): what the key is called, 1 to 64 characters on one
  line.
- `help` (optional): where in the product the key is made, and what it
  needs, 1 to 512 characters on one line.
- `label` and `help` may not hold line breaks, tabs or other control
  characters.
- `docsUrl` (required): the https: page that says where to get the key, at
  most 2048 printable ASCII characters with no spaces. A `#fragment` is fine.
- `second` (optional): a second key for servers that take two. It holds
  `header`, `prefix`, `label` and `help`, with the same rules. Its header
  must differ from the first one (ignoring case).
- `check` (optional, only in this repository's own files): a tool mesher
  calls with a new key when it is saved, for a server that lists its tools
  for any key and refuses a wrong one only at a tool call:

  ```json
  "check": { "tool": "list_monitors" }
  ```

  `tool` is its name on the server, 1 to 128 letters, digits, `_`, `-` or
  `.`; `arguments` (optional) an object of at most 4096 bytes as JSON. Name
  a tool that changes nothing in the account. mesher calls it only when the
  server lists it and doesn't mark it destructive; a result marked
  `isError`, or a 401 or 403, refuses the key. Since it chooses which tool
  is called with a user's key, the catalog takes `check` only in files
  reviewed in agentrq/mesher-connectors. mesher reads a listed server's file
  itself, not a copy in `catalog.json`, so the catalog cannot drop a
  `check`: a file in any other repository that has one is left out of the
  catalog, with the reason. A mesher host older than the one that reads it
  (agentrq/mesher#84) refuses a file that has one.
- No other key, in `apiKey` or in `second`.

A file may give `apiKey` beside `oauth`, for a server that takes either: the
user picks how to connect, the OAuth sign-in first, and each profile keeps
one credential. Give a key only where it helps: a server whose OAuth mesher
can use with no setup needs none. A mesher host older than the one that
reads `apiKey` (agentrq/mesher#80) refuses a file that has one, and one
older than the one that takes both (agentrq/mesher#104) refuses a file with
`apiKey` and `oauth`; either leaves just that server out of its list.

The `checkly`, `hcp-terraform`, `render`, `sonarqube-cloud` and
`sonarqube-cloud-us` servers take only a key. Each is
the vendor's own hosted server, and none registers mesher as an OAuth client:
Render and Checkly sign in only the AI clients they list (Checkly also
takes client ID metadata documents, which mesher does not send), SonarQube
Cloud only clients Sonar approves by client ID metadata document, and HCP
Terraform has no OAuth at all. Each sends the key as
`Authorization: Bearer <key>`, and each file's link opens the page where
the key is made, with the least access that works:

- Render ([MCP server](https://render.com/docs/mcp-server),
  [API keys](https://render.com/docs/api-keys)): a new key, scoped to
  one workspace, with only the permissions you grant (Read only is enough
  to look); a classic key, made before scoped keys, reaches every
  workspace you belong to with your role.
- HCP Terraform
  ([remote MCP server](https://developer.hashicorp.com/terraform/mcp-server/deploy/remote-mcp),
  [API tokens](https://developer.hashicorp.com/terraform/cloud-docs/users-teams-organizations/api-tokens)):
  a team token reaches only its team's workspaces, a user token acts as you
  in all your organizations, and an organization token can't start runs.
  The hosted server serves only organizations in the United States, not
  HCP Europe or Terraform Enterprise ones; for Terraform Enterprise,
  HashiCorp points to its self-hosted server.
- Checkly ([MCP setup](https://www.checklyhq.com/docs/ai/mcp-server/setup/),
  [API keys](https://www.checklyhq.com/docs/admin/creating-api-key/)): a
  service API key with the Read Only role (Read & Run to trigger checks), or
  on plans without service keys a user key, which acts with your role.
- SonarQube Cloud
  ([Cloud-hosted MCP server](https://docs.sonarsource.com/sonarqube-mcp-server/setup/sonarqube-cloud-hosted/),
  [personal access tokens](https://docs.sonarsource.com/sonarqube-cloud/managing-your-account/managing-tokens/)):
  a user token, which acts with your permissions; it belongs to one
  region, so the EU (`sonarcloud.io`) and US (`sonarqube.us`) servers are
  entries of their own, titled by region, and the Australian one
  (`https://api.sonarqube.au/mcp`) is named in their descriptions, to add
  by URL in Advanced mode. A wrong token is refused at `initialize` (403),
  so the files need no key check.

Render's server lists its tools for any key and refuses a wrong one only
when a tool is called, so its file names a key check: `list_workspaces`,
which lists the workspaces the key reaches and changes nothing in the
account (for a key that reaches one workspace it also selects it in that
MCP session; Render marks it neither read-only nor destructive, and mesher
calls any listed tool not marked destructive). Saving a mistyped Render
key then fails at once with Render's "unauthorized" instead of on the
first call (mesher#84 and later; an older mesher refuses the file and
leaves Render out). Their icons are
the vendors' own marks (Render's and HashiCorp's brand kits, Checkly's site
logo; SonarQube Cloud's, from Simple Icons, as its hook in
agentrq/mesher-hooks uses), 48x48.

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

A component needs a mesher whose catalog reads category indexes and
per-connector releases (group and category in every manifest, mesher-sdk
0.2); an older one cannot read this repository's index at all. Install it
from Discover in the mesher web UI (search for the connector or the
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
  `anthropic` picks the newest Sonnet, `openai` picks the newest `gpt-N`,
  `openai-decisions` uses `gpt-6-luna` and `typesafe-jev` uses `jev-latest`.
- `base_url`: for a proxy or gateway. It must also be allowed in the
  manifest's `permissions.http.allow`.

`openai` and `openai-decisions` also take `organization` and `project`.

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
    openai-decisions/
    typesafe-jev/
remote-connectors/
  productivity/cloud-storage/         group productivity, category cloud-storage
    mesher-manifest.json              the category index
    google-drive/                     one remote MCP server
      remote-connector.json           where it is, how to sign in
      icon.png                        its 48x48 icon, which remote-connector.json points at
  productivity/{calendar,communication,documents,email,project-management}/
  finance/payments/                   Stripe's hosted server, filed the same way
  software/developer-tools/           vendors' hosted servers (Datadog, Heroku, Netlify, ...), filed the same way
  software/search/                    Google's other Workspace servers, filed the same way
crates/kit/                           what every connector shares: transport and settings traits (with fakes), error bodies, queries
crates/vertex/                        what the Vertex AI connectors share
scripts/                              ci.sh (every CI job), check-coverage.mjs, affected.mjs, release-plan.mjs,
                                      release-assets.sh, build-catalog.mjs, catalog-rules.mjs,
                                      icon-rules.mjs, build-hooks-catalog.mjs, hook-rules.mjs
test/                                 the repository rules below, and the scripts' tests
catalog.json                          the public connector catalog (generated, see Catalog)
hooks-catalog.json                    the public hooks catalog (generated, see Hooks catalog)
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
  when the category has only remote servers (as every `productivity` one,
  `finance/payments` and `software/developer-tools` do today).
- The root `mesher-manifest.json` lists nothing itself: it links each
  category index and declares the bundles. A bundle names connectors and
  remote servers (by the `name` of their file) this repository lists.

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
  servers over all categories, 20 bundles of 1 to 100 connectors or named
  remote servers;
- each listed manifest has a `group` and `category` matching its index, plus
  `icons` (at least one a `data:` icon) and `instructions`; each remote file
  (`url` over https, `group`, `category`, `icons` (1 to 8, each an https: URL
  or a `data:image/` URI of at most 64 KiB), optional `name`, `title`,
  `description`, `oauth` with `scopes`, `extraAuthParams` and
  `clientSecretRequired`, and `apiKey` as described under "Remote MCP
  servers", either or both) is filed as its index says. Every `data:` icon must
  be a safe PNG or SVG, as the SDK checks it (`scripts/icon-rules.mjs`): at
  most 64 KiB; a PNG of 16 to 1024 pixels a side with correct CRCs and only
  drawing chunks; an SVG of plain XML shapes, with no scripts, event handlers,
  styles, images, DTD or links outside the icon. One that is missing, invalid, filed elsewhere or reuses an earlier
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
  repository keeps is not listed; an index just leaves that server out (of
  its bundles too), with a warning, and keeps the rest.

Problems that don't keep a repository out, such as unknown keys, a missing
description or a connector left out, are listed in its row's `warnings`.
Each connector on a row carries its `release` (tag and asset).

### Hooks catalog

[hooks-catalog.json](hooks-catalog.json) lists webhook hooks (WASI commands a
host runs for each delivery, such as agentrq/mesher-hooks): every public
repository with the `mesher-hook` topic, built by
[`scripts/build-hooks-catalog.mjs`](scripts/build-hooks-catalog.mjs) in the
same Update catalog run (`npm run build:hooks-catalog` locally). Its rows hold
GitHub's fields as above, then `rank`, `score`, `warnings` and `hooks`; the
repositories not listed are in its `excluded`, each with the reason. A hook is
listed when:

- its repository is licensed MIT or Apache-2.0, and has a
  `mesher-hooks.json` at its root listing each hook's `hook.json` in path
  order (`{ "manifestVersion": 1, "hooks": [{ "manifest": "hooks/<name>/hook.json" }] }`,
  up to 1000);
- its `hook.json` is what the hook prints for `manifest`, held to mesher's
  hook rules (`scripts/hook-rules.mjs`: name, version, at most 32 inputs with
  a required secret, 1 to 64 events, texts of at most 512 bytes), filed under
  a `group` and `category` from the table, with `icon` naming a `.svg` or
  `.png` file next to it that is a safe icon (the rules above) and fits the
  16 KiB `data:` URI a hook prints. An optional `setup`,
  `{ "vendor", "docs", "steps" }`, is the vendor's name (1 to 64 bytes), the
  https URL of its documentation (at most 512 bytes, no white space), and 1 to
  12 steps, each a `text` (1 to 512 bytes, not blank, markdown with bold and
  code only: no `<` or `[`) plus, optionally, a `copy` value (1 to 512 bytes),
  the vendor's `events` to tick (1 to 64 names of 1 to 512 bytes), the `input`
  the step yields (one the hook declares), or a `template` (1 to 4096 bytes)
  with its `language` (lowercase letters, such as `json`). In `copy` and
  `template` a host replaces exactly `{{url}}` and `{{input.<name>}}`, which
  must name a declared input that is not secret; any other `{{` is the
  vendor's own and copied as is. The row carries the setup as is; one that
  breaks a rule is left off with a warning, and the hook is still listed;
- the release `<name>-v<version>` of the version it names exists and carries
  `<name>.wasm` and `<name>.wasm.sha256`, which a host checks the module
  against. On install, mesher refuses a component whose own manifest is not
  its `hook.json` at that tag.

The row is read at that release's tag: the `hook.json` and icon a host
installs, not what the default branch holds since. A hook that fails is left
out with a warning on its row; a repository left with none is excluded. A
read that fails (a timeout, a 5xx, a rate limit) leaves nothing out: the hook,
or the row, stays as the last catalog had it, with a warning. Each listed hook
carries its `release`, and its `icon` as a raw URL at the tag. Two
repositories listing a hook of one name are both listed, each with
`nameConflicts`; a host installs one of them, and refuses the other while it
is installed.

## License

Apache-2.0

# Command-Line Interface

The `api_basement` CLI provides the operational and configuration parity surface
for the desktop app. It shares the same `cloud.config.json`, SQLite database,
JSON Schemas, App Packs, `.cloud-shell/` files, workspace snapshots, and
authentication secrets.

Build or run the CLI from the repository root:

```bash
cargo run --
cargo run -- --help
```

For a release binary:

```bash
./target/release/api_basement --help
```

The examples below use `cargo run --` for source builds.

## Global command groups

```text
validate
serve
pair
record
schema
app-pack
tunnel
ai
workspace
token
```

## Validate a configuration

```bash
cargo run -- validate --config ./cloud.config.json
```

Checks branding, schema paths, assets, and other configured workspace inputs.

## Start the daemon

```bash
cargo run -- serve --config ./cloud.config.json --bind 127.0.0.1:3000
```

This starts the HTTP API, compatibility routes, tunnel worker, and SDK route.

Default bind address:

```text
127.0.0.1:3000
```

## Generate a setup pairing token

```bash
cargo run -- pair --config ./cloud.config.json
```

The output is a `cloud-shell://pair?token=...` setup URL.

## Records

The CLI can inspect and change collection records directly in SQLite.

### List records

```bash
cargo run -- record list \
  --config ./cloud.config.json \
  --collection tasks
```

### Get one record

```bash
cargo run -- record get \
  --config ./cloud.config.json \
  --collection tasks \
  --id task-id
```

### Create a record

```bash
cargo run -- record create \
  --config ./cloud.config.json \
  --collection tasks \
  --json '{"title":"Check boiler","done":false}'
```

JSON can contain unknown fields when the collection schema allows
`additionalProperties: true`.

### Update a record

```bash
cargo run -- record update \
  --config ./cloud.config.json \
  --collection tasks \
  --id task-id \
  --json '{"done":true}'
```

Updates merge with existing JSON instead of replacing unknown fields.

### Delete a record

```bash
cargo run -- record delete \
  --config ./cloud.config.json \
  --collection tasks \
  --id task-id
```

## Schemas

### List configured schema paths

```bash
cargo run -- schema list --config ./cloud.config.json
```

### Create a schema

Create a default schema:

```bash
cargo run -- schema create \
  --config ./cloud.config.json \
  --name tasks
```

Create a schema from JSON:

```bash
cargo run -- schema create \
  --config ./cloud.config.json \
  --name tasks \
  --json '{"$schema":"https://json-schema.org/draft/2020-12/schema","title":"Tasks","type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"done":{"type":"boolean"}},"required":["title"],"additionalProperties":true}'
```

The CLI writes `schemas/tasks.schema.json` and adds it to `schema_paths`.

### Delete a schema

```bash
cargo run -- schema delete \
  --config ./cloud.config.json \
  --schema schemas/tasks.schema.json
```

This removes the live schema file and its `schema_paths` entry.

## App Packs

### List available App Packs

```bash
cargo run -- app-pack list
```

App Packs are discovered from JSON files in:

```text
app_packs/
```

### Install an App Pack

```bash
cargo run -- app-pack install \
  --config ./cloud.config.json \
  --pack music
```

Installing a pack:

- Creates missing collection schemas in `schemas/`
- Adds collection paths to `schema_paths`
- Adds the pack ID to `app_packs`
- Adds its compatibility routes to `compatibility_routes`

Existing schema files are not overwritten.

Example App Pack JSON:

```json
{
  "id": "music",
  "name": "Local Listener Music",
  "description": "Tracks and playlists",
  "collections": [
    {
      "name": "tracks",
      "schema": {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Tracks",
        "type": "object",
        "properties": {
          "id": { "type": "string" },
          "name": { "type": "string" }
        },
        "required": ["name"],
        "additionalProperties": true,
        "x-file-upload": true
      }
    }
  ],
  "compatibility_routes": [
    {
      "alias": "tracks",
      "collection": "tracks"
    }
  ]
}
```

## Tunneling

### Inspect tunnel settings

```bash
cargo run -- tunnel status --config ./cloud.config.json
```

### Select LAN mode

```bash
cargo run -- tunnel set \
  --config ./cloud.config.json \
  --preset lan
```

LAN mode shows the detected LAN IPv4 address and local daemon port.

### Select Tailscale mode

```bash
cargo run -- tunnel set \
  --config ./cloud.config.json \
  --preset tailscale \
  --hostname device.tailnet.ts.net
```

### Select Cloudflare mode

```bash
cargo run -- tunnel set \
  --config ./cloud.config.json \
  --preset cloudflared \
  --token <cloudflared-tunnel-token>
```

The token is stored in `cloud.config.json`. Use a secrets-management workflow
before distributing or committing configuration files.

Supported presets:

| Preset | Mode | Result |
|---|---|---|
| LAN | `lan` | Local/LAN address |
| Tailscale | `tailscale` | Tailscale IPv4 or configured hostname |
| Cloudflare | `cloudflared` | `cloudflared tunnel run --token ...` |

## AI provider configuration

AI configuration is stored outside `cloud.config.json`:

```text
.cloud-shell/ai.json
```

### Inspect AI status

```bash
cargo run -- ai status --config ./cloud.config.json
```

### Complete an AI prompt

The CLI currently displays the prompt plus local configuration summary:

```bash
cargo run -- ai complete \
  --config ./cloud.config.json \
  --prompt "Create a JSON Schema for a photo library" \
  --model llama3.2
```

Full provider chat completion is available through the HTTP `/api/ai/complete`
route and the desktop AI Assistant.

## Workspace snapshots

### Export

```bash
cargo run -- workspace export --config ./cloud.config.json
```

The command prints the snapshot path.

### Restore

```bash
cargo run -- workspace restore \
  --config ./cloud.config.json \
  --snapshot .cloud-shell/backups/<snapshot-path>
```

Workspace snapshots include config, schemas, CSS, and supported workspace state.

## Named pairing tokens

### List tokens

```bash
cargo run -- token list --config ./cloud.config.json
```

### Issue a named token

```bash
cargo run -- token issue \
  --config ./cloud.config.json \
  --name "Ian's Phone - LocalListener"
```

The command prints the token ID and setup URL.

### Revoke a token

```bash
cargo run -- token revoke \
  --config ./cloud.config.json \
  --id <token-id>
```

Revoked tokens are rejected by bearer authentication.

## HTTP and SDK parity

The CLI can also use the HTTP API directly:

```bash
curl http://127.0.0.1:3000/api/health
curl -H "Authorization: Bearer <token>" \
  http://127.0.0.1:3000/api/v1/tasks
```

Download the browser SDK:

```text
http://127.0.0.1:3000/sdk/client.js
```

AI HTTP routes:

```text
GET  /api/ai/status
POST /api/ai/complete
```

Collection routes:

```text
GET    /api/v1/{collection}
POST   /api/v1/{collection}
GET    /api/v1/{collection}/{id}
PUT    /api/v1/{collection}/{id}
DELETE /api/v1/{collection}/{id}
```

Blob routes:

```text
GET    /api/v1/{collection}/{id}/file
PUT    /api/v1/{collection}/{id}/file
DELETE /api/v1/{collection}/{id}/file

GET    /api/v1/{collection}/{id}/artwork
PUT    /api/v1/{collection}/{id}/artwork
DELETE /api/v1/{collection}/{id}/artwork
```

## CLI parity summary

| Area | CLI coverage |
|---|---|
| Validation | Full |
| Daemon startup | Full |
| Pairing setup | Full |
| Record CRUD | Full |
| Schema CRUD | Full |
| App Pack install/list | Full |
| Tunnel preset/config/status | Full |
| AI status/configuration | Partial |
| Workspace export/restore | Full |
| Named token issue/list/revoke | Full |
| Visual collection field editor | REST/Schemas required; no visual terminal UI |
| Visual schema proposal review | No; use the desktop AI Assistant |
| QR image rendering | No terminal QR image; pairing URL is available |

The CLI is intended for automation and server workflows. The desktop shell remains
the preferred interface for visual schema, pairing QR, App Pack, and AI proposal
workflows.

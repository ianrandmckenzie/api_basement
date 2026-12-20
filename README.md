# api_basement

api_basement is a Rust CLI + desktop shell scaffold for configuration-driven schemas, endpoints, and local tunneling.

## Quick Start

Create your local configuration from the committed example:

```bash
cp cloud.config.json.example cloud.config.json
cp -R schemas.example schemas
```

Run the config validator from the repository root:

```bash
cargo run -- validate --config ./cloud.config.json
```

Run the desktop shell:

```bash
cargo tauri dev
```

Run the local daemon UI without the desktop shell:

```bash
cargo run -- serve --config ./cloud.config.json --bind 127.0.0.1:3004
```

Generate a pairing token for the auth flow:

```bash
cargo run -- pair --config ./cloud.config.json
```

## Demo Data

Seed local SQLite demo records without Python:

```bash
./scripts/seed_demo_records.sh --count 25
```

Useful options:

```bash
./scripts/seed_demo_records.sh --database .cloud-shell/state.db --count 10
./scripts/seed_demo_records.sh --clear --tables users tracks playlists
./scripts/seed_demo_records.sh --help
```

## Configuration

The project reads a local `cloud.config.json` file from the repository root by default. Start from `cloud.config.json.example`; the live file is intentionally gitignored. The current schema supports:

- `branding.name`: display name used in the UI.
- `branding.primary_color`: accent color used by the desktop shell.
- `branding.logo_path`: path to the branding logo asset.
- `custom_css_path`: path to a CSS file injected into the desktop shell.
- `schema_paths`: list of JSON Schema files used to seed and render the data explorer.
- `custom_endpoints`: list of named SQL-backed API routes.
- `tunnel.domain`: your owned domain or tunnel hostname base.
- `tunnel.subdomain`: the hostname prefix used for the external tunnel URL.

Example:

```json
{
	"branding": {
		"name": "api_basement",
		"primary_color": "#0ea5e9",
		"logo_path": "assets/logo.svg"
	},
	"custom_css_path": "styles/custom.css",
	"schema_paths": [
		"schemas/users.schema.json",
		"schemas/artists.schema.json",
		"schemas/albums.schema.json",
		"schemas/tracks.schema.json",
		"schemas/playlists.schema.json",
		"schemas/playlist_items.schema.json"
	],
	"custom_endpoints": [
		{
			"method": "GET",
			"path": "/api/v1/tracks/recent",
			"sql_query": "SELECT id, name, created_at FROM tracks ORDER BY created_at DESC LIMIT 10;"
		}
	],
	"tunnel": {
		"domain": "your-domain.com",
		"subdomain": "cloud-shell"
	}
}
```

## Tunnel Setup

The tunnel code is configured for owned domains, but the app still needs a real tunnel provider or reverse proxy to make the URL reachable.

How it works:

1. The app creates a local daemon and a reverse tunnel session.
2. `tunnel.domain` and `tunnel.subdomain` define the public hostname that should resolve to your tunnel provider.
3. The reverse tunnel provider maps that hostname to the active local daemon connection.
4. The desktop shell shows the external URL returned by the tunnel worker.

For a domain you own:

- Register the domain with your DNS provider.
- Point the tunnel hostname or wildcard subdomain at the tunnel provider’s target.
- Configure the tunnel provider to forward traffic to the local daemon port.
- Set `tunnel.domain` and `tunnel.subdomain` in `cloud.config.json` to match the public hostname you want users to hit.

Example patterns:

- `cloud-shell.your-domain.com`
- `local.your-domain.com`
- `*.your-domain.com` if your tunnel provider supports wildcard routing

If you are using a provider such as Cloudflare Tunnel, keep the DNS record pointed at the provider-managed tunnel target and let the provider route requests to the daemon over the outbound tunnel. If you are using another reverse proxy or tunnel service, follow that provider’s DNS target and public hostname conventions, then keep the config values aligned with the hostname you publish.

## Documentation

- [Command-Line Interface](wiki/cli.md)
- [Drop-In Client SDK](wiki/drop-in-client-sdk.md)

## Notes

- Run commands from the repository root so relative config paths resolve correctly.
- The sample config is intended to be edited before production use.
- `cargo tauri dev` launches the desktop shell, while `cargo run -- serve ...` launches the daemon-only path.

## Coverage

Generate LCOV and HTML coverage reports for the root application and desktop crate:

```bash
./scripts/coverage.sh
```

The reports are written to `target/coverage/`:

- `target/coverage/lcov/root.info`
- `target/coverage/lcov/desktop.info`
- `target/coverage/html/root/`
- `target/coverage/html/desktop/`

The script prints a coverage summary and writes `target/coverage/coverage-summary.md`. It uses a soft 75% root line-coverage threshold during the Phase 2 ratchet; report generation does not fail solely because coverage is below that threshold.

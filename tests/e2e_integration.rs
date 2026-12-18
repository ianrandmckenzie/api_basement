use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rand::{rngs::StdRng, RngCore, SeedableRng};
use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tokio::time::sleep;

struct DaemonProcess {
    child: Child,
}

impl Drop for DaemonProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[tokio::test]
async fn e2e_integration() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let tempdir = tempfile::tempdir().expect("tempdir should be created");

    prepare_fixture_workspace(&workspace_root, tempdir.path())
        .expect("fixture workspace should prepare");

    let binary = PathBuf::from(env!("CARGO_BIN_EXE_api_basement"));
    let token = setup_token(&binary, tempdir.path());
    let port = free_port();
    let address = format!("127.0.0.1:{port}");

    let mut command = Command::new(&binary);
    command
        .arg("serve")
        .arg("--config")
        .arg(tempdir.path().join("cloud.config.json"))
        .arg("--bind")
        .arg(&address)
        .current_dir(tempdir.path())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    let daemon = DaemonProcess {
        child: command.spawn().expect("daemon should start"),
    };

    let client = reqwest::Client::new();
    let base_url = format!("http://{address}");
    wait_for_server(&client, &base_url, &token).await;

    let mut rng = StdRng::seed_from_u64(8_424_242);
    let mut expected_total_bytes = 0_u64;

    for index in 0..1_000_u32 {
        let metadata_name = format!("Object {index:04}");
        let payload = make_payload(&mut rng, index);
        expected_total_bytes += payload.len() as u64;

        let response = client
            .post(format!("{base_url}/api/v1/tracks"))
            .header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
            .multipart(
                reqwest::multipart::Form::new()
                    .text(
                        "metadata",
                        json!({"id": format!("{index:04}"), "name": metadata_name}).to_string(),
                    )
                    .part(
                        "file",
                        reqwest::multipart::Part::bytes(payload.clone())
                            .file_name(format!("object-{index:04}.png"))
                            .mime_str("image/png")
                            .expect("mime should be valid"),
                    ),
            )
            .send()
            .await
            .expect("upload request should succeed");

        assert!(
            response.status().is_success(),
            "upload {index} failed: {}",
            response.status()
        );

        let body: Value = response.json().await.expect("response should be json");
        let payload_path = body
            .get("payload_path")
            .and_then(Value::as_str)
            .expect("payload path should be present");

        let stored_bytes = fs::read(payload_path).expect("payload should exist on disk");
        assert_eq!(
            stored_bytes, payload,
            "payload mismatch for request {index}"
        );
    }

    drop(daemon);

    let database_path = tempdir.path().join(".cloud-shell/state.db");
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&database_path)
                .create_if_missing(true),
        )
        .await
        .expect("database should reopen");

    let (count, total_bytes): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) AS count, COALESCE(SUM(bytes_written), 0) AS total_bytes FROM records WHERE collection_id = 'tracks'",
    )
    .fetch_one(&pool)
    .await
    .expect("record count should be queryable");

    assert_eq!(count, 1_000);
    assert_eq!(total_bytes, expected_total_bytes as i64);
}

fn prepare_fixture_workspace(workspace_root: &Path, tempdir: &Path) -> Result<(), std::io::Error> {
    fs::create_dir_all(tempdir.join("assets"))?;
    fs::create_dir_all(tempdir.join("styles"))?;
    fs::create_dir_all(tempdir.join("schemas"))?;

    fs::write(
        tempdir.join("assets/logo.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"></svg>"#,
    )?;
    fs::write(
        tempdir.join("styles/custom.css"),
        "body { background: #ffffff; }\n",
    )?;

    let schemas = [
        (
            "users.schema.json",
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Users",
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "email": { "type": "string", "format": "email" }
                },
                "required": ["id", "name"],
                "additionalProperties": false
            }),
        ),
        (
            "artists.schema.json",
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Artists",
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "genre": { "type": "string" }
                },
                "required": ["id", "name"],
                "additionalProperties": false
            }),
        ),
        (
            "albums.schema.json",
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Albums",
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "artist_id": { "type": "string" },
                    "release_date": { "type": "string", "format": "date" }
                },
                "required": ["id", "name"],
                "additionalProperties": false
            }),
        ),
        (
            "tracks.schema.json",
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Tracks",
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "album_id": { "type": "string" },
                    "artist_id": { "type": "string" },
                    "duration_seconds": { "type": "integer", "minimum": 1 }
                },
                "required": ["id", "name"],
                "additionalProperties": false
            }),
        ),
        (
            "playlists.schema.json",
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Playlists",
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "owner_user_id": { "type": "string" },
                    "is_public": { "type": "boolean" }
                },
                "required": ["id", "name"],
                "additionalProperties": false
            }),
        ),
        (
            "playlist_items.schema.json",
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "Playlist Items",
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "playlist_id": { "type": "string" },
                    "track_id": { "type": "string" },
                    "position": { "type": "integer", "minimum": 1 }
                },
                "required": ["id", "name"],
                "additionalProperties": false
            }),
        ),
    ];

    for (file_name, schema) in schemas {
        fs::write(
            tempdir.join("schemas").join(file_name),
            serde_json::to_string_pretty(&schema)?,
        )?;
    }

    let config = json!({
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
    });

    fs::write(
        tempdir.join("cloud.config.json"),
        serde_json::to_string_pretty(&config)?,
    )?;

    let _ = workspace_root;
    Ok(())
}

fn setup_token(binary: &Path, tempdir: &Path) -> String {
    let output = Command::new(binary)
        .arg("pair")
        .arg("--config")
        .arg(tempdir.join("cloud.config.json"))
        .current_dir(tempdir)
        .output()
        .expect("pair command should run");

    assert!(
        output.status.success(),
        "pair command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("pair output should be utf8");
    stdout
        .trim()
        .split_once("token=")
        .map(|(_, token)| token.to_string())
        .expect("pair output should contain a token")
}

async fn wait_for_server(client: &reqwest::Client, base_url: &str, token: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);

    loop {
        match client
            .get(format!("{base_url}/"))
            .header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => return,
            _ if Instant::now() >= deadline => panic!("daemon did not become ready in time"),
            _ => sleep(Duration::from_millis(100)).await,
        }
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("ephemeral port should be available")
        .local_addr()
        .expect("local address should be available")
        .port()
}

fn make_payload(rng: &mut StdRng, index: u32) -> Vec<u8> {
    let mut bytes = vec![0_u8; 768 + (index as usize % 512)];
    bytes[0..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    rng.fill_bytes(&mut bytes[8..]);
    bytes
}

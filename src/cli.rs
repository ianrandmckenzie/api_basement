use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "api_basement",
    about = "Validate api_basement configuration files"
)]
pub struct Command {
    #[command(subcommand)]
    pub action: Actions,
}

#[derive(Debug, Subcommand)]
pub enum Actions {
    /// Parse and validate a config file.
    Validate {
        /// Path to cloud.config.json.
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    /// Start the HTTP API server.
    Serve {
        /// Path to cloud.config.json.
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
        /// Bind address for the HTTP server.
        #[arg(long, value_name = "ADDR", default_value = "127.0.0.1:3000")]
        bind: std::net::SocketAddr,
    },
    /// Print a QR-code-ready setup token for client pairing.
    Pair {
        /// Path to cloud.config.json.
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    /// Create, inspect, update, or delete collection records.
    Record {
        #[command(subcommand)]
        action: RecordActions,
    },
    /// Create or remove JSON Schemas.
    Schema {
        #[command(subcommand)]
        action: SchemaActions,
    },
    /// Install a JSON App Pack.
    AppPack {
        #[command(subcommand)]
        action: AppPackActions,
    },
    /// Configure or inspect the tunnel backend.
    Tunnel {
        #[command(subcommand)]
        action: TunnelActions,
    },
    /// Inspect or update AI provider configuration.
    Ai {
        #[command(subcommand)]
        action: AiActions,
    },
    /// Export or restore workspace snapshots.
    Workspace {
        #[command(subcommand)]
        action: WorkspaceActions,
    },
    /// Manage named pairing tokens.
    Token {
        #[command(subcommand)]
        action: TokenActions,
    },
}

#[derive(Debug, Subcommand)]
pub enum RecordActions {
    List {
        #[arg(long, value_name = "COLLECTION")]
        collection: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Get {
        #[arg(long, value_name = "COLLECTION")]
        collection: String,
        #[arg(long, value_name = "ID")]
        id: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Create {
        #[arg(long, value_name = "COLLECTION")]
        collection: String,
        #[arg(long, value_name = "JSON")]
        json: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Update {
        #[arg(long, value_name = "COLLECTION")]
        collection: String,
        #[arg(long, value_name = "ID")]
        id: String,
        #[arg(long, value_name = "JSON")]
        json: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Delete {
        #[arg(long, value_name = "COLLECTION")]
        collection: String,
        #[arg(long, value_name = "ID")]
        id: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum SchemaActions {
    List {
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Create {
        #[arg(long, value_name = "NAME")]
        name: String,
        #[arg(long, value_name = "JSON")]
        json: Option<String>,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Delete {
        #[arg(long, value_name = "SCHEMA")]
        schema: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum AppPackActions {
    List,
    Install {
        #[arg(long, value_name = "PACK")]
        pack: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum TunnelActions {
    Status {
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Set {
        #[arg(long, value_name = "PRESET")]
        preset: String,
        #[arg(long, value_name = "HOSTNAME")]
        hostname: Option<String>,
        #[arg(long, value_name = "TOKEN")]
        token: Option<String>,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum AiActions {
    Status {
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Complete {
        #[arg(long, value_name = "PROMPT")]
        prompt: String,
        #[arg(long, value_name = "MODEL")]
        model: Option<String>,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum WorkspaceActions {
    Export {
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Restore {
        #[arg(long, value_name = "SNAPSHOT")]
        snapshot: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
pub enum TokenActions {
    List {
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Issue {
        #[arg(long, value_name = "NAME")]
        name: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
    Revoke {
        #[arg(long, value_name = "ID")]
        id: String,
        #[arg(long, value_name = "PATH", default_value = "./cloud.config.json")]
        config: PathBuf,
    },
}

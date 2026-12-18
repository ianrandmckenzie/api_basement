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
}

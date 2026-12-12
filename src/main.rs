use clap::Parser;

use cloud_shell_cli::auth;
use cloud_shell_cli::cli::Command;
use cloud_shell_cli::config::AppConfig;
use cloud_shell_cli::server;
use cloud_shell_cli::validation::validate_config;

#[tokio::main]
async fn main() {
    let command = Command::parse();

    match command.action {
        cloud_shell_cli::cli::Actions::Validate { config } => match AppConfig::load(&config) {
            Ok(loaded) => match validate_config(&loaded, config.parent()) {
                Ok(()) => {
                    println!("Configuration is valid.");
                }
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            },
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        },
        cloud_shell_cli::cli::Actions::Serve { config, bind } => match AppConfig::load(&config) {
            Ok(loaded) => {
                if let Err(error) = server::run(loaded, config.parent(), bind).await {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            }
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        },
        cloud_shell_cli::cli::Actions::Pair { config } => match AppConfig::load(&config) {
            Ok(loaded) => match auth::setup_token_for_config(&loaded, config.parent()) {
                Ok(token) => println!("{token}"),
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            },
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        },
    }
}

use clap::Parser;

use api_basement::auth;
use api_basement::cli::Command;
use api_basement::config::AppConfig;
use api_basement::server;
use api_basement::validation::validate_config;

#[tokio::main]
async fn main() {
    let command = Command::parse();

    match command.action {
        api_basement::cli::Actions::Validate { config } => match AppConfig::load(&config) {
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
        api_basement::cli::Actions::Serve { config, bind } => match AppConfig::load(&config) {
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
        api_basement::cli::Actions::Pair { config } => match AppConfig::load(&config) {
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

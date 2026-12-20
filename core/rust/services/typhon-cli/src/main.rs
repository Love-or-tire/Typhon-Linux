use clap::{Parser, Subcommand};
use std::process::ExitCode;
use typhon_common::Result;

mod commands;

use commands::*;

#[derive(Parser)]
#[command(name = "typhon")]
#[command(about = "Typhon package manager and system utilities", long_about = None)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Search for packages
    Search { query: String },

    /// Install a package
    Install { package: String },

    /// Remove a package
    Remove { package: String },

    /// Run an installed package
    Run { package: String },

    /// List installed packages
    List,

    /// Check for and apply system updates
    Update,

    /// Run system diagnostics (typhon-help --check)
    Doctor,

    /// Fix system issues (typhon-help --auto)
    Fix {
        #[arg(value_parser = ["repair", "cleanup", "network", "services", "full-auto"])]
        action: Option<String>,
    },

    /// Show Typhon OS, kernel, CPU/RAM, and service status (or package info)
    Info { package: Option<String> },

    /// Launch Typhon app installer (typhon-install)
    Apps,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    if let Err(e) = run(cli.command).await {
        eprintln!("Error: {}", e);
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

async fn run(command: Commands) -> Result<()> {
    match command {
        Commands::Search { query } => search::run(query).await,
        Commands::Install { package } => install::run(package).await,
        Commands::Remove { package } => remove::run(package).await,
        Commands::Run { package } => run_cmd::run(package).await,
        Commands::List => list::run().await,
        Commands::Update => update::run().await,
        Commands::Doctor => doctor::run().await,
        Commands::Fix { action } => fix::run(action.unwrap_or_else(|| "full-auto".to_string())).await,
        Commands::Info { package } => info::run(package).await,
        Commands::Apps => apps::run().await,
    }
}

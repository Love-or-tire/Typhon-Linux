use clap::{Parser, Subcommand};
use std::process::ExitCode;
use typhon_common::Result;

mod appimage;
mod client;
mod commands;
mod share;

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

    /// Run system diagnostics
    Doctor {
        /// Wait for Enter before exiting
        #[arg(long)]
        wait: bool,
    },

    /// Fix system issues
    Fix {
        #[arg(value_parser = ["packages", "network", "services", "cleanup", "full-auto"])]
        action: String,
        /// Wait for Enter before exiting
        #[arg(long)]
        wait: bool,
    },

    /// Automatic error reports: on, off or status
    Telemetry {
        #[arg(value_parser = ["on", "off", "status"], default_value = "status")]
        state: String,
    },

    #[command(hide = true)]
    FixRoot { name: String },

    /// Send files, a link or text to the paired phone (ShareByHand)
    Share {
        /// Files or one http(s) link
        #[arg(required_unless_present = "text")]
        items: Vec<String>,
        /// Send this text instead
        #[arg(long, conflicts_with = "items")]
        text: Option<String>,
        /// Also show the outcome as a desktop notification (for menus)
        #[arg(long)]
        notify: bool,
    },

    /// Show information about a package
    Info { package: String },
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
        Commands::Doctor { wait } => doctor::run(wait).await,
        Commands::Fix { action, wait } => fix::run(action, wait).await,
        Commands::Telemetry { state } => fix::telemetry(state).await,
        Commands::FixRoot { name } => fix::root(name).await,
        Commands::Share {
            items,
            text,
            notify,
        } => share::run(items, text, notify).await,
        Commands::Info { package } => info::run(package).await,
    }
}

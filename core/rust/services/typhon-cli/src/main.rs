use clap::{Parser, Subcommand};
use std::process::ExitCode;
use typhon_common::Result;

mod appimage;
mod client;
mod commands;
mod native;
mod peers;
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
    Update {
        /// Only list what has a newer version
        #[arg(long)]
        check: bool,
        /// Do not ask before updating
        #[arg(short, long, conflicts_with = "check")]
        yes: bool,
    },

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
        /// Send to this Typhon PC (name or address) instead of the phone
        #[arg(long)]
        to: Option<String>,
        /// Ask where to send when other PCs are around
        #[arg(long, conflicts_with = "to")]
        pick: bool,
        /// Also show the outcome as a desktop notification (for menus)
        #[arg(long)]
        notify: bool,
    },

    /// List other Typhon PCs that can be sent to
    Peers,

    /// Show information about a package
    Info { package: String },
}

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args()
        .nth(1)
        .is_some_and(|a| a.starts_with(native::ORIGIN_PREFIX))
    {
        return match native::run().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::FAILURE
            }
        };
    }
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
        Commands::Update { check, yes } => update::run(check, yes).await,
        Commands::Doctor { wait } => doctor::run(wait).await,
        Commands::Fix { action, wait } => fix::run(action, wait).await,
        Commands::Telemetry { state } => fix::telemetry(state).await,
        Commands::FixRoot { name } => fix::root(name).await,
        Commands::Share {
            items,
            text,
            to,
            pick,
            notify,
        } => {
            let target = match to {
                Some(pc) => share::Target::Pc(pc),
                None if pick => share::Target::Ask,
                None => share::Target::Phone,
            };
            share::run(items, text, target, notify).await
        }
        Commands::Peers => share::list_peers(),
        Commands::Info { package } => info::run(package).await,
    }
}

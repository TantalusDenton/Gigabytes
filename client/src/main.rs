mod api;
mod auth;
mod cache;
mod config;
mod fs;
mod nfs;
mod ui;

use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;

pub mod built_info {
    include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

#[derive(Parser)]
#[command(name = "gigabytes")]
#[command(author = "Gigabytes Team")]
#[command(version = built_info::PKG_VERSION)]
#[command(about = "Gigabytes cloud storage client", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Run in daemon mode (background)
    #[arg(short, long)]
    daemon: bool,

    /// Enable verbose logging
    #[arg(short, long)]
    verbose: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Login to your Gigabytes account
    Login {
        /// Email address
        #[arg(short, long)]
        email: Option<String>,
    },

    /// Logout from your account
    Logout,

    /// Show account status
    Status,

    /// Mount the virtual drive
    Mount {
        /// Mount point (default: ~/Gigabytes on Linux, G: on Windows)
        #[arg(short, long)]
        path: Option<String>,
    },

    /// Unmount the virtual drive
    Unmount,

    /// Open settings
    Settings,

    /// Show storage usage
    Usage,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Set up logging
    let log_level = if cli.verbose { Level::DEBUG } else { Level::INFO };
    let subscriber = FmtSubscriber::builder()
        .with_max_level(log_level)
        .with_target(false)
        .init();

    info!("Gigabytes v{}", built_info::PKG_VERSION);

    // Load configuration
    let config = config::Config::load()?;

    match cli.command {
        Some(Commands::Login { email }) => {
            auth::login(email).await?;
        }
        Some(Commands::Logout) => {
            auth::logout().await?;
        }
        Some(Commands::Status) => {
            auth::status().await?;
        }
        Some(Commands::Mount { path }) => {
            let mount_path = path.unwrap_or_else(|| config.mount_path.clone());
            fs::mount(&mount_path).await?;
        }
        Some(Commands::Unmount) => {
            fs::unmount().await?;
        }
        Some(Commands::Settings) => {
            config::open_settings()?;
        }
        Some(Commands::Usage) => {
            api::show_usage().await?;
        }
        None => {
            // Default behavior: start with system tray
            if cli.daemon {
                run_daemon().await?;
            } else {
                ui::run_tray_app().await?;
            }
        }
    }

    Ok(())
}

async fn run_daemon() -> Result<()> {
    info!("Starting Gigabytes daemon...");

    // Check if logged in
    let tokens = auth::get_stored_tokens()?;
    if tokens.is_none() {
        println!("Not logged in. Run 'gigabytes login' first.");
        return Ok(());
    }

    // Load config and mount
    let config = config::Config::load()?;

    // Start filesystem mount
    let mount_handle = tokio::spawn(async move {
        if let Err(e) = fs::mount(&config.mount_path).await {
            tracing::error!("Mount failed: {}", e);
        }
    });

    // Wait for shutdown signal
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            info!("Received shutdown signal");
        }
        result = mount_handle => {
            if let Err(e) = result {
                tracing::error!("Mount task failed: {}", e);
            }
        }
    }

    // Cleanup
    fs::unmount().await?;
    info!("Gigabytes daemon stopped");

    Ok(())
}

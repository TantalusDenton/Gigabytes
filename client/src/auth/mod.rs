use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::io::{self, Write};

use crate::api::ApiClient;

const SERVICE_NAME: &str = "gigabytes";
const TOKENS_KEY: &str = "tokens";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: DateTime<Utc>,
}

impl Tokens {
    pub fn is_access_token_expired(&self) -> bool {
        // Consider expired if less than 1 minute remaining
        self.expires_at < Utc::now() + chrono::Duration::minutes(1)
    }
}

pub fn get_stored_tokens() -> Result<Option<Tokens>> {
    let entry = Entry::new(SERVICE_NAME, TOKENS_KEY)?;

    match entry.get_password() {
        Ok(json) => {
            let tokens: Tokens = serde_json::from_str(&json)
                .context("Failed to parse stored tokens")?;
            Ok(Some(tokens))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn store_tokens(tokens: &Tokens) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, TOKENS_KEY)?;
    let json = serde_json::to_string(tokens)?;
    entry.set_password(&json)?;
    Ok(())
}

pub fn clear_tokens() -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, TOKENS_KEY)?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub async fn login(email: Option<String>) -> Result<()> {
    // Check if already logged in
    if let Some(tokens) = get_stored_tokens()? {
        if !tokens.is_access_token_expired() {
            println!("Already logged in. Use 'gigabytes logout' first.");
            return Ok(());
        }
    }

    // Get email
    let email = match email {
        Some(e) => e,
        None => {
            print!("Email: ");
            io::stdout().flush()?;
            let mut input = String::new();
            io::stdin().read_line(&mut input)?;
            input.trim().to_string()
        }
    };

    // Get password (hide input)
    let password = rpassword::prompt_password("Password: ")?;

    println!("Logging in...");

    let client = ApiClient::new()?;
    let response = client.login(&email, &password).await?;

    println!("Logged in as {}", response.user.email);
    if let Some(name) = response.user.name {
        println!("Welcome, {}!", name);
    }

    Ok(())
}

pub async fn logout() -> Result<()> {
    let client = ApiClient::new()?;
    client.logout().await?;
    println!("Logged out successfully");
    Ok(())
}

pub async fn status() -> Result<()> {
    let tokens = get_stored_tokens()?;

    if tokens.is_none() {
        println!("Not logged in");
        println!("Run 'gigabytes login' to log in");
        return Ok(());
    }

    let client = ApiClient::new()?;

    // Get user profile
    match client.get_user_profile().await {
        Ok(profile) => {
            println!("Logged in as: {}", profile.email);
            if let Some(name) = profile.name {
                println!("Name: {}", name);
            }
            println!(
                "Email verified: {}",
                if profile.email_verified { "Yes" } else { "No" }
            );

            // Subscription status
            if let Some(sub) = profile.subscription {
                println!("\nSubscription:");
                println!("  Status: {}", format_status(&sub.status));
                if let Some(end) = sub.current_period_end {
                    println!("  Period ends: {}", end);
                }
                if sub.cancel_at_period_end {
                    println!("  (Scheduled for cancellation)");
                }
            } else {
                println!("\nSubscription: None");
            }

            // Storage status
            if let Some(efs) = profile.efs_mount {
                println!("\nStorage:");
                println!("  Status: {}", format_status(&efs.status));
                println!("  Used: {:.2} GB", efs.size_gb);
            }
        }
        Err(e) => {
            println!("Failed to get account status: {}", e);
            println!("You may need to log in again.");
        }
    }

    Ok(())
}

fn format_status(status: &str) -> &str {
    match status {
        "active" => "Active",
        "inactive" => "Inactive",
        "canceled" => "Canceled",
        "past_due" => "Past Due",
        "trialing" => "Trial",
        "provisioning" => "Provisioning",
        "suspended" => "Suspended",
        "deleted" => "Deleted",
        _ => status,
    }
}

// Helper for password input
mod rpassword {
    use std::io::{self, BufRead, Write};

    pub fn prompt_password(prompt: &str) -> io::Result<String> {
        print!("{}", prompt);
        io::stdout().flush()?;

        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;

            let stdin = io::stdin();
            let fd = stdin.as_raw_fd();

            // Get current terminal settings
            let mut termios = unsafe {
                let mut t = std::mem::zeroed();
                if libc::tcgetattr(fd, &mut t) != 0 {
                    return Err(io::Error::last_os_error());
                }
                t
            };

            // Disable echo
            let old_termios = termios;
            termios.c_lflag &= !libc::ECHO;

            unsafe {
                if libc::tcsetattr(fd, libc::TCSANOW, &termios) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }

            // Read password
            let mut password = String::new();
            let result = stdin.lock().read_line(&mut password);

            // Restore terminal settings
            unsafe {
                libc::tcsetattr(fd, libc::TCSANOW, &old_termios);
            }

            println!(); // New line after password

            result?;
            Ok(password.trim().to_string())
        }

        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows::Win32::System::Console::{
                GetConsoleMode, SetConsoleMode, CONSOLE_MODE, ENABLE_ECHO_INPUT,
            };

            let stdin = io::stdin();
            let handle = windows::Win32::Foundation::HANDLE(stdin.as_raw_handle() as isize);

            let mut mode = CONSOLE_MODE(0);
            unsafe {
                GetConsoleMode(handle, &mut mode).ok()?;
            }

            let new_mode = CONSOLE_MODE(mode.0 & !ENABLE_ECHO_INPUT.0);
            unsafe {
                SetConsoleMode(handle, new_mode).ok()?;
            }

            let mut password = String::new();
            let result = stdin.lock().read_line(&mut password);

            unsafe {
                SetConsoleMode(handle, mode).ok()?;
            }

            println!();

            result?;
            Ok(password.trim().to_string())
        }
    }
}

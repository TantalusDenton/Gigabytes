use anyhow::Result;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tracing::{error, info};
use tray_icon::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::api::ApiClient;
use crate::auth;
use crate::config::Config;
use crate::fs;

enum TrayEvent {
    Mount,
    Unmount,
    Login,
    Logout,
    Settings,
    Usage,
    Quit,
}

pub async fn run_tray_app() -> Result<()> {
    info!("Starting Gigabytes tray application");

    let config = Config::load()?;

    // Check if logged in and auto-mount if configured
    let tokens = auth::get_stored_tokens()?;
    let is_logged_in = tokens.is_some();

    if is_logged_in && config.auto_mount {
        info!("Auto-mounting drive...");
        if let Err(e) = fs::mount(&config.mount_path).await {
            error!("Auto-mount failed: {}", e);
        }
    }

    // Run the event loop
    run_event_loop(is_logged_in).await
}

async fn run_event_loop(initial_logged_in: bool) -> Result<()> {
    let mut event_loop = EventLoopBuilder::new().build();

    let is_logged_in = Arc::new(AtomicBool::new(initial_logged_in));

    // Create menu
    let menu = create_menu(initial_logged_in, fs::is_mounted());

    // Create tray icon
    let icon = load_icon()?;
    let _tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Gigabytes")
        .with_icon(icon)
        .build()?;

    // Menu event channel
    let menu_channel = MenuEvent::receiver();

    info!("Tray application started");

    // Event loop
    let logged_in = is_logged_in.clone();
    event_loop.run_return(move |_event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        // Handle menu events
        if let Ok(event) = menu_channel.try_recv() {
            match event.id.0.as_str() {
                "mount" => {
                    let config = Config::load().unwrap();
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    if let Err(e) = rt.block_on(fs::mount(&config.mount_path)) {
                        error!("Mount failed: {}", e);
                    }
                }
                "unmount" => {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    if let Err(e) = rt.block_on(fs::unmount()) {
                        error!("Unmount failed: {}", e);
                    }
                }
                "login" => {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    if let Err(e) = rt.block_on(auth::login(None)) {
                        error!("Login failed: {}", e);
                    } else {
                        logged_in.store(true, Ordering::SeqCst);
                    }
                }
                "logout" => {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    if let Err(e) = rt.block_on(auth::logout()) {
                        error!("Logout failed: {}", e);
                    } else {
                        logged_in.store(false, Ordering::SeqCst);
                    }
                }
                "settings" => {
                    if let Err(e) = crate::config::open_settings() {
                        error!("Failed to open settings: {}", e);
                    }
                }
                "usage" => {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    if let Err(e) = rt.block_on(show_usage_dialog()) {
                        error!("Failed to show usage: {}", e);
                    }
                }
                "quit" => {
                    info!("Quit requested");
                    // Unmount before quitting
                    if fs::is_mounted() {
                        let rt = tokio::runtime::Runtime::new().unwrap();
                        let _ = rt.block_on(fs::unmount());
                    }
                    *control_flow = ControlFlow::Exit;
                }
                _ => {}
            }
        }
    });

    Ok(())
}

fn create_menu(logged_in: bool, mounted: bool) -> Menu {
    let menu = Menu::new();

    if logged_in {
        if mounted {
            let unmount = MenuItem::with_id("unmount", "Unmount Drive", true, None);
            menu.append(&unmount).unwrap();
        } else {
            let mount = MenuItem::with_id("mount", "Mount Drive", true, None);
            menu.append(&mount).unwrap();
        }

        menu.append(&PredefinedMenuItem::separator()).unwrap();

        let usage = MenuItem::with_id("usage", "Storage Usage...", true, None);
        menu.append(&usage).unwrap();

        let logout = MenuItem::with_id("logout", "Logout", true, None);
        menu.append(&logout).unwrap();
    } else {
        let login = MenuItem::with_id("login", "Login...", true, None);
        menu.append(&login).unwrap();
    }

    menu.append(&PredefinedMenuItem::separator()).unwrap();

    let settings = MenuItem::with_id("settings", "Settings...", true, None);
    menu.append(&settings).unwrap();

    menu.append(&PredefinedMenuItem::separator()).unwrap();

    let about = PredefinedMenuItem::about(
        Some("About Gigabytes"),
        Some(AboutMetadata {
            name: Some("Gigabytes".to_string()),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            copyright: Some("Copyright 2024 Gigabytes".to_string()),
            ..Default::default()
        }),
    );
    menu.append(&about).unwrap();

    let quit = MenuItem::with_id("quit", "Quit", true, None);
    menu.append(&quit).unwrap();

    menu
}

fn load_icon() -> Result<Icon> {
    // Generate a simple 32x32 blue square icon
    let size = 32u32;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);

    for y in 0..size {
        for x in 0..size {
            // Create a rounded rectangle effect
            let margin = 4;
            let is_corner = (x < margin && y < margin)
                || (x < margin && y >= size - margin)
                || (x >= size - margin && y < margin)
                || (x >= size - margin && y >= size - margin);

            if is_corner {
                // Check if within corner radius
                let corner_x = if x < margin { margin - x } else { x - (size - margin) + 1 };
                let corner_y = if y < margin { margin - y } else { y - (size - margin) + 1 };
                let dist_sq = corner_x * corner_x + corner_y * corner_y;

                if dist_sq > margin * margin {
                    pixels.extend_from_slice(&[0, 0, 0, 0]); // Transparent
                    continue;
                }
            }

            // Blue color (#2563EB)
            pixels.extend_from_slice(&[37, 99, 235, 255]);
        }
    }

    let icon = Icon::from_rgba(pixels, size, size)?;
    Ok(icon)
}

async fn show_usage_dialog() -> Result<()> {
    let client = ApiClient::new()?;
    let usage = client.get_storage_usage().await?;

    println!("\n=== Gigabytes Storage Usage ===");
    println!("Used: {:.2} GB / {} TB", usage.used_gb, usage.total_tb);
    println!("Usage: {:.2}%", usage.used_percentage);
    println!("================================\n");

    // In a real app, this would show a native dialog
    // For now, we just print to console

    Ok(())
}

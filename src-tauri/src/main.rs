//! The desktop app. It runs the same engine as the `manzanitos` command
//! (backend/), then opens a window that shows the dashboard.
//!
//! Why the window loads http://localhost instead of files inside the app:
//! the page then works exactly like in a browser, and a phone or tablet on
//! the same Wi-Fi can open the same address. One page, one data stream,
//! no special desktop-only code.

// On Windows, do not open a black console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::thread;

use manzanitos::net;
use manzanitos::options::Options;
use manzanitos::server::{self, Hub};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_updater::UpdaterExt;

fn main() {
    // The app accepts the same options as the command line tool, for example
    // --replay tests/recordings/sample-laps.bin. Double-clicking the app uses the defaults.
    let opts = Options::parse(std::env::args().skip(1)).unwrap_or_else(|e| {
        eprintln!("{e}. Using the default settings.");
        Options::default()
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // Recordings go to Documents/Manzanitos Racing/recordings, easy to find and share
            let record_dir = opts
                .record
                .then(|| app.path().document_dir().ok())
                .flatten()
                .map(|d| d.join("Manzanitos Racing").join("recordings"));

            // Settings (recordings, tyre compound) in the app's own settings folder
            let settings_path = app
                .path()
                .app_config_dir()
                .ok()
                .map(|d| d.join("settings.json"));

            let hub = Hub::with_storage(
                if opts.replay.is_some() {
                    "replay"
                } else {
                    "live"
                },
                record_dir,
                settings_path,
            );
            // Compresses and cleans up old recordings now and then
            let h = hub.clone();
            thread::spawn(move || server::run_housekeeping(h));
            let worker_hub = hub.clone();
            let o = opts.clone();
            thread::spawn(move || match &o.replay {
                Some(path) => {
                    if let Err(e) = server::run_replay(worker_hub.clone(), path, o.speed) {
                        worker_hub.set_message(format!("Cannot replay: {e}"));
                    }
                }
                None => server::run_live(worker_hub, o.ps5, o.packet_type),
            });

            // The web server picks 8000, or the next free port
            let listener = server::bind(opts.port)?;
            let port = listener.local_addr()?.port();
            thread::spawn(move || server::serve(listener, hub));

            // The title shows the address for phones and tablets
            let mut title = String::from("Manzanitos Racing");
            if let Ok(ip) = net::my_local_ip() {
                title += &format!("  ·  on your phone: http://{ip}:{port}");
            }
            let url = format!("http://localhost:{port}").parse()?;
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title(title)
                .inner_size(1280.0, 800.0)
                .min_inner_size(800.0, 500.0)
                .build()?;

            // Look for a new version in the background, so the app opens right away.
            // Skipped while developing (npm run dev), where it would always find one.
            if !cfg!(debug_assertions) {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = check_for_update(handle).await {
                        eprintln!("Update check failed: {e}");
                    }
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Manzanitos Racing could not start");
}

/// Auto-update. Reads latest.json from the newest GitHub Release. If it names
/// a newer version, asks the driver first (never in the middle of a race
/// without asking), then downloads it, checks its signature and restarts.
///
/// The signature check matters: the app only installs files signed with the
/// project's private key, so nobody else can push an "update" to friends.
async fn check_for_update(app: AppHandle) -> tauri_plugin_updater::Result<()> {
    let Some(update) = app.updater()?.check().await? else {
        return Ok(()); // already up to date, or offline
    };
    let question = format!(
        "Manzanitos Racing {} is ready (you have {}).\n\nInstall it now? The app closes and opens again in a few seconds.",
        update.version, update.current_version
    );
    let handle = app.clone();
    app.dialog()
        .message(question)
        .title("Update available")
        .buttons(MessageDialogButtons::OkCancelCustom("Update now".into(), "Later".into()))
        .show(move |yes| {
            if !yes {
                return; // asked again next time the app opens
            }
            tauri::async_runtime::spawn(async move {
                match update.download_and_install(|_, _| {}, || {}).await {
                    Ok(()) => handle.restart(),
                    Err(e) => {
                        handle
                            .dialog()
                            .message(format!("The update could not be installed: {e}\n\nYou can download it from the project's Releases page."))
                            .title("Update failed")
                            .show(|_| {});
                    }
                }
            });
        });
    Ok(())
}

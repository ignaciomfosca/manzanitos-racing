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
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

fn main() {
    // The app accepts the same options as the command line tool, for example
    // --replay tests/recordings/sample-laps.bin. Double-clicking the app uses the defaults.
    let opts = Options::parse(std::env::args().skip(1)).unwrap_or_else(|e| {
        eprintln!("{e}. Using the default settings.");
        Options::default()
    });

    tauri::Builder::default()
        .setup(move |app| {
            // Recordings go to Documents/Manzanitos Racing/recordings, easy to find and share
            let record_dir = opts
                .record
                .then(|| app.path().document_dir().ok())
                .flatten()
                .map(|d| d.join("Manzanitos Racing").join("recordings"));

            let hub = Hub::new(if opts.replay.is_some() {
                "replay"
            } else {
                "live"
            });
            let worker_hub = hub.clone();
            let o = opts.clone();
            thread::spawn(move || match &o.replay {
                Some(path) => {
                    if let Err(e) = server::run_replay(worker_hub.clone(), path, o.speed) {
                        worker_hub.set_message(format!("Cannot replay: {e}"));
                    }
                }
                None => server::run_live(worker_hub, o.ps5, o.packet_type, record_dir),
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
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Manzanitos Racing could not start");
}

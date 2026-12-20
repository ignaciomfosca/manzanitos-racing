//! Manzanitos Racing telemetry engine.
//!
//! The pieces, in the order data flows through them:
//! - `net`: finds the PS5 and receives its UDP packets
//! - `salsa20` + `gt7`: decrypt a packet and read its values
//! - `session` + `engineer`: lap clock, delta, track map, lap analysis
//! - `server`: serves the dashboard page and streams the state to it
//! - `recording`: saves packets to a file and plays them back
//! - `settings`: the driver's choices (recordings, tyre compound), saved as JSON
//! - `storage`: compresses and cleans up old recordings
//!
//! The command line tool (`src/main.rs`) and the desktop app (`src-tauri/`)
//! both use this library, so they always behave the same.

pub mod engineer;
pub mod gt7;
pub mod net;
pub mod options;
pub mod recording;
pub mod salsa20;
pub mod server;
pub mod session;
pub mod settings;
pub mod storage;

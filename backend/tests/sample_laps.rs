//! Tests with real PS5 data: tests/recordings/sample-laps.bin (two laps of a
//! Jaguar F-type Gr.3).
//!
//! `golden/sample-laps-states.json` holds what the original Python backend
//! sent to the page for this recording (every 500th packet, plus the last one
//! and the final track map). The Rust backend must give the same numbers.

use std::path::PathBuf;

use manzanitos::gt7;
use manzanitos::recording::read_packets;
use manzanitos::session::{Session, State};
use serde_json::Value;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Runs the whole recording. Returns the session and the state after every packet.
fn run() -> (Session, Vec<State>) {
    let packets = read_packets(&repo().join("tests/recordings/sample-laps.bin")).unwrap();
    let mut session = Session::new();
    let states = packets
        .iter()
        .map(|(_, data)| {
            let (ptype, plain) = gt7::decrypt(data).expect("every sample packet decrypts");
            session.update(&gt7::parse(&plain), ptype)
        })
        .collect();
    (session, states)
}

#[test]
fn laps_match_the_game() {
    let (session, states) = run();
    let last = states.last().unwrap();
    // Lap times must match what GT7 showed in the game
    let ms: Vec<i64> = session.laps.iter().map(|l| l.ms).collect();
    assert_eq!(ms, vec![110_980, 110_809]);
    assert!(session.best_ref_ms().is_some() && session.track_points().len() > 500);
    assert_eq!(last.car.name, "F-type Gr.3");
    assert!(last.delta.is_some());

    // Engineer screen
    let e = &last.engineer;
    assert!(e.corner_count >= 5, "{}", e.corner_count);
    let lap = &session.laps[0];
    let sectors: f64 = lap
        .summary
        .as_ref()
        .unwrap()
        .sectors
        .iter()
        .map(|s| s.unwrap())
        .sum();
    assert!(
        (sectors * 1000.0 - lap.ms as f64).abs() < 50.0,
        "{sectors} vs {}",
        lap.ms
    );
    assert!(e.theoretical_best.unwrap() <= 110.809);
    assert!(e.corner.as_ref().is_some_and(|c| c.time_delta.is_some()));
}

/// Fields added after the Python version, so the golden file cannot have them.
const NEW_IN_RUST: &[&str] = &["corner_refs"];

/// Compares two JSON values. Numbers may differ by a tiny rounding amount.
fn same(path: &str, want: &Value, got: &Value, errors: &mut Vec<String>) {
    match (want, got) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            if (a - b).abs() > 1e-9 * a.abs().max(1.0) {
                errors.push(format!("{path}: Python {a}, Rust {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                errors.push(format!(
                    "{path}: Python has {} items, Rust {}",
                    a.len(),
                    b.len()
                ));
                return;
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                same(&format!("{path}[{i}]"), x, y, errors);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, x) in a {
                match b.get(k) {
                    Some(y) => same(&format!("{path}.{k}"), x, y, errors),
                    None => errors.push(format!("{path}.{k}: missing in Rust")),
                }
            }
            for k in b
                .keys()
                .filter(|k| !a.contains_key(*k) && !NEW_IN_RUST.contains(&k.as_str()))
            {
                errors.push(format!("{path}.{k}: only in Rust"));
            }
        }
        (a, b) if a == b => {}
        (a, b) => errors.push(format!("{path}: Python {a}, Rust {b}")),
    }
}

#[test]
fn same_numbers_as_the_python_version() {
    let gold: Value = serde_json::from_str(include_str!("golden/sample-laps-states.json"))
        .expect("golden file is JSON");
    let (session, states) = run();
    assert_eq!(gold["packets"].as_u64().unwrap() as usize, states.len());

    let mut errors = Vec::new();
    for snap in gold["snapshots"].as_array().unwrap() {
        let n = snap["packet"].as_u64().unwrap() as usize;
        let got = serde_json::to_value(&states[n]).unwrap();
        same(&format!("packet {n}"), &snap["state"], &got, &mut errors);
    }
    same(
        "track",
        &gold["track"],
        &serde_json::to_value(session.track()).unwrap(),
        &mut errors,
    );

    if !errors.is_empty() {
        let shown: Vec<_> = errors.iter().take(30).collect();
        panic!("{} differences, first ones:\n{:#?}", errors.len(), shown);
    }
}

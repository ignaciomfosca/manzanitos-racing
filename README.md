# Manzanitos Racing

A live telemetry dashboard for Gran Turismo 7 on PS5. Made by Memph for La Pandilla Manzanita.

> Status: early development. The desktop app, the live receiver and two dashboard screens work.

## What it will do

- Read the live telemetry data that GT7 sends over your local network
- Show speed, RPM, gear, throttle, brake, tire and lap data in real time
- Run on a computer on the same network as your PS5

## Install the app (for friends)

1. Open the latest [Release](https://github.com/ignaciomfosca/manzanitos-racing/releases/latest) and download the file for your computer:
   - **Mac**: the `.dmg`. Open it and drag Manzanitos Racing to Applications.
   - **Windows**: the `-setup.exe`.
   - **Linux**: the `.AppImage` (updates itself) or the `.deb` / `.rpm`.
2. Turn on the PS5, open Gran Turismo 7, then open Manzanitos Racing. It finds the PS5 by itself.

The app is free and not signed with a paid certificate, so the first launch shows a warning:

- **Mac**: right-click the app, choose **Open**, then **Open** again. If macOS says the app "is damaged", run `xattr -cr "/Applications/Manzanitos Racing.app"` in Terminal once.
- **Windows**: on "Windows protected your PC", click **More info**, then **Run anyway**.
- If your computer asks whether the app may accept incoming network connections, press **Allow**. That is how the PS5 data comes in.

**Updates are automatic.** When a new version is out, the app asks "Install it now?" when it opens. Press **Update now** and it restarts with the new version in a few seconds, or **Later** to be asked next time. Nothing to download by hand.

The window title shows an address like `http://192.168.0.20:8000`: open it on a phone or tablet on the same Wi-Fi to see the dashboard there too. Every session is saved in **Documents/Manzanitos Racing/recordings**. The first time the app opens (and after each update) it asks how long to keep recordings; you can change it, and pick your tyre compound, with the **Settings** button. Finished recordings are compressed about 3 times smaller without losing anything.

## What you see

The dashboard shows gear, speed, RPM and shift lights, the lap clock with a live delta to your best lap, lap history, a track map drawn from your best lap, throttle and brake traces, tyre temperatures with lock-up and wheelspin warnings, G-force, fuel and top speed. Every value GT7 sends is listed in [docs/telemetry-fields.md](docs/telemetry-fields.md).

Switch screens with the tabs at the top:

- **Driver**: the main live screen.
- **Coach**: a second screen for the driver, big enough to read on a straight. Your delta to your best lap, the next corner with one tip from last time ("Throttle sooner: your exit was 5 km/h slower"), the corners where you lose the most time, a corner-by-corner color strip and your theoretical best.
- **Companion**: straight answers to the questions you ask yourself in a long race: laps to go (for example "10.5 laps, flag at the end of lap 20"), do I have enough fuel, how much to save per lap, which lap to pit on ("End of lap 14"), am I getting faster, how consistent am I, are my tyres OK. GT7 does not send tyre wear or other cars, so those are not shown.
- **Engineer**: what GT7's own screen does not show. A track map colored where you gained or lost time against your best lap, live sectors with your theoretical best and consistency, a card for the last corner (braking point, slowest speed, exit speed against your best), tyre temperature trends, lock-ups and wheelspins, how much TCS and ABS worked, fuel per lap and peak G.

**End session** shows a summary: best lap, theoretical best, average, consistency, every lap and the corners that cost you time. It also opens by itself when the car stands still for 30 seconds or the game stops sending data. **About** shows the version and lets you set a driver name, saved on that device only. There are no accounts: everything runs on your own computer and network.

## Work on the code

The app is a [Tauri](https://tauri.app) app: a small Rust program that uses the computer's own web view to show the dashboard page.

| Folder | What it is | Language |
|---|---|---|
| `dashboard/` | The screens | HTML, CSS, JavaScript |
| `backend/` | The engine: receive, decrypt, laps, engineer, web server. Also the `manzanitos` command line tool | Rust |
| `src-tauri/` | The desktop app: opens a window on the dashboard | Rust |
| `tests/recordings/` | Real PS5 recordings for offline work and tests | |

### One-time setup (Mac)

1. Xcode command line tools: `xcode-select --install`
2. Rust: follow [rustup.rs](https://rustup.rs) (one command in Terminal)
3. Node.js (only for the Tauri build tool): [nodejs.org](https://nodejs.org), then `npm install` in the project folder

Windows and Linux need a few more pieces, listed in [Tauri's prerequisites](https://tauri.app/start/prerequisites/).

### Everyday commands

| What | Command |
|---|---|
| Open the app, live from the PS5 | `npm run dev` |
| Open the app with two saved laps (no PS5 needed) | `npm run replay` |
| Dashboard in your browser instead of a window | `cargo run -p manzanitos` |
| Same, with the saved laps | `cargo run -p manzanitos -- --replay tests/recordings/sample-laps.bin` |
| Live numbers in the terminal | `cargo run -p manzanitos -- live` |
| Check a recording | `cargo run -p manzanitos -- replay recordings/<file>.bin --summary` |
| Run every check, like GitHub does | `scripts/check.sh` |
| Build the installer for this computer | `scripts/build.sh v0.1.0` |

While `npm run dev` or `cargo run` is open, changes to `dashboard/` show after a page reload (Cmd+R). Changes to Rust code need a restart. If the PS5 is not found, add its address (PS5 **Settings > Network > View Connection Status**): `cargo run -p manzanitos -- --ps5 192.168.0.104`. The command line tool saves recordings in `recordings/` and its settings in `manzanitos-settings.json`.

### How it works

- `backend/src/net.rs` sends a small "heartbeat" to the PS5 (UDP port 33739) every second. GT7 answers with about 60 packets a second on port 33740.
- Packets are encrypted with Salsa20. `backend/src/salsa20.rs` decrypts them.
- `backend/src/gt7.rs` knows where each value sits in the packet (speed, RPM, gear, tires, laps and more).
- `backend/src/session.rs` works out what GT7 does not send: lap clock, delta, lap history, track map, wheel slip, fuel per lap.
- `backend/src/engineer.rs` compares every lap to your best: mini-sectors, sectors, corners, aids and tyres.
- `backend/src/server.rs` serves the page in `dashboard/` and streams the data to it 30 times a second. The release build carries the page inside the program.
- `src-tauri/src/main.rs` starts all of that and opens the window.

The backend was first written in Python and moved to Rust for a smaller, faster app. `backend/tests/golden/` keeps what the Python version computed for the sample laps, and a test checks that the Rust version gives the same numbers.

### Auto-updates

Every Release also publishes `latest.json`, a small file that says "the newest version is 0.3.0, and here is where to download it for Mac, Windows and Linux". The app reads it each time it opens.

Each update file is **signed**, like a wax seal on a letter. The app only installs files sealed with the project's private key, so nobody else can send fake updates to your friends. The private key lives in two GitHub secrets (hidden settings only the Release workflow can read):

| Secret name | What goes in it |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | The private key: one long line of letters |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The password that unlocks it |

To add them: repository **Settings > Secrets and variables > Actions > New repository secret**, once per row. The matching public key (safe to share) is already in `src-tauri/tauri.conf.json`.

Keep a backup of both values in a password manager. If they are lost, new versions can't be signed, and everyone would need to download and install the app by hand once, from a new key.

## Branches and releases

| Branch | What it is | Who updates it |
|---|---|---|
| `develop` | Work in progress. All daily work goes here. | You, with every push or pull request |
| `main` | The last version released to friends. | Only the Release workflow |

Every push to `develop` and every pull request runs **Check** (`scripts/check.sh`). A green check means it passed; a red X means something is broken.

### How to release

1. In GitHub, open **Actions**, pick **Release** and press **Run workflow**.
2. Choose the bump:
   - `patch` for fixes (v0.1.0 to v0.1.1)
   - `minor` for new features (v0.1.1 to v0.2.0)
   - `major` for big milestones (v0.9.0 to v1.0.0)
3. Leave **Dry run** ticked to preview: it shows the version and notes and keeps the installers with the run for 7 days, but publishes nothing.
4. Run it again with **Dry run** unticked to publish. It checks the code, builds installers on Mac, Windows and Linux, moves `main` to `develop`, adds the version tag and creates a GitHub Release with the installers.

## Contributing

Ideas, bug reports and code are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how: fork, pull request into `develop`, Check, review.

## License

[MIT](LICENSE). You can use, modify and share this project freely.

## Disclaimer

This project is not affiliated with, endorsed by, or sponsored by Sony Interactive Entertainment or Polyphony Digital. Gran Turismo and PlayStation are trademarks of their respective owners.

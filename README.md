# Manzanitos Racing

A live telemetry dashboard for Gran Turismo 7 on PS5, made by and for the Manzanitos.

> Status: early development. The live receiver and a first dashboard screen work.

## What it will do

- Read the live telemetry data that GT7 sends over your local network
- Show speed, RPM, gear, throttle, brake, tire and lap data in real time
- Run on a computer on the same network as your PS5

## Try it: the dashboard

You need a Mac or PC on the same network as your PS5, with Python 3 (already on every Mac). No installs.

1. Turn on the PS5 and open Gran Turismo 7.
2. In the project folder, run:

   ```bash
   python3 backend/server.py
   ```

3. Your browser opens the dashboard at http://localhost:8000. A phone or tablet on the same Wi-Fi can open the other address it prints. Press Ctrl+C in Terminal to stop.

No PS5 nearby? Watch two saved laps instead:

```bash
python3 backend/server.py --replay tests/recordings/sample-laps.bin
```

The dashboard shows gear, speed, RPM and shift lights, the lap clock with a live delta to your best lap, lap history, a track map drawn from your best lap, throttle and brake traces, tyre temperatures with lock-up and wheelspin warnings, G-force, fuel and top speed. Every value GT7 sends is listed in [docs/telemetry-fields.md](docs/telemetry-fields.md).

Switch screens with the tabs at the top:

- **Driver**: the main live screen.
- **Engineer**: what GT7's own screen does not show. A track map colored where you gained or lost time against your best lap, live sectors with your theoretical best and consistency, a card for the last corner (braking point, slowest speed, exit speed against your best), tyre temperature trends, lock-ups and wheelspins, how much TCS and ABS worked, fuel per lap and peak G.

## Live data in your terminal

For a quick check without the browser, run `python3 backend/live.py`. It finds the PS5 by itself and prints speed, RPM, gear, throttle and brake while you drive. Press Ctrl+C to stop.

If either one cannot find the PS5, pass its address (PS5 **Settings > Network > View Connection Status**), for example `--ps5 192.168.0.104`. If your Mac asks whether Python may accept incoming connections, press **Allow**.

Every session is saved in `recordings/`. Play one back without the PS5:

```bash
python3 backend/replay.py recordings/<file>.bin
```

### How it works

- `backend/live.py` sends a small "heartbeat" to the PS5 (UDP port 33739) every second. GT7 answers with about 60 packets a second on port 33740.
- Packets are encrypted with Salsa20. `backend/salsa20.py` decrypts them in plain Python.
- `backend/gt7.py` knows where each value sits in the packet (speed, RPM, gear, tires, laps and more).
- `backend/session.py` works out what GT7 does not send: lap clock, delta, lap history, track map, wheel slip, fuel per lap.
- `backend/engineer.py` compares every lap to your best: mini-sectors, sectors, corners, aids and tyres.
- `backend/server.py` serves the page in `dashboard/` and streams the data to it 30 times a second.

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
3. Leave **Dry run** ticked to preview: it shows the version and notes and keeps the zip with the run, but publishes nothing.
4. Run it again with **Dry run** unticked to publish. It checks the code, moves `main` to `develop`, adds the version tag and creates a GitHub Release with a zip your friends can download.

## License

[MIT](LICENSE). You can use, modify and share this project freely.

## Disclaimer

This project is not affiliated with, endorsed by, or sponsored by Sony Interactive Entertainment or Polyphony Digital. Gran Turismo and PlayStation are trademarks of their respective owners.

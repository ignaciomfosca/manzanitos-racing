# Manzanitos Racing

A live telemetry dashboard for Gran Turismo 7 on PS5, made by and for the Manzanitos.

> Status: early development. Nothing to install yet.

## What it will do

- Read the live telemetry data that GT7 sends over your local network
- Show speed, RPM, gear, throttle, brake, tire and lap data in real time
- Run on a computer on the same network as your PS5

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

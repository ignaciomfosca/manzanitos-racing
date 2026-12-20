# Contributing to Manzanitos Racing

Thanks for helping. Manzanitos Racing is a free, open-source telemetry dashboard
for Gran Turismo 7, made by Memph for La Pandilla Manzanita. Anyone can suggest
a change. Memph reviews every change before it goes in.

## The short version

1. **Fork** the repo (your own copy on GitHub).
2. **Clone** your fork to your computer and make a branch.
3. Make your change and run `scripts/check.sh`.
4. Open a **pull request into `develop`** (not `main`).
5. GitHub runs **Check** on it. It must be green.
6. Memph reviews it, may ask for changes, and merges it.

## Step by step

### 1. Fork and clone

A fork is your own copy of the project on GitHub. You can change it freely
without touching the original.

1. Press **Fork** at the top right of the
   [project page](https://github.com/ignaciomfosca/manzanitos-racing).
2. Copy your fork to your computer and start a branch for your change:

   ```sh
   git clone https://github.com/YOUR-NAME/manzanitos-racing.git
   cd manzanitos-racing
   git checkout develop
   git checkout -b fix-fuel-card     # a short name that says what you change
   ```

3. Set up your computer once, as in the README, section
   [One-time setup](README.md#one-time-setup-mac).

### 2. Make your change

- Keep one pull request to one idea. A small fix is easier to review than a
  big mix of changes.
- Without a PS5 you can still test: `npm run replay` opens the app with two
  saved laps.
- Run every check, the same way GitHub does:

  ```sh
  scripts/check.sh
  ```

  It checks formatting, common mistakes and the tests. If it prints
  `Check passed.`, you are ready.

### 3. Open a pull request into `develop`

1. Push your branch to your fork: `git push -u origin fix-fuel-card`.
2. GitHub shows a **Compare & pull request** button. Press it.
3. Set **base** to `develop`. Pull requests into `main` are closed: `main` only
   changes when Memph publishes a release.
4. Fill in the form: what changed, why, and how you tested it.

### 4. Check and review

- **Check** runs by itself on every pull request. A green check means the code
  passed. A red X means something failed: open **Details** to see which step.
  If this is your first pull request, Check waits until Memph approves it to
  run. That is a safety rule for code from outside, not a problem with yours.
- Memph reads every pull request. Expect questions or change requests: that is
  normal. Push new commits to the same branch and the pull request updates.
- Nobody can merge into `develop` without a pull request and a green Check.

## Rules for what goes in

### License: MIT

The project is MIT licensed (see [LICENSE](LICENSE)). By opening a pull
request you agree that your change is shared under the MIT license too.

### Dependencies (libraries)

Only add libraries whose license works with MIT: **MIT, BSD, Apache 2.0, ISC**
or similar. Do not add libraries under **GPL, AGPL or LGPL**: they would force
the whole app to change its license. If you are not sure, ask in the pull
request before adding it.

### No Sony or Gran Turismo art

This is a fan project, not affiliated with Sony Interactive Entertainment or
Polyphony Digital. Do not add Sony, PlayStation or Gran Turismo logos, game
art, screenshots of the game, fonts or sounds taken from the game. Your own
drawings and data you recorded yourself are fine.

### No personal data

Recordings in `tests/recordings/` are only telemetry (speed, position and so
on). Do not add files with names, IP addresses, account details or anything
else personal.

## Using AI tools

AI tools (Claude, ChatGPT, Copilot and others) are welcome. Many changes in
this project are written with their help. Three rules:

1. **You are the author.** You answer for every line you send. Before you open
   the pull request, read the change, run it, and make sure you can explain
   what it does and why. "The AI wrote it" is not an answer in a review.
2. **Say so in the pull request.** Tick the "AI tools helped" box in the form
   and add one line on what they did, for example "Claude wrote the first
   version of the fuel calculation, I tested it on two recordings."
3. **No tool signatures in commits.** Do not add AI credit lines such as
   `Co-Authored-By: <an AI tool>` or "Generated with ..." to commit messages
   or pull request descriptions. The checkbox above is enough. AI agents that
   work on this repo follow the same rule, in [AGENTS.md](AGENTS.md).

## Ideas and bugs

Not ready to write code? Open an
[issue](https://github.com/ignaciomfosca/manzanitos-racing/issues) instead:
describe what you saw or what you would like, and add a screenshot if it helps.

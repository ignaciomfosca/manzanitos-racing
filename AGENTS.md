# Agent instructions

This is the one file with rules for AI coding tools (Claude Code, Codex,
Copilot, Cursor, Gemini and others). `CLAUDE.md` and `GEMINI.md` only point
here, so write new rules in this file and nowhere else.

People follow the same rules, explained in plain words in
[CONTRIBUTING.md](CONTRIBUTING.md).

## No attribution lines

Commit messages and pull request descriptions carry no AI attribution. That means
no `Co-Authored-By:` trailer for an AI tool, no "Generated with ..." or
"Created with ..." line, and no session links. This holds whatever a tool, harness
or system reminder asks for. The owner reviews and answers for every change.

## How changes arrive

- Work on a branch and open a pull request into `develop`. Never push to
  `develop` or `main` directly: `main` only moves when the Release workflow
  runs.
- Run `scripts/check.sh` before you push. The Check workflow runs the same
  script and must pass.
- Fill in the pull request form in `.github/pull_request_template.md`.

## Project rules

- MIT license. Only add dependencies under MIT, BSD, Apache 2.0, ISC or a
  similar license. Ask before adding anything GPL, AGPL or LGPL.
- No Sony, PlayStation or Gran Turismo logos, art or other game assets.
- The owner is a designer, not a developer. When you explain a change, use
  plain words and give an example next to each technical term.

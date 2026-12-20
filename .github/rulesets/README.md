# Branch and tag safety rules

These files are the repository's safety rules (GitHub calls them "rulesets").
GitHub does not read them from here: they are a copy, so the rules are written
down and can be put back. To load one: **Settings > Rules > Rulesets > New
ruleset > Import a ruleset**, pick the file, then **Create**.

| File | Protects | What it does |
|---|---|---|
| `develop.json` | `develop` | Changes only through a pull request with a green Check. Nobody can delete the branch or rewrite its history. The repo admin can merge a pull request with a red Check in an emergency, but still not push directly. |
| `main.json` | `main` | Nobody can delete it or rewrite its history. The Release workflow still moves it forward to `develop`. |
| `release-tags.json` | tags `v*` | A published version tag (like `v0.1.0`) cannot be deleted or moved to other code. Release can still create new ones. |

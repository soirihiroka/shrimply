# Contributing

Contributions of code, documentation, translations, and other improvements are welcome.

## Rust workspaces

- `core/crates/` contains the project format, protocol, shared media code, and Panko math. Its workspace is `core/Cargo.toml`.
- `editor/crates/` contains the editor, Ebi, rendering, and GPU backends. The root `Cargo.toml` builds the editors, and Ebi also has its own workspace.
- `project-server/crates/` contains the standalone project server. `make project-server-check` uses its workspace and lockfile under `project-server/`.

Keep the editor and server workspace versions in sync for project-server compatibility checks.

## AI Policy

AI-assisted contributions are welcome. AI disclosures are appreciated but not required.

You are responsible for understanding, reviewing, and testing everything you submit. If you cannot understand what your AI did after talking to it, nobody else will either, and the PR will be rejected.

## Translations

Interface translations live in [`core/crates/i18n/locales`](core/crates/i18n/locales). Preserve placeholders such as `%{count}` when translating strings.

Do **not** contribute to languages you are not fluent in. Maintainers can ask Claude or ChatGPT themselves.

## Spam

Submitting untested code, repeatedly reopening explicitly out-of-scope requests, and other spam behavior are not permitted. Maintainers will warn contributors when behavior is considered spam; repeated violations may result in a ban.

## Submission Terms

By submitting a contribution, you grant the project maintainers a perpetual, worldwide, irrevocable, royalty-free license to use, modify, sublicense, and distribute it under any license, now or in the future, without further permission or notice to you. You represent that you have the right to grant this license.

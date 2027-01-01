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

The editor and website use [the same language list](core/crates/i18n/languages.toml). Each entry specifies the language code, native name and text direction.

- Put editor labels in [the editor catalogs](core/crates/i18n/locales). For labels used on multiple surfaces, use [shared.toml](core/crates/i18n/locales/shared.toml) and reference the key in the website catalog’s `shared` section.
- Translate site navigation and landing page copy in [ui.toml](docs/locales/ui.toml), Ebi Studio and example controls in [ebi.toml](docs/locales/ebi.toml), and Linux desktop metadata in [desktop.toml](packaging/linux/desktop.toml).
- Keep guide prose in [localized Markdown files](docs/locales). Use the editor’s wording for buttons and menu paths. Preserve commands, filenames and placeholders such as `%{count}` and `{count}`.

Do **not** contribute to languages you are not fluent in. Maintainers can ask Claude or ChatGPT themselves.

## Spam

Submitting untested code, repeatedly reopening explicitly out-of-scope requests, and other spam behavior are not permitted. Maintainers will warn contributors when behavior is considered spam; repeated violations may result in a ban.

## Submission Terms

By submitting a contribution, you grant the project maintainers a perpetual, worldwide, irrevocable, royalty-free license to use, modify, sublicense, and distribute it under any license, now or in the future, without further permission or notice to you. You represent that you have the right to grant this license.

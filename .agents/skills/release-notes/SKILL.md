---
name: release-notes
description: >-
  Write consistent user-facing release notes for pull requests promoting dev to
  main (Shrimply Tumbleweed). Use when opening, updating, or reviewing a PR
  targeting main or drafting Tumbleweed release notes.
---

# Tumbleweed Release Notes

Pull requests targeting `main` require user-facing release notes in the PR description. CI validates this automatically, and the notes are published as the GitHub Release body when `main` builds.

Before promoting to `main`, increase `workspace.package.version` in the root `Cargo.toml` above the version on `main`. A patch bump is enough. Set the same version in `project-server/Cargo.toml`, update both lockfiles and increment `versionCode` in `packaging/android/app/build.gradle.kts` with the bump. Dev builds can keep the same version.

## Format

Use only the `## Release Notes` section for the PR description. Keep personal hardware, device names, network addresses, local paths, benchmark results and QA narratives out of public PRs, comments and releases. Report test results privately to the user. Mention platform or hardware support only when describing a product feature or requirement.

Use only the applicable subsections from this list. Group related command-line changes in a single **CLI** bullet under the relevant change type. Never create a separate CLI section.

```markdown
## Release Notes

Optional one-sentence summary of the release.

### Highlights
- **Feature name:** Short user-facing summary of a major addition.

### Added
- Support for ...

### Changed
- Improved ...

### Fixed
- Fixed an issue where ...

### Breaking Changes
- Describe the breaking change and any required user action.
```

## Style

- **Write for users, not Git history:** Describe visible features, fixes, and packaging changes—not internal refactors, file paths, symbol names, or commit hashes.
- **Keep bullets concise:** One bullet per user-visible change; group related fixes together.
- **Call out platform-specific changes** with a bold prefix (e.g., `**macOS:** ...`, `**Android:** ...`).
- **Skip non-user noise:** Omit CI/cache changes, formatting, lint fixes, and dead-code cleanup.
- **No placeholders:** Never leave empty sections, `TBD`, `TODO`, or `N/A`.

## Validation

Verify the PR description passes the CI check locally:

```sh
python3 .github/scripts/release-notes.py check <<'EOF'
<paste PR description>
EOF
```

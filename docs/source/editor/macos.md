# macOS

## Requirements

- **OS:** macOS 15 or later.
- **Hardware:** Apple Silicon Mac.
- **Package manager:** [Homebrew](https://brew.sh).

## Install with Homebrew

Install Shrimply Tumbleweed (rolling builds from `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

To install Shrimply Dev (active development builds from `dev`) alongside Tumbleweed as `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

To update to the latest builds:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Platform notes

- Both casks remove macOS quarantine attributes automatically on install and
  upgrade (Shrimply is ad-hoc signed).
- Shrimply defaults to the Liquid Glass window style on macOS; change styles in
  **Settings → Appearance**.

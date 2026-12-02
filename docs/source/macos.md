# macOS

## Requirements

* **OS**: macOS 15 or later.
* **Hardware**: Apple Silicon Mac.
* **Package manager**: [Homebrew](https://brew.sh).

## Install and launch

Install Shrimply from the [Homebrew tap](https://github.com/soirihiroka/homebrew-tap), then launch it:

```console
$ brew install --cask soirihiroka/tap/shrimply
$ open -a Shrimply
```

You can also open Shrimply from your Applications folder.

Shrimply is ad-hoc signed. The cask automatically removes its quarantine
attribute on installation and upgrades, bypassing the Gatekeeper quarantine
check.

## Update

The tap tracks Dev releases with completed macOS builds:

```console
$ brew update
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Terminal command

To install the `shrimply` CLI on your `PATH`, open
Settings → Integrations and select <span class="guilabel">Install</span> next
to <span class="guilabel">CLI</span>. See [Agent Editing CLI](integrations/cli.md) for details.

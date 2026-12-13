# macOS

## Requirements

* **OS**: macOS 15 or later.
* **Hardware**: Apple Silicon Mac.
* **Package manager**: [Homebrew](https://brew.sh).

## Install

Both editions can be installed together. Nori defaults to Liquid Glass. Choose
another window style in **Settings → Appearance**.

### Nori

```console
$ brew install --cask soirihiroka/tap/shrimply-nori
```

### AppKit

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Shrimply is ad-hoc signed. The cask automatically removes its quarantine
attribute on installation and upgrades, bypassing the Gatekeeper quarantine
check.

## Files pane

The editor's **Files** pane is the project's media bin. Its two buttons sit
above the file list.

- **Search** (magnifying glass) opens a field in place. Type to filter the
  current project's files. The field's clear button resets the query and keeps
  the field open. Click **Search** again to close the field and show the full
  list.
- **Add** (plus) opens the media bin menu. Choose **Import File…** or **New
  Ebi File**.

### Liquid Glass appearance

On macOS 26 and later, the Search and Add buttons use Liquid Glass. The search
field uses the standard macOS control. Files fade as they scroll behind the
controls, and the scrollbar starts below them.

If the controls look opaque, check **System Settings → Accessibility → Display
→ Reduce transparency**. macOS increases the opacity of translucent
materials when this setting is on. On macOS 15, the controls use the standard
AppKit appearance. [Apple's display accessibility documentation](https://developer.apple.com/documentation/appkit/nsworkspace/accessibilitydisplayshouldreducetransparency)

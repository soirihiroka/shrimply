# GitHub Copilot

The GTK, Windows Qt, and macOS AppKit editors can show GitHub Copilot inline
suggestions when editing [property expressions](../../ebi/expressions.md).
In GTK, the clip inspector's **Code** tab also offers suggestions for
`.ebi` files imported into or linked from the project.

## Setup

1. Install the
   [GitHub Copilot language server](https://github.com/github/copilot-language-server-release#readme)
   so `copilot-language-server` is available on Shrimply's `PATH`.
2. Open **Settings → Integrations → GitHub Copilot** and choose **Log In**.
3. Enter the device code shown in Shrimply on the GitHub page that opens.

Shrimply restores a saved login automatically on later launches.

## Inline suggestions

Use the **Inline Suggestions** toggle under **GitHub Copilot** to turn
suggestions on or off while staying signed in. When enabled, Shrimply shares
the active expression and relevant Ebi reference text, or the active Ebi
file's source, with GitHub Copilot.

Suggestions appear at the end of a line:

- **Tab** — accept suggestion
- **Esc** — dismiss suggestion
- **Ctrl+Shift+Space** — request a suggestion manually

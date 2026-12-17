# GitHub Copilot

Shrimply can show GitHub Copilot inline suggestions when editing
[property expressions](../../ebi/expressions.md) and `.ebi` files in the clip
inspector's **Source** tab. Select **Preview** to see the animation and **Source** to return to the code.

## Setup

1. Open **Settings → Integrations → GitHub Copilot**.
2. If you see **Install**, choose it to download the standalone
   [GitHub Copilot language server](https://github.com/github/copilot-language-server-release#readme)
   from npm. Shrimply verifies the download and installs it for your user
   account. You can skip this step if Shrimply already finds
   `copilot-language-server` on your `PATH`.
3. Choose **Log In** and enter the device code shown in Shrimply on the
   GitHub page that opens.

The installer supports Linux, macOS and Windows on x64 and ARM64.
It runs without Node.js, npm or Bun installed.

Shrimply restores a saved login automatically on later launches.

## Inline suggestions

Use the **Inline Suggestions** toggle under **GitHub Copilot** to turn
suggestions on or off while staying signed in. When enabled, Shrimply shares
the active expression and relevant Ebi reference text, or the active Ebi
file's source, with GitHub Copilot.

Suggestions appear at the end of a line:

- <kbd>Tab</kbd>: accept suggestion
- <kbd>Esc</kbd>: dismiss suggestion
- <kbd>Ctrl+Shift+Space</kbd>: request a suggestion manually

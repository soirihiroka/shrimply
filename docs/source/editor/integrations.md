# Integrations

Shrimply integrates with external applications, codecs, and developer tools
configured under **Settings → Integrations**:

- **[Blender](integrations/blender.md)** — render `.blend` scenes directly on the timeline.
- **[Manim](integrations/manim.md)** — run ManimGL Python scenes and expose parameters in the inspector.
- **[Nonfree Codecs](integrations/nonfree-codecs.md)** — decode Blackmagic RAW (`.braw`) and RED (`.r3d`) clips and review nonfree GPU/codec terms.
- **[GitHub Copilot](integrations/copilot.md)** — inline suggestions for property expressions and standalone Ebi files in the GTK Code tab.
- **[CLI](cli.md)** — install `shrimply` and `ebi` commands onto your `PATH`.

## Source trust

Blender and Manim files can execute arbitrary code as your user account.
Shrimply prompts before inspecting or rendering a file you have not approved.
The choices are **Cancel**, **Trust N files**, and **Trust N folders**.

- **Trust N files** covers later edits at those exact paths.
- **Trust N folders** covers everything under those folders, including new files.

Approvals are stored in **Settings → Trusted Sources**, not in the project
file. Moving a file out of a trusted path triggers the prompt again.

Trust extends to anything that file imports or runs—this is not a sandbox.
Only approve files you control or whose authors you trust.

[Ebi](../ebi/quickstart.md) (`.ebi`) scenes run inside Ebi's bounded compiler
and do not execute arbitrary external programs.

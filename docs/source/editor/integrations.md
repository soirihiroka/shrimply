# Integrations

Configure external applications, AI backends, camera RAW decoders, and code
completions under **Settings → Integrations** (to install `shrimply` and `ebi`
on your `PATH`, see [CLI](cli.md)):

- [Paste media links](media.md#pasting-media-links) lets you import from YouTube and X with yt-dlp, or choose a download on Pixabay with a Chromium-based browser.
- [Blender](integrations/blender.md): render `.blend` scenes directly on video tracks and pick scenes, view layers, and cameras in the Inspector (local desktop projects only; not compatible with [Project Server](../servers/project-server.md)).
- [Manim](integrations/manim.md): run ManimGL Python scenes on the timeline and expose parameters as Inspector controls (local desktop projects only; not compatible with [Project Server](../servers/project-server.md)).
- [Nonfree Codecs](integrations/nonfree-codecs.md): decode RED R3D (`.r3d`) and Blackmagic RAW (`.braw`) clips on desktop.
- [Local AI](integrations/local-ai.md): speech transcription and synthesis, voice conversion, video and audio generation, SAM 2 segmentation, 3D camera tracking, and preview OCR via a self-hosted [Inference Server](../servers/compute-server.md).
- [Google AI](integrations/google-ai.md): cloud video and audio generation using a Google AI API key.
- [GitHub Copilot](integrations/copilot.md): inline completions for [property expressions](../ebi/expressions.md) and `.ebi` files in the Source editor.

## Source trust

Blender and Manim files execute code under your user account, so Shrimply asks
for approval before inspecting or rendering an untrusted path:

- **Trust N files** approves those exact file paths across future edits.
- **Trust N folders** approves everything under those folders, including newly created files.

Approvals are stored in **Settings → Trust** (Trusted Sources), not inside
`.shrimplydb` project files; moving a file out of a trusted path prompts again.
Trust applies to anything that file imports or runs. It is not a sandbox, so
only approve files you control or trust.

[Ebi](../ebi/quickstart.md) (`.ebi`) scenes run inside Ebi's bounded interpreter
without executing external programs.

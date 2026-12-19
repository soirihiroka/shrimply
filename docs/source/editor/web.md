# Web (Experimental)

The web editor is experimental and is not recommended for actual work. Use a native build for real projects.

## Requirements

- A desktop browser with WebGPU, WebCodecs, and hardware acceleration enabled (such as Chrome or Edge).

## Open in the browser

Open [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) or [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev) to try Shrimply in your browser without installing anything.

To prefer a discrete or integrated GPU on a multi-GPU system, open **Settings → Performance**, change the WebGPU power preference (High performance, Browser default, or Low power), and reload the tab.

## Saving projects

- **This browser** (default) keeps projects inside your current browser profile so you can reopen them on later visits. Clearing site data removes browser-saved projects.
- **Local file** reads and writes a `.shrimp` file on disk in browsers that support native file access.
- **Project Server** opens shared projects when connected to a [Project Server](../servers/project-server.md) in **Settings → Servers → Project Servers**.

Choose **Save As** to download a `.shrimp` backup copy to disk, and keep your source media files so you can relink them if you switch browsers or machines.

## Desktop-only features

- External process tools ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Nonfree Codecs](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md), and **Remove Silences**) require a desktop installation.
- Browser WebCodecs video encoders do not export transparent video tracks (use GIF or APNG for transparency, or export on desktop).

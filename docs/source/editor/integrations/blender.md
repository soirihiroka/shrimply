# Blender

On desktop, Shrimply uses a local Blender installation to inspect and render
`.blend` files directly on the timeline. Blender sources require approval before
inspection or rendering; see [Source trust](../integrations.md#source-trust).

Blender scenes work only in local desktop projects and are not compatible with
shared [Project Server](../../servers/project-server.md) projects or the
[web editor](../web.md). Because Blender runs locally and `.blend` files can
depend on external textures, linked libraries, and other files outside the
project server, render Blender scenes to media files before adding them to a
shared project.

## Setup

On macOS, Shrimply checks `/Applications/Blender.app/Contents/MacOS/Blender` by
default. To pick another installation (or set up Blender on Linux and Windows),
open **Settings → Integrations**, click **Choose…** under Blender, and select
the Blender executable. The selected Blender version must support your `.blend`
file (including compressed `.blend` files).

## Using a scene on the timeline

Drag a `.blend` file onto a video track or choose **Add → Import Media…**.
Select the clip to pick its scene, view layer, camera, and preview settings in
the Inspector.

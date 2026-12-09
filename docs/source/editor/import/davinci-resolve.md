# DaVinci Resolve import

Use **Open Project** in Shrimply to convert a DaVinci Resolve project (`.drp`) or timeline (`.drt`). Choose a destination for the converted `.shrimp` project. Keep the source files available at their original paths, or relink them in the Shrimply media bin after import.

In Resolve, export a `.drp` from the Project Manager or export the selected timeline as a DaVinci Resolve Timeline file (`.drt`). For a project with several timelines, Shrimply uses the active timeline when the export identifies it and the first timeline otherwise. Export individual `.drt` files to choose which timelines to import.

Native import preserves the timeline frame rate and canvas, video and audio tracks, cut positions relative to the timeline start, source trims, file references, and supported compound clips and nested timelines. Shrimply can preserve an offline file reference for later relinking. Review the conversion warnings for skipped clips, overlap handling, or approximated timing.

Resolve's editing and finishing features have limited interchange. Native import approximates retimes at normal speed and omits transitions, Fusion titles and effects, grades, subtitles, clip markers, and Fairlight routing. For a timeline export, Shrimply also accepts [OpenTimelineIO](otio.md), [modern Final Cut Pro XML](final-cut-pro.md), and legacy Final Cut Pro XML (`.xml`).

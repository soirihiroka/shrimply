# DaVinci Resolve import

Use **Open Project** in Shrimply to convert a DaVinci Resolve project (`.drp`) or timeline (`.drt`). Choose a destination for the converted `.shrimp` project. Keep the source files available at their original paths, or relink them in the Shrimply media bin after import.

In Resolve, export a `.drp` from the Project Manager or export the selected timeline as a DaVinci Resolve Timeline file (`.drt`). For a project with several timelines, Shrimply uses the active timeline when the export identifies it and the first timeline otherwise. Export individual `.drt` files to choose which timelines to import.

Native import preserves the timeline frame rate and canvas, video and audio tracks, cut positions relative to the timeline start, source trims, file references, and supported compound clips and nested timelines. Shrimply can preserve an offline file reference for later relinking. Review the conversion warnings for skipped clips, overlap handling, or approximated timing.

Resolve's editing and finishing features have limited interchange. Native import approximates retimes at normal speed and omits transitions, Fusion titles and effects, grades, subtitles, clip markers, and Fairlight routing. For a timeline export, Shrimply also accepts [OpenTimelineIO](otio.md), [modern Final Cut Pro XML](final-cut-pro.md), and legacy Final Cut Pro XML (`.xml`).

## Final Cut Pro grading round trip

1. In Final Cut Pro, select the project and choose **File > Export XML**. Use the [FCPXML format](final-cut-pro.md) for the handoff.
2. In Resolve, import the FCPXML as a timeline, relink the original media if needed, and grade the edit.
3. In Resolve's Deliver page, use the Final Cut Pro round-trip preset to render individual graded clips and export the corresponding XML.
4. Import the returned XML in Final Cut Pro to finish the round trip, or open it in Shrimply to continue editing there. Keep the individually rendered clips with the XML so the edit uses the graded media.

See [Blackmagic Design's Colorist Guide](https://documents.blackmagicdesign.com/UserManuals/DaVinci-Resolve-20-Colorist-Guide.pdf?_v=1757574010000#page=451).

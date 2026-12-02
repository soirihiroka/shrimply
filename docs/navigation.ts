export const sections = [
  { title: "Start here", pages: ["getting-started", "linux", "macos", "windows", "android"] },
  { title: "Editing", pages: ["guides/editor", "guides/media", "guides/modifiers", "guides/expressions", "guides/export"] },
  { title: "Compute and automation", pages: ["server/index", "integrations/cli"] },
  { title: "Ebi", pages: ["ebi/index"] },
  { title: "Project information", pages: ["security", "licenses", "development"] },
];

export const children: Record<string, string[]> = {
  "guides/media": ["guides/blender", "guides/kdenlive-import", "guides/manim"],
  "guides/expressions": ["guides/from-after-effects", "guides/lip-sync"],
  "server/index": [
    "server/transcription", "server/text-to-speech", "server/video-segmentation",
    "server/voice-conversion", "server/camera-tracking", "server/video-generation",
  ],
  "ebi/index": [
    "ebi/quickstart", "ebi/layout-and-animation", "ebi/language",
    "ebi/scrolling", "ebi/text-wrapping", "ebi/code-view", "ebi/data-and-charts",
    "ebi/dataframes", "ebi/images-and-textures", "ebi/colors", "ebi/curves",
    "ebi/functions", "ebi/cli", "ebi/editor-and-presenter", "ebi/editor-setup",
    "ebi/voxels",
  ],
};

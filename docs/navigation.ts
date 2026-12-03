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
    "ebi/quickstart", "ebi/language", "ebi/functions", "ebi/signals",
    "ebi/cli", "ebi/editor-and-presenter", "ebi/editor-setup",
    "ebi/components", "ebi/data-and-charts",
  ],
  "ebi/components": [
    "ebi/layout", "ebi/shapes", "ebi/text-wrapping", "ebi/images-and-textures", "ebi/shaders",
    "ebi/layout-and-animation", "ebi/curves", "ebi/colors",
    "ebi/scrolling", "ebi/code-view", "ebi/voxels",
  ],
  "ebi/data-and-charts": ["ebi/dataframes", "ebi/charts"],
};

export function pageTree(id: string): string[] {
  return [id, ...(children[id] ?? []).flatMap(pageTree)];
}

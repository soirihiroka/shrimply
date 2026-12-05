const platformPages = ["editor/linux", "editor/macos", "editor/windows", "editor/android"];
const mediaGuides = ["editor/blender", "editor/kdenlive-import", "editor/manim"];
const computeFeatures = [
  "compute/transcription", "compute/text-to-speech", "compute/video-segmentation",
  "compute/voice-conversion", "compute/camera-tracking", "compute/video-generation",
];
const extraPages = ["extra/licenses", "extra/security", "extra/development"];

export const sections = [
  { title: "Editor", pages: ["editor/install", "editor/index", "editor/media", "editor/modifiers", "editor/export", "editor/cli", "editor/development"] },
  { title: "Compute", pages: ["compute/install", ...computeFeatures, "compute/development"] },
  { title: "Collaboration", pages: ["collaboration/install", "collaboration/index", "collaboration/development"] },
  { title: "Ebi", pages: [
    "ebi/quickstart", "ebi/language-basics", "ebi/advanced-language",
    "ebi/components", "ebi/expressions", "ebi/cli", "ebi/presenter", "ebi/editor-setup", "ebi/development",
  ] },
  { title: "Extra", pages: extraPages },
];

export const children: Record<string, string[]> = {
  "editor/install": platformPages,
  "editor/media": mediaGuides,
  "ebi/language-basics": ["ebi/language", "ebi/functions", "ebi/signals"],
  "ebi/advanced-language": ["ebi/dataframes", "ebi/queries", "ebi/shaders"],
  "ebi/expressions": ["ebi/from-after-effects", "ebi/lip-sync"],
  "ebi/editor-setup": ["ebi/editor-setup/vscode", "ebi/editor-setup/zed", "ebi/editor-setup/neovim", "ebi/editor-setup/language-server"],
  "ebi/components": [
    "ebi/layout", "ebi/shapes", "ebi/scene-3d", "ebi/charts", "ebi/text-wrapping", "ebi/images-and-textures",
    "ebi/layout-and-animation", "ebi/curves", "ebi/colors",
    "ebi/scrolling", "ebi/code", "ebi/tex",
  ],
  "ebi/charts": ["ebi/charts/functions-and-data", "ebi/charts/plot", "ebi/charts/flow-fields", "ebi/charts/vector-fields", "ebi/charts/distributions"],
  "ebi/images-and-textures": [
    "ebi/images-and-textures/remote-images",
    "ebi/images-and-textures/video",
    "ebi/images-and-textures/filters",
    "ebi/images-and-textures/masks-and-layers",
  ],
};

export const movedPages = new Map([
  ["getting-started", "index"],
  ["guides/editor", "editor/index"],
  ["integrations/cli", "editor/cli"],
  ["editor/build-from-source", "editor/development"],
  ["server/index", "compute/install"],
  ["compute/index", "compute/install"],
  ["ebi/index", "ebi/quickstart"],
  ["ebi/code-view", "ebi/code"],
  ["ebi/editor-and-presenter", "ebi/presenter"],
  ["ebi/data-and-charts", "ebi/queries"],
  ["ebi/charts/3d-plots", "ebi/charts/plot"],
  ...[...platformPages, ...extraPages].map((page) => [page.split("/")[1], page]),
  ...[
    "editor/media", "editor/modifiers", "editor/export", ...mediaGuides,
    "ebi/expressions", ...children["ebi/expressions"],
  ].map((page) => ["guides/" + page.split("/")[1], page]),
  ...computeFeatures.map((page) => [page.replace(/^compute\//, "server/"), page]),
] as [string, string][]);

export function pageTree(id: string): string[] {
  return [id, ...(children[id] ?? []).flatMap(pageTree)];
}

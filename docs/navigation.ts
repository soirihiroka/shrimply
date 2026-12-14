import type { SectionKey } from "./locales";

const platformPages = ["editor/linux", "editor/macos", "editor/windows", "editor/android"];
const legacyComputeFeatures = [
  "transcription", "text-to-speech", "video-segmentation",
  "voice-conversion", "camera-tracking", "video-generation",
];

export const sections = [
  {
    key: "editor" as SectionKey,
    pages: ["editor/install", "editor/index", "editor/import", "editor/integrations", "editor/development"],
  },
  {
    key: "ebi" as SectionKey,
    pages: [
      "ebi/quickstart", "ebi/syntax", "ebi/variables", "ebi/functions", "ebi/types",
      "ebi/elements", "ebi/animation", "ebi/expressions",
      "ebi/cli", "ebi/presenter", "ebi/editor-setup", "ebi/development",
    ],
  },
  {
    key: "computeServer" as SectionKey,
    pages: ["compute-server/install", "compute-server/index", "compute-server/licenses", "compute-server/development"],
  },
  {
    key: "projectServer" as SectionKey,
    pages: ["project-server/install", "project-server/index", "project-server/development"],
  },
  {
    key: "project" as SectionKey,
    pages: ["contributing", "licenses"],
  },
];

export const children: Record<string, string[]> = {
  "editor/install": platformPages,
  "editor/import": [
    "editor/import/kdenlive",
    "editor/import/otio",
    "editor/import/premiere",
    "editor/import/final-cut-pro",
    "editor/import/davinci-resolve",
  ],
  "editor/integrations": [
    "editor/integrations/blender",
    "editor/integrations/manim",
    "editor/integrations/nonfree-codecs",
    "editor/integrations/copilot",
    "editor/cli",
  ],
  "ebi/types": [
    "ebi/types/collections",
    "ebi/types/dataframes-and-sql",
    "ebi/types/colors",
    "ebi/types/curves",
    "ebi/types/textures",
  ],
  "ebi/elements": [
    "ebi/elements/box",
    "ebi/elements/text",
    "ebi/elements/shapes",
    "ebi/elements/media",
    "ebi/code",
    "ebi/elements/tex",
    "ebi/elements/charts",
    "ebi/elements/scene-3d",
  ],
  "ebi/elements/charts": [
    "ebi/elements/charts/functions-and-data",
    "ebi/elements/charts/distributions",
    "ebi/elements/charts/3d-plots",
  ],
  "ebi/expressions": ["ebi/lip-sync", "ebi/from-after-effects"],
  "ebi/editor-setup": [
    "ebi/editor-setup/vscode",
    "ebi/editor-setup/zed",
    "ebi/editor-setup/neovim",
    "ebi/editor-setup/language-server",
  ],
};

export const movedPages = new Map<string, string>([
  ["getting-started", "index"],
  ["guides/editor", "editor/index"],
  ["integrations/cli", "editor/cli"],
  ["editor/build-from-source", "editor/development"],
  ["editor/media", "editor/index"],
  ["editor/modifiers", "editor/index"],
  ["editor/export", "editor/index"],
  ["guides/media", "editor/index"],
  ["guides/modifiers", "editor/index"],
  ["guides/export", "editor/index"],
  ["editor/blender", "editor/integrations/blender"],
  ["guides/blender", "editor/integrations/blender"],
  ["editor/manim", "editor/integrations/manim"],
  ["guides/manim", "editor/integrations/manim"],
  ["editor/kdenlive-import", "editor/import/kdenlive"],
  ["guides/kdenlive-import", "editor/import/kdenlive"],
  ...platformPages.map((page): [string, string] => [page.split("/")[1], page]),
  ["server/index", "compute-server/install"],
  ["compute/index", "compute-server/install"],
  ["compute/install", "compute-server/install"],
  ["compute/development", "compute-server/development"],
  ...legacyComputeFeatures.flatMap((feature): [string, string][] => [
    ["compute/" + feature, "compute-server/index"],
    ["server/" + feature, "compute-server/index"],
  ]),
  ["collaboration/install", "project-server/install"],
  ["collaboration/index", "project-server/index"],
  ["collaboration/development", "project-server/development"],
  ["ebi/index", "ebi/quickstart"],
  ["ebi/language-basics", "ebi/syntax"],
  ["ebi/language", "ebi/syntax"],
  ["ebi/signals", "ebi/variables"],
  ["ebi/advanced-language", "ebi/types/dataframes-and-sql"],
  ["ebi/dataframes", "ebi/types/dataframes-and-sql"],
  ["ebi/queries", "ebi/types/dataframes-and-sql"],
  ["ebi/data-and-charts", "ebi/types/dataframes-and-sql"],
  ["ebi/shaders", "ebi/functions"],
  ["ebi/colors", "ebi/types/colors"],
  ["ebi/curves", "ebi/types/curves"],
  ["ebi/images-and-textures", "ebi/types/textures"],
  ["ebi/images-and-textures/remote-images", "ebi/types/textures"],
  ["ebi/images-and-textures/filters", "ebi/types/textures"],
  ["ebi/images-and-textures/masks-and-layers", "ebi/types/textures"],
  ["ebi/components", "ebi/elements"],
  ["ebi/layout", "ebi/elements/box"],
  ["ebi/scrolling", "ebi/elements/box"],
  ["ebi/text-wrapping", "ebi/elements/text"],
  ["ebi/shapes", "ebi/elements/shapes"],
  ["ebi/video", "ebi/elements/media"],
  ["ebi/code-view", "ebi/code"],
  ["ebi/tex", "ebi/elements/tex"],
  ["ebi/charts", "ebi/elements/charts"],
  ["ebi/charts/functions-and-data", "ebi/elements/charts/functions-and-data"],
  ["ebi/charts/distributions", "ebi/elements/charts/distributions"],
  ["ebi/charts/plot", "ebi/elements/charts/3d-plots"],
  ["ebi/charts/3d-plots", "ebi/elements/charts/3d-plots"],
  ["ebi/charts/flow-fields", "ebi/elements/charts/3d-plots"],
  ["ebi/charts/vector-fields", "ebi/elements/charts/3d-plots"],
  ["ebi/scene-3d", "ebi/elements/scene-3d"],
  ["ebi/layout-and-animation", "ebi/animation"],
  ["ebi/editor-and-presenter", "ebi/presenter"],
  ["guides/expressions", "ebi/expressions"],
  ["guides/from-after-effects", "ebi/from-after-effects"],
  ["guides/lip-sync", "ebi/lip-sync"],
  ["extra/licenses", "licenses"],
  ["extra/security", "editor/integrations"],
  ["security", "editor/integrations"],
  ["extra/development", "contributing"],
  ["development", "contributing"],
]);

export function pageTree(id: string): string[] {
  return [id, ...(children[id] ?? []).flatMap(pageTree)];
}

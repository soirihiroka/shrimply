import type { SectionKey } from "./locales";

export const sections: readonly { key: SectionKey; pages: readonly string[] }[] = [
  {
    key: "editor",
    pages: [
      "editor/install",
      "editor/index",
      "editor/media",
      "editor/timeline",
      "editor/transitions",
      "editor/effects",
      "editor/export",
      "editor/import",
      "editor/integrations",
      "editor/cli",
      "editor/development",
    ],
  },
  {
    key: "ebi",
    pages: [
      "ebi/quickstart",
      "ebi/syntax",
      "ebi/layout",
      "ebi/graphics",
      "ebi/elements",
      "ebi/charts",
      "ebi/animation",
      "ebi/expressions",
      "ebi/cli",
      "ebi/editor-setup",
      "ebi/development",
    ],
  },
  {
    key: "servers",
    pages: ["servers/index", "servers/project-server", "servers/compute-server", "servers/development"],
  },
  {
    key: "project",
    pages: ["contributing", "licenses"],
  },
];

export const children: Record<string, string[]> = {
  "editor/install": ["editor/linux", "editor/macos", "editor/windows", "editor/android", "editor/web"],
  "editor/import": [
    "editor/import/premiere",
    "editor/import/final-cut-pro",
    "editor/import/davinci-resolve",
    "editor/import/vegas",
    "editor/import/kdenlive",
    "editor/import/otio",
  ],
  "editor/integrations": [
    "editor/integrations/blender",
    "editor/integrations/manim",
    "editor/integrations/nonfree-codecs",
    "editor/integrations/local-ai",
    "editor/integrations/google-ai",
    "editor/integrations/copilot",
  ],
  "ebi/syntax": ["ebi/variables", "ebi/functions", "ebi/types"],
  "ebi/types": ["ebi/types/collections", "ebi/types/dataframes-and-sql", "ebi/types/curves"],
  "ebi/layout": ["ebi/layout/text", "ebi/code", "ebi/layout/tex"],
  "ebi/graphics": ["ebi/graphics/materials-and-effects", "ebi/graphics/textures", "ebi/graphics/shaders"],
  "ebi/elements": ["ebi/elements/shapes", "ebi/elements/media", "ebi/elements/scenes"],
  "ebi/charts": ["ebi/charts/functions-and-data", "ebi/charts/distributions", "ebi/charts/3d-plots"],
  "ebi/expressions": ["ebi/lip-sync", "ebi/from-after-effects"],
  "ebi/cli": ["ebi/presenter"],
  "ebi/editor-setup": [
    "ebi/editor-setup/vscode",
    "ebi/editor-setup/zed",
    "ebi/editor-setup/neovim",
    "ebi/editor-setup/language-server",
  ],
};

export function pageTree(id: string): string[] {
  return [id, ...(children[id] ?? []).flatMap(pageTree)];
}

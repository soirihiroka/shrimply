import type { SectionKey } from "./locales";

export const sections: readonly { key: SectionKey; pages: readonly string[] }[] = [
  {
    key: "editor",
    pages: ["editor/install", "editor/index", "editor/import", "editor/integrations", "editor/development"],
  },
  {
    key: "ebi",
    pages: [
      "ebi/quickstart", "ebi/syntax", "ebi/variables", "ebi/functions", "ebi/types",
      "ebi/elements", "ebi/animation", "ebi/expressions",
      "ebi/cli", "ebi/presenter", "ebi/editor-setup", "ebi/development",
    ],
  },
  {
    key: "computeServer",
    pages: ["compute-server/install", "compute-server/index", "compute-server/licenses", "compute-server/development"],
  },
  {
    key: "projectServer",
    pages: ["project-server/install", "project-server/index", "project-server/development"],
  },
  {
    key: "project",
    pages: ["contributing", "licenses"],
  },
];

export const children: Record<string, string[]> = {
  "editor/install": ["editor/linux", "editor/macos", "editor/windows", "editor/android"],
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

export function pageTree(id: string): string[] {
  return [id, ...(children[id] ?? []).flatMap(pageTree)];
}

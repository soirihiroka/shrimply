export type LocalWatchMode = "observer" | "poll";

export type LocalWorkerRequest =
  | { type: "start"; dir: FileSystemDirectoryHandle; hidden: boolean }
  | { type: "visibility"; hidden: boolean }
  | { type: "write"; id: number; path: string; bytes: Uint8Array }
  | { type: "remove"; id: number; path: string }
  | { type: "rename"; id: number; from: string; to: string; bytes: Uint8Array };

export type LocalWorkerResponse =
  | { type: "snapshot"; entries: [string, Uint8Array][]; mode: LocalWatchMode }
  | { type: "diff"; changed: [string, Uint8Array][]; deleted: string[] }
  | { type: "mode"; mode: LocalWatchMode }
  | { type: "ack"; id: number }
  | { type: "error"; id?: number; message: string };

const ignoredLocalNames = new Set(["node_modules", "target", "__pycache__"]);

export function isIgnoredLocalSegment(name: string) {
  return !name || name.startsWith(".") || name.endsWith(".crswap") || ignoredLocalNames.has(name);
}

export function normalizePath(raw: string): string | null {
  const cleaned = raw.trim().replaceAll("\\", "/").replace(/^\/+|\/+$/g, "");
  if (!cleaned) return null;
  const parts: string[] = [];
  for (const part of cleaned.split("/")) {
    if (!part || part === ".") continue;
    if (part === "..") return null;
    parts.push(part);
  }
  return parts.length ? parts.join("/") : null;
}

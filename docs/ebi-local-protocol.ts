export type LocalWatchMode = "observer" | "poll";

export type LocalWorkerRequest =
  | { type: "start"; gen: number; dir: FileSystemDirectoryHandle; hidden: boolean }
  | { type: "stop" }
  | { type: "visibility"; hidden: boolean }
  | { type: "sync"; gen: number }
  | { type: "write"; gen: number; id: number; path: string; bytes: Uint8Array }
  | { type: "remove"; gen: number; id: number; path: string }
  | { type: "rename"; gen: number; id: number; from: string; to: string; bytes: Uint8Array };

export type LocalWorkerResponse =
  | { type: "snapshot"; gen: number; entries: [string, Uint8Array][]; mode: LocalWatchMode }
  | { type: "diff"; gen: number; changed: [string, Uint8Array][]; deleted: string[] }
  | { type: "mode"; gen: number; mode: LocalWatchMode }
  | { type: "ack"; gen: number; id: number }
  | { type: "error"; gen: number; id?: number; message: string };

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

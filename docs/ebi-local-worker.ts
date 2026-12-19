import {
  isIgnoredLocalSegment,
  normalizePath,
  type LocalWatchMode,
  type LocalWorkerRequest,
  type LocalWorkerResponse,
} from "./ebi-local-protocol";

type LocalFileMeta = { lastModified: number; size: number };
type IterableDirectoryHandle = FileSystemDirectoryHandle & {
  entries(): AsyncIterableIterator<[string, FileSystemHandle]>;
};
type FileSystemChangeRecord = {
  root: FileSystemHandle;
  changedHandle: FileSystemHandle | null;
  relativePathComponents: string[];
  relativePathMovedFrom?: string[] | null;
  type: "appeared" | "disappeared" | "errored" | "modified" | "moved" | "unknown";
};
type FileSystemObserverInstance = {
  observe(root: FileSystemHandle, options?: { recursive?: boolean }): Promise<void>;
  disconnect(): void;
};
type FileSystemObserverCtor = new (
  callback: (records: FileSystemChangeRecord[], observer: FileSystemObserverInstance) => void,
) => FileSystemObserverInstance;

const workerScope = self as unknown as DedicatedWorkerGlobalScope & {
  FileSystemObserver?: FileSystemObserverCtor;
};

const observerDebounceMs = 120;
const basePollMs = 2500;
const maxPollMs = 15000;

function errorMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function post(message: LocalWorkerResponse, transfer: Transferable[] = []) {
  workerScope.postMessage(message, transfer);
}

async function collectHandles(
  dir: FileSystemDirectoryHandle,
  prefix: string,
  out: Map<string, FileSystemFileHandle>,
) {
  for await (const [name, handle] of (dir as IterableDirectoryHandle).entries()) {
    if (isIgnoredLocalSegment(name)) continue;
    const rel = prefix ? `${prefix}/${name}` : name;
    if (handle.kind === "file") {
      const normalized = normalizePath(rel);
      if (normalized) out.set(normalized, handle as FileSystemFileHandle);
    } else if (handle.kind === "directory") {
      await collectHandles(handle as FileSystemDirectoryHandle, rel, out);
    }
  }
}

async function resolveParentDir(
  root: FileSystemDirectoryHandle,
  path: string,
  create: boolean,
): Promise<{ dir: FileSystemDirectoryHandle; name: string } | null> {
  const parts = path.split("/");
  const name = parts.pop();
  if (!name) return null;
  let dir = root;
  for (const part of parts) {
    try {
      dir = await dir.getDirectoryHandle(part, { create });
    } catch (error) {
      if (!create && error instanceof DOMException && error.name === "NotFoundError") return null;
      throw error;
    }
  }
  return { dir, name };
}

async function writeFile(
  root: FileSystemDirectoryHandle,
  path: string,
  bytes: Uint8Array,
): Promise<LocalFileMeta> {
  const target = await resolveParentDir(root, path, true);
  if (!target) throw new Error(`Invalid file path: ${path}`);
  const handle = await target.dir.getFileHandle(target.name, { create: true });
  const writable = await handle.createWritable();
  try {
    await writable.write(bytes as BufferSource);
    await writable.close();
  } catch (error) {
    await writable.abort().catch(() => {});
    throw error;
  }
  const file = await handle.getFile();
  return { lastModified: file.lastModified, size: file.size };
}

async function removeFile(root: FileSystemDirectoryHandle, path: string) {
  const target = await resolveParentDir(root, path, false);
  if (!target) return;
  try {
    await target.dir.removeEntry(target.name);
  } catch (error) {
    if (error instanceof DOMException && error.name === "NotFoundError") return;
    throw error;
  }
}

let rootDir: FileSystemDirectoryHandle | undefined;
let observer: FileSystemObserverInstance | undefined;
let watchMode: LocalWatchMode = "poll";
let pageHidden = false;
let pollTimer = 0;
let syncTimer = 0;
let opChain: Promise<void> = Promise.resolve();

const knownFiles = new Map<string, LocalFileMeta>();
const recentOwnWrites = new Map<string, LocalFileMeta>();
const pendingTargetedPaths = new Set<string>();
let pendingFullScan = false;

function enqueue(task: () => Promise<void>, ackId?: number) {
  opChain = opChain.then(async () => {
    try {
      await task();
      if (ackId !== undefined) post({ type: "ack", id: ackId });
    } catch (error) {
      post({ type: "error", id: ackId, message: errorMessage(error) });
    }
  });
}

function scheduleNextPoll(lastDurationMs = 0) {
  clearTimeout(pollTimer);
  pollTimer = 0;
  if (!rootDir || watchMode !== "poll" || pageHidden) return;
  const delay = Math.max(basePollMs, Math.min(maxPollMs, Math.round(lastDurationMs * 10)));
  pollTimer = self.setTimeout(() => {
    pollTimer = 0;
    runPollCycle();
  }, delay);
}

function runPollCycle() {
  enqueue(async () => {
    const started = performance.now();
    try {
      await syncFull();
    } finally {
      scheduleNextPoll(performance.now() - started);
    }
  });
}

function emitDiff(changed: [string, Uint8Array][], deleted: string[]) {
  if (!changed.length && !deleted.length) return;
  const transfer: Transferable[] = changed.map(([, bytes]) => bytes.buffer);
  post({ type: "diff", changed, deleted }, transfer);
}

function markDeleted(path: string, deleted: string[]) {
  if (knownFiles.delete(path)) {
    recentOwnWrites.delete(path);
    deleted.push(path);
  }
  const prefix = path + "/";
  for (const existing of [...knownFiles.keys()]) {
    if (existing.startsWith(prefix)) {
      knownFiles.delete(existing);
      recentOwnWrites.delete(existing);
      deleted.push(existing);
    }
  }
}

async function readIfChanged(
  path: string,
  handle: FileSystemFileHandle,
  forceRead: boolean,
): Promise<Uint8Array | null> {
  let file: File;
  try {
    file = await handle.getFile();
  } catch {
    return null;
  }
  const own = recentOwnWrites.get(path);
  if (own && own.lastModified === file.lastModified && own.size === file.size) {
    recentOwnWrites.delete(path);
    knownFiles.set(path, own);
    return null;
  }
  const prev = knownFiles.get(path);
  const metaChanged = !prev || prev.lastModified !== file.lastModified || prev.size !== file.size;
  if (!metaChanged && !forceRead) return null;
  try {
    const bytes = new Uint8Array(await file.arrayBuffer());
    knownFiles.set(path, { lastModified: file.lastModified, size: file.size });
    recentOwnWrites.delete(path);
    return bytes;
  } catch {
    return null;
  }
}

async function syncFull(forceReadPaths?: ReadonlySet<string>) {
  const dir = rootDir;
  if (!dir) return;
  const handles = new Map<string, FileSystemFileHandle>();
  await collectHandles(dir, "", handles);

  const changed: [string, Uint8Array][] = [];
  const deleted: string[] = [];

  for (const [path, handle] of handles) {
    const bytes = await readIfChanged(path, handle, !!forceReadPaths?.has(path));
    if (bytes) changed.push([path, bytes]);
  }

  for (const path of [...knownFiles.keys()]) {
    if (!handles.has(path)) {
      knownFiles.delete(path);
      recentOwnWrites.delete(path);
      deleted.push(path);
    }
  }

  emitDiff(changed, deleted);
}

async function syncTargeted(paths: ReadonlySet<string>) {
  const dir = rootDir;
  if (!dir) return;
  const changed: [string, Uint8Array][] = [];
  const deleted: string[] = [];

  for (const path of paths) {
    let handle: FileSystemFileHandle | null = null;
    try {
      const target = await resolveParentDir(dir, path, false);
      if (target) handle = await target.dir.getFileHandle(target.name);
    } catch (error) {
      if (!(error instanceof DOMException && error.name === "NotFoundError")) {
        // Flush any already-applied changes before falling back to a full scan.
        emitDiff(changed, deleted);
        await syncFull(paths);
        return;
      }
    }
    if (!handle) {
      markDeleted(path, deleted);
      continue;
    }
    const bytes = await readIfChanged(path, handle, true);
    if (bytes) changed.push([path, bytes]);
  }

  emitDiff(changed, deleted);
}

function scheduleObserverSync(paths: Iterable<string>, fullScan: boolean) {
  if (!rootDir) return;
  for (const path of paths) pendingTargetedPaths.add(path);
  if (fullScan) pendingFullScan = true;
  clearTimeout(syncTimer);
  syncTimer = self.setTimeout(() => {
    syncTimer = 0;
    const targets = new Set(pendingTargetedPaths);
    const doFull = pendingFullScan;
    pendingTargetedPaths.clear();
    pendingFullScan = false;
    enqueue(() => (doFull ? syncFull(targets) : syncTargeted(targets)));
  }, observerDebounceMs);
}

async function startWatcher(dir: FileSystemDirectoryHandle): Promise<LocalWatchMode> {
  const ObserverCtor = workerScope.FileSystemObserver;
  if (typeof ObserverCtor === "function") {
    try {
      const nextObserver = new ObserverCtor((records) => {
        if (!rootDir) return;
        const touched: string[] = [];
        let relevant = false;
        let fullScan = false;
        let errored = false;
        for (const record of records) {
          if (record.type === "errored") {
            errored = true;
            continue;
          }
          if (record.type === "unknown") {
            relevant = true;
            fullScan = true;
            continue;
          }
          const parts = record.relativePathComponents ?? [];
          const movedFrom = record.relativePathMovedFrom ?? [];
          if (!parts.length && !movedFrom.length) {
            relevant = true;
            fullScan = true;
            continue;
          }
          const pathIgnored = !parts.length || parts.some(isIgnoredLocalSegment);
          const fromIgnored = !movedFrom.length || movedFrom.some(isIgnoredLocalSegment);
          if (pathIgnored && fromIgnored) continue;
          relevant = true;
          if (record.type === "moved" || record.changedHandle?.kind === "directory") {
            fullScan = true;
          }
          if (!pathIgnored) {
            const normalized = normalizePath(parts.join("/"));
            if (normalized) touched.push(normalized);
          }
          if (!fromIgnored) {
            const normalizedFrom = normalizePath(movedFrom.join("/"));
            if (normalizedFrom) touched.push(normalizedFrom);
          }
        }
        if (errored) {
          nextObserver.disconnect();
          observer = undefined;
          watchMode = "poll";
          post({ type: "mode", mode: "poll" });
          runPollCycle();
          return;
        }
        if (relevant) scheduleObserverSync(touched, fullScan);
      });
      await nextObserver.observe(dir, { recursive: true });
      observer = nextObserver;
      return "observer";
    } catch {
      // Fall through to gentle adaptive polling inside this worker.
    }
  }
  return "poll";
}

workerScope.addEventListener("message", (event: MessageEvent<LocalWorkerRequest>) => {
  const msg = event.data;
  if (msg.type === "visibility") {
    pageHidden = msg.hidden;
    if (pageHidden) {
      clearTimeout(pollTimer);
      pollTimer = 0;
    } else if (rootDir) {
      runPollCycle();
    }
    return;
  }
  async function writeTracked(path: string, bytes: Uint8Array) {
    if (!rootDir) return;
    const meta = await writeFile(rootDir, path, bytes);
    knownFiles.set(path, meta);
    recentOwnWrites.set(path, meta);
  }

  async function removeTracked(path: string) {
    if (!rootDir) return;
    await removeFile(rootDir, path);
    knownFiles.delete(path);
    recentOwnWrites.delete(path);
  }

  if (msg.type === "start") {
    pageHidden = msg.hidden;
    enqueue(async () => {
      const handles = new Map<string, FileSystemFileHandle>();
      await collectHandles(msg.dir, "", handles);
      const entries: [string, Uint8Array][] = [];
      const transfer: Transferable[] = [];
      for (const [path, handle] of handles) {
        const bytes = await readIfChanged(path, handle, true);
        if (!bytes) continue;
        entries.push([path, bytes]);
        transfer.push(bytes.buffer);
      }
      rootDir = msg.dir;
      watchMode = await startWatcher(msg.dir);
      post({ type: "snapshot", entries, mode: watchMode }, transfer);
      scheduleNextPoll();
    });
    return;
  }
  if (msg.type === "write") {
    enqueue(() => writeTracked(msg.path, msg.bytes), msg.id);
    return;
  }
  if (msg.type === "remove") {
    enqueue(() => removeTracked(msg.path), msg.id);
    return;
  }
  if (msg.type === "rename") {
    enqueue(async () => {
      if (msg.from.toLowerCase() === msg.to.toLowerCase()) {
        await removeTracked(msg.from);
        await writeTracked(msg.to, msg.bytes);
      } else {
        await writeTracked(msg.to, msg.bytes);
        await removeTracked(msg.from);
      }
    }, msg.id);
  }
});

import { normalizePath, type LocalWatchMode, type LocalWorkerRequest, type LocalWorkerResponse } from "./ebi-local-protocol";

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

const ignoredLocalNames = new Set(["node_modules", "target", "__pycache__"]);
const observerDebounceMs = 120;
const basePollMs = 2500;
const maxPollMs = 15000;

function isIgnoredSegment(name: string) {
  return !name || name.startsWith(".") || name.endsWith(".crswap") || ignoredLocalNames.has(name);
}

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
    if (isIgnoredSegment(name)) continue;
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

let activeGen = 0;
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

function clearTimers() {
  clearTimeout(pollTimer);
  pollTimer = 0;
  clearTimeout(syncTimer);
  syncTimer = 0;
}

function stopSession() {
  activeGen++;
  observer?.disconnect();
  observer = undefined;
  clearTimers();
  rootDir = undefined;
  knownFiles.clear();
  recentOwnWrites.clear();
  pendingTargetedPaths.clear();
  pendingFullScan = false;
}

function enqueue(gen: number, task: () => Promise<void>, ackId?: number) {
  opChain = opChain.then(async () => {
    if (gen !== activeGen || !rootDir) return;
    try {
      await task();
      if (ackId !== undefined && gen === activeGen) {
        post({ type: "ack", gen, id: ackId });
      }
    } catch (error) {
      if (gen === activeGen) {
        post({ type: "error", gen, id: ackId, message: errorMessage(error) });
      }
    }
  });
}

function scheduleNextPoll(gen: number, lastDurationMs = 0) {
  clearTimeout(pollTimer);
  pollTimer = 0;
  if (gen !== activeGen || !rootDir || watchMode !== "poll" || pageHidden) return;
  const delay = Math.max(basePollMs, Math.min(maxPollMs, Math.round(lastDurationMs * 10)));
  pollTimer = self.setTimeout(() => {
    pollTimer = 0;
    enqueue(gen, async () => {
      const started = performance.now();
      await syncFull(gen, false);
      scheduleNextPoll(gen, performance.now() - started);
    });
  }, delay);
}

function emitDiff(gen: number, changed: [string, Uint8Array][], deleted: string[]) {
  if (gen !== activeGen || (!changed.length && !deleted.length)) return;
  const transfer: Transferable[] = changed.map(([, bytes]) => bytes.buffer);
  post({ type: "diff", gen, changed, deleted }, transfer);
}

async function syncFull(gen: number, forceReadPaths: ReadonlySet<string> | boolean = false) {
  const dir = rootDir;
  if (!dir || gen !== activeGen) return;
  const handles = new Map<string, FileSystemFileHandle>();
  await collectHandles(dir, "", handles);
  if (gen !== activeGen) return;

  const changed: [string, Uint8Array][] = [];
  const deleted: string[] = [];

  for (const [path, handle] of handles) {
    let file: File;
    try {
      file = await handle.getFile();
    } catch {
      continue;
    }
    const own = recentOwnWrites.get(path);
    if (own && own.lastModified === file.lastModified && own.size === file.size) {
      recentOwnWrites.delete(path);
      knownFiles.set(path, own);
      continue;
    }
    const prev = knownFiles.get(path);
    const isNew = !prev;
    const metaChanged = !prev || prev.lastModified !== file.lastModified || prev.size !== file.size;
    const forced = forceReadPaths === true || (forceReadPaths instanceof Set && forceReadPaths.has(path));
    if (!isNew && !metaChanged && !forced) continue;
    let bytes: Uint8Array;
    try {
      bytes = new Uint8Array(await file.arrayBuffer());
    } catch {
      continue;
    }
    if (gen !== activeGen) return;
    knownFiles.set(path, { lastModified: file.lastModified, size: file.size });
    recentOwnWrites.delete(path);
    changed.push([path, bytes]);
  }

  for (const path of [...knownFiles.keys()]) {
    if (!handles.has(path)) {
      knownFiles.delete(path);
      recentOwnWrites.delete(path);
      deleted.push(path);
    }
  }

  emitDiff(gen, changed, deleted);
}

async function syncTargeted(gen: number, paths: ReadonlySet<string>) {
  const dir = rootDir;
  if (!dir || gen !== activeGen) return;
  const changed: [string, Uint8Array][] = [];
  const deleted: string[] = [];

  for (const path of paths) {
    if (gen !== activeGen) return;
    let target: { dir: FileSystemDirectoryHandle; name: string } | null;
    try {
      target = await resolveParentDir(dir, path, false);
    } catch {
      await syncFull(gen, paths);
      return;
    }
    if (!target) {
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
      continue;
    }

    let handle: FileSystemFileHandle;
    try {
      handle = await target.dir.getFileHandle(target.name);
    } catch (error) {
      if (error instanceof DOMException && error.name === "NotFoundError") {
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
        continue;
      }
      // Directory appeared/changed or unexpected handle type: fall back to full scan.
      await syncFull(gen, paths);
      return;
    }

    let file: File;
    try {
      file = await handle.getFile();
    } catch {
      continue;
    }
    const own = recentOwnWrites.get(path);
    if (own && own.lastModified === file.lastModified && own.size === file.size) {
      recentOwnWrites.delete(path);
      knownFiles.set(path, own);
      continue;
    }
    let bytes: Uint8Array;
    try {
      bytes = new Uint8Array(await file.arrayBuffer());
    } catch {
      continue;
    }
    if (gen !== activeGen) return;
    knownFiles.set(path, { lastModified: file.lastModified, size: file.size });
    recentOwnWrites.delete(path);
    changed.push([path, bytes]);
  }

  emitDiff(gen, changed, deleted);
}

function scheduleObserverSync(gen: number, paths: Iterable<string>, fullScan: boolean) {
  if (gen !== activeGen || !rootDir) return;
  for (const path of paths) pendingTargetedPaths.add(path);
  if (fullScan) pendingFullScan = true;
  clearTimeout(syncTimer);
  syncTimer = self.setTimeout(() => {
    syncTimer = 0;
    const targets = new Set(pendingTargetedPaths);
    const doFull = pendingFullScan;
    pendingTargetedPaths.clear();
    pendingFullScan = false;
    enqueue(gen, () => (doFull ? syncFull(gen, targets) : syncTargeted(gen, targets)));
  }, observerDebounceMs);
}

async function startWatcher(dir: FileSystemDirectoryHandle, gen: number): Promise<LocalWatchMode> {
  const ObserverCtor = workerScope.FileSystemObserver;
  if (typeof ObserverCtor === "function") {
    try {
      const nextObserver = new ObserverCtor((records) => {
        if (gen !== activeGen || !rootDir) return;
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
          const pathIgnored = !parts.length || parts.some(isIgnoredSegment);
          const fromIgnored = !movedFrom.length || movedFrom.some(isIgnoredSegment);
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
          if (observer === nextObserver) observer = undefined;
          watchMode = "poll";
          post({ type: "mode", gen, mode: "poll" });
          enqueue(gen, async () => {
            const started = performance.now();
            await syncFull(gen, false);
            scheduleNextPoll(gen, performance.now() - started);
          });
          return;
        }
        if (relevant) scheduleObserverSync(gen, touched, fullScan);
      });
      await nextObserver.observe(dir, { recursive: true });
      if (gen !== activeGen) {
        nextObserver.disconnect();
        return "poll";
      }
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
  if (msg.type === "stop") {
    stopSession();
    return;
  }
  if (msg.type === "visibility") {
    pageHidden = msg.hidden;
    if (pageHidden) {
      clearTimeout(pollTimer);
      pollTimer = 0;
    } else if (rootDir) {
      const gen = activeGen;
      enqueue(gen, async () => {
        const started = performance.now();
        await syncFull(gen, false);
        if (watchMode === "poll") scheduleNextPoll(gen, performance.now() - started);
      });
    }
    return;
  }
  if (msg.type === "start") {
    stopSession();
    activeGen = msg.gen;
    rootDir = msg.dir;
    pageHidden = msg.hidden;
    const gen = msg.gen;
    const dir = msg.dir;
    enqueue(gen, async () => {
      const handles = new Map<string, FileSystemFileHandle>();
      await collectHandles(dir, "", handles);
      if (gen !== activeGen) return;
      const entries: [string, Uint8Array][] = [];
      const transfer: Transferable[] = [];
      for (const [path, handle] of handles) {
        try {
          const file = await handle.getFile();
          const bytes = new Uint8Array(await file.arrayBuffer());
          if (gen !== activeGen) return;
          entries.push([path, bytes]);
          transfer.push(bytes.buffer);
          knownFiles.set(path, { lastModified: file.lastModified, size: file.size });
        } catch {
          // Skip unreadable files.
        }
      }
      if (gen !== activeGen) return;
      watchMode = await startWatcher(dir, gen);
      if (gen !== activeGen) return;
      post({ type: "snapshot", gen, entries, mode: watchMode }, transfer);
      if (watchMode === "poll") scheduleNextPoll(gen);
    });
    return;
  }
  if (msg.type === "sync") {
    enqueue(msg.gen, () => syncFull(msg.gen, false));
    return;
  }
  if (msg.type === "write") {
    enqueue(msg.gen, async () => {
      const meta = await writeFile(rootDir!, msg.path, msg.bytes);
      if (msg.gen !== activeGen) return;
      knownFiles.set(msg.path, meta);
      recentOwnWrites.set(msg.path, meta);
    }, msg.id);
    return;
  }
  if (msg.type === "remove") {
    enqueue(msg.gen, async () => {
      await removeFile(rootDir!, msg.path);
      if (msg.gen !== activeGen) return;
      knownFiles.delete(msg.path);
      recentOwnWrites.delete(msg.path);
    }, msg.id);
    return;
  }
  if (msg.type === "rename") {
    enqueue(msg.gen, async () => {
      const meta = await writeFile(rootDir!, msg.to, msg.bytes);
      if (msg.gen !== activeGen) return;
      knownFiles.set(msg.to, meta);
      recentOwnWrites.set(msg.to, meta);
      await removeFile(rootDir!, msg.from);
      if (msg.gen !== activeGen) return;
      knownFiles.delete(msg.from);
      recentOwnWrites.delete(msg.from);
    }, msg.id);
  }
});

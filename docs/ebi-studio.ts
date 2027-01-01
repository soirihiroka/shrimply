/// <reference types="vite/client" />
import { tr } from "../editor/crates/ebi/web/messages";
import "./language-picker";
import { initDropdowns } from "./dropdown";
import { isIgnoredLocalSegment, normalizePath, type LocalWatchMode, type LocalWorkerRequest, type LocalWorkerResponse } from "./ebi-local-protocol";
import LocalFsWorker from "./ebi-local-worker?worker&inline";
import type { StudioTemplate as Template } from "./ebi-studio-templates";
import { connectEditor, type ConnectedEditor, type EditorModel } from "../editor/crates/ebi/web/editor";
import { el } from "../editor/crates/ebi/web/dom";
import {
  createEditorGpuFactory,
  createPlayerFactory,
  evaluateWithReflection,
  loadEbiRuntime,
  type EbiWeb,
  type Evaluator,
} from "../editor/crates/ebi/web/playground";
import { describe, displayFrameRate, mountPreview, type Evaluation } from "../editor/crates/ebi/web/preview";
import { reflectionFields } from "../editor/crates/ebi/web/reflection";

type AspectKey = "16:9" | "4:3" | "1:1" | "3:4" | "9:16";
const aspectViewports: Record<AspectKey, { width: number; height: number }> = {
  "16:9": { width: 1920, height: 1080 },
  "4:3": { width: 1440, height: 1080 },
  "1:1": { width: 1080, height: 1080 },
  "3:4": { width: 1080, height: 1440 },
  "9:16": { width: 1080, height: 1920 },
};
type SourceDiagnostic = { source?: string; range?: [number, number]; message: string };
type PersistedWorkspace = {
  files: [string, Uint8Array][];
  entryPath: string;
  activePath: string;
  openTabs?: string[];
  aspect?: AspectKey;
  projectName: string;
};
type LocalFsWindow = Window & {
  showDirectoryPicker?: (options?: { id?: string; mode?: "read" | "readwrite" }) => Promise<FileSystemDirectoryHandle>;
};

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });
const workspaceDb = "shrimply-ebi-studio";
const workspaceStore = "workspace";
const workspaceKey = "current";

const binaryExtensions = new Set([
  "png", "jpg", "jpeg", "webp", "gif", "avif", "bmp", "ico",
  "mp4", "webm", "mov", "mkv", "m4v", "mp3", "wav", "ogg", "flac", "aac",
  "ttf", "otf", "woff", "woff2", "pdf", "zip", "npz", "npy", "wasm", "bin", "braw",
]);
const imageExtensions = new Set(["png", "jpg", "jpeg", "webp", "gif", "avif", "bmp", "ico"]);
const videoExtensions = new Set(["mp4", "webm", "mov", "mkv", "m4v"]);

const templates: Record<string, Template> = JSON.parse(
  document.getElementById("studio-templates")?.textContent || "{}",
);

function extensionOf(path: string) {
  const dot = path.lastIndexOf(".");
  return dot > path.lastIndexOf("/") ? path.slice(dot + 1).toLowerCase() : "";
}

function isEbiPath(path: string) {
  const ext = extensionOf(path);
  return ext === "ebi" || ext === "sanim";
}

function hasPathCollision(files: ReadonlyMap<string, Uint8Array>, candidate: string, ignore?: string) {
  for (const existing of files.keys()) {
    if (existing === ignore) continue;
    if (existing === candidate || existing.startsWith(candidate + "/") || candidate.startsWith(existing + "/")) {
      return existing;
    }
  }
  return undefined;
}

function isBinary(path: string, bytes: Uint8Array) {
  if (binaryExtensions.has(extensionOf(path))) return true;
  if (bytes.includes(0)) return true;
  try {
    decoder.decode(bytes);
    return false;
  } catch {
    return true;
  }
}

function formatBytes(size: number) {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KiB`;
  return `${(size / (1024 * 1024)).toFixed(2)} MiB`;
}

function adwaitaIcon(id: string, cls = "studio-file-icon") {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  if (cls) svg.setAttribute("class", cls);
  const use = document.createElementNS(ns, "use");
  use.setAttribute("href", "#" + id);
  svg.append(use);
  return svg;
}

function openWorkspaceDb(): Promise<IDBDatabase | null> {
  return new Promise((resolve) => {
    try {
      const request = indexedDB.open(workspaceDb, 1);
      request.onupgradeneeded = () => {
        const db = request.result;
        if (!db.objectStoreNames.contains(workspaceStore)) db.createObjectStore(workspaceStore);
      };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

async function loadSavedWorkspace(): Promise<PersistedWorkspace | null> {
  const db = await openWorkspaceDb();
  if (!db) return null;
  try {
    return await new Promise((resolve) => {
      const tx = db.transaction(workspaceStore, "readonly");
      const req = tx.objectStore(workspaceStore).get(workspaceKey);
      req.onsuccess = () => {
        const value = req.result as PersistedWorkspace | undefined;
        if (value && Array.isArray(value.files) && value.files.length > 0) resolve(value);
        else resolve(null);
      };
      req.onerror = () => resolve(null);
    });
  } finally {
    db.close();
  }
}

async function saveWorkspace(state: PersistedWorkspace) {
  const db = await openWorkspaceDb();
  if (!db) return;
  try {
    await new Promise<void>((resolve) => {
      const tx = db.transaction(workspaceStore, "readwrite");
      tx.objectStore(workspaceStore).put(state, workspaceKey);
      tx.oncomplete = () => resolve();
      tx.onerror = () => resolve();
    });
  } finally {
    db.close();
  }
}

type TreeNode = {
  dirs: Map<string, TreeNode>;
  files: string[];
};

function buildTree(paths: Iterable<string>): TreeNode {
  const root: TreeNode = { dirs: new Map(), files: [] };
  for (const path of [...paths].sort()) {
    const parts = path.split("/");
    let node = root;
    for (let i = 0; i < parts.length - 1; i++) {
      const seg = parts[i];
      let child = node.dirs.get(seg);
      if (!child) {
        child = { dirs: new Map(), files: [] };
        node.dirs.set(seg, child);
      }
      node = child;
    }
    node.files.push(path);
  }
  return root;
}

async function readDroppedEntry(entry: FileSystemEntry, prefix: string, out: [string, Uint8Array][]) {
  if (entry.isFile) {
    const file = await new Promise<File>((resolve, reject) =>
      (entry as FileSystemFileEntry).file(resolve, reject));
    const path = normalizePath(prefix ? `${prefix}/${file.name}` : file.name);
    if (path) out.push([path, new Uint8Array(await file.arrayBuffer())]);
  } else if (entry.isDirectory) {
    const reader = (entry as FileSystemDirectoryEntry).createReader();
    const nextPrefix = prefix ? `${prefix}/${entry.name}` : entry.name;
    while (true) {
      const batch = await new Promise<FileSystemEntry[]>((resolve, reject) =>
        reader.readEntries(resolve, reject));
      if (!batch.length) break;
      for (const child of batch) await readDroppedEntry(child, nextPrefix, out);
    }
  }
}

function bytesEqual(a: Uint8Array | undefined, b: Uint8Array) {
  return !!a && a.byteLength === b.byteLength && a.every((byte, i) => byte === b[i]);
}

async function startStudio(root: HTMLElement) {
  const session = new AbortController();
  const { signal } = session;

  const filesToggle = root.querySelector<HTMLButtonElement>("[data-toggle-files]")!;
  const templateMenu = root.querySelector<HTMLDetailsElement>("[data-template-menu]")!;
  const aspectMenu = root.querySelector<HTMLDetailsElement>("[data-aspect-menu]")!;
  const aspectLabel = root.querySelector<HTMLElement>("[data-aspect-label]")!;
  const presentBtn = root.querySelector<HTMLButtonElement>("[data-present]")!;
  const openFolderBtn = root.querySelector<HTMLButtonElement>("[data-open-folder]")!;
  const filesHeading = root.querySelector<HTMLElement>("[data-files-heading]")!;
  const disconnectFolderBtn = root.querySelector<HTMLButtonElement>("[data-disconnect-folder]")!;
  const importZipBtn = root.querySelector<HTMLButtonElement>("[data-import-zip]")!;
  const exportZipBtn = root.querySelector<HTMLButtonElement>("[data-export-zip]")!;
  const importZipInput = root.querySelector<HTMLInputElement>("[data-import-zip-input]")!;
  const uploadInput = root.querySelector<HTMLInputElement>("[data-upload-input]")!;
  const newFileBtn = root.querySelector<HTMLButtonElement>("[data-new-file]")!;
  const uploadBtn = root.querySelector<HTMLButtonElement>("[data-upload-files]")!;
  const filesPane = root.querySelector<HTMLElement>(".studio-files")!;
  const treeEl = root.querySelector<HTMLElement>("[data-file-tree]")!;
  const tabBarEl = root.querySelector<HTMLElement>("[data-tab-bar]")!;
  const setEntryBtn = root.querySelector<HTMLButtonElement>("[data-set-entry]")!;
  const editorWidget = root.querySelector<HTMLElement>(".studio-editor-host .ebi-widget")!;
  const editorCanvas = editorWidget.querySelector<HTMLCanvasElement>(".ebi-editor canvas")!;
  const binaryPane = root.querySelector<HTMLElement>("[data-binary-pane]")!;
  const statusBar = root.querySelector<HTMLElement>("[data-studio-status]")!;
  const previewSlot = root.querySelector<HTMLElement>(".ebi-preview-slot")!;
  const reflectionSection = root.querySelector<HTMLElement>(".ebi-reflection")!;
  const splitter = root.querySelector<HTMLElement>(".studio-splitter")!;
  const workspaceEl = root.querySelector<HTMLElement>(".studio-workspace")!;
  const toastEl = root.querySelector<HTMLElement>("[data-studio-toast]")!;

  const files = new Map<string, Uint8Array>();
  const models = new Map<string, EditorModel>();
  const collapsedDirs = new Set<string>();
  let syncedFiles = new Map<string, Uint8Array>();
  let entryPath = "main.ebi";
  let activePath = "main.ebi";
  let openTabs: string[] = ["main.ebi"];
  let draggedTab: string | undefined;
  let aspect: AspectKey = "16:9";
  let projectName = "ebi-presentation";
  let ebi: (EbiWeb & { webgpu: boolean }) | undefined;
  let createEditorGpu: (() => ReturnType<ReturnType<typeof createEditorGpuFactory>>) | undefined;
  let evaluator: Evaluator | undefined;
  let editorHandle: ConnectedEditor | undefined;
  let activeModel: { path: string; model: EditorModel } | undefined;
  let preview: ReturnType<typeof mountPreview> | undefined;
  let shown: Evaluation | undefined;
  let lastDiagnostic: SourceDiagnostic | undefined;
  let filesVersion = 0;
  let previousEvaluatedVersion = -1;
  let revision = 0;
  let pending = false;
  let evaluating: Promise<void> | undefined;
  let evalTimer = 0;
  let saveTimer = 0;
  let toastTimer = 0;
  let binaryUrl: string | undefined;
  let creatingFile = false;
  let renamingPath: string | undefined;
  const localFsWindow = window as LocalFsWindow;
  const supportsLocalFolder = typeof localFsWindow.showDirectoryPicker === "function" && window.top === window;
  let localFolderTitle: string | undefined;
  let localWorker: Worker | undefined;
  let nextLocalOpId = 1;
  const dirtyLocalPaths = new Set<string>();
  const inFlightLocalOps = new Map<string, { id: number; bytes: Uint8Array | undefined }>();
  const pendingOpPaths = new Map<number, string[]>();

  function showToast(message: string) {
    clearTimeout(toastTimer);
    toastEl.textContent = message;
    toastEl.hidden = false;
    toastTimer = window.setTimeout(() => { toastEl.hidden = true; }, 2600);
  }

  function revokeBinaryUrl() {
    if (binaryUrl) {
      URL.revokeObjectURL(binaryUrl);
      binaryUrl = undefined;
    }
  }

  function disposeModel(path: string) {
    const model = models.get(path);
    if (!model) return;
    if (activeModel?.path === path) {
      editorHandle?.setModel(undefined);
      activeModel = undefined;
    }
    models.delete(path);
    model.free();
  }

  function clearModels() {
    editorHandle?.setModel(undefined);
    activeModel = undefined;
    for (const model of models.values()) model.free();
    models.clear();
  }

  function applyAspectCss() {
    const { width, height } = aspectViewports[aspect];
    for (const target of [previewSlot, previewSlot.querySelector<HTMLElement>(".ebi-preview")]) {
      target?.style.setProperty("--studio-aspect", `${width} / ${height}`);
      target?.style.setProperty("--studio-aspect-ratio", String(width / height));
    }
    aspectLabel.textContent = aspect;
    for (const option of aspectMenu.querySelectorAll<HTMLButtonElement>("[data-aspect-option]")) {
      option.setAttribute("aria-pressed", String(option.dataset.aspectOption === aspect));
    }
  }

  function isLocalFolderActive() {
    return localFolderTitle !== undefined && localWorker !== undefined;
  }

  function postToLocalWorker(message: LocalWorkerRequest) {
    localWorker?.postMessage(message);
  }

  function trackLocalOp(id: number, entries: [string, Uint8Array | undefined][]) {
    const paths: string[] = [];
    for (const [path, bytes] of entries) {
      dirtyLocalPaths.add(path);
      inFlightLocalOps.set(path, { id, bytes });
      paths.push(path);
    }
    pendingOpPaths.set(id, paths);
  }

  function settleLocalOp(id: number, succeeded: boolean) {
    const paths = pendingOpPaths.get(id);
    if (!paths) return;
    pendingOpPaths.delete(id);
    for (const path of paths) {
      const latest = inFlightLocalOps.get(path);
      if (latest?.id !== id) continue;
      inFlightLocalOps.delete(path);
      if (succeeded ? files.get(path) === latest.bytes : !files.has(path)) {
        dirtyLocalPaths.delete(path);
      }
    }
  }

  function updateLocalHeading(name: string, mode: LocalWatchMode) {
    filesHeading.textContent = name;
    filesHeading.title = mode === "observer"
      ? tr("Watching local folder “{name}”", { name })
      : tr("Watching local folder “{name}” (background check)", { name });
  }

  function fallbackActivePath() {
    return openTabs[openTabs.length - 1] ?? (files.has(entryPath) ? entryPath : [...files.keys()].sort()[0] ?? "");
  }

  function detachLocalFolder(notify = false) {
    if (!localWorker && !localFolderTitle) return;
    const name = localFolderTitle ?? tr("local folder");
    clearTimeout(saveTimer);
    if (localWorker) {
      localWorker.terminate();
      localWorker = undefined;
    }
    localFolderTitle = undefined;
    dirtyLocalPaths.clear();
    inFlightLocalOps.clear();
    pendingOpPaths.clear();
    filesHeading.textContent = tr("Files");
    filesHeading.removeAttribute("title");
    disconnectFolderBtn.hidden = true;
    if (!files.size && !signal.aborted) renderTree();
    if (notify) {
      persistWorkspace();
      showToast(tr("Disconnected from “{name}”.", { name }));
    }
  }

  function applyWorkerDiff(changedEntries: [string, Uint8Array][], deletedPaths: string[]) {
    const changed = new Map<string, Uint8Array>();
    const deleted: string[] = [];

    for (const path of deletedPaths) {
      if (dirtyLocalPaths.has(path) || !files.has(path)) continue;
      deleted.push(path);
    }
    for (const [path, bytes] of changedEntries) {
      if (dirtyLocalPaths.has(path)) continue;
      if (bytesEqual(files.get(path), bytes)) continue;
      changed.set(path, bytes);
    }
    if (!changed.size && !deleted.length) return;

    for (const path of deleted) {
      disposeModel(path);
      files.delete(path);
      if (renamingPath === path) renamingPath = undefined;
      openTabs = openTabs.filter((tab) => tab !== path);
    }
    for (const [path, bytes] of changed) {
      disposeModel(path);
      files.set(path, bytes);
    }
    filesVersion++;
    pickEntryPath();
    if (!files.has(activePath)) {
      activePath = fallbackActivePath();
      openFile(activePath);
    } else if (changed.has(activePath)) {
      openFile(activePath);
    } else {
      updateFileHeader();
      if (!creatingFile && !renamingPath) renderTree();
    }
    scheduleEvaluate(true);
  }

  async function openLocalFolder() {
    if (!localFsWindow.showDirectoryPicker) return;
    let dir: FileSystemDirectoryHandle;
    try {
      dir = await localFsWindow.showDirectoryPicker({ id: "ebi-studio", mode: "readwrite" });
    } catch (error) {
      if (error instanceof DOMException && error.name === "AbortError") return;
      showToast(describe(error));
      return;
    }

    detachLocalFolder(false);
    const folderName = dir.name || "ebi-project";
    const worker = new LocalFsWorker();
    localWorker = worker;

    worker.addEventListener("message", (event: MessageEvent<LocalWorkerResponse>) => {
      const msg = event.data;
      if (signal.aborted || worker !== localWorker) return;
      if (msg.type === "snapshot") {
        localFolderTitle = folderName;
        updateLocalHeading(folderName, msg.mode);
        disconnectFolderBtn.hidden = false;
        root.removeAttribute("data-files-collapsed");
        filesToggle.setAttribute("aria-expanded", "true");
        replaceProject(msg.entries, folderName);
        showToast(tr("Watching “{name}” · Files: {count}", { name: folderName, count: files.size }));
      } else if (msg.type === "diff") {
        if (isLocalFolderActive()) applyWorkerDiff(msg.changed, msg.deleted);
      } else if (msg.type === "mode") {
        if (localFolderTitle) updateLocalHeading(localFolderTitle, msg.mode);
      } else if (msg.type === "ack") {
        settleLocalOp(msg.id, true);
      } else if (msg.type === "error") {
        if (msg.id !== undefined) settleLocalOp(msg.id, false);
        showToast(msg.message);
        if (!localFolderTitle) detachLocalFolder(false);
      }
    });

    worker.addEventListener("error", (event) => {
      if (signal.aborted || worker !== localWorker) return;
      showToast(event.message || tr("Local folder worker failed."));
      detachLocalFolder(false);
    });

    worker.postMessage({
      type: "start",
      dir,
      hidden: document.hidden,
    } satisfies LocalWorkerRequest);
  }

  function flushActiveModel() {
    if (!activeModel || !files.has(activeModel.path)) return;
    const next = encoder.encode(activeModel.model.source);
    if (bytesEqual(files.get(activeModel.path), next)) return;
    files.set(activeModel.path, next);
    if (isLocalFolderActive()) dirtyLocalPaths.add(activeModel.path);
    filesVersion++;
  }

  function persistWorkspace() {
    clearTimeout(saveTimer);
    flushActiveModel();
    if (isLocalFolderActive()) {
      for (const path of [...dirtyLocalPaths]) {
        const bytes = files.get(path);
        const inFlight = inFlightLocalOps.get(path);
        if (!bytes) {
          if (!inFlight) dirtyLocalPaths.delete(path);
          continue;
        }
        if (inFlight?.bytes === bytes) continue;
        const id = nextLocalOpId++;
        trackLocalOp(id, [[path, bytes]]);
        postToLocalWorker({ type: "write", id, path, bytes });
      }
      return;
    }
    void saveWorkspace({
      files: [...files.entries()],
      entryPath,
      activePath,
      openTabs,
      aspect,
      projectName,
    });
  }

  function scheduleSave() {
    if (isLocalFolderActive() && !dirtyLocalPaths.size) return;
    clearTimeout(saveTimer);
    saveTimer = window.setTimeout(persistWorkspace, 350);
  }

  function pickEntryPath() {
    if (files.has(entryPath) && isEbiPath(entryPath)) return;
    if (files.has("main.ebi")) { entryPath = "main.ebi"; return; }
    const firstEbi = [...files.keys()].sort().find(isEbiPath);
    entryPath = firstEbi ?? [...files.keys()].sort()[0] ?? "main.ebi";
  }

  function replaceProject(entries: Iterable<[string, Uint8Array]>, name: string, preferredEntry?: string) {
    clearModels();
    files.clear();
    for (const [path, bytes] of entries) files.set(path, bytes);
    filesVersion++;
    previousEvaluatedVersion = -1;
    reflection.update([], new Map());
    projectName = name;
    entryPath = preferredEntry ?? "";
    pickEntryPath();
    activePath = files.has(entryPath) ? entryPath : "";
    openTabs = activePath ? [activePath] : [];
    creatingFile = false;
    renamingPath = undefined;
    lastDiagnostic = undefined;
    openFile(activePath);
    scheduleEvaluate(true);
  }

  function getOrCreateModel(path: string, bytes: Uint8Array) {
    let model = models.get(path);
    if (!model && ebi) {
      model = new ebi.CodeEditor(decoder.decode(bytes), path);
      models.set(path, model);
    }
    return model;
  }

  function applyActiveDiagnostic() {
    if (!editorHandle || !activeModel) return;
    const match = lastDiagnostic && lastDiagnostic.source === activeModel.path && lastDiagnostic.range;
    editorHandle.setPreviewError(match
      ? { range: lastDiagnostic!.range!, message: lastDiagnostic!.message }
      : undefined);
  }

  function renderStatus() {
    statusBar.replaceChildren();
    if (!lastDiagnostic) return;
    statusBar.append(el("span", undefined, undefined, lastDiagnostic.message));
    if (lastDiagnostic.source && lastDiagnostic.source !== activePath && files.has(lastDiagnostic.source)) {
      const target = lastDiagnostic.source;
      const jump = el("button", "studio-status-link", { type: "button" }, tr("Open {path}", { path: target }));
      jump.addEventListener("click", () => openFile(target));
      statusBar.append(jump);
    }
  }

  function renderBinaryPreview(path: string, bytes: Uint8Array) {
    revokeBinaryUrl();
    binaryPane.replaceChildren();
    const ext = extensionOf(path);
    const isImage = imageExtensions.has(ext);
    const isVideo = videoExtensions.has(ext);
    if (isImage || isVideo) {
      binaryUrl = URL.createObjectURL(new Blob([bytes as BlobPart]));
      const media = isImage
        ? el("img", undefined, { src: binaryUrl, alt: path })
        : el("video", undefined, { src: binaryUrl, controls: true, muted: true });
      const tag = isImage ? "Image" : "Video";
      binaryPane.append(
        media,
        el("div", "studio-binary-meta", undefined, `${path} · ${formatBytes(bytes.byteLength)}`),
        el("pre", "studio-binary-snippet", undefined, `<${tag} src=${JSON.stringify(path)} />`),
      );
    } else {
      binaryPane.append(
        el("strong", undefined, undefined, path),
        el("div", "studio-binary-meta", undefined, `${tr("Binary file")} · ${formatBytes(bytes.byteLength)}`),
      );
    }
  }

  function fileIconFor(path: string) {
    const isEntry = path === entryPath;
    const ext = extensionOf(path);
    const id = isEntry ? "adw-play"
      : isEbiPath(path) ? "adw-code"
      : imageExtensions.has(ext) ? "adw-image-file"
      : videoExtensions.has(ext) ? "adw-video-file"
      : "adw-text-file";
    return adwaitaIcon(id, isEntry ? "studio-file-icon studio-entry-icon" : "studio-file-icon");
  }

  function renderTabs() {
    draggedTab = undefined;
    openTabs = openTabs.filter((path) => files.has(path));
    if (files.has(activePath) && !openTabs.includes(activePath)) openTabs.push(activePath);
    tabBarEl.replaceChildren();
    const canClose = openTabs.length > 1;
    const names = new Map<string, number>();
    for (const path of openTabs) {
      const base = path.slice(path.lastIndexOf("/") + 1);
      names.set(base, (names.get(base) ?? 0) + 1);
    }
    for (const path of openTabs) {
      const base = path.slice(path.lastIndexOf("/") + 1);
      const label = (names.get(base) ?? 0) > 1 ? path : base;
      const tab = el("div", "studio-tab");
      if (path === activePath) tab.setAttribute("data-active", "");
      const btn = el("button", "studio-tab-select", {
        type: "button",
        role: "tab",
        "aria-selected": String(path === activePath),
        title: path,
      });
      btn.append(fileIconFor(path), el("span", "studio-tab-label", undefined, label));
      if (lastDiagnostic?.source === path) btn.append(el("span", "studio-error-dot", { title: tr("Error in file") }));
      btn.addEventListener("click", () => {
        if (path !== activePath) openFile(path);
      });
      tab.addEventListener("auxclick", (event) => {
        if (event.button === 1 && canClose) {
          event.preventDefault();
          closeTab(path);
        }
      });
      if (canClose) {
        tab.draggable = true;
        tab.addEventListener("dragstart", (event) => {
          draggedTab = path;
          tab.setAttribute("data-dragging", "");
          if (event.dataTransfer) {
            event.dataTransfer.effectAllowed = "move";
            event.dataTransfer.setData("text/plain", path);
          }
        });
        const dropSide = (event: DragEvent) => {
          const rect = tab.getBoundingClientRect();
          const firstHalf = event.clientX < rect.left + rect.width / 2;
          return (getComputedStyle(tabBarEl).direction === "rtl" ? !firstHalf : firstHalf) ? "before" : "after";
        };
        tab.addEventListener("dragover", (event) => {
          if (!draggedTab || draggedTab === path) return;
          event.preventDefault();
          tab.setAttribute("data-drop", dropSide(event));
        });
        tab.addEventListener("dragleave", (event) => {
          if (event.relatedTarget && tab.contains(event.relatedTarget as Node)) return;
          tab.removeAttribute("data-drop");
        });
        tab.addEventListener("drop", (event) => {
          if (!draggedTab || draggedTab === path) return;
          event.preventDefault();
          const side = dropSide(event);
          tab.removeAttribute("data-drop");
          const source = draggedTab;
          draggedTab = undefined;
          const from = openTabs.indexOf(source);
          if (from === -1) return;
          openTabs.splice(from, 1);
          const targetIndex = openTabs.indexOf(path);
          if (targetIndex === -1) openTabs.push(source);
          else openTabs.splice(side === "after" ? targetIndex + 1 : targetIndex, 0, source);
          renderTabs();
          scheduleSave();
        });
        tab.addEventListener("dragend", () => {
          draggedTab = undefined;
          tab.removeAttribute("data-dragging");
          for (const elTab of tabBarEl.querySelectorAll("[data-drop]")) elTab.removeAttribute("data-drop");
        });
      }
      tab.append(btn);
      if (canClose) {
        const close = el("button", "studio-tab-close", {
          type: "button",
          "aria-label": tr("Close {path}", { path }),
          title: tr("Close {path}", { path }),
        });
        close.append(adwaitaIcon("adw-close", ""));
        close.addEventListener("click", () => closeTab(path));
        tab.append(close);
      }
      tabBarEl.append(tab);
    }
    tabBarEl.querySelector<HTMLElement>(".studio-tab[data-active]")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  function closeTab(path: string) {
    if (openTabs.length <= 1) return;
    const index = openTabs.indexOf(path);
    if (index === -1) return;
    openTabs.splice(index, 1);
    if (activePath === path) {
      const next = openTabs[Math.min(index, openTabs.length - 1)];
      openFile(next);
    } else {
      renderTabs();
      scheduleSave();
    }
  }

  function updateFileHeader() {
    setEntryBtn.hidden = !files.has(activePath) || !isEbiPath(activePath) || activePath === entryPath;
    renderTabs();
  }

  function openFile(path: string) {
    const bytes = files.get(path);
    if (!bytes) {
      editorHandle?.setModel(undefined);
      activeModel = undefined;
      revokeBinaryUrl();
      editorWidget.hidden = true;
      binaryPane.hidden = true;
      updateFileHeader();
      if (!creatingFile && !renamingPath) renderTree();
      renderStatus();
      return;
    }
    flushActiveModel();
    activePath = path;
    if (!openTabs.includes(path)) openTabs.push(path);
    updateFileHeader();
    if (isBinary(path, bytes)) {
      editorHandle?.setModel(undefined);
      activeModel = undefined;
      editorWidget.hidden = true;
      binaryPane.hidden = false;
      renderBinaryPreview(path, bytes);
    } else {
      revokeBinaryUrl();
      binaryPane.hidden = true;
      editorWidget.hidden = false;
      if (ebi && createEditorGpu) {
        const model = getOrCreateModel(path, bytes)!;
        activeModel = { path, model };
        if (!editorHandle) {
          editorHandle = connectEditor(editorCanvas, model, signal, () => {
            flushActiveModel();
            scheduleEvaluate();
            scheduleSave();
          }, createEditorGpu, { autoResize: false });
        } else {
          editorHandle.setModel(model);
        }
        applyActiveDiagnostic();
      }
    }
    renderTree();
    renderStatus();
    scheduleSave();
  }

  function createInlineForm(initial: string, placeholder: string, onSubmit: (value: string) => string | null, onCancel: () => void) {
    const form = el("form", "studio-inline-form");
    const input = el("input", "studio-inline-input", {
      type: "text",
      value: initial,
      placeholder,
      spellcheck: false,
      autocomplete: "off",
    });
    const errorEl = el("div", "studio-inline-error");
    errorEl.hidden = true;
    form.append(input, errorEl);

    let finished = false;
    const cancel = () => {
      if (finished) return;
      finished = true;
      onCancel();
    };
    const commit = (cancelOnError: boolean) => {
      if (finished) return;
      finished = true;
      const err = onSubmit(input.value);
      if (!err) return;
      if (cancelOnError) {
        onCancel();
        return;
      }
      finished = false;
      errorEl.textContent = err;
      errorEl.hidden = false;
      input.focus();
    };
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      commit(false);
    });
    input.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        cancel();
      }
    });
    input.addEventListener("blur", () => {
      if (finished) return;
      if (!input.value.trim()) cancel();
      else commit(true);
    });
    queueMicrotask(() => {
      input.focus();
      const dot = initial.lastIndexOf(".");
      const slash = initial.lastIndexOf("/");
      input.setSelectionRange(slash + 1, dot > slash ? dot : initial.length);
    });
    return form;
  }

  function validatePath(raw: string, ignore?: string): { path?: string; error?: string } {
    const path = normalizePath(raw);
    if (!path) return { error: tr("Enter a valid relative file path.") };
    if (isLocalFolderActive() && path.split("/").some(isIgnoredLocalSegment)) {
      return { error: tr("Hidden or ignored paths are not synced in local folders.") };
    }
    const conflict = hasPathCollision(files, path, ignore);
    if (conflict) return { error: tr("Path conflicts with “{path}”.", { path: conflict }) };
    return { path };
  }

  function renderTree() {
    treeEl.replaceChildren();
    if (creatingFile) {
      treeEl.append(createInlineForm("", "slides/intro.ebi", (raw) => {
        const { path, error } = validatePath(raw);
        if (error || !path) return error ?? tr("Invalid path.");
        creatingFile = false;
        files.set(path, encoder.encode(isEbiPath(path) ? "\n" : ""));
        filesVersion++;
        if (isLocalFolderActive()) {
          dirtyLocalPaths.add(path);
          persistWorkspace();
        }
        if (!files.has(entryPath) && isEbiPath(path)) entryPath = path;
        openFile(path);
        editorHandle?.focus();
        scheduleEvaluate();
        return null;
      }, () => {
        creatingFile = false;
        renderTree();
      }));
    }

    if (!files.size && !creatingFile) {
      treeEl.append(el("div", "studio-tree-empty", undefined, isLocalFolderActive() ? tr("Empty folder — waiting for files.") : tr("No files.")));
      return;
    }

    const tree = buildTree(files.keys());

    function renderNode(node: TreeNode, prefix: string, depth: number) {
      for (const [name, child] of [...node.dirs.entries()].sort(([a], [b]) => a.localeCompare(b))) {
        const dirPath = prefix ? `${prefix}/${name}` : name;
        const expanded = !collapsedDirs.has(dirPath);
        const dirBtn = el("button", "studio-tree-dir", {
          type: "button",
          "aria-expanded": String(expanded),
        });
        dirBtn.style.setProperty("--depth", String(depth));
        dirBtn.append(
          adwaitaIcon("adw-pan-end", "studio-chevron"),
          adwaitaIcon("adw-folder"),
          el("span", "studio-tree-name", undefined, name),
        );
        dirBtn.addEventListener("click", () => {
          if (collapsedDirs.has(dirPath)) collapsedDirs.delete(dirPath);
          else collapsedDirs.add(dirPath);
          renderTree();
        });
        treeEl.append(dirBtn);
        if (expanded) renderNode(child, dirPath, depth + 1);
      }

      for (const path of node.files) {
        if (renamingPath === path) {
          treeEl.append(createInlineForm(path, path, (raw) => {
            const { path: next, error } = validatePath(raw, path);
            if (error || !next) return error ?? tr("Invalid path.");
            if (next === path) {
              renamingPath = undefined;
              renderTree();
              return null;
            }
            renameFile(path, next);
            return null;
          }, () => {
            renamingPath = undefined;
            renderTree();
          }));
          continue;
        }
        const name = path.slice(path.lastIndexOf("/") + 1);
        const row = el("div", "studio-tree-row");
        if (path === activePath) row.setAttribute("data-active", "");

        const select = el("button", "studio-tree-select", { type: "button", title: path });
        select.style.setProperty("--depth", String(depth));
        select.append(fileIconFor(path), el("span", "studio-tree-name", undefined, name));
        if (lastDiagnostic?.source === path) select.append(el("span", "studio-error-dot", { title: tr("Error in file") }));
        select.addEventListener("click", () => openFile(path));

        const actions = el("div", "studio-row-actions");
        if (isEbiPath(path) && path !== entryPath) {
          const entryBtn = el("button", "studio-row-action", { type: "button", title: tr("Set as entry file"), "aria-label": tr("Set {path} as entry", { path }) });
          entryBtn.append(adwaitaIcon("adw-play", ""));
          entryBtn.addEventListener("click", () => setEntry(path));
          actions.append(entryBtn);
        }
        const renameBtn = el("button", "studio-row-action", { type: "button", title: tr("Rename"), "aria-label": tr("Rename {path}", { path }) });
        renameBtn.append(adwaitaIcon("adw-edit", ""));
        renameBtn.addEventListener("click", () => {
          creatingFile = false;
          renamingPath = path;
          renderTree();
        });
        const delBtn = el("button", "studio-row-action danger", { type: "button", title: tr("Delete"), "aria-label": tr("Delete {path}", { path }) });
        delBtn.append(adwaitaIcon("adw-trash", ""));
        delBtn.addEventListener("click", () => deleteFile(path));
        actions.append(renameBtn, delBtn);

        row.append(select, actions);
        treeEl.append(row);
      }
    }

    renderNode(tree, "", 0);
  }

  function setEntry(path: string) {
    if (!files.has(path) || !isEbiPath(path)) return;
    entryPath = path;
    filesVersion++;
    updateFileHeader();
    renderTree();
    scheduleEvaluate(true);
    scheduleSave();
  }

  function renameFile(from: string, to: string) {
    flushActiveModel();
    const bytes = files.get(from);
    if (!bytes) return;
    disposeModel(from);
    files.delete(from);
    files.set(to, bytes);
    filesVersion++;
    if (isLocalFolderActive()) {
      const id = nextLocalOpId++;
      trackLocalOp(id, [[from, undefined], [to, bytes]]);
      postToLocalWorker({ type: "rename", id, from, to, bytes });
    }
    if (entryPath === from) entryPath = to;
    if (activePath === from) activePath = to;
    openTabs = openTabs.map((tab) => (tab === from ? to : tab));
    renamingPath = undefined;
    pickEntryPath();
    openFile(activePath);
    scheduleEvaluate(true);
  }

  function deleteFile(path: string) {
    if (!isLocalFolderActive() && files.size <= 1) {
      showToast(tr("Keep at least one file in the workspace."));
      return;
    }
    flushActiveModel();
    disposeModel(path);
    files.delete(path);
    filesVersion++;
    if (isLocalFolderActive()) {
      const id = nextLocalOpId++;
      trackLocalOp(id, [[path, undefined]]);
      postToLocalWorker({ type: "remove", id, path });
    }
    openTabs = openTabs.filter((tab) => tab !== path);
    pickEntryPath();
    if (activePath === path) {
      activePath = fallbackActivePath();
    }
    openFile(activePath);
    scheduleEvaluate(true);
  }

  function addUploadedFiles(entries: [string, Uint8Array][]) {
    if (!entries.length) return;
    flushActiveModel();
    let firstAdded: string | undefined;
    let added = 0;
    for (const [path, bytes] of entries) {
      if (isLocalFolderActive() && path.split("/").some(isIgnoredLocalSegment)) {
        showToast(tr("Skipped “{path}” (ignored in local folders).", { path }));
        continue;
      }
      const conflict = hasPathCollision(files, path, path);
      if (conflict) {
        showToast(tr("Skipped “{path}” (conflicts with “{other}”).", { path, other: conflict }));
        continue;
      }
      disposeModel(path);
      files.set(path, bytes);
      if (isLocalFolderActive()) dirtyLocalPaths.add(path);
      firstAdded ??= path;
      added++;
    }
    if (!added) return;
    filesVersion++;
    if (isLocalFolderActive()) persistWorkspace();
    pickEntryPath();
    if (firstAdded) openFile(firstAdded);
    scheduleEvaluate(true);
    showToast(tr("Files added: {count}", { count: added }));
  }

  async function importZipFile(file: File) {
    if (!ebi) {
      showToast(tr("Wait for the Ebi runtime to finish loading."));
      return;
    }
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const unpacked = ebi.import_zip(bytes);
      const name = file.name.replace(/\.zip$/i, "") || "ebi-project";
      detachLocalFolder(false);
      replaceProject(unpacked, name);
      showToast(tr("Files imported from {name}: {count}", { name: file.name, count: files.size }));
    } catch (error) {
      showToast(describe(error));
    }
  }

  function exportZip() {
    if (!ebi) return;
    try {
      flushActiveModel();
      const zipBytes = ebi.export_zip([...files.entries()]);
      const url = URL.createObjectURL(new Blob([zipBytes as BlobPart], { type: "application/zip" }));
      const link = el("a", undefined, { href: url, download: `${projectName}.zip` });
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      showToast(tr("Exported {name}", { name: projectName + ".zip" }));
    } catch (error) {
      showToast(describe(error));
    }
  }

  const reflection = reflectionFields(reflectionSection, signal, () => scheduleEvaluate());
  const frameRate = displayFrameRate(signal);

  function syncEvaluatorFiles(engine: Evaluator) {
    for (const path of [...syncedFiles.keys()]) {
      if (!files.has(path)) {
        engine.remove_file(path);
        syncedFiles.delete(path);
      }
    }
    for (const [path, bytes] of files) {
      if (syncedFiles.get(path) !== bytes) {
        engine.set_file(path, bytes);
        syncedFiles.set(path, bytes);
      }
    }
  }

  async function runEvaluate(request: number, edits: Map<string, string>) {
    const stale = () => signal.aborted || revision !== request;
    let loaded: Evaluation | undefined;
    try {
      if (!ebi) return;
      preview?.prepareAnimation();
      const rate = await frameRate;
      if (stale()) return;
      if (!evaluator) {
        const { width, height } = aspectViewports[aspect];
        evaluator = new ebi.Evaluator(width, height, rate, false);
        syncedFiles = new Map();
      }
      const engine = evaluator;
      const version = filesVersion;
      const entry = entryPath;
      if (!files.has(entry)) {
        preview?.stopLoading();
        lastDiagnostic = undefined;
        applyActiveDiagnostic();
        renderStatus();
        return;
      }
      syncEvaluatorFiles(engine);
      const outcome = await evaluateWithReflection(
        reflection,
        (overrides) => engine.evaluate_entry(entry, overrides),
        edits,
        version !== previousEvaluatedVersion,
        stale,
      );
      if (!outcome) return;
      loaded = outcome.evaluation;
      previousEvaluatedVersion = version;
      reflection.update(outcome.metadata.inputs, outcome.edits);
      lastDiagnostic = undefined;
      applyActiveDiagnostic();
      renderStatus();
      renderTabs();
      if (!creatingFile && !renamingPath) renderTree();
      shown?.free();
      shown = loaded;
      loaded = undefined;
      if (preview && shown) preview.show(shown);
    } catch (error) {
      if (stale()) return;
      preview?.stopLoading();
      const range = error instanceof Error && "range" in error ? (error as Error & { range?: unknown }).range : undefined;
      const source = error instanceof Error && "source" in error && typeof (error as Error & { source?: unknown }).source === "string"
        ? (error as Error & { source: string }).source
        : undefined;
      lastDiagnostic = {
        source,
        range: Array.isArray(range) && range.length === 2 ? [range[0], range[1]] : undefined,
        message: describe(error),
      };
      applyActiveDiagnostic();
      renderStatus();
      renderTabs();
      if (!creatingFile && !renamingPath) renderTree();
    } finally {
      loaded?.free();
    }
  }

  function runPending() {
    if (evaluating || !pending || signal.aborted || !ebi) return;
    pending = false;
    flushActiveModel();
    evaluating = runEvaluate(revision, reflection.read()).finally(() => {
      evaluating = undefined;
      runPending();
    });
  }

  function scheduleEvaluate(immediate = false) {
    revision++;
    preview?.prepareAnimation();
    pending = false;
    clearTimeout(evalTimer);
    if (immediate) {
      pending = true;
      runPending();
    } else {
      evalTimer = window.setTimeout(() => {
        pending = true;
        runPending();
      }, 200);
    }
  }

  function resetEvaluatorForAspect() {
    const old = evaluator;
    evaluator = undefined;
    syncedFiles = new Map();
    void Promise.resolve(evaluating).finally(() => old?.free());
    applyAspectCss();
    scheduleEvaluate(true);
    scheduleSave();
  }

  // Restore saved workspace or load default starter before wiring interactive listeners.
  const saved = await loadSavedWorkspace();
  if (saved) {
    for (const [path, bytes] of saved.files) files.set(path, new Uint8Array(bytes));
    entryPath = saved.entryPath;
    pickEntryPath();
    activePath = files.has(saved.activePath) ? saved.activePath : entryPath;
    openTabs = (saved.openTabs ?? [activePath]).filter((path) => files.has(path));
    if (!openTabs.includes(activePath)) openTabs.push(activePath);
    if (saved.aspect && saved.aspect in aspectViewports) aspect = saved.aspect;
    if (saved.projectName) projectName = saved.projectName;
  } else {
    const starter = templates.presentation;
    for (const [path, content] of Object.entries(starter.files)) files.set(path, encoder.encode(content));
    entryPath = starter.entry;
    activePath = starter.entry;
    openTabs = Object.keys(starter.files);
    projectName = starter.projectName;
  }
  applyAspectCss();
  updateFileHeader();
  renderTree();

  // Wire toolbar & sidebar actions.
  filesToggle.addEventListener("click", () => {
    const collapsed = root.toggleAttribute("data-files-collapsed");
    filesToggle.setAttribute("aria-expanded", String(!collapsed));
  }, { signal });

  initDropdowns(signal);
  document.addEventListener("keydown", (event) => {
    const control = event.ctrlKey || (navigator.platform.startsWith("Mac") && event.metaKey);
    if (control && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "s") {
      event.preventDefault();
      if (document.activeElement !== editorCanvas && activeModel && isEbiPath(activeModel.path)) {
        if (activeModel.model.command("format", false, false)) editorHandle?.redraw();
      }
      persistWorkspace();
      scheduleEvaluate(true);
    }
  }, { signal });

  for (const item of templateMenu.querySelectorAll<HTMLButtonElement>("[data-template-option]")) {
    item.addEventListener("click", () => {
      templateMenu.open = false;
      const chosen = templates[item.dataset.templateOption!];
      if (!chosen) return;
      detachLocalFolder(false);
      replaceProject(
        Object.entries(chosen.files).map(([path, content]) => [path, encoder.encode(content)] as [string, Uint8Array]),
        chosen.projectName,
        chosen.entry,
      );
      showToast(tr("Loaded “{name}” starter.", { name: chosen.projectName }));
    }, { signal });
  }

  for (const item of aspectMenu.querySelectorAll<HTMLButtonElement>("[data-aspect-option]")) {
    item.addEventListener("click", () => {
      aspectMenu.open = false;
      const next = item.dataset.aspectOption as AspectKey;
      if (next in aspectViewports && next !== aspect) {
        aspect = next;
        resetEvaluatorForAspect();
      }
    }, { signal });
  }

  if (supportsLocalFolder) {
    openFolderBtn.hidden = false;
    openFolderBtn.addEventListener("click", () => void openLocalFolder(), { signal });
    disconnectFolderBtn.addEventListener("click", () => detachLocalFolder(true), { signal });
    document.addEventListener("visibilitychange", () => {
      postToLocalWorker({ type: "visibility", hidden: document.hidden });
    }, { signal });
  }

  setEntryBtn.addEventListener("click", () => setEntry(activePath), { signal });
  presentBtn.addEventListener("click", () => preview?.present(), { signal });
  exportZipBtn.addEventListener("click", exportZip, { signal });
  importZipBtn.addEventListener("click", () => importZipInput.click(), { signal });
  importZipInput.addEventListener("change", () => {
    const file = importZipInput.files?.[0];
    importZipInput.value = "";
    if (file) void importZipFile(file);
  }, { signal });

  newFileBtn.addEventListener("click", () => {
    root.removeAttribute("data-files-collapsed");
    filesToggle.setAttribute("aria-expanded", "true");
    renamingPath = undefined;
    creatingFile = true;
    renderTree();
  }, { signal });

  uploadBtn.addEventListener("click", () => uploadInput.click(), { signal });
  uploadInput.addEventListener("change", async () => {
    try {
      const selected = [...(uploadInput.files ?? [])];
      uploadInput.value = "";
      if (selected.length === 1 && selected[0].name.toLowerCase().endsWith(".zip")) {
        await importZipFile(selected[0]);
        return;
      }
      const entries: [string, Uint8Array][] = [];
      for (const file of selected) {
        const path = normalizePath(file.webkitRelativePath || file.name);
        if (path) entries.push([path, new Uint8Array(await file.arrayBuffer())]);
      }
      addUploadedFiles(entries);
    } catch (error) {
      showToast(describe(error));
    }
  }, { signal });

  // Drag-and-drop files or .zip archives onto the file tree.
  let dragDepth = 0;
  filesPane.addEventListener("dragenter", (event) => {
    if (draggedTab) return;
    event.preventDefault();
    dragDepth++;
    filesPane.setAttribute("data-drop-active", "");
  }, { signal });
  filesPane.addEventListener("dragover", (event) => {
    if (draggedTab) return;
    event.preventDefault();
  }, { signal });
  filesPane.addEventListener("dragleave", () => {
    if (draggedTab) return;
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) filesPane.removeAttribute("data-drop-active");
  }, { signal });
  filesPane.addEventListener("drop", async (event) => {
    if (draggedTab) return;
    event.preventDefault();
    dragDepth = 0;
    filesPane.removeAttribute("data-drop-active");
    const transfer = event.dataTransfer;
    if (!transfer) return;
    try {
      if (transfer.files.length === 1 && transfer.files[0].name.toLowerCase().endsWith(".zip")) {
        await importZipFile(transfer.files[0]);
        return;
      }
      const entries: [string, Uint8Array][] = [];
      const webkitEntries = [...(transfer.items ?? [])]
        .map((item) => (item as DataTransferItem & { webkitGetAsEntry?(): FileSystemEntry | null }).webkitGetAsEntry?.())
        .filter((entry): entry is FileSystemEntry => !!entry);
      if (webkitEntries.length) {
        for (const entry of webkitEntries) await readDroppedEntry(entry, "", entries);
      } else {
        for (const file of transfer.files) {
          const path = normalizePath(file.name);
          if (path) entries.push([path, new Uint8Array(await file.arrayBuffer())]);
        }
      }
      addUploadedFiles(entries);
    } catch (error) {
      showToast(describe(error));
    }
  }, { signal });

  // Resizable vertical splitter between editor/files and preview.
  splitter.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    splitter.setPointerCapture(event.pointerId);
    splitter.setAttribute("data-dragging", "");
    const onMove = (move: PointerEvent) => {
      const bounds = workspaceEl.getBoundingClientRect();
      const offset = root.matches(":dir(rtl)") ? bounds.right - move.clientX : move.clientX - bounds.left;
      const ratio = (offset / bounds.width) * 100;
      const clamped = Math.max(25, Math.min(75, ratio));
      root.style.setProperty("--studio-split", `${clamped.toFixed(2)}%`);
    };
    const onUp = () => {
      splitter.removeAttribute("data-dragging");
      splitter.removeEventListener("pointermove", onMove);
      splitter.removeEventListener("pointerup", onUp);
      splitter.removeEventListener("pointercancel", onUp);
    };
    splitter.addEventListener("pointermove", onMove, { signal });
    splitter.addEventListener("pointerup", onUp, { signal });
    splitter.addEventListener("pointercancel", onUp, { signal });
  }, { signal });

  // Boot the Ebi WebAssembly runtime.
  try {
    const runtimeBase = new URL("/docs/_ebi/", location.href);
    ebi = await loadEbiRuntime(runtimeBase);
    if (signal.aborted) return;
    createEditorGpu = createEditorGpuFactory(ebi, signal);
    const createPlayer = createPlayerFactory(ebi, () => {
      const warning = root.querySelector<HTMLElement>(".ebi-webgl-warning");
      if (warning) warning.hidden = false;
    });
    preview = mountPreview(previewSlot, createPlayer, frameRate, signal, Number.POSITIVE_INFINITY);
    presentBtn.disabled = false;
    importZipBtn.disabled = false;
    exportZipBtn.disabled = false;
    openFile(activePath);
    scheduleEvaluate(true);
  } catch (error) {
    previewSlot.removeAttribute("data-loading");
    lastDiagnostic = { message: describe(error) };
    renderStatus();
  }

  addEventListener("beforeunload", () => {
    detachLocalFolder(false);
    session.abort();
    clearTimeout(evalTimer);
    clearTimeout(saveTimer);
    revokeBinaryUrl();
    clearModels();
    shown?.free();
    void Promise.resolve(evaluating).finally(() => evaluator?.free());
  });
}

const studio = document.querySelector<HTMLElement>(".ebi-studio");
if (studio) void startStudio(studio);

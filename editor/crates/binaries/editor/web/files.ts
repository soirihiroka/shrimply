// File handles must be structured-cloned. Keep capabilities out of project documents.
type FileHandle = FileSystemFileHandle & {
  shrimplySnapshot?: (bytes: ArrayBuffer) => Promise<unknown>;
  requestPermission?: (options: { mode: "read" | "readwrite" }) => Promise<PermissionState>;
  remove?: () => Promise<void>;
};
type Project = { handle: FileHandle; entry: { path: string }; folder?: string | null };
type PickType = { description: string; accept: Record<string, string[]> };
type Remove = () => Promise<void>;
declare global {
  interface Window {
    showSaveFilePicker?: (options: { suggestedName: string; types: PickType[] }) => Promise<FileHandle>;
    showOpenFilePicker?: (options: { multiple: boolean; types: PickType[] }) => Promise<FileHandle[]>;
  }
  interface DataTransferItem {
    getAsFileSystemHandle?: () => Promise<FileSystemHandle | null>;
  }
}
declare const EyeDropper: new () => { open(): Promise<{ sRGBHex: string }> };
function database(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open("shrimply", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("files");
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function files<T>(
  mode: IDBTransactionMode,
  operation: (store: IDBObjectStore) => Pick<IDBRequest<T>, "result"> | undefined,
): Promise<T> {
  const db = await database();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction("files", mode);
      try {
        const request = operation(tx.objectStore("files"));
        tx.oncomplete = () => (request ? resolve(request.result) : reject(new Error("Empty file operation")));
        tx.onabort = () => reject(tx.error);
      } catch (error) {
        tx.abort();
        reject(error);
      }
    });
  } finally {
    db.close();
  }
}

export async function recent() {
  const rows: Project[] = await files("readonly", (store) =>
    store.getAll(IDBKeyRange.bound("project:", "project;")),
  );
  return rows.filter((row) => row.entry);
}

function mediaRange(key: string) {
  return IDBKeyRange.bound(`${key}:`, `${key};`, false, true);
}

export async function remember(handle: FileHandle, entry: Project["entry"], copyFrom?: string) {
  let folder: Project["folder"] = temporary.get(handle)?.folder;
  for (const row of await recent()) {
    if (await handle.isSameEntry(row.handle)) {
      entry.path = row.entry.path;
      folder = row.folder;
      if (folder === undefined && navigator.storage?.getDirectory) {
        const root = await navigator.storage.getDirectory();
        const path = await root.resolve(handle);
        if (path?.length === 2) folder = path[0];
      }
      break;
    }
  }
  // A private session can lose its origin filesystem while keeping IndexedDB.
  // Mirror only browser-owned documents, never a user-selected disk file.
  const snapshot = folder && (await (await handle.getFile()).arrayBuffer());
  await files("readwrite", (store) => {
    if (folder) store.put(snapshot, `snapshot:${entry.path}`);
    // Save As retains undo/redo, including media absent from the current snapshot.
    if (copyFrom && copyFrom !== entry.path) {
      store.delete(mediaRange(entry.path));
      const request = store.openCursor(mediaRange(copyFrom));
      request.onsuccess = () => {
        const cursor = request.result;
        if (!cursor) return;
        store.put(cursor.value, entry.path + String(cursor.key).slice(copyFrom.length));
        cursor.continue();
      };
    }
    return store.put({ handle, entry, folder: folder ?? null }, `project:${entry.path}`);
  });
  if (folder) handle.shrimplySnapshot = (bytes) => storeFile(`snapshot:${entry.path}`, bytes);
  temporary.delete(handle);
  return entry.path;
}

function missingFile(error: unknown) {
  return error instanceof DOMException && error.name === "NotFoundError";
}

async function readProject(handle: FileHandle) {
  try {
    return await handle.getFile();
  } catch (error) {
    if (!missingFile(error)) throw error;
    return undefined;
  }
}

export async function openRecent(key: string) {
  const row: Project = await lookup(`project:${key}`);
  const { handle, folder } = row;
  if (!folder || (await readProject(handle))?.size) return handle;
  const snapshot: ArrayBuffer | undefined = await lookup(`snapshot:${key}`);
  if (!snapshot) throw new Error("The browser no longer has this project");
  const root = await navigator.storage.getDirectory();
  const directory = await root.getDirectoryHandle(folder, { create: true });
  const reopen = () => directory.getFileHandle(handle.name, { create: true });
  let recovered = await reopen();
  let file = await readProject(recovered);
  // Chromium can return a stale handle once after private storage is cleared.
  if (!file) {
    recovered = await reopen();
    file = await recovered.getFile();
  }
  if (!file.size) await new Blob([snapshot]).stream().pipeTo(await recovered.createWritable());
  await storeFile(`project:${key}`, { ...row, handle: recovered });
  return recovered;
}

export async function access(handle: FileHandle, mode: "read" | "readwrite") {
  if (handle.requestPermission && (await handle.requestPermission({ mode })) !== "granted")
    throw new Error(
      mode === "read"
        ? "Read access is required for this media file."
        : "Read and write access is required to edit this project.",
    );
}

export function canPickSave() {
  return typeof window.showSaveFilePicker === "function" && window.top === window;
}

const temporary = new WeakMap<FileHandle, { folder: string; remove: Remove }>();

// Separate directories allow identically named projects without overwriting a draft.
export async function browserFile(name: string) {
  if (!navigator.storage?.getDirectory || !globalThis.FileSystemFileHandle?.prototype.createWritable)
    throw new Error("This browser does not support writable project storage.");
  const root = await navigator.storage.getDirectory();
  const directory = await root.getDirectoryHandle(crypto.randomUUID(), { create: true });
  try {
    const handle = await directory.getFileHandle(name, { create: true });
    temporary.set(handle, {
      folder: directory.name,
      remove: () => root.removeEntry(directory.name, { recursive: true }),
    });
    return handle;
  } catch (error) {
    await root.removeEntry(directory.name);
    throw error;
  }
}

export async function projectHandle(file: File | FileHandle) {
  if (!(file instanceof File)) return file;
  if (!file.name.toLowerCase().endsWith(".shrimp")) throw new Error("Choose a .shrimp project file");
  const handle = await browserFile(file.name);
  try {
    await file.stream().pipeTo(await handle.createWritable());
    return handle;
  } catch (error) {
    await finishOutput(handle, false);
    throw error;
  }
}

// Only discard files created here. A user-selected handle is never temporary.
export async function finishOutput(handle: FileHandle, save: boolean) {
  const remove = temporary.get(handle)?.remove;
  if (!remove) return;
  temporary.delete(handle);
  if (save) {
    try {
      await download(handle, remove);
      return;
    } catch (error) {
      await remove();
      throw error;
    }
  }
  await remove();
}

export async function download(handle: FileHandle, remove?: Remove) {
  downloadFile(await handle.getFile(), remove);
}

export function downloadFile(file: File, remove?: Remove) {
  const link = document.createElement("a");
  link.download = file.name;
  link.href = URL.createObjectURL(file);
  link.click();
  // A file-backed object URL must survive until the browser reads the file.
  setTimeout(() => {
    URL.revokeObjectURL(link.href);
    if (remove) remove().catch(console.error);
  }, 60000);
}

export async function pick(name: string, project: boolean, multiple: boolean) {
  const types = project
    ? [{ description: "Shrimply", accept: { "application/octet-stream": [".shrimp"] } }]
    : [];
  if (name)
    return canPickSave() && window.showSaveFilePicker
      ? window.showSaveFilePicker({ suggestedName: name, types })
      : browserFile(name);
  if (window.showOpenFilePicker && window.top === window)
    return window.showOpenFilePicker({ multiple, types });
  return new Promise<File[]>((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = multiple;
    if (project) input.accept = ".shrimp";
    input.onchange = () => resolve(Array.from(input.files ?? []));
    input.oncancel = () => reject(new DOMException("Cancelled", "AbortError"));
    if (input.showPicker) input.showPicker();
    else input.click();
  });
}

// Keep child file handles for reopening. Only relative names enter the project.
type Dropped = File | FileSystemHandle;
type Import = Dropped | [string, Dropped];
async function droppedFiles(handles: Dropped[]) {
  const result: Import[] = [];
  async function visit(handle: Dropped, parent: string): Promise<void> {
    if (handle instanceof File || handle?.kind !== "directory") {
      if (!handle) throw new Error("The browser did not provide the dropped file.");
      result.push(parent ? [parent + handle.name, handle] : handle);
      return;
    }
    const path = `${parent + handle.name}/`;
    for await (const child of (handle as FileSystemDirectoryHandle).values()) {
      if (!child.name.startsWith(".")) await visit(child, path);
    }
  }
  for (const handle of handles) await visit(handle, "");
  return result;
}

export function listen(
  canvas: HTMLCanvasElement,
  drop: (files: Promise<Import[]>, x: number, y: number) => void,
) {
  canvas.addEventListener("dragover", (e) => {
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
  });
  canvas.addEventListener("drop", (e) => {
    e.preventDefault();
    // All handle requests must start while the data store is still accessible.
    if (!e.dataTransfer) return;
    const items = Array.from(e.dataTransfer.items).filter((item) => item.kind === "file");
    const files = Array.from(e.dataTransfer.files);
    const pending = items.map(async (item, i) => {
      const file = item.getAsFile() ?? files[i];
      let handle: FileSystemHandle | null | undefined;
      try {
        handle = await item.getAsFileSystemHandle?.();
      } catch (error) {
        if (!file) throw error;
      }
      return handle ?? file;
    });
    drop(Promise.all(pending.length ? pending : files).then(droppedFiles), e.offsetX, e.offsetY);
  });
}

export async function lookup(key: string) {
  return files("readonly", (store) => store.get(key));
}

export function storeFile(key: string, file: unknown) {
  return storeFiles([[key, file]]);
}

export function storeFiles(bindings: [string, unknown][], remove = false) {
  if (!bindings.length) return Promise.resolve();
  return files<IDBValidKey | undefined>("readwrite", (store) => {
    let request: IDBRequest<undefined> | IDBRequest<IDBValidKey> | undefined;
    for (const [key, source] of bindings) request = remove ? store.delete(key) : store.put(source, key);
    return request;
  });
}

export async function removeProject(key: string) {
  const row = `project:${key}`;
  const { handle, folder }: Project = await lookup(row);
  try {
    await access(handle, "readwrite");
    const root = await navigator.storage.getDirectory();
    const path = await root.resolve(handle);
    if (path?.length === 2) {
      const directory = await root.getDirectoryHandle(path[0]);
      await directory.removeEntry(path[1]);
      await root.removeEntry(path[0]);
    } else {
      if (!handle.remove) throw new Error("This browser cannot delete the selected file");
      await handle.remove();
    }
  } catch (error) {
    if (!folder || !missingFile(error)) throw error;
  }
  await files("readwrite", (store) => {
    store.delete(mediaRange(key));
    store.delete(`snapshot:${key}`);
    return store.delete(row);
  });
}

export async function sampleColor() {
  return (await new EyeDropper().open()).sRGBHex;
}

export async function readClipboard() {
  if (!navigator.clipboard.read) return navigator.clipboard.readText();
  const items = await navigator.clipboard.read();
  const image = items.find((item) => item.types.includes("image/png"));
  if (image) return new File([await image.getType("image/png")], "Clipboard.png", { type: "image/png" });
  const text = items.find((item) => item.types.includes("text/plain"));
  if (text) return (await text.getType("text/plain")).text();
  throw new Error("The clipboard contains no image or text.");
}

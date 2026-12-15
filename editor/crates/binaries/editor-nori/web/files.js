// File handles must be structured-cloned. Keep capabilities out of project documents.
function database() {
    return new Promise((resolve, reject) => {
        const request = indexedDB.open("shrimply", 1)
        request.onupgradeneeded = () => request.result.createObjectStore("files")
        request.onsuccess = () => resolve(request.result)
        request.onerror = () => reject(request.error)
    })
}

async function files(mode, operation) {
    const db = await database()
    try {
        return await new Promise((resolve, reject) => {
            const tx = db.transaction("files", mode)
            try {
                const request = operation(tx.objectStore("files"))
                tx.oncomplete = () => resolve(request.result)
                tx.onabort = () => reject(tx.error)
            } catch (error) {
                tx.abort()
                reject(error)
            }
        })
    } finally {
        db.close()
    }
}

export async function recent() {
    const rows = await files("readonly", store => store.getAll(IDBKeyRange.bound("project:", "project;")))
    return rows.filter(row => row.entry)
}

function mediaRange(key) {
    return IDBKeyRange.bound(key + ":", key + ";", false, true)
}

export async function remember(handle, entry, copyFrom) {
    let folder = temporary.get(handle)?.folder
    for (const row of await recent()) {
        if (await handle.isSameEntry(row.handle)) {
            entry.path = row.entry.path
            folder = row.folder
            if (folder === undefined && navigator.storage?.getDirectory) {
                const root = await navigator.storage.getDirectory()
                const path = await root.resolve(handle)
                if (path?.length === 2) folder = path[0]
            }
            break
        }
    }
    // A private session can lose its origin filesystem while keeping IndexedDB.
    // Mirror only browser-owned documents, never a user-selected disk file.
    const snapshot = folder && await (await handle.getFile()).arrayBuffer()
    await files("readwrite", store => {
        if (folder) store.put(snapshot, "snapshot:" + entry.path)
        // Save As retains undo/redo, including media absent from the current snapshot.
        if (copyFrom && copyFrom !== entry.path) {
            store.delete(mediaRange(entry.path))
            const request = store.openCursor(mediaRange(copyFrom))
            request.onsuccess = () => {
                const cursor = request.result
                if (!cursor) return
                store.put(cursor.value, entry.path + cursor.key.slice(copyFrom.length))
                cursor.continue()
            }
        }
        return store.put({handle, entry, folder:folder ?? null}, "project:" + entry.path)
    })
    if (folder) handle.shrimplySnapshot = bytes => storeFile("snapshot:" + entry.path, bytes)
    temporary.delete(handle)
    return entry.path
}

export async function openRecent(key) {
    const row = await lookup("project:" + key)
    const {handle, folder} = row
    if (!folder) return handle
    try {
        if ((await handle.getFile()).size) return handle
    } catch (error) {
        if (error.name !== "NotFoundError") throw error
    }
    const snapshot = await lookup("snapshot:" + key)
    if (!snapshot) throw new Error("The browser no longer has this project")
    const root = await navigator.storage.getDirectory()
    const directory = await root.getDirectoryHandle(folder, {create:true})
    const recovered = await directory.getFileHandle(handle.name, {create:true})
    if (!(await recovered.getFile()).size)
        await new Blob([snapshot]).stream().pipeTo(await recovered.createWritable())
    await storeFile("project:" + key, {...row,handle:recovered})
    return recovered
}

export async function access(handle, mode) {
    if (handle.requestPermission && await handle.requestPermission({mode}) !== "granted")
        throw new Error(mode === "read" ? "Read access is required for this media file."
            : "Read and write access is required to edit this project.")
}

export function canPickSave() {
    return typeof window.showSaveFilePicker === "function" && window.top === window
}

const temporary = new WeakMap()

// Separate directories allow identically named projects without overwriting a draft.
export async function browserFile(name) {
    if (!navigator.storage?.getDirectory || !globalThis.FileSystemFileHandle?.prototype.createWritable)
        throw new Error("This browser does not support writable project storage.")
    const root = await navigator.storage.getDirectory()
    const directory = await root.getDirectoryHandle(crypto.randomUUID(), {create:true})
    try {
        const handle = await directory.getFileHandle(name, {create:true})
        temporary.set(handle, {folder:directory.name, remove:() => root.removeEntry(directory.name, {recursive:true})})
        return handle
    } catch (error) {
        await root.removeEntry(directory.name)
        throw error
    }
}

export async function projectHandle(file) {
    if (!(file instanceof File)) return file
    if (!file.name.toLowerCase().endsWith(".shrimp")) throw new Error("Choose a .shrimp project file")
    const handle = await browserFile(file.name)
    try {
        await file.stream().pipeTo(await handle.createWritable())
        return handle
    } catch (error) {
        await finishOutput(handle, false)
        throw error
    }
}

// Only discard files created here. A user-selected handle is never temporary.
export async function finishOutput(handle, save) {
    const remove = temporary.get(handle)?.remove
    if (!remove) return
    temporary.delete(handle)
    if (save) {
        try {
            await download(handle, remove)
            return
        } catch (error) {
            await remove()
            throw error
        }
    }
    await remove()
}

export async function download(handle, remove) {
    downloadFile(await handle.getFile(), remove)
}

export function downloadFile(file, remove) {
    const link = document.createElement("a")
    link.download = file.name
    link.href = URL.createObjectURL(file)
    link.click()
    // A file-backed object URL must survive until the browser reads the file.
    setTimeout(() => {
        URL.revokeObjectURL(link.href)
        if (remove) remove().catch(console.error)
    }, 60000)
}

export async function pick(name, project, multiple) {
    const types = project ? [{description: "Shrimply", accept: {"application/octet-stream": [".shrimp"]}}] : []
    if (name) return canPickSave() ? window.showSaveFilePicker({suggestedName: name, types}) : browserFile(name)
    if (window.showOpenFilePicker && window.top === window) return window.showOpenFilePicker({multiple, types})
    return new Promise((resolve, reject) => {
        const input = document.createElement("input")
        input.type = "file"
        input.multiple = multiple
        if (project) input.accept = ".shrimp"
        input.onchange = () => resolve(Array.from(input.files))
        input.oncancel = () => reject(new DOMException("Cancelled", "AbortError"))
        if (input.showPicker) input.showPicker()
        else input.click()
    })
}

// Keep child file handles for reopening. Only relative names enter the project.
async function droppedFiles(handles) {
    const result = []
    async function visit(handle, parent) {
        if (handle?.kind !== "directory") {
            if (!handle) throw new Error("The browser did not provide the dropped file.")
            result.push(parent ? [parent + handle.name, handle] : handle)
            return
        }
        const path = parent + handle.name + "/"
        for await (const child of handle.values()) {
            if (!child.name.startsWith(".")) await visit(child, path)
        }
    }
    for (const handle of handles) await visit(handle, "")
    return result
}

export function listen(canvas, drop) {
    canvas.addEventListener("dragover", e => {
        e.preventDefault()
        e.dataTransfer.dropEffect = "copy"
    })
    canvas.addEventListener("drop", e => {
        e.preventDefault()
        // All handle requests must start while the data store is still accessible.
        const items = Array.from(e.dataTransfer.items).filter(item => item.kind === "file")
        const files = Array.from(e.dataTransfer.files)
        const pending = items.map(async (item, i) => {
            const file = item.getAsFile() ?? files[i]
            let handle
            try {
                handle = await item.getAsFileSystemHandle?.()
            } catch (error) {
                if (!file) throw error
            }
            return handle ?? file
        })
        drop(Promise.all(pending.length ? pending : files).then(droppedFiles), e.offsetX, e.offsetY)
    })
}

export async function lookup(key) {
    return files("readonly", store => store.get(key))
}

export function storeFile(key, file) {
    return storeFiles([[key, file]])
}

export function storeFiles(bindings, remove = false) {
    return files("readwrite", store => {
        let request
        for (const [key, source] of bindings) request = remove ? store.delete(key) : store.put(source, key)
        return request
    })
}

export async function removeProject(key) {
    const row = "project:" + key
    const {handle,folder} = await lookup(row)
    try {
        await access(handle, "readwrite")
        const root = await navigator.storage.getDirectory()
        const path = await root.resolve(handle)
        if (path?.length === 2) {
            const directory = await root.getDirectoryHandle(path[0])
            await directory.removeEntry(path[1])
            await root.removeEntry(path[0])
        } else {
            await handle.remove()
        }
    } catch (error) {
        if (!folder || error.name !== "NotFoundError") throw error
    }
    await files("readwrite", store => {
        store.delete(mediaRange(key))
        store.delete("snapshot:" + key)
        return store.delete(row)
    })
}

export async function sampleColor() {
    return (await new EyeDropper().open()).sRGBHex
}

export async function readClipboard() {
    if (!navigator.clipboard.read) return navigator.clipboard.readText()
    const items = await navigator.clipboard.read()
    const image = items.find(item => item.types.includes("image/png"))
    if (image) return new File([await image.getType("image/png")], "Clipboard.png", {type:"image/png"})
    const text = items.find(item => item.types.includes("text/plain"))
    if (text) return (await text.getType("text/plain")).text()
    throw new Error("The clipboard contains no image or text.")
}

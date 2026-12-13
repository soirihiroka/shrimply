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
    return (await files("readonly", store => store.getAll(IDBKeyRange.bound("project:", "project;")))).filter(row => row.entry)
}

function mediaRange(key) {
    return IDBKeyRange.bound(key + ":", key + ";", false, true)
}

export async function remember(handle, entry, copyFrom) {
    const rows = await recent()
    for (const row of rows) {
        if (await handle.isSameEntry(row.handle)) {
            entry.path = row.entry.path
            break
        }
    }
    await files("readwrite", store => {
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
        return store.put({handle, entry}, "project:" + entry.path)
    })
    return entry.path
}

export async function access(handle, mode) {
    if (await handle.requestPermission({mode}) !== "granted")
        throw new Error(mode === "read" ? "Read access is required for this media file."
            : "Read and write access is required to edit this project.")
}

export function pick(name, project, multiple) {
    const types = project ? [{description: "Shrimply", accept: {"application/octet-stream": [".shrimp"]}}] : []
    if (name) return window.showSaveFilePicker({suggestedName: name, types})
    return window.showOpenFilePicker({multiple, types})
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
    const {handle} = await lookup(row)
    await access(handle, "readwrite")
    await handle.remove()
    await files("readwrite", store => {
        store.delete(mediaRange(key))
        return store.delete(row)
    })
}

export async function sampleColor() {
    return (await new EyeDropper().open()).sRGBHex
}

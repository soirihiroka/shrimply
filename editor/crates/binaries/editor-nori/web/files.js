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
            const request = operation(tx.objectStore("files"))
            tx.oncomplete = () => resolve(request.result)
            tx.onabort = () => reject(tx.error)
        })
    } finally {
        db.close()
    }
}

export async function recent() {
    return (await files("readonly", store => store.getAll(IDBKeyRange.bound("project:", "project;")))).filter(row => row.entry)
}

export async function remember(handle, entry) {
    const rows = await recent()
    for (const row of rows) {
        if (await handle.isSameEntry(row.handle)) {
            entry.path = row.entry.path
            break
        }
    }
    await files("readwrite", store => store.put({handle, entry}, "project:" + entry.path))
    return entry.path
}

export async function access(handle) {
    if (await handle.requestPermission({mode: "readwrite"}) !== "granted")
        throw new Error("Read and write access is required to edit this project.")
}

export function pick(name, project, multiple) {
    const types = project ? [{description: "Shrimply", accept: {"application/octet-stream": [".shrimp"]}}] : []
    if (name) return window.showSaveFilePicker({suggestedName: name, types})
    return window.showOpenFilePicker({multiple, types})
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
        drop(Promise.all(items.map(async item => {
            const file = item.getAsFile()
            return await item.getAsFileSystemHandle?.() ?? file
        })), e.offsetX, e.offsetY)
    })
}

export async function lookup(key) {
    return files("readonly", store => store.get(key))
}

export async function storeFile(key, file) {
    await files("readwrite", store => store.put(file, key))
}

export async function removeProject(key) {
    key = "project:" + key
    const {handle} = await lookup(key)
    await access(handle)
    await handle.remove()
    await files("readwrite", store => store.delete(key))
}

export async function sampleColor() {
    return (await new EyeDropper().open()).sRGBHex
}

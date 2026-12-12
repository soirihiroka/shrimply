// Browser-only capture and muxing. Nori owns the track, position and project edits.
let active
let publish
function features(track) {
    const settings = track.getSettings()
    const result = []
    for (const [id, range] of Object.entries(track.getCapabilities?.() ?? {})) {
        const value = settings[id]
        let kind
        if (typeof value === "number" && range.max > range.min) {
            kind = {kind:"float", min:range.min, max:range.max, step:range.step || 1, default:value}
        } else if (Array.isArray(range) && range.length > 1) {
            if (typeof value === "boolean") kind = {kind:"bool", default:value}
            if (typeof value === "string") kind = {kind:"choice", default:value, options:range.map(v=>({label:v,value:v}))}
        }
        if (kind) result.push({id, label:id, kind, current:{kind:kind.kind,value}})
    }
    return result
}

async function enumerate() {
    const devices = [{id:"screen",name:"Screen",media:"video"}]
    for (const d of await navigator.mediaDevices.enumerateDevices()) {
        if (!d.kind.endsWith("input")) continue
        const media = d.kind.slice(0,-5)
        const id = d.deviceId || "default"
        const track = active?.stream.getTracks().find(t => t.kind===media && t.getSettings().deviceId===id)
        devices.push({id,name:d.label || media,media,features:track ? features(track) : []})
    }
    publish(JSON.stringify(devices))
}

export function watchDevices(callback) {
    if (!navigator.mediaDevices) return
    publish=callback
    navigator.mediaDevices.addEventListener("devicechange",enumerate)
    enumerate().catch(console.error)
}

function record(stream,options) {
    const recorder = new MediaRecorder(stream,options)
    const chunks = []
    const result = new Promise((resolve,reject)=>{
        recorder.ondataavailable = event=>{if (event.data.size) chunks.push(event.data)}
        recorder.onerror = event=>reject(event.error)
        recorder.onstop = ()=>{
            for (const track of stream.getTracks()) track.stop()
            if (chunks.length) resolve(new Blob(chunks,{type:recorder.mimeType}))
            else reject(new Error("No media was captured"))
        }
    })
    recorder.start(1000)
    return {stream,recorder,result}
}

export async function configure(settings) {
    const track=active.stream.getTracks()[0]
    const constraints={}
    for (const [key,setting] of Object.entries(JSON.parse(settings))) constraints[key]={exact:setting.value}
    await track.applyConstraints(constraints)
}

export async function capture(video,id,settings,duration,started) {
    const device=id && id!=="default" ? {deviceId:{exact:id}} : true
    const stream=id==="screen" ? await navigator.mediaDevices.getDisplayMedia({video:true}) :
        await navigator.mediaDevices.getUserMedia(video?{video:device}:{audio:device})
    let timer
    try {
        const mimeType=video && MediaRecorder.isTypeSupported("video/mp4") ? "video/mp4" : undefined
        active=record(stream,{mimeType})
        await configure(settings)
        await enumerate()
        started()
        for (const track of stream.getTracks()) track.onended=stopCapture
        if (duration>0) timer=setTimeout(stopCapture,duration*1000)
        const data=await active.result
        const ext=data.type.includes("mp4")?(video?"mp4":"m4a"):"webm"
        return new File([data],"Recording-"+Date.now()+"."+ext,{type:data.type})
    } finally {
        clearTimeout(timer)
        for (const track of stream.getTracks()) track.stop()
        active=undefined
    }
}
export function stopCapture(){
    if (active && active.recorder.state!=="inactive") active.recorder.stop()
}

export function encode(canvas,fps,bitrate,audio) {
    const stream=canvas ? canvas.captureStream(fps) : new MediaStream()
    if (audio) for (const track of audio.stream.getAudioTracks()) stream.addTrack(track)
    return record(stream,{mimeType:canvas?"video/webm":"audio/webm",videoBitsPerSecond:bitrate})
}
export async function finish(job,handle){
    if (job.recorder.state!=="inactive") job.recorder.stop()
    const blob=await job.result
    if (!handle) return
    const writer=await handle.createWritable()
    try {
        await writer.write(blob)
        await writer.close()
    } catch (error) {
        await writer.abort().catch(()=>{})
        throw error
    }
}

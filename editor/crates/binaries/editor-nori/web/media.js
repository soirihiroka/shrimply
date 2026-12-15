// Browser-only capture and muxing. Nori owns the track, position and project edits.
import {finishOutput} from "./files.js"

let active
let stopping=false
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
    const devices = navigator.mediaDevices.getDisplayMedia ? [{id:"screen",name:"Screen",media:"video"}] : []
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
    stopping=false
    const device=id && id!=="default" ? {deviceId:{exact:id}} : true
    const stream=id==="screen" ? await navigator.mediaDevices.getDisplayMedia({video:true}) :
        await navigator.mediaDevices.getUserMedia(video?{video:device}:{audio:device})
    let timer
    try {
        if (stopping) throw new DOMException("Recording cancelled", "AbortError")
        const mimeType=video && MediaRecorder.isTypeSupported("video/mp4") ? "video/mp4" : undefined
        active={stream}
        await configure(settings)
        await enumerate()
        if (stopping) throw new DOMException("Recording cancelled", "AbortError")
        active=record(stream,{mimeType})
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
        enumerate().catch(console.error)
    }
}
export function stopCapture(){
    stopping=true
    if (active?.recorder && active.recorder.state!=="inactive") active.recorder.stop()
}


// Web Audio's offline buffer sources always change pitch with playbackRate.
// Use the same FFmpeg tempo chain as native for pitch-preserving cuts.
async function stretch(codec, source, spec, offset, rate, duration, loopEnd, signal) {
    const hz = source.sampleRate
    if (source.numberOfChannels > 2) {
        const stereo = new OfflineAudioContext(2, source.length, hz)
        const input = stereo.createBufferSource()
        input.buffer = source
        input.connect(stereo.destination)
        input.start()
        source = await stereo.startRendering()
    }
    const output = new AudioBuffer({numberOfChannels:2, sampleRate:hz, length:Math.ceil(duration * hz)})
    const limit = loopEnd ? Math.min(source.length, Math.round(loopEnd * hz)) : source.length
    let pos = Math.round(offset * hz), written = 0
    let remaining = Math.ceil(duration * rate * hz)
    const filter = codec.ccall("ika_tempo_open", "number", ["number","string"], [hz, spec])
    if (!filter) throw new Error("Could not initialize pitch-preserving audio")
    try {
        codec.ikaReadAudio = (left, right) => {
            source.copyFromChannel(left, 0, pos)
            if (source.numberOfChannels === 1) right.set(left)
            else source.copyFromChannel(right, 1, pos)
        }
        codec.ikaWriteAudio = (left, right) => {
            if (written >= output.length) return
            output.copyToChannel(left, 0, written)
            output.copyToChannel(right, 1, written)
            written += left.length
        }
        let yieldAt = performance.now() + 8
        while (true) {
            signal.throwIfAborted()
            if (loopEnd && limit) pos %= limit
            const count = Math.max(0, Math.min(8192, remaining, limit - pos))
            if (codec._ika_tempo_process(filter, count) < 0) throw new Error("Audio tempo filter failed")
            if (!count || written >= output.length) break
            pos += count
            remaining -= count
            if (performance.now() >= yieldAt) {
                await new Promise(resolve => setTimeout(resolve, 0))
                yieldAt = performance.now() + 8
            }
        }
        // Like the native mixer, use ordinary resampling for clips shorter
        // than the filter's first window if flushing emitted no samples.
        return written ? output : null
    } finally {
        codec._ika_tempo_close(filter)
        delete codec.ikaReadAudio
        delete codec.ikaWriteAudio
    }
}

async function mix(codec, tracks, decoded, duration, signal) {
    const context = new OfflineAudioContext(2, Math.ceil(duration * 48000), 48000)
    for (const [source, start, end, offset, rate, levels, loopEnd, tempo] of tracks) {
        signal.throwIfAborted()
        const node = context.createBufferSource()
        if (typeof source === "string" && !decoded.has(source)) {
            const response = await fetch(source, {signal})
            decoded.set(source, await context.decodeAudioData(await response.arrayBuffer()))
        }
        const buffer = decoded.get(source) ?? source
        let adjusted
        if (tempo) {
            const [spec, parentRate, key] = tempo
            adjusted = await stretch(codec, buffer, spec, offset, rate / parentRate, (end - start) * parentRate, loopEnd, signal)
            if (adjusted) decoded.set(key, adjusted)
        }
        node.buffer = adjusted ?? buffer
        if (loopEnd && !adjusted) {
            node.loop = true
            node.loopEnd = loopEnd
        }
        node.playbackRate.value = adjusted ? tempo[1] : rate
        const gain = context.createGain()
        for (const [time, value] of levels) gain.gain.setValueAtTime(value, time)
        node.connect(gain).connect(context.destination)
        node.start(start, adjusted ? 0 : offset)
        node.stop(end)
    }
    signal.throwIfAborted()
    return context.startRendering()
}

export async function encode(handle, size, fps, bitrate, tracks, decoded, duration) {
    const job = {handle, cursor:0, pending:0, frames:0, packets:0}
    let codec
    const fail = error => { job.error ??= error }
    const output = index => (chunk) => {
        if (job.error) return
        const ptr = codec._malloc(chunk.byteLength)
        try {
            if (!ptr) throw new Error("Insufficient packet memory")
            chunk.copyTo(codec.HEAPU8.subarray(ptr,ptr+chunk.byteLength))
            if (codec._ika_mux_packet(job.mux,index,chunk.type==="key",ptr,chunk.byteLength,
                    chunk.timestamp,chunk.duration ?? 0,job.buffer?.length ?? 0)<0) throw new Error("WebM packet write failed")
            if (size && index===0) job.packets++
        } catch (error) { fail(error) }
        finally { codec._free(ptr) }
    }
    try {
        const {default: load} = await import(new URL("ika-ffmpeg.js", document.baseURI))
        codec = job.codec = await load()
        if (size) {
            const config = {codec:"vp8", width:size[0], height:size[1], framerate:fps, bitrate}
            if (!(await VideoEncoder.isConfigSupported(config)).supported)
                throw new Error("VP8 encoding unavailable at this resolution")
            job.video = new VideoEncoder({output:output(0), error:fail})
            job.video.configure(config)
        }
        if (tracks.length) {
            job.audio = new AudioEncoder({output:output(size?1:0), error:fail})
            job.audio.configure({codec:"opus", sampleRate:48000, numberOfChannels:2, bitrate:128000})
        }
        job.writer = await handle.createWritable()
        codec.ikaPosition = 0
        codec.ikaWrite = data => {
            job.pending++
            job.writer.write({type:"write",position:codec.ikaPosition,data})
                .catch(fail).finally(()=>job.pending--)
            codec.ikaPosition += data.length
        }
        job.mux = codec._ika_mux_open(size?.[0] ?? 0,size?.[1] ?? 0,!!job.audio)
        if (!job.mux) throw new Error("Could not open the WebM muxer")
        if (job.audio) {
            job.mixer = new AbortController()
            mix(codec, tracks, decoded, duration, job.mixer.signal).then(buffer => { job.buffer = buffer }, fail)
        }
        return job
    } catch (error) {
        await finish(job,false)
        throw error
    }
}

export function ready(job) {
    if (job.error) throw job.error
    if (job.audio && !job.buffer) return false
    return job.pending<16 && (job.video?.encodeQueueSize ?? 0)<4 && (job.audio?.encodeQueueSize ?? 0)<16
}

export function submit(job, canvas, timestamp, end) {
    if (canvas) {
        // A WebGPU canvas can hand WebCodecs an empty back buffer. Transfer
        // ownership of the finished texture before taking the next frame.
        const image = canvas.transferToImageBitmap()
        try {
            const frame = new VideoFrame(image, {alpha:"discard",timestamp,duration:end-timestamp})
            try { job.video.encode(frame,{keyFrame:job.frames++ % 120===0}) }
            finally { frame.close() }
        } finally { image.close() }
    }
    const {buffer}=job
    // One Opus packet covers 20 ms at 48 kHz.
    while (buffer && job.cursor < buffer.length && job.cursor*1e6 < end*buffer.sampleRate) {
        const data = new Float32Array(2*960)
        for (let channel=0;channel<2;channel++)
            buffer.copyFromChannel(data.subarray(channel*960,(channel+1)*960),channel,job.cursor)
        const samples = new AudioData({format:"f32-planar",sampleRate:buffer.sampleRate,
            numberOfChannels:2,numberOfFrames:960,timestamp:job.cursor*1e6/buffer.sampleRate,data})
        try { job.audio.encode(samples) }
        finally { samples.close() }
        job.cursor+=960
    }
}

export async function finish(job,save) {
    try {
        if (!save) {
            job.mixer?.abort()
            return
        }
        await Promise.all([job.video?.flush(),job.audio?.flush()])
        if (job.error) throw job.error
        if (job.video && (!job.frames || job.frames!==job.packets)) throw new Error("Incomplete video export")
        if (job.codec._ika_mux_finish(job.mux)<0) throw new Error("WebM finalization failed")
        await job.writer.close()
        job.writer=null
        await finishOutput(job.handle, true)
    } finally {
        for (const encoder of [job.video,job.audio]) if (encoder && encoder.state!=="closed") encoder.close()
        if (job.mux) job.codec._ika_mux_close(job.mux)
        if (job.writer) await job.writer.abort().catch(()=>{})
        await finishOutput(job.handle, false)
    }
}

// Reserve clipboard access during the user gesture. Decoding may outlive it.
export function png_output(handle) {
    if (handle) return {handle}
    const image = Promise.withResolvers()
    const write = navigator.clipboard.write([new ClipboardItem({"image/png": image.promise})])
    write.catch(() => {}) // observed by save_png after the render completes
    return {image, write}
}

export async function save_png({handle, image, write}, canvas) {
    if (!canvas) {
        if (handle) await finishOutput(handle, false)
        image?.reject(new DOMException("Capture cancelled", "AbortError"))
        return
    }
    const png = canvas.convertToBlob({type:"image/png"})
    if (image) {
        image.resolve(png)
        return write
    }
    try {
        const data = await png
        await data.stream().pipeTo(await handle.createWritable())
        await finishOutput(handle, true)
    } finally {
        await finishOutput(handle, false)
    }
}

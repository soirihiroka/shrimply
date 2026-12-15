// Browser-only capture and muxing. Nori owns the track, position and project edits.

import type { Frame, Open, Settings } from "./export-types.js";
import { finishOutput } from "./files.js";
import type { Codec } from "./ika-encode.js";

type Track = [
  AudioBuffer | string,
  number,
  number,
  number,
  number,
  [number, number][],
  number?,
  [string, number, string]?,
];
type Decoded = Map<string, AudioBuffer>;
type Helpers = {
  gif: (rgba: Uint8ClampedArray, width: number, height: number, colors: number) => Uint8Array<ArrayBuffer>;
  aac_block: (input: Float32Array) => Uint8Array<ArrayBuffer> | undefined;
  free: () => void;
};
type Job = {
  settings: Settings;
  handle: FileSystemFileHandle;
  helpers: Helpers;
  writer: FileSystemWritableFileStream;
  worker: Worker;
  surface?: OffscreenCanvasRenderingContext2D;
  mixer?: AbortController;
  buffer?: AudioBuffer;
  block: number;
  cursor: number;
  pending: number;
  frames: number;
  packets: number;
  error?: unknown;
  opened: PromiseWithResolvers<void>;
  finished: PromiseWithResolvers<void>;
};

// Probe independently of editor startup. Recheck the exact project in the worker.
const videoCodecs: Record<string, Record<string, string>> = {
  h264: { high: "avc1.640034", main: "avc1.4d0034", baseline: "avc1.420034" },
  hevc: { default: "hvc1.1.6.L156.B0" },
  vp8: { default: "vp8" },
  vp9: { default: "vp09.00.52.08" },
  av1: { default: "av01.0.13M.08" },
};
const annexB = { avc: { format: "annexb" } } as const;
let available: string | undefined;
export function web_encoders() {
  return available;
}

async function probeVideo() {
  const supported: Record<string, Partial<VideoEncoderConfig & { webProfile: string }>[]> = {};
  const probes = [];
  for (const [name, profiles] of Object.entries(videoCodecs)) {
    for (const [webProfile, codec] of Object.entries(profiles))
      for (const hardwareAcceleration of ["no-preference", "prefer-hardware", "prefer-software"] as const)
        for (const latencyMode of ["quality", "realtime"] as const)
          for (const bitrateMode of ["variable", "constant"] as const) {
            const options = { hardwareAcceleration, latencyMode, bitrateMode };
            probes.push(
              VideoEncoder.isConfigSupported({
                codec,
                width: 1920,
                height: 1080,
                framerate: 30,
                bitrate: 8000000,
                ...options,
                ...(name === "h264" && annexB),
              })
                .then((result) => {
                  if (!result.supported) return;
                  supported[name] ??= [];
                  supported[name].push({ ...options, webProfile });
                })
                .catch(() => {}),
            );
          }
  }
  await Promise.all(probes);
  available = JSON.stringify(supported);
}
if (globalThis.VideoEncoder) probeVideo();

let active: { stream: MediaStream; recorder?: MediaRecorder } | undefined;
let stopping = false;
let publish: (devices: string) => void;
function features(track: MediaStreamTrack) {
  const settings = track.getSettings() as Record<string, unknown>;
  const result = [];
  for (const [id, range] of Object.entries(
    (track.getCapabilities?.() ?? {}) as Record<
      string,
      { max: number; min: number; step?: number } | unknown[]
    >,
  )) {
    const value = settings[id];
    let kind:
      | {
          kind: string;
          default: unknown;
          min?: number;
          max?: number;
          step?: number;
          options?: { label: unknown; value: unknown }[];
        }
      | undefined;
    if (typeof value === "number" && !Array.isArray(range) && range.max > range.min) {
      kind = { kind: "float", min: range.min, max: range.max, step: range.step || 1, default: value };
    } else if (Array.isArray(range) && range.length > 1) {
      if (typeof value === "boolean") kind = { kind: "bool", default: value };
      if (typeof value === "string")
        kind = { kind: "choice", default: value, options: range.map((v) => ({ label: v, value: v })) };
    }
    if (kind) result.push({ id, label: id, kind, current: { kind: kind.kind, value } });
  }
  return result;
}

async function enumerate() {
  const devices: { id: string; name: string; media: string; features?: ReturnType<typeof features> }[] =
    "getDisplayMedia" in navigator.mediaDevices ? [{ id: "screen", name: "Screen", media: "video" }] : [];
  for (const d of await navigator.mediaDevices.enumerateDevices()) {
    if (!d.kind.endsWith("input")) continue;
    const media = d.kind.slice(0, -5);
    const id = d.deviceId || "default";
    const track = active?.stream.getTracks().find((t) => t.kind === media && t.getSettings().deviceId === id);
    devices.push({ id, name: d.label || media, media, features: track ? features(track) : [] });
  }
  publish(JSON.stringify(devices));
}

export function watchDevices(callback: typeof publish) {
  if (!navigator.mediaDevices) return;
  publish = callback;
  navigator.mediaDevices.addEventListener("devicechange", enumerate);
  enumerate().catch(console.error);
}

function record(stream: MediaStream, options: MediaRecorderOptions) {
  const recorder = new MediaRecorder(stream, options);
  const chunks: Blob[] = [];
  const result = new Promise<Blob>((resolve, reject) => {
    recorder.ondataavailable = (event) => {
      if (event.data.size) chunks.push(event.data);
    };
    recorder.onerror = (event) => reject("error" in event ? event.error : new Error("Recording failed"));
    recorder.onstop = () => {
      for (const track of stream.getTracks()) track.stop();
      if (chunks.length) resolve(new Blob(chunks, { type: recorder.mimeType }));
      else reject(new Error("No media was captured"));
    };
  });
  recorder.start(1000);
  return { stream, recorder, result };
}

export async function configure(settings: string) {
  if (!active) throw new Error("No active capture");
  const track = active.stream.getTracks()[0];
  const constraints: Record<string, { exact: string | number | boolean }> = {};
  for (const [key, setting] of Object.entries<{ value: string | number | boolean }>(JSON.parse(settings)))
    constraints[key] = { exact: setting.value };
  await track.applyConstraints(constraints);
}

export async function capture(
  video: boolean,
  id: string,
  settings: string,
  duration: number,
  started: () => void,
) {
  stopping = false;
  const device = id && id !== "default" ? { deviceId: { exact: id } } : true;
  const stream =
    id === "screen"
      ? await navigator.mediaDevices.getDisplayMedia({ video: true })
      : await navigator.mediaDevices.getUserMedia(video ? { video: device } : { audio: device });
  let timer: number | undefined;
  try {
    if (stopping) throw new DOMException("Recording cancelled", "AbortError");
    const mimeType = video && MediaRecorder.isTypeSupported("video/mp4") ? "video/mp4" : undefined;
    active = { stream };
    await configure(settings);
    await enumerate();
    if (stopping) throw new DOMException("Recording cancelled", "AbortError");
    const recording = record(stream, { mimeType });
    active = recording;
    started();
    for (const track of stream.getTracks()) track.onended = stopCapture;
    if (duration > 0) timer = setTimeout(stopCapture, duration * 1000);
    const data = await recording.result;
    const ext = data.type.includes("mp4") ? (video ? "mp4" : "m4a") : "webm";
    return new File([data], `Recording-${Date.now()}.${ext}`, { type: data.type });
  } finally {
    clearTimeout(timer);
    for (const track of stream.getTracks()) track.stop();
    active = undefined;
    enumerate().catch(console.error);
  }
}
export function stopCapture() {
  stopping = true;
  if (active?.recorder && active.recorder.state !== "inactive") active.recorder.stop();
}

// Web Audio's offline buffer sources always change pitch with playbackRate.
// Use the same FFmpeg tempo chain as native for pitch-preserving cuts.
async function stretch(
  codec: Codec,
  source: AudioBuffer,
  spec: string,
  offset: number,
  rate: number,
  duration: number,
  loopEnd: number,
  signal: AbortSignal,
) {
  const hz = source.sampleRate;
  if (source.numberOfChannels > 2) {
    const stereo = new OfflineAudioContext(2, source.length, hz);
    const input = stereo.createBufferSource();
    input.buffer = source;
    input.connect(stereo.destination);
    input.start();
    source = await stereo.startRendering();
  }
  const output = new AudioBuffer({ numberOfChannels: 2, sampleRate: hz, length: Math.ceil(duration * hz) });
  const limit = loopEnd ? Math.min(source.length, Math.round(loopEnd * hz)) : source.length;
  let pos = Math.round(offset * hz),
    written = 0;
  let remaining = Math.ceil(duration * rate * hz);
  const filter = codec.ccall("ika_tempo_open", "number", ["number", "string"], [hz, spec]);
  if (!filter) throw new Error("Could not initialize pitch-preserving audio");
  try {
    codec.ikaReadAudio = (left, right) => {
      source.copyFromChannel(left, 0, pos);
      if (source.numberOfChannels === 1) right.set(left);
      else source.copyFromChannel(right, 1, pos);
    };
    codec.ikaWriteAudio = (left, right) => {
      if (written >= output.length) return;
      output.copyToChannel(left, 0, written);
      output.copyToChannel(right, 1, written);
      written += left.length;
    };
    let yieldAt = performance.now() + 8;
    while (true) {
      signal.throwIfAborted();
      if (loopEnd && limit) pos %= limit;
      const count = Math.max(0, Math.min(8192, remaining, limit - pos));
      if (codec._ika_tempo_process(filter, count) < 0) throw new Error("Audio tempo filter failed");
      if (!count || written >= output.length) break;
      pos += count;
      remaining -= count;
      if (performance.now() >= yieldAt) {
        await new Promise((resolve) => setTimeout(resolve, 0));
        yieldAt = performance.now() + 8;
      }
    }
    // Like the native mixer, use ordinary resampling for clips shorter
    // than the filter's first window if flushing emitted no samples.
    return written ? output : null;
  } finally {
    codec._ika_tempo_close(filter);
    delete codec.ikaReadAudio;
    delete codec.ikaWriteAudio;
  }
}

async function mix(tracks: Track[], decoded: Decoded, duration: number, hz: number, signal: AbortSignal) {
  let codec: Codec | undefined;
  const context = new OfflineAudioContext(2, Math.ceil(duration * hz), hz);
  for (const [source, start, end, offset, rate, levels, loopEnd = 0, tempo] of tracks) {
    signal.throwIfAborted();
    const node = context.createBufferSource();
    if (typeof source === "string" && !decoded.has(source)) {
      const response = await fetch(source, { signal });
      decoded.set(source, await context.decodeAudioData(await response.arrayBuffer()));
    }
    const buffer = typeof source === "string" ? decoded.get(source) : source;
    if (!buffer) throw new Error("Missing decoded audio");
    let adjusted: AudioBuffer | null = null;
    if (tempo) {
      codec ??= await (await import("./ika-encode.js")).default();
      const [spec, parentRate, key] = tempo;
      adjusted = await stretch(
        codec,
        buffer,
        spec,
        offset,
        rate / parentRate,
        (end - start) * parentRate,
        loopEnd,
        signal,
      );
      if (adjusted) decoded.set(key, adjusted);
    }
    node.buffer = adjusted ?? buffer;
    if (loopEnd && !adjusted) {
      node.loop = true;
      node.loopEnd = loopEnd;
    }
    node.playbackRate.value = adjusted && tempo ? tempo[1] : rate;
    const gain = context.createGain();
    for (const [time, value] of levels) gain.gain.setValueAtTime(value, time);
    node.connect(gain).connect(context.destination);
    node.start(start, adjusted ? 0 : offset);
    node.stop(end);
  }
  signal.throwIfAborted();
  return context.startRendering();
}

export async function encode(
  handle: FileSystemFileHandle,
  size: Open["size"],
  json: string,
  subtitles: Open["subtitles"],
  helpers: Helpers,
  tracks: Track[],
  decoded: Decoded,
  duration: number,
) {
  const settings: Settings = JSON.parse(json);
  const profiles = settings.video && videoCodecs[settings.video];
  if (profiles && size) {
    const [num, den] = settings.rate;
    settings.web = {
      codec: profiles.default ?? profiles[settings.webProfile ?? "default"],
      ...(settings.video === "h264" && annexB),
      ...(settings.muxer === "avi" && settings.video === "hevc" && { hevc: { format: "annexb" } }),
      width: size[0],
      height: size[1],
      framerate: num / den,
      bitrate: settings.bitrate_kbps * 1000,
      bitrateMode: settings.rate_control === "constant_bitrate" ? "constant" : "variable",
      hardwareAcceleration: settings.hardwareAcceleration,
      latencyMode: settings.latencyMode,
    };
  }
  let writer: FileSystemWritableFileStream | undefined;
  let worker: Worker | undefined;
  try {
    writer = await handle.createWritable();
    worker = new Worker(new URL("ika-export.js", document.baseURI), { type: "module" });
    const job: Job = {
      handle,
      helpers,
      settings,
      writer,
      worker,
      block: 0,
      cursor: 0,
      pending: 0,
      frames: 0,
      packets: 0,
      opened: Promise.withResolvers(),
      finished: Promise.withResolvers(),
    };
    const fail = (error: unknown) => {
      job.error ??= error;
      job.opened.reject(error);
      job.finished.reject(error);
    };
    job.finished.promise.catch(() => {}); // observed on finalization or cancellation
    worker.onerror = (event) => fail(new Error(event.message || "Could not load export worker"));
    worker.onmessage = ({ data }) => {
      switch (data.type) {
        case "opened":
          job.block = data.block;
          job.opened.resolve();
          break;
        case "processed":
          job.pending--;
          break;
        case "finished":
          job.finished.resolve();
          break;
        case "error":
          fail(new Error(data.message));
          break;
        case "write":
          job.pending++;
          job.writer
            .write(data)
            .catch(fail)
            .finally(() => job.pending--);
          break;
      }
    };
    worker.postMessage({ type: "open", size, settings, subtitles } satisfies Open);
    await job.opened.promise;
    if (settings.video === "gif" && size) {
      const surface = new OffscreenCanvas(...size).getContext("2d", { willReadFrequently: true });
      if (!surface) throw new Error("Could not create GIF surface");
      job.surface = surface;
    }
    if (settings.audio) {
      job.mixer = new AbortController();
      mix(tracks, decoded, duration, settings.audio_sample_rate, job.mixer.signal).then((buffer) => {
        job.buffer = buffer;
      }, fail);
    }
    return job;
  } catch (error) {
    await cleanup(handle, helpers, worker, writer);
    throw error;
  }
}

export function ready(job: Job) {
  if (job.error) throw job.error;
  return (!job.mixer || job.buffer) && job.pending < 3;
}

export function submit(job: Job, canvas: OffscreenCanvas | undefined, end: number) {
  const message: Frame = { end };
  const transfer: Transferable[] = [];
  if (canvas && job.settings.web) {
    const [num, den] = job.settings.rate;
    const timestamp = Math.round((job.frames++ * den * 1e6) / num);
    message.image = new VideoFrame(canvas, { timestamp, alpha: "discard" });
    transfer.push(message.image);
  } else if (canvas) {
    const image = canvas.transferToImageBitmap();
    if (job.surface) {
      try {
        job.surface.globalCompositeOperation = "copy";
        job.surface.drawImage(image, 0, 0);
        const { width, height } = image;
        const rgba = job.surface.getImageData(0, 0, width, height).data;
        message.pixels = job.helpers.gif(rgba, width, height, job.settings.gif_palette_colors);
        transfer.push(message.pixels.buffer);
      } finally {
        image.close();
      }
    } else {
      message.image = image;
      transfer.push(image);
    }
  }
  const { buffer, block } = job;
  if (buffer && job.cursor < buffer.length) {
    const limit = Math.min(buffer.length, Math.ceil((end * buffer.sampleRate) / (block * 1e6)) * block);
    const samples = new Float32Array((limit - job.cursor) * 2);
    for (let c = 0; c < 2; c++) {
      const channel = buffer.getChannelData(c);
      for (let i = job.cursor; i < limit; i++) samples[(i - job.cursor) * 2 + c] = channel[i];
    }
    if (job.settings.aac) {
      const packets: NonNullable<Frame["aac"]> = [];
      message.aac = packets;
      const encodeBlock = (input: Float32Array) => {
        const data = job.helpers.aac_block(input);
        if (!data) return;
        const start = (job.packets++ - 1) * block;
        packets.push([start, Math.min(block, buffer.length - start), data]);
        transfer.push(data.buffer);
      };
      for (let i = 0; i < samples.length; i += block * 2) encodeBlock(samples.subarray(i, i + block * 2));
      if (limit === buffer.length) {
        while ((job.packets - 1) * block < limit) encodeBlock(new Float32Array());
      }
    } else if (samples.length) {
      message.samples = samples;
      transfer.push(samples.buffer);
    }
    job.cursor = limit;
  }
  job.pending++;
  job.worker.postMessage(message, transfer);
}

export async function finish(job: Job, save: boolean) {
  let closed = false;
  try {
    if (!save) return;
    if (job.error) throw job.error;
    job.worker.postMessage({ type: "finish" });
    await job.finished.promise;
    await job.writer.close();
    closed = true;
    await finishOutput(job.handle, true);
  } finally {
    job.mixer?.abort();
    await cleanup(job.handle, job.helpers, job.worker, closed ? undefined : job.writer);
  }
}

async function cleanup(
  handle: FileSystemFileHandle,
  helpers: Helpers,
  worker?: Worker,
  writer?: FileSystemWritableFileStream,
) {
  worker?.terminate();
  helpers.free();
  if (writer) await writer.abort().catch(() => {});
  await finishOutput(handle, false);
}

export async function save_blob(handle: FileSystemFileHandle, data: Blob | Promise<Blob>) {
  try {
    await (await data).stream().pipeTo(await handle.createWritable());
    await finishOutput(handle, true);
  } finally {
    await finishOutput(handle, false);
  }
}

// Reserve clipboard access during the user gesture. Decoding may outlive it.
export function png_output(handle?: FileSystemFileHandle) {
  if (handle) return { handle };
  const image = Promise.withResolvers<Blob>();
  const write = navigator.clipboard.write([new ClipboardItem({ "image/png": image.promise })]);
  write.catch(() => {}); // observed by save_png after the render completes
  return { image, write };
}

export async function save_png(
  { handle, image, write }: ReturnType<typeof png_output>,
  canvas?: OffscreenCanvas,
) {
  if (!canvas) {
    if (handle) await finishOutput(handle, false);
    image?.reject(new DOMException("Capture cancelled", "AbortError"));
    return;
  }
  const png = canvas.convertToBlob({ type: "image/png" });
  if (image) {
    image.resolve(png);
    return write;
  }
  return save_blob(handle, png);
}

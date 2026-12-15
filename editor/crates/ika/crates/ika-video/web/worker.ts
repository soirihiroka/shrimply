type Module = {
  HEAPU8: Uint8Array;
  ccall(name: string, result: "number", types: string[], args: number[]): number;
  ccall(name: string, result: "number", types: string[], args: number[], options: { async: true }): Promise<number>;
  _malloc(length: number): number;
  _free(pointer: number): void;
  UTF8ToString(pointer: number): string;
  ikaRead: (source: number, offset: number, length: number) => Promise<Uint8Array>;
  ikaReadFailure?: string;
};
type Source = {
  input: Blob | string;
  length: number;
  validator?: string;
  metadata?: Metadata;
  decoderConfig?: VideoDecoderConfig | null;
  grainRejected?: boolean;
  prefetch?: { start: number; abort: AbortController; ready: Promise<void> };
};
type Metadata = { audio: number; width: number; height: number; rotation: number; duration: number; proresDepth: number; braw: number; premultiplied: number };
type Frame = { time: number; preview?: ImageBitmap; grain?: number; decoded: number | VideoFrame | Uint8Array };
type Session = {
  source: number;
  context: number;
  frames: Frame[];
  prores: boolean;
  braw: boolean;
  codec?: VideoDecoder;
  grain?: { handle: number; first?: VideoDecoderConfig; pending: Map<number, number | undefined>; free: number[] };
  failure?: string;
  target: number;
  eof: boolean;
  bitmapContext?: OffscreenCanvasRenderingContext2D;
  decodeReady?: () => void;
  discardedTimestamp?: number;
  needsSeek?: boolean;
  playbackStart?: number;
  pendingRefine?: number;
  mode: Mode;
};
type Mode = "scrub" | "playback" | "export";
type Request =
  | { type: "clearCache" }
  | { type: "open"; request: number; source: number; input: Blob | string }
  | { type: "drop"; source: number }
  | { type: "sample"; request: number; source: number; cursor: string; time: number; mode: Mode; accurate?: boolean; previous?: number; prores: boolean; braw?: boolean; av1?: boolean; bitmapLimits?: [number, number]; previewScale?: number }
  | { type: "evict"; cursor: string }
  | { type: "release"; cursor: string }
  | { type: "cancel"; cursor: string };

const context: DedicatedWorkerGlobalScope = self as unknown as DedicatedWorkerGlobalScope;
const sources = new Map<number, Source>();
const sessions = new Map<string, Session>();
const blocks = new Map<string, Uint8Array>();
const queued = new Map<number, string>();
const readAhead = 2 * 1024 * 1024;
const maxCachedBytes = 64 * 1024 * 1024;
const smallForwardSeek = 1_000_000;
const decodeBatch = 6;
// Bound parameter storage across in-flight chunks and retained outputs.
const grainSlots = 32;
const decodeTimeout = 2_000;
const decodeTasks = new MessageChannel();
let loaded: Promise<Module> | undefined;
let active: { cursor?: string; sequential?: boolean; controller: AbortController } | undefined;
let cachedBytes = 0;
let queue = Promise.resolve();

function module() {
  loaded ??= (async () => {
    const url = new URL("./ika-ffmpeg.js", import.meta.url);
    const { default: open } = await import(url.href);
    return await open({ ikaRead: read }) as Module;
  })();
  return loaded;
}

async function range(input: string, start: number, end: number, source?: Source, cancel = active?.controller.signal) {
  const headers = new Headers({ Range: `bytes=${start}-${end}` });
  if (source?.validator && new URL(input, context.location.href).origin === context.location.origin) {
    headers.set("If-Range", source.validator);
  }
  const timeout = AbortSignal.timeout(10_000);
  const signal = cancel ? AbortSignal.any([cancel, timeout]) : timeout;
  // Our block cache stores verified ranges. The browser cache may revalidate
  // a partial entry and return the entire file for a later range.
  const response = await fetch(input, { headers, signal, cache: "no-store" });
  const range = /^bytes (\d+)-(\d+)\/(\d+)$/.exec(response.headers.get("Content-Range") ?? "");
  const total = Number(range?.[3]);
  const last = Math.min(end, total - 1);
  if (response.status !== 206 || !range || !Number.isSafeInteger(total) || last < start ||
      Number(range[1]) !== start || Number(range[2]) !== last || (source && source.length !== total)) {
    await response.body?.cancel();
    throw new Error("Video URL must expose a valid Content-Range on a seekable HTTP response");
  }
  const etag = response.headers.get("ETag");
  const validator = (etag?.startsWith('"') && etag) || response.headers.get("Last-Modified") || undefined;
  if (source?.validator && validator !== source.validator) {
    await response.body?.cancel();
    throw new Error("Video source changed during byte-range read");
  }
  const buffer = new Uint8Array(last - start + 1);
  const reader = response.body?.getReader();
  if (!reader) throw new Error("Video byte-range response has no body");
  let offset = 0;
  try {
    while (true) {
      const chunk = await reader.read();
      if (chunk.done) break;
      if (chunk.value.byteLength > buffer.byteLength - offset) throw new Error("Unexpected video range size");
      buffer.set(chunk.value, offset);
      offset += chunk.value.byteLength;
    }
  } finally {
    if (offset !== buffer.byteLength) await reader.cancel();
    reader.releaseLock();
  }
  if (offset !== buffer.byteLength) throw new Error("Incomplete video byte range");
  return { buffer, validator, total };
}

function cacheBlock(key: string, bytes: Uint8Array) {
  const previous = blocks.get(key);
  if (previous) {
    blocks.delete(key);
    cachedBytes -= previous.byteLength;
  }
  cachedBytes += bytes.byteLength;
  while (cachedBytes > maxCachedBytes) {
    const entry = blocks.entries().next();
    if (entry.done) throw new Error("Video block exceeds cache capacity");
    const [oldest, block] = entry.value;
    blocks.delete(oldest);
    cachedBytes -= block.byteLength;
  }
  blocks.set(key, bytes);
  context.postMessage(cachedBytes);
}

function dropSource(id: number) {
  sources.get(id)?.prefetch?.abort.abort();
  sources.delete(id);
  for (const [key, block] of blocks) {
    if (!key.startsWith(`${id}:`)) continue;
    blocks.delete(key);
    cachedBytes -= block.byteLength;
  }
  context.postMessage(cachedBytes);
}

async function readBlock(source: Source, start: number, end: number, signal?: AbortSignal) {
  return source.input instanceof Blob
    ? new Uint8Array(await source.input.slice(start, end).arrayBuffer())
    : (await range(source.input, start, end - 1, source, signal)).buffer;
}

async function read(id: number, offset: number, length: number) {
  const source = sources.get(id);
  if (!source) throw new Error("Video source was released");
  const start = Math.floor(offset / readAhead) * readAhead;
  const end = Math.min(start + readAhead, source.length);
  if (offset + length > end) length = end - offset;
  const key = `${id}:${start}`;
  let bytes = blocks.get(key);
  if (bytes) {
    blocks.delete(key);
    blocks.set(key, bytes);
  } else {
    const prefetch = source.prefetch;
    if (prefetch?.start === start) {
      abortIfSuperseded();
      const signal = active?.controller.signal;
      const cancel = () => prefetch.abort.abort();
      signal?.addEventListener("abort", cancel, { once: true });
      try {
        await prefetch.ready;
      } finally {
        signal?.removeEventListener("abort", cancel);
      }
      bytes = blocks.get(key);
      if (source.prefetch === prefetch) source.prefetch = undefined;
    }
    abortIfSuperseded();
    if (!bytes) {
      bytes = await readBlock(source, start, end);
      cacheBlock(key, bytes);
    }
  }
  const nextKey = `${id}:${end}`;
  if (active?.sequential && end < source.length &&
      offset + length >= start + readAhead / 2 && !blocks.has(nextKey) && source.prefetch?.start !== end) {
    source.prefetch?.abort.abort();
    const abort = new AbortController();
    const last = Math.min(end + readAhead, source.length);
    const ready = readBlock(source, end, last, abort.signal).then(buffer => {
      if (!abort.signal.aborted) cacheBlock(nextKey, buffer);
    }, () => {});
    source.prefetch = { start: end, abort, ready };
  }
  return bytes.subarray(offset - start, offset - start + length);
}

function call(ffmpeg: Module, name: string, ...args: number[]): number {
  return ffmpeg.ccall(name, "number", args.map(() => "number"), args);
}

async function io(ffmpeg: Module, name: string, ...args: number[]): Promise<number> {
  ffmpeg.ikaReadFailure = undefined;
  const result = await ffmpeg.ccall(name, "number", args.map(() => "number"), args, { async: true });
  if (ffmpeg.ikaReadFailure) throw new Error(ffmpeg.ikaReadFailure);
  return result;
}

function check(result: number, message: string) {
  if (result < 0) throw new Error(`${message} (FFmpeg ${result})`);
  return result;
}

function release(ffmpeg: Module, session: Session, frame: Frame) {
  frame.preview?.close();
  if (frame.grain !== undefined && session.grain) session.grain.free.push(frame.grain);
  if (typeof frame.decoded === "number") call(ffmpeg, "ika_frame_release", frame.decoded);
  else if (!(frame.decoded instanceof Uint8Array)) frame.decoded.close();
}

function reset(ffmpeg: Module, session: Session, closing = false) {
  if (session.codec && session.codec.state !== "closed") {
    if (!closing && !session.grain && !session.failure) {
      try {
        session.codec.reset();
      } catch {
        session.codec.close();
        session.codec = undefined;
      }
    } else {
      session.codec.close();
      session.codec = undefined;
    }
  } else {
    session.codec = undefined;
  }
  for (const frame of session.frames) release(ffmpeg, session, frame);
  session.frames.length = 0;
  if (session.grain) call(ffmpeg, "split_close", session.grain.handle);
  session.grain = undefined;
  session.failure = undefined;
  session.eof = false;
  session.discardedTimestamp = undefined;
  session.pendingRefine = undefined;
}

function close(ffmpeg: Module, session: Session) {
  reset(ffmpeg, session, true);
  call(ffmpeg, "ika_video_close", session.context);
}

function trimHistory(ffmpeg: Module, session: Session) {
  const frames = session.frames;
  // Keep a small history within the existing WebCodecs frame limit. Moving
  // back a frame can then reuse the decoder instead of seeking to a keyframe.
  const keep = session.mode === "scrub" && session.codec ? decodeBatch : 1;
  while (frames.length > Math.max(2, keep) && frames[keep].time <= session.target) {
    release(ffmpeg, session, frames[0]);
    frames.shift();
  }
}

function storeFrame(ffmpeg: Module, session: Session, frame: Frame) {
  if (!Number.isFinite(frame.time)) {
    release(ffmpeg, session, frame);
    session.failure = "Decoded video frame has no presentation timestamp";
    return;
  }
  const frames = session.frames;
  frames.push(frame);
  frames.sort((a, b) => a.time - b.time);
  trimHistory(ffmpeg, session);
  // Flushing only drains already submitted packets. Evicting that tail would
  // force another keyframe seek just to show the final pictures.
  if (session.eof) return;
  const limit = session.codec ? 2 * decodeBatch : decodeBatch;
  while (frames.length > limit) {
    // History is disposable. Never evict a successor to keep a past frame.
    if (frames[1].time <= session.target) {
      release(ffmpeg, session, frames[0]);
      frames.shift();
      continue;
    }
    const discarded = frames[frames.length - 1];
    frames.pop();
    session.discardedTimestamp = Math.min(session.discardedTimestamp ?? Infinity, discarded.time);
    release(ffmpeg, session, discarded);
  }
}

async function supportedConfig(ffmpeg: Module, session: Session, metadata: Metadata) {
  if (typeof VideoDecoder === "undefined") return null;
  const ref = session.context;
  const name = ffmpeg.UTF8ToString(call(ffmpeg, "ika_video_codec", ref));
  const pointer = call(ffmpeg, "ika_video_config", ref);
  const length = call(ffmpeg, "ika_video_config_size", ref);
  if (length > 1024 * 1024) return null;
  const description = ffmpeg.HEAPU8.slice(pointer, pointer + length);
  const hex = (offset: number) => description[offset].toString(16).padStart(2, "0");
  const pixels = metadata.width * metadata.height;
  const vp9Level = pixels <= 36_864 ? "10" : pixels <= 221_184 ? "20" : pixels <= 552_960 ? "30"
    : pixels <= 983_040 ? "31" : pixels <= 2_228_224 ? "41" : pixels <= 8_912_896 ? "51" : "60";
  const av1Level = pixels <= 983_040 ? "05" : pixels <= 2_228_224 ? "08" : pixels <= 8_912_896 ? "13" : "16";
  // ISO/IEC 14496-15 hvcC stores the compatibility flags in the
  // opposite bit order to the WebCodecs codec string.
  function hevcCodec() {
    const profile = description[1];
    const space = ["", "A", "B", "C"][profile >> 6];
    const tier = profile & 32 ? "H" : "L";
    let flags = 0;
    for (let bit = 0; bit < 32; bit++)
      flags |= ((description[2 + (bit >> 3)] >> (7 - (bit & 7))) & 1) << bit;
    let end = 12;
    while (end > 6 && description[end - 1] === 0) end--;
    let codec = `hvc1.${space}${profile & 31}.${(flags >>> 0).toString(16)}.${tier}${description[12]}`;
    for (let i = 6; i < end; i++) codec += `.${hex(i).toUpperCase()}`;
    return codec;
  }
  const codec = name === "h264" && length >= 4 && description[0] === 1
    ? `avc1.${hex(1)}${hex(2)}${hex(3)}`
    : name === "hevc" && length >= 23 && description[0] === 1 ? hevcCodec()
    : name === "vp8" ? "vp8"
    : name === "vp9" ? `vp09.00.${vp9Level}.08`
    : name === "av1" ? `av01.0.${av1Level}M.08` : undefined;
  if (!codec) return null;
  const info: VideoDecoderConfig = {
    codec,
    codedWidth: metadata.width,
    codedHeight: metadata.height,
    hardwareAcceleration: "prefer-hardware",
    ...((name === "h264" || name === "hevc") && { description }),
  };
  try {
    if (!(await VideoDecoder.isConfigSupported(info)).supported) {
      info.hardwareAcceleration = "no-preference";
      if (!(await VideoDecoder.isConfigSupported(info)).supported) return null;
    }
  } catch {
    return null;
  }
  return info;
}

function configure(ffmpeg: Module, session: Session, info: VideoDecoderConfig | null, split = false) {
  if (!info) return;
  const optimizeForLatency = session.mode === "export" ||
    (session.mode === "scrub" && info.hardwareAcceleration === "prefer-hardware");
  const config = { ...info, optimizeForLatency };
  const handle = split && info.codedWidth && info.codedHeight && info.codec.startsWith("av01")
    ? call(ffmpeg, "split_open", info.codedWidth, info.codedHeight, grainSlots) : 0;
  // Reuse the reset VideoDecoder across seeks to avoid GPU-process teardown/re-init latency.
  if (!handle && session.codec && session.codec.state !== "closed") {
    try {
      session.codec.configure(config);
      session.failure = undefined;
      return;
    } catch {
      session.codec.close();
      session.codec = undefined;
    }
  } else if (session.codec && session.codec.state !== "closed") {
    session.codec.close();
    session.codec = undefined;
  }
  const decoder = new VideoDecoder({
    output(frame) {
      if (session.codec === decoder) {
        const pending = session.grain?.pending;
        const grain = pending?.get(frame.timestamp);
        if (pending && !pending.delete(frame.timestamp)) session.failure = "Unexpected AV1 output";
        storeFrame(ffmpeg, session, { time: frame.timestamp, decoded: frame, grain });
        session.decodeReady?.();
      } else frame.close();
    },
    error(error) {
      if (session.codec === decoder) {
        session.failure = String(error);
        session.decodeReady?.();
      }
    },
  });
  try {
    if (handle) {
      session.grain = { handle, first: config, pending: new Map(), free: Array.from({ length: grainSlots }, (_, i) => i) };
    } else decoder.configure(config);
    session.failure = undefined;
    session.codec = decoder;
  } catch {
    decoder.close();
    session.codec = undefined;
  }
}

async function openVideo(ffmpeg: Module, source: number, length: number) {
  const ref = await io(ffmpeg, "ika_video_open", source, length);
  if (!ref) throw new Error("FFmpeg could not open a seekable video with a finite duration");
  return ref;
}

async function openSource(ffmpeg: Module, id: number, input: Blob | string) {
  const remote = typeof input === "string" ? await range(input, 0, readAhead - 1) : undefined;
  const length = typeof input === "string" ? remote?.total : input.size;
  if (!length) throw new Error("Video source is empty");
  const source: Source = { input, length, validator: remote?.validator };
  if (remote) cacheBlock(`${id}:0`, remote.buffer);
  sources.set(id, source);
  try {
    const ref = await openVideo(ffmpeg, id, length);
    const metadata = {
      audio: call(ffmpeg, "ika_video_has_audio", ref),
      width: call(ffmpeg, "ika_video_width", ref),
      height: call(ffmpeg, "ika_video_height", ref),
      rotation: call(ffmpeg, "ika_video_rotation", ref),
      duration: call(ffmpeg, "ika_video_duration", ref),
      proresDepth: call(ffmpeg, "ika_video_prores_depth", ref),
      braw: call(ffmpeg, "ika_video_is_braw", ref),
      premultiplied: call(ffmpeg, "ika_video_premultiplied", ref),
    };
    source.metadata = metadata;
    call(ffmpeg, "ika_video_close", ref);
    return metadata;
  } catch (error) {
    dropSource(id);
    throw error;
  }
}

function closest(session: Session, start: number, previous?: number) {
  const { frames, target } = session;
  if (session.eof) return frames.findLast((frame) => frame.time <= target) ?? frames[0];
  const after = frames.findIndex((frame) => frame.time > target);
  if (after >= 0) return frames[Math.max(0, after - 1)];

  // After one frame interval, allow forward playback to present the latest
  // complete interval instead of waiting for an ever-growing decode gap.
  const frame = frames.at(-2);
  if (previous !== undefined && frame && frame.time > previous && target - frame.time <= smallForwardSeek &&
      (performance.now() - start) * 1000 >= frames[frames.length - 1].time - frame.time) {
    return frame;
  }
  return undefined;
}

function abortIfSuperseded() {
  active?.controller.signal.throwIfAborted();
}

function waitForDecodeProgress(session: Session, decoder: VideoDecoder) {
  const signal = active?.controller.signal;
  return new Promise<void>((resolve) => {
    const timeout = setTimeout(() => {
      session.failure = "VideoDecoder did not process queued packets";
      wake();
    }, decodeTimeout);
    function wake() {
      clearTimeout(timeout);
      session.decodeReady = undefined;
      decoder.removeEventListener("dequeue", wake);
      signal?.removeEventListener("abort", wake);
      resolve();
    }
    session.decodeReady = wake;
    decoder.addEventListener("dequeue", wake, { once: true });
    signal?.addEventListener("abort", wake, { once: true });
    if (signal?.aborted) wake();
  });
}

async function flushDecoder(decoder: VideoDecoder) {
  const timeout = AbortSignal.timeout(decodeTimeout);
  const signal = active ? AbortSignal.any([active.controller.signal, timeout]) : timeout;
  const close = () => { if (decoder.state !== "closed") decoder.close(); };
  signal.addEventListener("abort", close, { once: true });
  try {
    if (signal.aborted) close();
    await decoder.flush();
  } finally {
    signal.removeEventListener("abort", close);
  }
}

// A fresh decoder starts at a keyframe. Keep clean streams on the original
// path and associate grain with presentation timestamps across decoder delay.
function av1Packet(ffmpeg: Module, session: Session, pointer: number, size: number, time: number) {
  const { grain: split, codec } = session;
  if (!split || !codec) throw new Error("Missing AV1 decoder");
  const slot = split.free.pop();
  if (slot === undefined || split.pending.has(time) || split.pending.size >= grainSlots)
    throw new Error("Unsupported AV1 frame order");
  const length = call(ffmpeg, "split_packet", split.handle, slot, pointer, size);
  if (split.first) {
    if (length <= 0) {
      codec.configure(split.first);
      call(ffmpeg, "split_close", split.handle);
      session.grain = undefined;
      return;
    }
    codec.configure({ ...split.first, hardwareAcceleration: "prefer-software", optimizeForLatency: session.mode === "export" });
    split.first = undefined;
  }
  check(length, "split AV1 grain");
  split.pending.set(time, length ? slot : undefined);
  if (!length) {
    split.free.push(slot);
    return;
  }
  const clean = call(ffmpeg, "split_data", split.handle);
  return ffmpeg.HEAPU8.subarray(clean, clean + length);
}

async function grainFrame(ffmpeg: Module, handle: number, slot: number, frame: VideoFrame, { width, height }: Metadata) {
  const { matrix, fullRange, primaries, transfer } = frame.colorSpace;
  if (frame.format !== "I420" || frame.visibleRect?.width !== width || frame.visibleRect.height !== height ||
      (matrix && !["bt709", "bt470bg", "smpte170m"].includes(matrix)) ||
      (primaries && !["bt709", "bt470bg", "smpte170m"].includes(primaries)) ||
      (transfer && !["bt709", "smpte170m", "iec61966-2-1"].includes(transfer))) {
    throw new Error("Unsupported AV1 grain output");
  }
  const size = width * height;
  const length = call(ffmpeg, "split_grain_bytes", handle);
  const bytes = new Uint8Array(16 + size * 3 / 2 + length);
  const flags = Number(!!fullRange) | (matrix === "bt470bg" || matrix === "smpte170m" ? 2 : 0);
  new Uint32Array(bytes.buffer, 0, 4).set([width, height, height, flags]);
  await frame.copyTo(bytes.subarray(16), { layout: [
    { offset: 0, stride: width },
    { offset: size, stride: width / 2 },
    { offset: size * 5 / 4, stride: width / 2 },
  ] });
  // Generate tables only for the selected output, never for seek dependencies.
  const table = call(ffmpeg, "split_grain", handle, slot);
  if (!table) throw new Error("Could not prepare AV1 grain");
  bytes.set(ffmpeg.HEAPU8.subarray(table, table + length), bytes.length - length);
  return bytes;
}

async function fill(ffmpeg: Module, session: Session, previous?: number, fastSeek?: { previous?: number }) {
  const start = performance.now();
  let batch = 0;
  while (true) {
    abortIfSuperseded();
    if (session.failure) throw new Error(session.failure);
    // Seeking within one GOP can return the picture already displayed.
    // Keep decoding until there is something new to show.
    const keyframe = fastSeek && session.frames[0]?.time !== fastSeek.previous ? session.frames[0] : undefined;
    const selected = keyframe ?? closest(session, start, previous);
    // Feed one packet per playback tick before the decoded queue runs dry.
    // Waiting for the last frame causes periodic stalls on reordered streams.
    const refill = session.mode === "playback" && session.codec && !session.eof && !batch &&
      session.frames.length < decodeBatch && session.codec.decodeQueueSize < decodeBatch;
    if (selected && !refill) {
      // Decoder callbacks can evict the successor while copyTo is pending.
      const next = Math.min(
        session.frames.find((frame) => frame.time > selected.time)?.time ??
          (session.eof ? Infinity : selected.time),
        session.discardedTimestamp ?? Infinity,
      );
      const approximate = !!keyframe && selected.time < session.target;
      return { selected, next, approximate };
    }
    if (session.eof) throw new Error("No video frame covers the requested time");
    if (batch === decodeBatch) {
      // Allow worker messages and decoder callbacks to run without timer clamping.
      await new Promise<void>((resolve) => {
        decodeTasks.port1.onmessage = () => resolve();
        decodeTasks.port2.postMessage(null);
      });
      batch = 0;
      continue;
    }
    const decoder = session.codec;
    if (decoder || session.prores || session.braw) {
      if (decoder && decoder.decodeQueueSize >= decodeBatch) {
        await waitForDecodeProgress(session, decoder);
        continue;
      }
      if (!check(await io(ffmpeg, "ika_video_packet", session.context), "read video packet")) {
        session.eof = true;
        if (decoder) await flushDecoder(decoder);
        if (session.grain?.pending.size) throw new Error("Missing AV1 output");
        continue;
      }
      const pointer = call(ffmpeg, "ika_packet_data", session.context);
      const size = call(ffmpeg, "ika_packet_size", session.context);
      const time = call(ffmpeg, "ika_packet_time", session.context);
      if (!Number.isFinite(time)) throw new Error("Missing video packet timestamp");
      if (!decoder) {
        // ProRes frames are intra-coded. Keep compressed packets for timeline
        // lookahead and let the compositor's device decode only the selected frame.
        storeFrame(ffmpeg, session, { time, decoded: ffmpeg.HEAPU8.slice(pointer, pointer + size) });
      } else {
        const clean = session.grain && av1Packet(ffmpeg, session, pointer, size, time);
        decoder.decode(new EncodedVideoChunk({
          type: call(ffmpeg, "ika_packet_key", session.context) ? "key" : "delta",
          timestamp: time,
          data: clean ?? ffmpeg.HEAPU8.subarray(pointer, pointer + size),
        }));
      }
    } else {
      if (!check(await io(ffmpeg, "ika_video_decode", session.context), "decode video frame")) {
        session.eof = true;
        continue;
      }
      const decoded = call(ffmpeg, "ika_frame_retain", session.context);
      if (!decoded) throw new Error("FFmpeg WASM video heap exhausted");
      storeFrame(ffmpeg, session, { time: call(ffmpeg, "ika_frame_time", session.context, decoded), decoded });
    }
    batch++;
  }
}

function softwarePixels(ffmpeg: Module, session: Session, decoded: number, metadata: Metadata) {
  const { width, height, rotation } = metadata;
  const length = width * height * 4;
  const output = ffmpeg._malloc(length);
  if (!output) throw new Error("FFmpeg WASM video heap exhausted");
  try {
    check(call(ffmpeg, "ika_frame_rgba", session.context, decoded, output, length), "convert video frame");
    const view = ffmpeg.HEAPU8.subarray(output, output + length);
    if (!rotation) return view.slice();
    const pixels = new Uint8Array(length);
    const input = new Uint32Array(view.buffer, view.byteOffset, length / 4);
    const rotated = new Uint32Array(pixels.buffer);
    if (rotation === 180) {
      for (let y = 0; y < height; y++) {
        const srcRow = y * width;
        const dstRow = (height - 1 - y) * width;
        for (let x = 0; x < width; x++) {
          rotated[dstRow + (width - 1 - x)] = input[srcRow + x];
        }
      }
      return pixels;
    }
    const tile = 32;
    for (let y0 = 0; y0 < height; y0 += tile) {
      const y1 = Math.min(y0 + tile, height);
      for (let x0 = 0; x0 < width; x0 += tile) {
        const x1 = Math.min(x0 + tile, width);
        for (let y = y0; y < y1; y++) {
          const srcRow = y * width;
          for (let x = x0; x < x1; x++) {
            const target = rotation === 90
              ? x * height + (height - 1 - y)
              : (width - 1 - x) * height + y;
            rotated[target] = input[srcRow + x];
          }
        }
      }
    }
    return pixels;
  } finally {
    ffmpeg._free(output);
  }
}

async function sample(ffmpeg: Module, request: Extract<Request, { type: "sample" }>) {
  const source = sources.get(request.source);
  if (!source?.metadata) throw new Error("Video is no longer open");
  const prores = request.prores && source.metadata.proresDepth !== 0;
  const braw = Boolean(request.braw) && source.metadata.braw !== 0;
  let session = sessions.get(request.cursor);
  if (session && session.source !== request.source) {
    close(ffmpeg, session);
    sessions.delete(request.cursor);
    session = undefined;
  }
  const fresh = !session;
  if (!session) {
    session = {
      source: request.source,
      context: await openVideo(ffmpeg, request.source, source.length),
      frames: [],
      prores,
      braw,
      mode: request.mode,
      target: -Infinity,
      eof: false,
    };
    sessions.set(request.cursor, session);
  }
  const modeChanged = session.prores !== prores || session.braw !== braw;
  session.prores = prores;
  session.braw = braw;
  // Include time spent waiting for the worker and compositor. A long tick
  // during continuous playback should not restart a sparse GOP from the beginning.
  const now = performance.now();
  const elapsed = (now - (session.playbackStart ?? now)) * 1000;
  const advance = request.time - Math.max(0, session.target);
  const previous = session.codec && request.mode === "playback" && session.playbackStart !== undefined &&
    advance > 0 && advance <= elapsed + smallForwardSeek ? request.previous : undefined;
  session.playbackStart = request.mode === "playback" ? now : undefined;
  const behind = previous !== undefined && request.time - previous > smallForwardSeek;
  const previousMode = session.mode;
  session.mode = request.mode;
  const accurate = request.accurate ?? (request.mode !== "scrub");
  const continuingRefine = accurate && previousMode === request.mode &&
    session.pendingRefine === request.time && !session.needsSeek && !modeChanged &&
    request.time < (session.discardedTimestamp ?? Infinity);
  const rewind = request.time < session.target &&
    (session.mode !== "scrub" || request.time < (session.frames[0]?.time ?? Infinity));
  const seek = !continuingRefine && (session.needsSeek || modeChanged || rewind ||
    request.time >= (session.discardedTimestamp ?? Infinity) ||
    (behind ? call(ffmpeg, "ika_video_can_advance", session.context, previous, request.time) !== 0
      : advance > smallForwardSeek));
  session.target = request.time;
  session.needsSeek = false;
  session.pendingRefine = undefined;
  try {
    const fastSeek = request.mode === "scrub" && !accurate && seek && !session.prores && !session.braw ? request : undefined;
    const configureDecoder = fresh || modeChanged || seek && Boolean(session.codec);
    if (seek) reset(ffmpeg, session, session.prores || session.braw);
    else trimHistory(ffmpeg, session);
    if (configureDecoder && !session.prores && !session.braw) {
      if (source.decoderConfig === undefined) {
        source.decoderConfig = await supportedConfig(ffmpeg, session, source.metadata);
      }
      // Direct VideoFrame presentation avoids copying the entire I420 image through
      // the worker on every preview tick. Choose once per decode run to avoid re-seeking.
      const split = request.av1 && !source.grainRejected && !!request.bitmapLimits &&
        source.decoderConfig?.hardwareAcceleration !== "prefer-hardware";
      configure(ffmpeg, session, source.decoderConfig, split);
      if (!session.codec) check(call(ffmpeg, "ika_video_software", session.context), "open software video decoder");
    }
    if (seek) {
      check(await io(ffmpeg, "ika_video_seek", session.context, request.time), "seek video");
    }
    let selected: Frame;
    let next: number;
    let approximate = false;
    let av1: Uint8Array | undefined;
    try {
      ({ selected, next, approximate } = await fill(ffmpeg, session, seek ? undefined : previous, fastSeek));
      if (selected.grain !== undefined && selected.time !== request.previous) {
        if (!session.grain || !(selected.decoded instanceof VideoFrame)) throw new Error("Missing AV1 grain data");
        av1 = await grainFrame(ffmpeg, session.grain.handle, selected.grain, selected.decoded, source.metadata);
      }
    } catch (error) {
      abortIfSuperseded();
      if (!session.codec) throw error;
      const retryOriginal = !!session.grain;
      reset(ffmpeg, session, !retryOriginal);
      if (retryOriginal) {
        source.grainRejected = true;
        configure(ffmpeg, session, source.decoderConfig ?? null);
      }
      if (!session.codec) check(call(ffmpeg, "ika_video_software", session.context), "open fallback video decoder");
      check(await io(ffmpeg, "ika_video_seek", session.context, request.time), "seek fallback video decoder");
      ({ selected, next, approximate } = await fill(ffmpeg, session, undefined, fastSeek));
    }
    abortIfSuperseded();
    if (approximate) session.pendingRefine = request.time;
    const result = { request: request.request, time: selected.time, next, ...(approximate && { approximate: 1 }) };
    if (request.previous === selected.time) {
      context.postMessage(result);
      return;
    }
    if (typeof selected.decoded === "number") {
      const bytes = softwarePixels(ffmpeg, session, selected.decoded, source.metadata);
      context.postMessage({ ...result, rgba: bytes }, [bytes.buffer]);
    } else if (selected.decoded instanceof Uint8Array) {
      if (session.braw) context.postMessage({ ...result, braw: selected.decoded });
      else context.postMessage({ ...result, prores: selected.decoded });
    } else if (av1) {
      context.postMessage({ ...result, av1 }, [av1.buffer]);
    } else if (!request.bitmapLimits) {
      const frame = selected.decoded.clone();
      context.postMessage({ ...result, video: frame }, [frame]);
    } else {
      const { displayWidth, displayHeight } = selected.decoded;
      const [maxDimension, maxPixels] = request.bitmapLimits;
      if (displayWidth > maxDimension || displayHeight > maxDimension || displayWidth * displayHeight > maxPixels) {
        throw new Error("Video display size exceeds Ika’s texture limits");
      }
      // Some WebGPU implementations accept ImageBitmap but not VideoFrame.
      // Let the browser wrap the decoded frame without drawing a second canvas.
      if (!request.previewScale && !session.bitmapContext) {
        let bitmap: ImageBitmap | undefined;
        try {
          bitmap = await createImageBitmap(selected.decoded);
          if (!active?.controller.signal.aborted && bitmap.width === displayWidth && bitmap.height === displayHeight) {
            context.postMessage({ ...result, video: bitmap }, [bitmap]);
            return;
          }
        } catch {
          // Fall back once per session for browsers without transferable video bitmaps.
        } finally {
          bitmap?.close();
        }
        abortIfSuperseded();
      }
      const scale = request.previewScale ?? 1;
      const width = Math.ceil(displayWidth * scale);
      const height = Math.ceil(displayHeight * scale);
      session.bitmapContext ??= new OffscreenCanvas(width, height).getContext("2d") ?? undefined;
      const ctx = session.bitmapContext;
      if (!ctx) throw new Error("Could not create a canvas for uploading video to WebGPU");
      const canvas = ctx.canvas;
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      const prepare = (frame: VideoFrame) => {
        ctx.drawImage(frame, 0, 0, width, height);
        return canvas.transferToImageBitmap();
      };
      let bitmap = selected.preview;
      selected.preview = undefined;
      if (bitmap && (bitmap.width !== width || bitmap.height !== height)) {
        bitmap.close();
        bitmap = undefined;
      }
      bitmap ??= prepare(selected.decoded);
      context.postMessage({ ...result, video: bitmap, reduced: Number(scale < 1) }, [bitmap]);
      // Prepare the next display-sized upload while the compositor draws this one.
      const following = request.previewScale && session.frames.find(frame => frame.time === next);
      if (following && !following.preview && following.decoded instanceof VideoFrame) {
        following.preview = prepare(following.decoded);
      }
    }
  } catch (error) {
    if (active?.controller.signal.aborted && !ffmpeg.ikaReadFailure) {
      // Keep the demuxer and its index warm while the user changes scrub targets.
      session.needsSeek = true;
    } else {
      sessions.delete(request.cursor);
      close(ffmpeg, session);
    }
    throw error;
  }
}

context.onmessage = (event: MessageEvent<Request>) => {
  const request = event.data;
  if (request.type === "clearCache") {
    for (const source of sources.values()) {
      source.prefetch?.abort.abort();
      source.prefetch = undefined;
    }
    blocks.clear();
    cachedBytes = 0;
    context.postMessage(cachedBytes);
    return;
  }
  if (request.type === "cancel" || request.type === "release") {
    for (const [id, cursor] of queued) {
      if (cursor === request.cursor) queued.delete(id);
    }
    if (active?.cursor === request.cursor) active.controller.abort();
    if (request.type === "cancel") return;
  }
  if (request.type === "sample") queued.set(request.request, request.cursor);
  queue = queue.then(async () => {
    try {
      const ffmpeg = await module();
      if (request.type === "release" || request.type === "evict") {
        const session = sessions.get(request.cursor);
        if (session) close(ffmpeg, session);
        sessions.delete(request.cursor);
      } else if (request.type === "drop") {
        dropSource(request.source);
        for (const [key, session] of sessions) {
          if (session.source !== request.source) continue;
          close(ffmpeg, session);
          sessions.delete(key);
        }
      } else if (request.type === "open") {
        active = { controller: new AbortController() };
        context.postMessage({
          request: request.request,
          metadata: await openSource(ffmpeg, request.source, request.input),
        });
      } else {
        if (!queued.delete(request.request)) throw new Error("Video request superseded");
        active = { cursor: request.cursor, sequential: request.mode !== "scrub", controller: new AbortController() };
        await sample(ffmpeg, request);
      }
    } catch (error) {
      if ("request" in request) context.postMessage({ request: request.request, error: String(error) });
    } finally {
      active = undefined;
    }
  });
};

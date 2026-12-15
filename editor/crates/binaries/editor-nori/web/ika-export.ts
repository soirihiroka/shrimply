// One worker owns a single FFmpeg job, including all codec and muxer state.

import type { Frame, Open, Settings } from "./export-types.js";
import load, { type Codec } from "./ika-encode.js";

let codec: Codec,
  surface: OffscreenCanvasRenderingContext2D | null,
  frame = 0,
  cursor = 0,
  block = 0;
const cues: { index: number; start: number; duration: number; data: Uint8Array }[] = [];
let encoder: VideoEncoder | undefined,
  keyInterval: number,
  encoded = 0;
const waiting: Frame[] = [];

function fail(error: unknown) {
  postMessage({ type: "error", message: String(error) });
}

async function configureVideo(s: Settings, web: VideoEncoderConfig) {
  if (!s.video) throw new Error("Missing WebCodecs format");
  const { supported } = await VideoEncoder.isConfigSupported(web);
  if (!supported) throw new Error("WebCodecs does not support these settings at this size and frame rate");
  const index = call("webcodecs", s.video, web.width, web.height, ...s.rate);
  keyInterval = s.keyframe_interval_seconds ? s.gop : 0;
  // Encoders may return B-frames in decode order. Keep presentation
  // timestamps and leave two frames of decode lead for AVC and HEVC.
  const delay = ["h264", "hevc"].includes(s.video) && web.latencyMode === "quality" ? 2 : 0;
  const reordered = new Set();
  let next = 0;
  encoder = new VideoEncoder({
    error: fail,
    output(chunk, metadata) {
      try {
        const bytes = new Uint8Array(chunk.byteLength);
        chunk.copyTo(bytes);
        if (!encoded) {
          const description = metadata?.decoderConfig?.description;
          // FFmpeg extracts SPS/PPS from Annex B, avoiding malformed
          // avcC records from some browsers. AVI keeps them in-band.
          const header =
            s.video === "h264"
              ? s.muxer === "avi"
                ? null
                : bytes
              : description?.byteLength
                ? ArrayBuffer.isView(description)
                  ? new Uint8Array(description.buffer, description.byteOffset, description.byteLength)
                  : new Uint8Array(description)
                : s.video === "av1"
                  ? bytes
                  : null;
          if (header) input(header, (ptr) => call("start", 0, ptr, header.byteLength));
          else call("start", 0, 0, 0);
        }
        const [num, den] = s.rate;
        const pts = Math.round((chunk.timestamp * num) / (1e6 * den));
        const dts = encoded - delay;
        if (pts < next || pts >= frame || reordered.has(pts) || pts < dts)
          throw new Error("Invalid WebCodecs frame timing. Try a CPU encoder.");
        reordered.add(pts);
        while (reordered.delete(next)) next++;
        packet(index, pts, 1, bytes, chunk.type === "key", dts);
        encoded++;
        for (const item of waiting.splice(0)) soundAndCues(item);
      } catch (error) {
        fail(error);
      }
    },
  });
  encoder.configure(web);
  encoder.ondequeue = acknowledge;
}

let pending = 0;
function acknowledge() {
  while (pending > (encoder?.encodeQueueSize ?? 0)) {
    pending--;
    postMessage({ type: "processed" });
  }
}

function check(value: number, operation: string) {
  if (value < 0) throw new Error(`${operation} failed (${codec.UTF8ToString(codec._ika_mux_error(value))})`);
  return value;
}

function call(name: string, ...args: (string | number)[]) {
  return check(
    codec.ccall(
      `ika_mux_${name}`,
      "number",
      args.map((v) => typeof v),
      args,
    ),
    name,
  );
}

function input(bytes: ArrayBufferView, process: (ptr: number) => void) {
  const ptr = codec._malloc(bytes.byteLength + 64); // AV_INPUT_BUFFER_PADDING_SIZE
  if (!ptr) throw new Error("Insufficient encoder memory");
  try {
    codec.HEAPU8.set(new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength), ptr);
    process(ptr);
  } finally {
    codec._free(ptr);
  }
}

function videoOptions(s: Settings) {
  const mode = s.rate_control;
  const target = s.bitrate_kbps * 1000;
  const cbr = mode === "constant_bitrate";
  const lossless = mode === "lossless";
  const options: Record<string, string | number> = {};
  let pixel = "yuv420p";
  switch (s.video) {
    case "prores_ks":
      options.profile =
        new Map([
          ["rgba", "4444"],
          ["rgba_xq", "4444xq"],
        ]).get(s.prores_profile) ?? s.prores_profile;
      pixel = options.profile.startsWith("4444") ? "yuva444p10le" : "yuv422p10le";
      break;
    case "ffv1":
      pixel = s.alpha ? "bgra" : "bgr0";
      break;
    case "qtrle":
      pixel = "argb";
      break;
    case "png":
    case "apng":
      pixel = "rgba";
      break;
    case "gif":
      pixel = "pal8";
      break;
    default: {
      const x264 = s.video === "libx264";
      const x265 = s.video === "libx265";
      const peak = cbr ? target : s.max_bitrate_kbps * 1000;
      if (peak) options.maxrate = options.bufsize = peak;
      if (cbr || mode === "variable_bitrate" || mode === "variable_bitrate_target_quality")
        options.b = target;
      if (mode === "constant_quality" || mode === "variable_bitrate_target_quality") options.crf = s.crf;
      if (mode === "constant_qp") options.qp = s.constant_qp;
      options.g = s.gop;
      if (x264 || x265) {
        options.preset = "veryfast";
        options.bf = s.b_frames;
        if (x265) {
          options["x265-params"] =
            "pools=none:frame-threads=1:wpp=0:log-level=error:rc-lookahead=" +
            Math.max(15, s.b_frames + 1) +
            (lossless ? ":lossless=1" : cbr ? ":strict-cbr=1" : "");
        } else if (lossless) options.qp = 0;
        else if (cbr) options["x264-params"] = "filler=1";
      } else {
        if (cbr) options.minrate = target;
        if (mode === "constant_quality") options.b = 0;
        if (s.video === "libaom-av1") options["cpu-used"] = 6;
        else {
          options["auto-alt-ref"] = 0;
          options["cpu-used"] = 4;
          if (s.alpha) {
            pixel = "yuva420p";
            options.keyint_min = s.gop;
          }
        }
      }
    }
  }
  return [
    pixel,
    Object.entries(options)
      .map(([key, v]) => `${key}=${v}`)
      .join(";"),
  ];
}

async function open({ settings: s, size, subtitles }: Open) {
  codec = await load();
  codec.ikaPosition = 0;
  codec.ikaWrite = (data) => {
    const position = codec.ikaPosition;
    codec.ikaPosition += data.byteLength;
    postMessage({ type: "write", position, data }, [data.buffer]);
  };
  call("open", s.muxer);
  if (s.web) await configureVideo(s, s.web);
  else if (size) {
    if (!s.video) throw new Error("Missing video encoder");
    const [pixel, options] = videoOptions(s);
    call("video", s.video, pixel, ...size, ...s.rate, options);
    if (s.video !== "gif")
      surface = new OffscreenCanvas(...size).getContext("2d", { willReadFrequently: true });
  }
  if (s.audio) {
    const opus = { variable: "on", constrained: "constrained", constant: "off" };
    const options = s.audio === "libopus" ? `vbr=${opus[s.opus_bitrate_mode]}` : "";
    block = call("audio", s.audio, s.audio_sample_rate, s.audio_bitrate_kbps * 1000, options, s.aac ?? 0);
  }
  for (const [language, samples] of subtitles) {
    const index = call("subtitle", language, s.header ?? "");
    for (const [start, duration, data] of samples) cues.push({ index, start, duration, data });
  }
  cues.sort((a, b) => b.start - a.start);
  if (!encoder) call("start", Number(s.loop_animation), 0, 0);
  postMessage({ type: "opened", block });
}

function packet(index: number, start: number, duration: number, data: Uint8Array, key = true, dts = start) {
  input(data, (ptr) =>
    check(codec._ika_mux_packet(index, ptr, data.length, start, duration, Number(key), dts), "Write packet"),
  );
}

function subtitlesUntil(end: number) {
  while (cues.length && cues[cues.length - 1].start * 1000 < end) {
    const { index, start, duration, data } = cues[cues.length - 1];
    cues.pop();
    packet(index, start, duration, data);
  }
}

function submit({ image, pixels, ...audio }: Frame) {
  if (encoder && image) {
    try {
      if (!(image instanceof VideoFrame)) throw new Error("Expected a video frame");
      encoder.encode(image, { keyFrame: frame === 0 || (!!keyInterval && frame % keyInterval === 0) });
      frame++;
    } finally {
      image.close();
    }
  } else if (image) {
    try {
      if (!surface || !(image instanceof ImageBitmap)) throw new Error("Missing export surface or bitmap");
      surface.globalCompositeOperation = "copy";
      surface.drawImage(image, 0, 0);
      pixels = surface.getImageData(0, 0, image.width, image.height).data;
    } finally {
      image.close();
    }
  }
  if (pixels) input(pixels, (ptr) => check(codec._ika_mux_picture(ptr, frame++), "Encode frame"));
  // FFmpeg needs the first decoder configuration before writing any stream.
  if (encoder && !encoded) waiting.push(audio);
  else soundAndCues(audio);
  pending++;
  acknowledge();
}

function soundAndCues({ samples, aac, end }: Frame) {
  if (samples)
    input(samples, (ptr) => {
      for (let offset = 0; offset < samples.length / 2; offset += block) {
        const length = Math.min(block, samples.length / 2 - offset);
        check(codec._ika_mux_samples(ptr + offset * 8, length, cursor), "Encode sound");
        cursor += length;
      }
    });
  if (aac) for (const [start, duration, data] of aac) packet(-1, start, duration, data);
  subtitlesUntil(end);
}

self.onmessage = async ({ data }) => {
  try {
    if (data.type === "open") await open(data);
    else if (data.type === "finish") {
      if (encoder) {
        await encoder.flush();
        encoder.close();
        if (!encoded || encoded !== frame) throw new Error("Incomplete WebCodecs export");
      }
      check(codec._ika_mux_finish(), "Finalize export");
      postMessage({ type: "finished" });
    } else submit(data);
  } catch (error) {
    fail(error);
  }
};

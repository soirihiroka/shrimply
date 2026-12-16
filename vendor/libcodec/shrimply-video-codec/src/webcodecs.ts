// Shared by the Ika worker and the standalone libcodec browser decoder.
export async function decoderConfig(name: string, width: number, height: number, description: Uint8Array<ArrayBuffer>) {
  if (typeof VideoDecoder === "undefined") return null;
  const length = description.length;
  const hex = (offset: number) => description[offset].toString(16).padStart(2, "0");
  const pixels = width * height;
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
  // MP4 carries an AVCDecoderConfigurationRecord. MPEG-TS and raw H.264
  // use Annex B. Read the profile, constraint flags and level from the SPS
  // and omit description so WebCodecs consumes start codes.
  function avcCodec() {
    if (length >= 4 && description[0] === 1) return `avc1.${hex(1)}${hex(2)}${hex(3)}`;
    for (let i = 3; i + 3 < length; i++) {
      if ((description[i] & 31) === 7 && description[i - 1] === 1 &&
          description[i - 2] === 0 && description[i - 3] === 0)
        return `avc1.${hex(i + 1)}${hex(i + 2)}${hex(i + 3)}`;
    }
    return undefined;
  }
  const codec = name === "h264" ? avcCodec()
    : name === "hevc" && length >= 23 && description[0] === 1 ? hevcCodec()
    : name === "vp8" ? "vp8"
    : name === "vp9" ? `vp09.00.${vp9Level}.08`
    : name === "av1" ? `av01.0.${av1Level}M.08` : undefined;
  if (!codec) return null;
  const info: VideoDecoderConfig = {
    codec,
    codedWidth: width,
    codedHeight: height,
    hardwareAcceleration: "prefer-hardware",
    ...((name === "h264" || name === "hevc") && description[0] === 1 && { description }),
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

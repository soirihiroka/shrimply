from array import array
from collections.abc import Callable, Generator, Iterator
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
from fractions import Fraction
from io import BytesIO
import os
from pathlib import Path
from typing import Annotated, BinaryIO, Literal, Self, TypeVar
from uuid import uuid4
import warnings

import av
import msgspec
import numpy as np
from PIL import Image, ImageOps
from pydantic import BaseModel, ConfigDict, Field, TypeAdapter, ValidationError, model_validator
import soundfile

_T = TypeVar("_T")
MAXIMUM_AUDIO_BYTES = 512 * 1024**2
# Bound the queued frame index to 64 MiB of records (16 bytes per indexed frame).
MAXIMUM_ARCHIVE_FRAMES = 4 * 1024**2
FLOAT_BYTES = 4
PCM_BLOCK_FRAMES = 4096
NON_RASTER_FORMATS = frozenset(("EPS", "PDF", "PSD", "WMF"))


class _AudioModel(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True, frozen=True)


class EncodedAudio(_AudioModel):
    kind: Literal["encoded"] = "encoded"
    data: bytes = Field(min_length=1, max_length=MAXIMUM_AUDIO_BYTES)


class PcmAudio(_AudioModel):
    kind: Literal["pcm"] = "pcm"
    data: bytes = Field(min_length=FLOAT_BYTES, max_length=MAXIMUM_AUDIO_BYTES)
    sample_rate: int = Field(gt=0)
    channels: Literal[1, 2]

    @model_validator(mode="after")
    def validate_frames(self) -> Self:
        if len(self.data) % (FLOAT_BYTES * self.channels):
            raise ValueError("PCM audio contains an incomplete float32 frame")
        return self


type AudioUpload = Annotated[EncodedAudio | PcmAudio, Field(discriminator="kind")]
type AudioSource = AudioUpload | bytes | Path | BinaryIO


def raw_audio_bytes(value: bytes | AudioUpload) -> bytes:
    return value if isinstance(value, bytes) else value.data


@contextmanager
def atomic_path(path: Path, suffix: str = ".tmp") -> Generator[Path]:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.{os.getpid()}.{uuid4().hex[:8]}{suffix}")
    try:
        yield tmp
        os.replace(tmp, path)
    finally:
        tmp.unlink(missing_ok=True)


def _pcm_frames(samples: np.ndarray, sample_rate: int) -> Iterator[av.AudioFrame]:
    channels, length = samples.shape
    if channels not in (1, 2):
        raise ValueError(f"Expected mono or stereo PCM, got {channels} channels")
    layout = "mono" if channels == 1 else "stereo"
    for start in range(0, length, PCM_BLOCK_FRAMES):
        frame = av.AudioFrame.from_ndarray(np.ascontiguousarray(samples[:, start : start + PCM_BLOCK_FRAMES]), format="fltp", layout=layout)
        frame.sample_rate, frame.pts, frame.time_base = sample_rate, start, Fraction(1, sample_rate)
        yield frame


def encode_video(output: Path, frames: np.ndarray, fps: int, gpu_index: int, *, audio: tuple[int, np.ndarray] | None = None) -> None:
    if frames.ndim != 4 or frames.shape[-1] != 3 or not frames.shape[0]:
        raise ValueError(f"Expected RGB video frames, got shape {frames.shape}")
    with atomic_path(output, ".mp4") as partial, av.open(str(partial), mode="w", format="mp4") as container:
        video = container.add_stream("h264_nvenc", rate=fps, options={"gpu": str(gpu_index)})
        video.height, video.width, video.pix_fmt = frames.shape[1], frames.shape[2], "yuv420p"
        sound = container.add_stream("aac", rate=audio[0]) if audio is not None else None
        if sound is not None:
            sound.layout = "stereo"
        container.start_encoding()
        for pixels in frames:
            if np.issubdtype(pixels.dtype, np.floating):
                pixels = np.rint(np.clip(pixels, 0, 1) * 255)
            container.mux(video.encode(av.VideoFrame.from_ndarray(np.ascontiguousarray(pixels, dtype=np.uint8), format="rgb24")))
        container.mux(video.encode())
        if audio is not None and sound is not None:
            for pcm in _pcm_frames(audio[1], audio[0]):
                container.mux(sound.encode(pcm))
            container.mux(sound.encode())


def decode_audio(
    source: AudioSource, *, sample_rate: int | None = None, layout: Literal["mono", "stereo"] = "mono",
    maximum_seconds: int | None = None, maximum_bytes: int = MAXIMUM_AUDIO_BYTES,
    check_cancelled: Callable[[], None] | None = None,
) -> tuple[int, np.ndarray]:
    if (sample_rate is not None and sample_rate <= 0) or (maximum_seconds is not None and maximum_seconds <= 0):
        raise ValueError("Audio sample rate and duration limit must be positive")
    with ExitStack() as stack:
        if isinstance(source, PcmAudio):
            src_rate, src_ch = source.sample_rate, source.channels
            frames = _pcm_frames(np.frombuffer(source.data, dtype="<f4").reshape(-1, src_ch).T, src_rate)
        else:
            raw = source.data if isinstance(source, EncodedAudio) else source
            container = stack.enter_context(av.open(BytesIO(raw) if isinstance(raw, bytes) else (str(raw) if isinstance(raw, Path) else raw), mode="r"))
            if not container.streams.audio:
                raise ValueError("Media contains no audio stream")
            stream = container.streams.audio[0]
            src_rate, src_ch = stream.codec_context.sample_rate, len(stream.codec_context.layout.channels)
            frames = container.decode(stream)
        if src_rate <= 0 or src_ch <= 0:
            raise ValueError("Audio is missing a sample rate or channel layout")
        out_rate = sample_rate or src_rate
        max_frames = maximum_bytes // (FLOAT_BYTES * (1 if layout == "mono" else 2))
        dur_frames = maximum_seconds * out_rate if maximum_seconds is not None else None
        resampler = av.AudioResampler(format="fltp", layout="stereo" if layout == "stereo" and src_ch > 2 else None, rate=out_rate)
        chunks: list[np.ndarray] = []
        count, src_dur = 0, Fraction(0)

        def collect(frame: av.AudioFrame | None) -> None:
            nonlocal count
            for converted in resampler.resample(frame):
                samples = converted.to_ndarray()
                if layout == "mono" and samples.shape[0] != 1:
                    samples = samples.mean(axis=0, keepdims=True)
                elif layout == "stereo" and samples.shape[0] == 1:
                    samples = np.repeat(samples, 2, axis=0)
                if dur_frames is not None:
                    samples = samples[:, : max(0, dur_frames - count)]
                if count + samples.shape[1] > max_frames:
                    raise ValueError("Decoded or resampled audio is too large")
                if not np.isfinite(samples).all():
                    raise ValueError("Audio contains non-finite samples")
                if samples.shape[1]:
                    chunks.append(samples)
                    count += samples.shape[1]

        for frame in frames:
            if check_cancelled is not None:
                check_cancelled()
            if frame.sample_rate <= 0:
                raise ValueError("Audio frame is missing a sample rate")
            if not np.isfinite(frame.to_ndarray()).all():
                raise ValueError("Audio contains non-finite samples")
            frame.pts = None
            collect(frame)
            src_dur += Fraction(frame.samples, frame.sample_rate)
            if maximum_seconds is not None and src_dur >= maximum_seconds:
                break
        collect(None)
        if not count:
            raise ValueError("Audio contains no decodable samples")
        return out_rate, np.concatenate(chunks, axis=1)


def load_image(source: Path | str | BinaryIO, *, max_pixels: int | None = None, matte: str = "white") -> Image.Image:
    with warnings.catch_warnings():
        warnings.simplefilter("error", Image.DecompressionBombWarning)
        with Image.open(source) as original:
            if original.format in NON_RASTER_FORMATS:
                raise ValueError("Vector and layered image formats are not supported")
            if max_pixels is not None and original.width * original.height > max_pixels:
                raise ValueError(f"Image exceeds {max_pixels} pixels")
            original.seek(0)
            image = ImageOps.exif_transpose(original)
            if image.mode in ("RGBA", "LA") or "transparency" in image.info:
                rgba = image.convert("RGBA")
                return Image.alpha_composite(Image.new("RGBA", rgba.size, matte), rgba).convert("RGB")
            return image.convert("RGB")


def encode_wav(samples: np.ndarray, sample_rate: int) -> bytes:
    wav = BytesIO()
    soundfile.write(wav, samples, sample_rate, format="WAV", subtype="FLOAT")
    return wav.getvalue()


def read_exact(file: BinaryIO, length: int, label: str) -> bytes:
    if len(value := file.read(length)) != length:
        raise ValueError(f"Truncated {label} archive")
    return value


@dataclass(frozen=True, slots=True)
class FrameArchive[T]:
    path: str
    request: T
    # Keep the index compact while waiting for a worker. Frames stay on disk.
    offsets: array[int]
    lengths: array[int]
    indices: array[int]

    def read_frame(self, file: BinaryIO, seq: int) -> bytes:
        file.seek(self.offsets[seq])
        return read_exact(file, self.lengths[seq], "frame")


def scan_archive(
    path: str, *, magic: bytes, max_header: int, max_frame: int, validator: TypeAdapter[_T], label: str,
    indexed: bool, check_cancelled: Callable[[], None],
) -> FrameArchive[_T]:
    with open(path, "rb") as file:
        if read_exact(file, len(magic), label) != magic:
            raise ValueError(f"Invalid {label} archive magic")
        if not 0 < (header_len := int.from_bytes(read_exact(file, 8, label), "little")) <= max_header:
            raise ValueError(f"Invalid {label} archive header length")
        try:
            req = validator.validate_python(msgspec.msgpack.decode(read_exact(file, header_len, label)))
        except (msgspec.DecodeError, ValidationError) as exc:
            raise ValueError(f"Invalid {label} header: {exc}") from exc
        frame_count: int = getattr(req, "frame_count")
        if frame_count > MAXIMUM_ARCHIVE_FRAMES:
            raise ValueError(f"{label} archive exceeds {MAXIMUM_ARCHIVE_FRAMES} frames")
        size = os.fstat(file.fileno()).st_size
        # Every record has a length, plus an index or at least one byte of data.
        if frame_count > (size - file.tell()) // (16 if indexed else 9):
            raise ValueError(f"Impossible {label} frame count")
        seen = bytearray(frame_count if indexed else 0)
        offsets, lengths, indices = array("Q"), array("I"), array("I")
        for _ in range(frame_count):
            check_cancelled()
            if indexed:
                rec = read_exact(file, 16, label)
                idx, length = int.from_bytes(rec[:8], "little"), int.from_bytes(rec[8:], "little")
                if idx >= frame_count or seen[idx]:
                    raise ValueError(f"Invalid or duplicate {label} frame index")
                seen[idx] = 1
                if not length:
                    continue
                indices.append(idx)
            else:
                length = int.from_bytes(read_exact(file, 8, label), "little")
                if length == 0:
                    raise ValueError(f"Invalid {label} frame length")
            if length > max_frame or length > size - file.tell():
                raise ValueError(f"Invalid or truncated {label} frame")
            offsets.append(file.tell())
            lengths.append(length)
            file.seek(length, os.SEEK_CUR)
        if file.tell() != size:
            raise ValueError(f"Unexpected trailing {label} archive data")
        return FrameArchive(path, req, offsets, lengths, indices)

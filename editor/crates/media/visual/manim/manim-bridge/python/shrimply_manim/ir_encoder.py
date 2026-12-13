from __future__ import annotations

from dataclasses import dataclass, field
from fractions import Fraction

from shrimply_manim.render_pool import (
    PreparedDraw,
    PreparedFrame,
    PreparedPipelineState,
    PreparedTexture,
)
from shrimply_manim.worker_types import Message, MessageValue

SCHEMA_VERSION = 11

type PipelineKey = tuple[str, PreparedPipelineState, tuple[tuple[str, str], ...]]


def packet(kind: str, payload: MessageValue = None) -> Message:
    body: Message = {"kind": kind}
    if payload is not None:
        body["payload"] = payload
    return {"schema_version": SCHEMA_VERSION, "body": body}


def rational(value: Fraction) -> Message:
    return {"numerator": value.numerator, "denominator": value.denominator}


def _numbers(value: MessageValue) -> list[float]:
    if not isinstance(value, list) or not all(isinstance(c, (int, float)) for c in value):
        raise TypeError("Manim camera vector must contain only numbers")
    return [float(c) for c in value]


def _number(value: MessageValue) -> float:
    if not isinstance(value, (int, float)):
        raise TypeError("Manim camera scalar must be a number")
    return float(value)


@dataclass(slots=True)
class Encoder:
    next_resource_id: int = 0
    pending_pipelines: list[MessageValue] = field(default_factory=list)
    pending_geometry: list[MessageValue] = field(default_factory=list)
    pending_uniforms: list[MessageValue] = field(default_factory=list)
    pending_textures: list[MessageValue] = field(default_factory=list)
    pipeline_ids: dict[PipelineKey, int] = field(default_factory=dict)
    texture_ids: dict[tuple[str, str, int, int, int, bytes], int] = field(default_factory=dict)

    def _id(self) -> int:
        resource_id = self.next_resource_id
        self.next_resource_id += 1
        return resource_id

    def _blob(self, target: list[MessageValue], data: bytes) -> int:
        resource_id = self._id()
        target.append({"id": resource_id, "bytes": data})
        return resource_id

    def encode_frame(self, index: int, time: Fraction, prepared: PreparedFrame) -> Message:
        draws: list[MessageValue] = [
            {
                "pipeline": self._pipeline(draw),
                "geometry": self._blob(self.pending_geometry, draw.data),
                "uniforms": self._blob(self.pending_uniforms, draw.uniforms),
                "vertex_count": draw.vertices,
                "indices": list(draw.indices),
                "textures": [
                    {"binding": t.binding, "name": t.name, "texture": self._texture(t)}
                    for t in draw.textures
                ],
            }
            for draw in prepared.draws
        ]
        camera = prepared.camera_uniforms
        return {
            "index": index,
            "time": rational(time),
            "camera": {
                "view": _numbers(camera["view"]),
                "frame_scale": _number(camera["frame_scale"]),
                "frame_rescale_factors": _numbers(camera["frame_rescale_factors"]),
                "pixel_size": _number(camera["pixel_size"]),
                "camera_position": _numbers(camera["camera_position"]),
                "light_position": _numbers(camera["light_position"]),
                "background_rgba": list(prepared.background_rgba),
                "uniforms": prepared.camera_bytes,
            },
            "draws": draws,
        }

    def resources(self) -> Message | None:
        if not any((self.pending_pipelines, self.pending_geometry, self.pending_textures, self.pending_uniforms)):
            return None
        result: Message = {
            "pipelines": self.pending_pipelines,
            "geometry": self.pending_geometry,
            "textures": self.pending_textures,
            "uniforms": self.pending_uniforms,
        }
        self.pending_pipelines, self.pending_geometry, self.pending_textures, self.pending_uniforms = [], [], [], []
        return result

    def _texture(self, t: PreparedTexture) -> int:
        key = (t.kind, t.filter, t.width, t.height, t.layers, t.pixels)
        if key in self.texture_ids:
            return self.texture_ids[key]
        tid = self._id()
        self.pending_textures.append(
            {
                "id": tid,
                "width": t.width,
                "height": t.height,
                "layers": t.layers,
                "kind": t.kind,
                "format": "rgba8",
                "filter": t.filter,
                "address": "clamp",
                "bytes": t.pixels,
            }
        )
        self.texture_ids[key] = tid
        return tid

    def _pipeline(self, draw: PreparedDraw) -> int:
        key: PipelineKey = (
            draw.source,
            draw.state,
            tuple((t.name, t.kind) for t in draw.textures),
        )
        if key in self.pipeline_ids:
            return self.pipeline_ids[key]
        pid = self._id()
        self.pipeline_ids[key] = pid
        s = draw.state
        self.pending_pipelines.append(
            {
                "id": pid,
                "source": draw.source,
                "state": {
                    "depth_test": s.depth_test,
                    "depth_write": s.depth_write,
                    "color_write": s.color_write,
                    "stencil_compare": s.stencil_compare,
                    "stencil_front": list(s.stencil_front),
                    "stencil_back": list(s.stencil_back),
                },
                "texture_names": [t.name for t in draw.textures],
                "texture_kinds": [t.kind for t in draw.textures],
            }
        )
        return pid

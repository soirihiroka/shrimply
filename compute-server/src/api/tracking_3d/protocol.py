from typing import Annotated, Literal, get_args

from pydantic import Field, TypeAdapter, model_validator

from api.protocol import (
    ErrorEvent,
    ProtocolModel,
    QueuedEvent,
    decode_event as _decode,
    encode_event,
)

type ModelId = Literal["colmap/colmap", "MIT-SPARK/VGGT-SLAM"]
type WorkerState = Literal["stopped", "loading", "analyzing", "ready"]
type ColmapQuality = Literal["low", "medium", "high", "extreme"]
type ColmapCameraModel = Literal[
    "simple_radial", "pinhole", "open_cv", "open_cv_fisheye", "equirectangular"
]
type Projection = Literal["perspective", "fisheye", "equirectangular"]

MODEL_IDS: tuple[ModelId, ...] = get_args(ModelId.__value__)
ARCHIVE_MAGIC = b"SHRM3D01"
MAXIMUM_HEADER_BYTES = 1024 * 1024
MAXIMUM_JPEG_BYTES = 64 * 1024 * 1024
MAXIMUM_ARCHIVE_BYTES = 8 * 1024**3


class AnalysisRequest(ProtocolModel):
    version: Literal[1]
    model: ModelId
    frame_count: int = Field(gt=1)
    quality: ColmapQuality | None = None
    camera_model: ColmapCameraModel | None = None

    @model_validator(mode="after")
    def validate_backend_settings(self) -> "AnalysisRequest":
        colmap = self.model == "colmap/colmap"
        if colmap and (self.quality is None or self.camera_model is None):
            raise ValueError("COLMAP quality and camera model are required")
        if not colmap and (self.quality is not None or self.camera_model is not None):
            raise ValueError("COLMAP settings cannot be used with this backend")
        return self


class ProgressEvent(ProtocolModel):
    kind: Literal["progress"] = "progress"
    message: str
    completed_frames: int = Field(ge=0)
    total_frames: int = Field(gt=0)


class CameraEvent(ProtocolModel):
    kind: Literal["camera"] = "camera"
    frame_index: int = Field(ge=0)
    camera_from_world_rotation: list[float] = Field(min_length=4, max_length=4)
    camera_from_world_translation: list[float] = Field(min_length=3, max_length=3)
    projection: Projection
    image_width: int = Field(gt=0)
    image_height: int = Field(gt=0)
    focal_y: float | None

    @model_validator(mode="after")
    def validate_intrinsics(self) -> "CameraEvent":
        if self.projection == "equirectangular":
            if self.focal_y is not None:
                raise ValueError("Equirectangular cameras cannot have a focal length")
        elif self.focal_y is None or self.focal_y <= 0:
            raise ValueError("Perspective and fisheye cameras require a focal length")
        return self


class ResultEvent(ProtocolModel):
    kind: Literal["result"] = "result"
    camera_count: int = Field(gt=1)


type WorkerEvent = Annotated[
    ProgressEvent | CameraEvent | ResultEvent | ErrorEvent, Field(discriminator="kind")
]
type PublicEvent = QueuedEvent | WorkerEvent
ANALYSIS_REQUEST_VALIDATOR = TypeAdapter(AnalysisRequest)
WORKER_EVENT_VALIDATOR = TypeAdapter(WorkerEvent)


def decode_event(payload: bytes) -> WorkerEvent:
    return _decode(WORKER_EVENT_VALIDATOR, payload)


__all__ = [
    "ANALYSIS_REQUEST_VALIDATOR",
    "ARCHIVE_MAGIC",
    "AnalysisRequest",
    "CameraEvent",
    "ColmapCameraModel",
    "ColmapQuality",
    "ErrorEvent",
    "MAXIMUM_ARCHIVE_BYTES",
    "MAXIMUM_HEADER_BYTES",
    "MAXIMUM_JPEG_BYTES",
    "MODEL_IDS",
    "ModelId",
    "ProgressEvent",
    "Projection",
    "PublicEvent",
    "QueuedEvent",
    "ResultEvent",
    "WORKER_EVENT_VALIDATOR",
    "WorkerEvent",
    "WorkerState",
    "decode_event",
    "encode_event",
]

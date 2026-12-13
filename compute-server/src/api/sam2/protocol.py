from typing import Annotated, Literal, get_args

from pydantic import Field, TypeAdapter, model_validator

from api.protocol import (
    ErrorEvent,
    ProtocolModel,
    QueuedEvent,
    decode_event as _decode,
    encode_event,
)

type ModelId = Literal[
    "facebook/sam2.1-hiera-tiny",
    "facebook/sam2.1-hiera-small",
    "facebook/sam2.1-hiera-base-plus",
    "facebook/sam2.1-hiera-large",
]
type WorkerState = Literal["stopped", "loading", "analyzing", "ready"]

MODEL_IDS: tuple[ModelId, ...] = get_args(ModelId.__value__)
ARCHIVE_MAGIC = b"SHRMSA01"
ARCHIVE_VERSION = 1
MASK_BYTES = 256 * 256
MAXIMUM_ARCHIVE_BYTES = 8 * 1024**3
MAXIMUM_FRAME_BYTES = 16 * 1024**2


class Point(ProtocolModel):
    x: float = Field(ge=0, le=1)
    y: float = Field(ge=0, le=1)
    label: Literal[0, 1]


class Box(ProtocolModel):
    minimum: list[float] = Field(min_length=2, max_length=2)
    maximum: list[float] = Field(min_length=2, max_length=2)

    @model_validator(mode="after")
    def validate_coordinates(self) -> "Box":
        if any(not 0 <= v <= 1 for v in (*self.minimum, *self.maximum)):
            raise ValueError("Box coordinates must be normalized")
        if self.minimum[0] > self.maximum[0] or self.minimum[1] > self.maximum[1]:
            raise ValueError("Box minimum must not exceed maximum")
        return self


class AnalysisRequest(ProtocolModel):
    version: Literal[1]
    model: ModelId
    frame_count: int = Field(gt=0)
    seed_frame: int = Field(ge=0)
    points: list[Point]
    box: Box | None = None

    @model_validator(mode="after")
    def validate_request(self) -> "AnalysisRequest":
        if self.seed_frame >= self.frame_count:
            raise ValueError("Seed frame is outside the proxy clip")
        if not self.points and self.box is None:
            raise ValueError("At least one point or box is required")
        return self


class ProgressEvent(ProtocolModel):
    kind: Literal["progress"] = "progress"
    message: str
    completed_frames: int = Field(ge=0)
    total_frames: int = Field(gt=0)


class MaskEvent(ProtocolModel):
    kind: Literal["mask"] = "mask"
    frame_index: int = Field(ge=0)
    mask: bytes = Field(min_length=MASK_BYTES, max_length=MASK_BYTES)


class ResultEvent(ProtocolModel):
    kind: Literal["result"] = "result"
    completed_frames: int = Field(gt=0)


type WorkerEvent = Annotated[
    ProgressEvent | MaskEvent | ResultEvent | ErrorEvent, Field(discriminator="kind")
]
type PublicEvent = QueuedEvent | WorkerEvent
ANALYSIS_REQUEST_VALIDATOR = TypeAdapter(AnalysisRequest)
WORKER_EVENT_VALIDATOR = TypeAdapter(WorkerEvent)


def decode_event(payload: bytes) -> WorkerEvent:
    return _decode(WORKER_EVENT_VALIDATOR, payload)


__all__ = [
    "ANALYSIS_REQUEST_VALIDATOR",
    "ARCHIVE_MAGIC",
    "ARCHIVE_VERSION",
    "AnalysisRequest",
    "Box",
    "ErrorEvent",
    "MASK_BYTES",
    "MAXIMUM_ARCHIVE_BYTES",
    "MAXIMUM_FRAME_BYTES",
    "MODEL_IDS",
    "MaskEvent",
    "ModelId",
    "Point",
    "ProgressEvent",
    "PublicEvent",
    "QueuedEvent",
    "ResultEvent",
    "WORKER_EVENT_VALIDATOR",
    "WorkerEvent",
    "WorkerState",
    "decode_event",
    "encode_event",
]

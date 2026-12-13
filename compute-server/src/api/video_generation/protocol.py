from typing import Annotated, Literal, Self, get_args

from pydantic import Field, TypeAdapter, model_validator

from api.protocol import (
    ErrorEvent,
    Media,
    MediaInput,
    MediaKind,
    MediaValue,
    NumberInput,
    NumberValue,
    ProtocolModel,
    QueuedEvent,
    Rational,
    SelectInput,
    SelectOption,
    SelectValue,
    TextInput,
    TextValue,
    VisibleWhen,
    ratio,
    validate_model_inputs,
)

type ModelId = Literal[
    "MiniMaxAI/MiniMax-H3",
    "Inner-Reflections/MiniMax-H3-Looping-Sketch-Anime",
    "Wan-AI/Wan2.1-T2V-1.3B-Diffusers",
    "Wan-AI/Wan2.2-TI2V-5B-Diffusers",
]
type WorkerState = Literal[
    "stopped", "loading", "conditioning", "generating", "decoding", "streaming"
]
type WorkerStage = Literal["generation", "decode"]
MODEL_IDS: tuple[ModelId, ...] = get_args(ModelId.__value__)
MAXIMUM_MEDIA_BYTES = 256 * 1024 * 1024

type InputDefinition = Annotated[
    TextInput | SelectInput | NumberInput | MediaInput,
    Field(discriminator="kind"),
]
type InputValue = Annotated[
    TextValue | SelectValue | NumberValue | MediaValue,
    Field(discriminator="kind"),
]


class ModelOutput(ProtocolModel):
    video: bool = True
    audio: bool = False


class ModelInfo(ProtocolModel):
    id: ModelId
    label: str = Field(min_length=1)
    inputs: list[InputDefinition]
    output: ModelOutput

    @model_validator(mode="after")
    def validate_inputs(self) -> Self:
        validate_model_inputs(self.id, self.inputs, allow_toggle_controller=False)
        return self


class ModelsResponse(ProtocolModel):
    models: list[ModelInfo]


class GenerationRequest(ProtocolModel):
    model: ModelId
    inputs: dict[str, InputValue]


class GenerationResult(ProtocolModel):
    duration: Rational
    frame_rate: Rational
    width: int = Field(gt=0)
    height: int = Field(gt=0)
    video_streams: int = Field(ge=0)
    audio_streams: int = Field(ge=0)


class ProgressEvent(ProtocolModel):
    kind: Literal["progress"] = "progress"
    message: str
    model: ModelId
    state: WorkerState


class OutputStartEvent(ProtocolModel):
    kind: Literal["output_start"] = "output_start"
    content_type: Literal["video/mp4"] = "video/mp4"
    bytes: int = Field(gt=0)


class OutputChunkEvent(ProtocolModel):
    kind: Literal["output_chunk"] = "output_chunk"
    data: bytes = Field(min_length=1, max_length=1024 * 1024)


class ResultEvent(ProtocolModel):
    kind: Literal["result"] = "result"
    result: GenerationResult


type PublicEvent = (
    QueuedEvent
    | ProgressEvent
    | OutputStartEvent
    | OutputChunkEvent
    | ResultEvent
    | ErrorEvent
)


class WorkerResultEvent(ProtocolModel):
    kind: Literal["worker_result"] = "worker_result"
    output: str
    result: GenerationResult


class WorkerCheckpointEvent(ProtocolModel):
    kind: Literal["worker_checkpoint"] = "worker_checkpoint"
    checkpoint: str
    frames: int = Field(gt=0)


type WorkerEvent = Annotated[
    ProgressEvent | WorkerCheckpointEvent | WorkerResultEvent | ErrorEvent,
    Field(discriminator="kind"),
]
GENERATION_REQUEST_VALIDATOR = TypeAdapter(GenerationRequest)
WORKER_EVENT_VALIDATOR = TypeAdapter(WorkerEvent)

__all__ = [
    "ErrorEvent",
    "GENERATION_REQUEST_VALIDATOR",
    "GenerationRequest",
    "GenerationResult",
    "InputDefinition",
    "InputValue",
    "MAXIMUM_MEDIA_BYTES",
    "MODEL_IDS",
    "Media",
    "MediaInput",
    "MediaKind",
    "MediaValue",
    "ModelId",
    "ModelInfo",
    "ModelOutput",
    "ModelsResponse",
    "NumberInput",
    "NumberValue",
    "OutputChunkEvent",
    "OutputStartEvent",
    "ProgressEvent",
    "ProtocolModel",
    "PublicEvent",
    "QueuedEvent",
    "Rational",
    "ResultEvent",
    "SelectInput",
    "SelectOption",
    "SelectValue",
    "TextInput",
    "TextValue",
    "VisibleWhen",
    "WORKER_EVENT_VALIDATOR",
    "WorkerCheckpointEvent",
    "WorkerEvent",
    "WorkerResultEvent",
    "WorkerStage",
    "WorkerState",
    "ratio",
]

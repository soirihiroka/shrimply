from typing import Annotated, Literal, Self, get_args

from pydantic import Field, TypeAdapter, model_validator

from api.protocol import (
    ErrorEvent as ErrorEvent,
    Media as Media,
    MediaInput as MediaInput,
    MediaKind as MediaKind,
    MediaValue as MediaValue,
    NumberInput as NumberInput,
    NumberValue as NumberValue,
    ProtocolModel as ProtocolModel,
    QueuedEvent as QueuedEvent,
    Rational as Rational,
    SelectInput as SelectInput,
    SelectValue as SelectValue,
    TextInput as TextInput,
    TextValue as TextValue,
    ratio as ratio,
    validate_model_inputs,
)

type ModelId = Literal[
    "MiniMaxAI/MiniMax-H3",
    "Inner-Reflections/MiniMax-H3-Looping-Sketch-Anime",
    "Wan-AI/Wan2.1-T2V-1.3B-Diffusers",
    "Wan-AI/Wan2.2-TI2V-5B-Diffusers",
]
type WorkerState = Literal["stopped", "loading", "conditioning", "generating", "decoding", "streaming"]
type WorkerStage = Literal["generation", "decode"]
MODEL_IDS: tuple[ModelId, ...] = get_args(ModelId.__value__)

type InputDefinition = Annotated[TextInput | SelectInput | NumberInput | MediaInput, Field(discriminator="kind")]
type InputValue = Annotated[TextValue | SelectValue | NumberValue | MediaValue, Field(discriminator="kind")]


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


type PublicEvent = QueuedEvent | ProgressEvent | OutputStartEvent | OutputChunkEvent | ResultEvent | ErrorEvent


class WorkerResultEvent(ProtocolModel):
    kind: Literal["worker_result"] = "worker_result"
    output: str
    result: GenerationResult


class WorkerCheckpointEvent(ProtocolModel):
    kind: Literal["worker_checkpoint"] = "worker_checkpoint"
    checkpoint: str
    frames: int = Field(gt=0)


type WorkerEvent = Annotated[ProgressEvent | WorkerCheckpointEvent | WorkerResultEvent | ErrorEvent, Field(discriminator="kind")]
GENERATION_REQUEST_VALIDATOR = TypeAdapter(GenerationRequest)
WORKER_EVENT_VALIDATOR = TypeAdapter(WorkerEvent)

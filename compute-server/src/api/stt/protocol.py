from typing import Annotated, Literal, get_args

from pydantic import BaseModel, Field, TypeAdapter, model_validator

from api.media import AudioUpload
from api.protocol import ErrorEvent, ModelProgressEvent, ModelResultEvent, ProtocolModel

type ModelId = Literal[
    "nvidia/parakeet-tdt-0.6b-v3",
    "Qwen/Qwen3-ASR-0.6B-hf",
    "openai/whisper-large-v3-turbo",
    "openai/whisper-small",
    "distil-whisper/distil-large-v3",
]
type WorkerState = Literal["stopped", "loading", "transcribing", "ready"]

MODEL_IDS = get_args(ModelId.__value__)
MODEL_ID_VALIDATOR = TypeAdapter(ModelId)
SAMPLE_RATE = 16_000
QWEN_MODEL_ID: ModelId = "Qwen/Qwen3-ASR-0.6B-hf"
QWEN_ALIGNER_ID = "Qwen/Qwen3-ForcedAligner-0.6B-hf"
PARAKEET_MODEL_ID: ModelId = "nvidia/parakeet-tdt-0.6b-v3"
WHISPER_MODEL_IDS: tuple[ModelId, ...] = (
    "openai/whisper-large-v3-turbo", "openai/whisper-small", "distil-whisper/distil-large-v3",
)


class TranscriptionRequest(ProtocolModel):
    model: ModelId
    audio: AudioUpload


class Segment(BaseModel):
    start_frame: int = Field(ge=0)
    end_frame: int = Field(ge=0)
    text: str = Field(min_length=1)

    @model_validator(mode="after")
    def validate_range(self) -> "Segment":
        if self.end_frame < self.start_frame:
            raise ValueError("Segment ends before it starts")
        return self


class Transcription(BaseModel):
    segments: list[Segment]


class ProgressEvent(ModelProgressEvent[ModelId, WorkerState]): ...
class ResultEvent(ModelResultEvent[Transcription]): ...


type WorkerEvent = Annotated[ProgressEvent | ResultEvent | ErrorEvent, Field(discriminator="kind")]
TRANSCRIPTION_REQUEST_VALIDATOR = TypeAdapter(TranscriptionRequest)
WORKER_EVENT_VALIDATOR = TypeAdapter(WorkerEvent)

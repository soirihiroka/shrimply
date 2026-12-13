import logging
from multiprocessing.connection import Connection

from api import log_failure, public_error_message
from api.model_progress import stream_model_progress
from api.resource import send_worker_event as send
from api.video_generation.minimax_h3.inference import (
    GenerationRequest as H3Request,
    align_num_frames,
    decode_checkpoint,
    generate,
)
from api.video_generation.protocol import (
    ErrorEvent,
    GenerationResult,
    ModelId,
    ProgressEvent,
    WorkerCheckpointEvent,
    WorkerResultEvent,
    WorkerStage,
    WorkerState,
    ratio,
)
from api.video_generation.wan.inference import (
    GenerationRequest as WanRequest,
    generate as generate_wan,
)

logger = logging.getLogger("shrimply.video_generation.worker")


def run(
    connection: Connection,
    request: H3Request | WanRequest,
    model_id: ModelId,
    device: str,
    stage: WorkerStage,
) -> None:
    try:
        import torch
        from api import gpu

        if not device.startswith("cuda:"):
            raise RuntimeError("Video generation requires a CUDA device")
        torch.cuda.set_device(device)
        if stage == "generation" and not gpu.bf16_supported(device):
            raise RuntimeError("Video generation requires a GPU with native BF16 support")
        torch.set_num_threads(1)

        def progress(message: str, state: WorkerState) -> None:
            send(connection, ProgressEvent(message=message, model=model_id, state=state))

        with stream_model_progress(
            lambda message: progress(message, "loading"), include_diffusers=True
        ):
            if isinstance(request, WanRequest):
                if stage != "generation":
                    raise RuntimeError("Wan does not use a separate decode worker")
                progress("Loading Wan pipeline…", "loading")
                generate_wan(request, progress, device)
                send(
                    connection,
                    WorkerResultEvent(
                        output=str(request.output),
                        result=GenerationResult(
                            duration=ratio(request.frames, request.frame_rate),
                            frame_rate=ratio(request.frame_rate),
                            width=request.width,
                            height=request.height,
                            video_streams=1,
                            audio_streams=0,
                        ),
                    ),
                )
                return
            if stage == "generation":
                progress("Loading MiniMax H3…", "loading")
                output = generate(request, progress=progress, decode_output=False)
                send(
                    connection,
                    WorkerCheckpointEvent(
                        checkpoint=output["checkpoint"], frames=output["frames"]
                    ),
                )
                return
            if request.checkpoint is None:
                raise RuntimeError("MiniMax H3 decode requires a latent checkpoint")
            progress("Loading MiniMax H3 decoder…", "loading")
            decode_checkpoint(request.checkpoint, request.output, request.model, progress)
        frames = align_num_frames(request.duration)
        send(
            connection,
            WorkerResultEvent(
                output=str(request.output),
                result=GenerationResult(
                    duration=ratio(frames, 24),
                    frame_rate=ratio(24),
                    width=request.width,
                    height=request.height,
                    video_streams=1,
                    audio_streams=1,
                ),
            ),
        )
    except Exception as exception:
        log_failure(logger, "Video-generation worker failed", exception)
        try:
            send(
                connection,
                ErrorEvent(code="generation_failed", message=public_error_message(exception)),
            )
        except (BrokenPipeError, EOFError, OSError):
            pass
    finally:
        connection.close()

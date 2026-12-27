from collections.abc import AsyncGenerator, Callable
from contextlib import AbstractAsyncContextManager, asynccontextmanager
from http import HTTPStatus
import logging
from pathlib import Path
import subprocess
import tomllib

import env
import mdns
from fastapi import Request
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import Response
from gradio import Server

from api import gpu, log_request, resource, respond, respond_error
from api.face import handle_request as handle_face_request
from api.ocr import handle_request as handle_ocr_request
from api.pneuma import handle_request as handle_pneuma_request, models as pneuma_models
from api.protocol import ModelsResponse
from api.sam2 import handle_request as handle_sam2_request
from api.status import server_status
from api.stt import handle_request as handle_stt_request
from api.tracking_3d import handle_request as handle_tracking_3d_request
from api.tts import handle_request as handle_tts_request
from api.tts.catalog import MODELS as TTS_MODELS
from api.video_generation import handle_request as handle_video_generation_request
from api.video_generation.catalog import MODELS as VIDEO_GENERATION_MODELS

logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s: %(message)s")
logger = logging.getLogger("shrimply.server")
SERVER_VERSION = tomllib.loads((Path(__file__).parent.parent / "pyproject.toml").read_text(encoding="utf-8"))["project"]["version"]


def read_git_hash() -> str:
    if env.SERVER_GIT_HASH:
        return env.SERVER_GIT_HASH
    try:
        return subprocess.run(
            ["git", "rev-parse", "--verify", "HEAD"],
            cwd=Path(__file__).parent.parent.parent, check=True, capture_output=True, text=True, timeout=2,
        ).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


SERVER_GIT_HASH = read_git_hash()


def _lifespan(host: str, port: int) -> Callable[[Server], AbstractAsyncContextManager[None]]:
    @asynccontextmanager
    async def lifespan(_app: Server) -> AsyncGenerator[None]:
        advertiser = mdns.start_advertiser(host, port)
        try:
            yield
        finally:
            if advertiser is not None:
                advertiser.stop()
            resource.shutdown_all()

    return lifespan


def create_app(host: str = env.SERVER_HOST, port: int = env.SERVER_PORT) -> Server:
    app = Server(
        title="Shrimply Server",
        version=SERVER_VERSION,
        docs_url=None,
        redoc_url=None,
        openapi_url=None,
        lifespan=_lifespan(host, port),
    )
    app.add_middleware(
        CORSMiddleware, allow_origins=["*"],
        allow_methods=["GET", "POST", "PUT", "DELETE"], allow_headers=["Content-Type", "Shrimply-Job-ID"],
    )

    @app.get("/")
    def get_status() -> Response:
        return respond(HTTPStatus.OK, server_status(SERVER_VERSION, SERVER_GIT_HASH))

    def _models_route(get_models):
        return lambda: respond(HTTPStatus.OK, ModelsResponse[object](models=list(get_models())))

    for path, get_models in (
        ("/tts/models", lambda: TTS_MODELS),
        ("/pneuma/models", pneuma_models),
        ("/video-generation/models", lambda: VIDEO_GENERATION_MODELS),
    ):
        app.add_api_route(path, _models_route(get_models), methods=["GET"])

    @app.put("/compute/device")
    def select_compute_device(request: Request) -> Response:
        log_request(request, "compute-device selection")
        vals = request.query_params.getlist("device")
        if len(vals) != 1:
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_device", "Exactly one compute device is required")
        try:
            gpu.select_device(vals[0])
        except ValueError as exc:
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_device", str(exc))
        except BlockingIOError as exc:
            return respond_error(HTTPStatus.CONFLICT, "compute_busy", str(exc))
        return respond(HTTPStatus.OK, server_status(SERVER_VERSION, SERVER_GIT_HASH))

    @app.put("/compute/jobs/{job_id}/heartbeat")
    def heartbeat_compute_job(job_id: str) -> Response:
        if not resource.heartbeat(job_id):
            return respond_error(HTTPStatus.NOT_FOUND, "job_not_found", "Compute job was not found")
        return Response(status_code=HTTPStatus.NO_CONTENT)

    @app.delete("/compute/jobs/{job_id}")
    def cancel_compute_job(job_id: str) -> Response:
        resource.cancel(job_id)
        return Response(status_code=HTTPStatus.NO_CONTENT)

    for path, handler in (
        ("/transcriptions", handle_stt_request),
        ("/speech", handle_tts_request),
        ("/pneuma/conversions", handle_pneuma_request),
        ("/video-generations", handle_video_generation_request),
        ("/face/capture", handle_face_request),
        ("/sam2/analyses", handle_sam2_request),
        ("/ocr", handle_ocr_request),
        ("/3dtracking/analyses", handle_tracking_3d_request),
    ):
        app.add_api_route(path, handler, methods=["POST"])
    return app


def main(host: str, port: int, share: bool) -> None:
    logger.info("Shrimply server listening on http://%s:%d", host, port)
    create_app(host, port).launch(server_name=host, server_port=port, share=share)


if __name__ == "__main__":
    main(env.SERVER_HOST, env.SERVER_PORT, env.SERVER_SHARE)

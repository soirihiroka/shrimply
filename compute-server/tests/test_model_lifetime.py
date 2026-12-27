import asyncio
from concurrent.futures import CancelledError, ThreadPoolExecutor
from pathlib import Path
from threading import Event
from unittest import IsolatedAsyncioTestCase
from uuid import uuid4
from weakref import ref

from fastapi import Request
from starlette.requests import ClientDisconnect
from starlette.types import Scope
import torch

from api import gpu, handle_upload_job, resource
from api.protocol import QueuedEvent
from api.tts.japanese import words


class ModelLifetimeChecks(IsolatedAsyncioTestCase):
    def test_worker_cache_drops_weights_before_thread_reuse(self) -> None:
        @gpu.worker_cache()
        def weights() -> torch.Tensor:
            return torch.ones(1)

        def run(cancel: bool):
            tensor = None
            try:
                with gpu.model_scope():
                    tensor = weights()
                    self.assertIs(tensor, weights())
                    if cancel:
                        raise CancelledError
            except CancelledError:
                pass
            assert tensor is not None
            return ref(tensor)

        with ThreadPoolExecutor(max_workers=1) as pool:
            for cancel in (False, True):
                previous = pool.submit(run, cancel).result()
                self.assertIsNone(previous(), "an idle pool thread still owns the tensor")

    def test_japanese_readings_survive_another_request(self) -> None:
        text = "お昼に家へ帰る。"

        def readings(nodes):
            return [(node.surface, node.feature.pron, node.feature.aType) for node in nodes]

        expected = readings(words(text))
        # Hold the first result unread until a second request reuses the MeCab buffer.
        first = words(text)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pool.submit(words, "声のテストです。").result()
        self.assertEqual(readings(first), expected)

    async def test_upload_disconnect_releases_file_and_reservation(self) -> None:
        async def check(phase: str) -> None:
            job_id = str(uuid4())
            waiting = phase == "http.disconnect"
            reuse = phase == "final frame"
            started = Event()
            scope: Scope = {
                "type": "http", "method": "POST", "path": "/upload", "asgi": {"spec_version": "2.3" if waiting else "2.4"},
                "headers": [(b"shrimply-job-id", job_id.encode()), (b"content-type", b"audio/wav"), (b"content-length", b"5")],
            }

            async def receive():
                return {"type": "http.request", "body": b"audio"}

            async def receive_disconnect():
                self.assertTrue(await asyncio.to_thread(started.wait, 2))
                return {"type": "http.disconnect"}

            async def disconnect(message):
                if reuse and message["type"] == "http.response.body" and not message["more_body"]:
                    # The worker has released its ID, but the old stream is still open.
                    self.assertNotIn(job_id, resource.scheduler.jobs)
                    self.addCleanup(resource.finish_job, resource.register_job(job_id))
                    raise OSError("client disconnected")
                if message["type"] == phase:
                    raise OSError("client disconnected")

            def run(job, header, path, size, send):
                started.set()
                if not waiting:
                    send(QueuedEvent(position=1))
                if not reuse:
                    job.cancellation.wait(timeout=5)

            uploads = []
            response = await handle_upload_job(
                Request(scope, receive), operation="test", content_types="audio/wav", max_bytes=5,
                label="test", max_label="5 bytes", prefix="test-disconnect-", thread_name="test-upload",
                read_header=lambda path, *_: uploads.append(Path(path)), run_job=run,
            )
            job = resource.scheduler.jobs[job_id]
            self.assertEqual(job.temporary_bytes, 5)
            self.assertTrue(uploads[0].is_file())
            if waiting:
                await asyncio.wait_for(response(scope, receive_disconnect, disconnect), timeout=2)
            else:
                with self.assertRaises(ClientDisconnect):
                    await response(scope, receive, disconnect)
            if reuse:
                self.assertFalse(resource.scheduler.jobs[job_id].cancellation.is_set())
            else:
                with resource.scheduler.changed:
                    self.assertTrue(resource.scheduler.changed.wait_for(lambda: job_id not in resource.scheduler.jobs, timeout=2))
            self.assertEqual(job.cancellation.is_set(), phase in ("http.response.body", "http.disconnect"))
            self.assertEqual(job.temporary_bytes, 0)
            self.assertFalse(uploads[0].exists())

        for phase in ("http.response.start", "http.response.body", "http.disconnect", "final frame"):
            with self.subTest(phase=phase):
                await check(phase)

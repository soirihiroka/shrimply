from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor
import ctypes
from dataclasses import dataclass, field, replace
import importlib
import logging
import os
from pathlib import Path
from queue import Queue, ShutDown
import shutil
import tempfile
import threading
from time import monotonic_ns
from typing import Any, Literal, TypeVar
from uuid import UUID

import env
from pydantic import BaseModel, TypeAdapter

from api import gpu
from api.protocol import ErrorEvent, QueuedEvent

type Service = Literal["3dtracking", "mediapipe", "ocr", "pneuma", "sam2", "stt", "tts", "video_generation"]
type WorkerState = Literal["reserved", "loading", "ready", "running", "decoding", "streaming", "stopped"]
type CancelCode = Literal["cancelled", "heartbeat_expired"]

JOB_HEADER = "Shrimply-Job-ID"
HEARTBEAT_TIMEOUT_SECONDS = 30
NANOSECONDS_PER_SECOND = 1_000_000_000
HEARTBEAT_TIMEOUT_NS = HEARTBEAT_TIMEOUT_SECONDS * NANOSECONDS_PER_SECOND
MAXIMUM_TEMPORARY_BYTES = 16 * 1024**3
_TERMINAL_STATES = frozenset(("queued", "completed", "failed", "cancelled", "heartbeat_expired"))
logger = logging.getLogger("shrimply.resource")
_malloc_trim = getattr(ctypes.CDLL(None), "malloc_trim", None)
CGROUP_MEMORY_MAX = Path("/sys/fs/cgroup/memory.max")
CGROUP_MEMORY_CURRENT = Path("/sys/fs/cgroup/memory.current")
CGROUP_MEMORY_STAT = Path("/sys/fs/cgroup/memory.stat")
MEMINFO = Path("/proc/meminfo")
ZFS_ARCSTATS = Path("/proc/spl/kstat/zfs/arcstats")
_EventT = TypeVar("_EventT")
_StateT = TypeVar("_StateT")


@dataclass(frozen=True, slots=True)
class WorkerKey:
    service: Service
    model: str
    configuration: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True, slots=True)
class ResourceProfile:
    resident_ram: int = 0
    resident_vram: int = 0
    active_ram: int = 0
    active_vram: int = 0
    cpu_slots: int = 1
    # Optional weights loaded during a request and kept until worker eviction.
    lazy_vram: int = 0

    @property
    def total_ram(self) -> int: return self.resident_ram + self.active_ram

    @property
    def retained_vram(self) -> int: return self.resident_vram + self.lazy_vram

    @property
    def total_vram(self) -> int: return self.retained_vram + self.active_vram

    def reservation(self, loaded: "ResourceProfile | None") -> tuple[int, int]:
        """Additional RAM and VRAM for a cold load or a matching warm worker."""
        if loaded is None:
            return self.total_ram, self.total_vram
        return self.active_ram, self.active_vram + max(0, self.lazy_vram - loaded.lazy_vram)

    def same_residency(self, other: "ResourceProfile") -> bool:
        return self.resident_ram == other.resident_ram and self.resident_vram == other.resident_vram

    def for_device(self, device: str) -> "ResourceProfile":
        return self if device.startswith("cuda:") else ResourceProfile(self.resident_ram + self.retained_vram, 0, self.active_ram + self.active_vram, 0, self.cpu_slots)


class InvalidJobId(ValueError): ...
class DuplicateJobId(FileExistsError): ...
class TemporaryStorageUnavailable(OSError): ...


class JobCancelled(InterruptedError):
    def __init__(self, code: CancelCode):
        self.code = code
        super().__init__("Compute job cancelled" if code == "cancelled" else "Compute job heartbeat expired")


@dataclass(slots=True)
class ManagedJob:
    id: str
    cancellation: threading.Event = field(default_factory=threading.Event)
    heartbeat_deadline: int = field(default_factory=lambda: monotonic_ns() + HEARTBEAT_TIMEOUT_NS)
    cancel_code: CancelCode | None = None
    state: str = "accepted"
    temporary_bytes: int = 0
    _record: "_JobRecord | None" = None

    def mark_cancelled(self, code: CancelCode = "cancelled") -> None:
        if not self.cancellation.is_set():
            self.cancel_code = code
            self.cancellation.set()

    def check_cancelled(self) -> None:
        if self.cancellation.is_set():
            raise JobCancelled(self.cancel_code or "cancelled")


@dataclass(slots=True)
class ModelWorker:
    """One model owner per scheduler reservation. Each thread handles one job at a time."""
    key: WorkerKey
    profile: ResourceProfile
    label: str
    reusable: bool
    state: WorkerState = "loading"
    requests: Queue[Any] = field(default_factory=lambda: Queue(1))
    events: Queue[BaseModel] = field(default_factory=lambda: Queue(8))
    task: Future[None] = field(init=False)

    @classmethod
    def start(
        cls, key: WorkerKey, profile: ResourceProfile, module_name: str, args: tuple[object, ...],
        *, name: str, reusable: bool = True, label: str = "Compute",
    ) -> "ModelWorker":
        worker = cls(key, profile, label, reusable)
        worker.task = scheduler.executor.submit(worker._run, name, module_name, args)
        return worker

    def _run(self, name: str, module_name: str, args: tuple[object, ...]) -> None:
        try:
            threading.current_thread().name = name
            with gpu.model_scope():
                with gpu.import_lock:
                    module = importlib.import_module(module_name)
                module.run(self, *args)
        except ShutDown:
            pass
        except BaseException as exc:
            # Avoid retaining exception frames (and potentially entire models) in a log record.
            logger.error("%s worker stopped: %s", self.label, str(exc))
        finally:
            self.events.shutdown()

    def healthy(self) -> bool:
        return not self.task.done()

    def receive(self, job: ManagedJob, validator: TypeAdapter[_EventT]) -> _EventT:
        job.check_cancelled()
        try:
            event = self.events.get()
        except ShutDown:
            job.check_cancelled()
            raise RuntimeError(f"{self.label} worker exited without a result") from None
        job.check_cancelled()
        return validator.validate_python(event)

    def interrupt(self) -> None:
        # Wake a blocked receiver or producer, including streams under backpressure.
        self.requests.shutdown(immediate=True)
        self.events.shutdown(immediate=True)

    def join(self) -> None:
        self.state = "stopped"
        self.task.result()
        gpu.clear_cuda_cache(collect=True)
        # Return free pages from the loader's glibc arenas only on eviction.
        if _malloc_trim is not None:
            _malloc_trim(0)


@dataclass(slots=True)
class _WorkerRecord:
    id: int
    key: WorkerKey
    profile: ResourceProfile
    worker: ModelWorker | None
    busy_job: str | None
    cohort_cutoff: int
    pending_ram: int = 0
    pending_vram: int = 0
    idle_timer: threading.Timer | None = None


@dataclass(frozen=True, slots=True)
class _RetiredWorker:
    record: _WorkerRecord
    worker: ModelWorker
    active: bool


@dataclass(slots=True)
class _JobRecord:
    job: ManagedJob
    key: WorkerKey
    profile: ResourceProfile
    factory: Callable[[], ModelWorker]
    queued: Callable[[QueuedEvent], None]
    sequence: int
    bypassed: bool = False
    assignment: _WorkerRecord | None = None
    admitted: threading.Event = field(default_factory=threading.Event)
    retry_count: int = 0
    failure: RuntimeError | None = None


@dataclass(slots=True)
class WorkerLease:
    scheduler: "Scheduler"
    job: ManagedJob
    record: _WorkerRecord

    @property
    def worker(self) -> ModelWorker:
        if self.record.worker is None:
            raise RuntimeError("Compute worker was not attached")
        return self.record.worker

    def set_state(self, state: WorkerState) -> None: self.scheduler.set_state(self.job, state)
    def complete(self) -> None: self.scheduler.finish_work(self.job, reuse=True)
    def discard(self) -> None: self.scheduler.finish_work(self.job, reuse=False)
    def retry_after_oom(self) -> "WorkerLease": return self.scheduler.retry_after_oom(self.job)


def _parse_job_uuid(raw_id: str) -> str | None:
    try:
        return str(UUID(raw_id))
    except ValueError:
        return None


def _raise_if(failure: BaseException | None) -> None:
    if failure is not None:
        raise failure


class Scheduler:
    def __init__(self) -> None:
        # PyTorch deliberately leaves cuDNN plan caches behind when threads exit.
        # Reuse a bounded set of threads while evicting each model independently.
        self.slots = os.process_cpu_count() or 1
        self.executor = ThreadPoolExecutor(max_workers=self.slots)
        self.lock = threading.RLock()
        self.changed = threading.Condition(self.lock)
        self.jobs: dict[str, ManagedJob] = {}
        self.cancelled_ids: dict[str, int] = {}
        self.queue: list[_JobRecord] = []
        self.workers: list[_WorkerRecord] = []
        self._failed_retirements: list[_RetiredWorker] = []
        self._sequence = self._worker_id = self._reserved_ram = self._reserved_vram = 0
        self._pending_ram = self._pending_vram = self._cpu_slots = self._temporary_bytes = 0
        self._temporary_capacity: int | None = None
        self._factories_loading = self._workers_stopping = 0
        self._switching_device = self._stopping = False
        self._watchdog = threading.Thread(target=self._watch_heartbeats, name="compute-heartbeats", daemon=True)
        self._watchdog.start()

    def _prune_cancelled_locked(self, now: int) -> None:
        self.cancelled_ids = {j: dl for j, dl in self.cancelled_ids.items() if dl > now}

    def _clear_pending_locked(self, w: _WorkerRecord, *, keep_workspace: bool = False) -> None:
        # Keep workspace and any newly requested lazy weights pending until
        # completion. A warm worker may already have those weights allocated.
        ram = w.profile.active_ram if keep_workspace else 0
        vram = min(w.pending_vram, w.profile.active_vram + w.profile.lazy_vram) if keep_workspace else 0
        self._pending_ram -= w.pending_ram - ram
        self._pending_vram -= w.pending_vram - vram
        w.pending_ram, w.pending_vram = ram, vram

    @staticmethod
    def _cancel_timer(w: _WorkerRecord) -> None:
        if w.idle_timer is not None:
            w.idle_timer.cancel()
            w.idle_timer = None

    def register(self, raw_id: str | None) -> ManagedJob:
        if raw_id is None:
            raise InvalidJobId(f"Missing {JOB_HEADER} header")
        if (job_id := _parse_job_uuid(raw_id)) is None:
            raise InvalidJobId(f"Malformed {JOB_HEADER} header")
        with self.changed:
            while self._switching_device and not self._stopping:
                self.changed.wait()
            if self._stopping:
                raise RuntimeError("Compute scheduler is shutting down")
            now = monotonic_ns()
            self._prune_cancelled_locked(now)
            if job_id in self.jobs:
                raise DuplicateJobId(f"Compute job {job_id} is already active")
            if self.cancelled_ids.get(job_id, 0) > now:
                raise JobCancelled("cancelled")
            self.jobs[job_id] = (job := ManagedJob(job_id))
            return job

    def heartbeat(self, raw_id: str) -> bool:
        if (job_id := _parse_job_uuid(raw_id)) is None:
            return False
        with self.lock:
            if (job := self.jobs.get(job_id)) is None or job.cancellation.is_set():
                return False
            job.heartbeat_deadline = monotonic_ns() + HEARTBEAT_TIMEOUT_NS
            self._schedule_locked()
            return True

    def cancel(self, raw_id: str, code: CancelCode = "cancelled", heartbeat_deadline: int | None = None) -> bool:
        if (job_id := _parse_job_uuid(raw_id)) is None:
            return False
        with self.lock:
            now = monotonic_ns()
            self._prune_cancelled_locked(now)
            job = self.jobs.get(job_id)
            if code == "heartbeat_expired" and (job is None or heartbeat_deadline != job.heartbeat_deadline or job.heartbeat_deadline > now):
                return False
            self.cancelled_ids[job_id] = now + HEARTBEAT_TIMEOUT_NS
            if job is None:
                return False
            job.mark_cancelled(code)
            if (record := job._record) is not None:
                if record in self.queue:
                    self.queue.remove(record)
                    job.state = code
                    record.admitted.set()
                    self._notify_positions_locked()
                    self._schedule_locked()
                elif record.assignment is not None:
                    job.state = code
                    record.admitted.set()
                    if (worker := record.assignment.worker) is not None:
                        worker.interrupt()
            self.changed.notify_all()
        return True

    def unregister(self, job: ManagedJob) -> None:
        failure: BaseException | None = None
        changed = False
        with self.lock:
            if (record := job._record) is not None:
                if record in self.queue:
                    self.queue.remove(record)
                    record.admitted.set()
                elif record.assignment is not None:
                    failure = self._discard_worker_locked(record.assignment) if record.assignment.worker is None else self._stop_one_locked(record.assignment)
                    changed = True
            job._record = None
            self._temporary_bytes -= job.temporary_bytes
            job.temporary_bytes = 0
            if not self._temporary_bytes:
                self._temporary_capacity = None
            self.jobs.pop(job.id, None)
            self._notify_positions_locked()
            self._reschedule_locked(clear_barriers=changed)
        _raise_if(failure)

    def acquire(
        self, job: ManagedJob, key: WorkerKey, profile: ResourceProfile,
        factory: Callable[[], ModelWorker], queued: Callable[[QueuedEvent], None],
    ) -> WorkerLease:
        profile = profile.for_device(gpu.device)
        with self.lock:
            job.check_cancelled()
            if self.jobs.get(job.id) is not job or job._record is not None:
                raise RuntimeError("Compute job cannot be queued twice")
            if reason := self._capacity_error_locked(profile):
                raise RuntimeError(f"Compute job {key.service}:{key.model} exceeds server capacity. {reason}")
            self._sequence += 1
            record = _JobRecord(job, key, profile, factory, queued, self._sequence)
            job._record, job.state = record, "queued"
            self.queue.append(record)
            self._notify_positions_locked()
            self._schedule_locked()
        return self._wait_for_assignment(record)

    def reserve_temporary(self, job: ManagedJob, size: int) -> None:
        with self.lock:
            job.check_cancelled()
            if size <= 0:
                raise ValueError("Temporary storage reservation must be positive")
            if self.jobs.get(job.id) is not job or job.temporary_bytes:
                raise RuntimeError("Compute job cannot reserve temporary storage")
            free = shutil.disk_usage(tempfile.gettempdir()).free
            capacity = self._temporary_capacity or min(MAXIMUM_TEMPORARY_BYTES, free)
            if self._temporary_bytes + size > capacity or size > free:
                raise TemporaryStorageUnavailable("Compute server has insufficient temporary storage")
            self._temporary_capacity, job.temporary_bytes = capacity, size
            self._temporary_bytes += size

    def _wait_for_assignment(self, record: _JobRecord) -> WorkerLease:
        while True:
            record.admitted.wait()
            record.job.check_cancelled()
            with self.lock:
                _raise_if(record.failure)
                if (assignment := record.assignment) is None:
                    record.job.check_cancelled()
                    record.admitted.clear()
                    continue
                if assignment.worker is not None:
                    return WorkerLease(self, record.job, assignment)
                self._factories_loading += 1
            try:
                try:
                    worker = record.factory()
                except Exception:
                    with self.lock:
                        self._discard_worker_locked(assignment)
                        record.assignment = record.job._record = None
                        self._schedule_locked()
                    raise
                retired: _RetiredWorker | None = None
                with self.lock:
                    if (
                        not record.job.cancellation.is_set() and assignment in self.workers
                        and worker.key == record.key and worker.profile.for_device(gpu.device) == record.profile
                    ):
                        assignment.worker = worker
                        worker.state = "loading"
                        return WorkerLease(self, record.job, assignment)
                    if assignment in self.workers:
                        assignment.worker = worker
                        retired = self._retire_worker_locked(assignment)
                        record.assignment = record.job._record = None
                if retired is not None:
                    with self.lock:
                        failure = self._stop_retired_unlocked([retired])
                        self._reschedule_locked(clear_barriers=True)
                    _raise_if(failure)
                else:
                    worker.interrupt()
                    worker.join()
                record.job.check_cancelled()
                raise RuntimeError("Compute worker does not match its reservation")
            finally:
                with self.changed:
                    self._factories_loading -= 1
                    self.changed.notify_all()

    def finish_work(self, job: ManagedJob, reuse: bool) -> None:
        failure: BaseException | None = None
        with self.lock:
            if (record := job._record) is None or record.assignment is None:
                return
            wrec, worker = record.assignment, record.assignment.worker
            record.assignment = job._record = None
            if reuse and worker is not None and worker.reusable and worker.healthy() and not job.cancellation.is_set():
                self._release_accounting_locked(wrec, active=True, resident=False)
                wrec.busy_job, worker.state, job.state = None, "ready", "completed"
                self._assign_cohort_locked(wrec)
                if wrec.busy_job is None:
                    wrec.idle_timer = threading.Timer(env.MODEL_IDLE_TTL_SECONDS, self._expire_idle_worker, (wrec.id,))
                    wrec.idle_timer.daemon = True
                    wrec.idle_timer.start()
            else:
                failure = self._stop_one_locked(wrec)
                job.state = job.cancel_code or "completed"
            self._reschedule_locked(clear_barriers=True)
        _raise_if(failure)

    def retry_after_oom(self, job: ManagedJob) -> WorkerLease:
        with self.lock:
            if (record := job._record) is None or record.assignment is None:
                job.check_cancelled()
                raise RuntimeError("Compute job has no worker to retry")
            if record.retry_count:
                raise RuntimeError("Compute job already retried after CUDA OOM")
            record.retry_count = 1
            stopped = self._retire_many_locked([record.assignment, *self._sorted_idle_workers_locked()])
            record.assignment, record.job.state = None, "queued"
            record.admitted.clear()
            self.queue.insert(0, record)
            self._clear_barriers_locked()
            self._notify_positions_locked()
            failure = self._stop_retired_unlocked(stopped)
            job.check_cancelled()
            self._schedule_locked()
            _raise_if(failure)
        return self._wait_for_assignment(record)

    def set_state(self, job: ManagedJob, state: WorkerState) -> None:
        with self.lock:
            if (record := job._record) is None or record.assignment is None:
                job.check_cancelled()
                return
            job.state = state
            if state not in {"reserved", "loading"}:
                self._clear_pending_locked(record.assignment, keep_workspace=True)
            if record.assignment.worker is not None:
                record.assignment.worker.state = state

    def select_device(self, selected: str) -> None:
        with self.lock:
            if self._switching_device or self.jobs:
                raise BlockingIOError("Compute is busy")
            if selected == gpu.device:
                return
            self._switching_device = True
            failure = self._stop_retired_unlocked(self._retire_many_locked(tuple(self.workers)))
            try:
                if failure is None and not self._stopping:
                    gpu.device = selected
            finally:
                self._switching_device = False
                self._reschedule_locked()
        _raise_if(failure)

    def summary(self) -> dict[str, object]:
        with self.lock:
            grouped: dict[tuple[WorkerKey, str], int] = {}
            for k in (
                *((rec.key, rec.worker.state if rec.worker is not None else "reserved") for rec in self.workers),
                *((r.record.key, "stopped") for r in self._failed_retirements),
            ):
                grouped[k] = grouped.get(k, 0) + 1
            return {
                "queued_jobs": len(self.queue),
                "active_jobs": sum(j.state not in _TERMINAL_STATES for j in self.jobs.values()),
                "reserved_ram_bytes": self._reserved_ram,
                "reserved_vram_bytes": self._reserved_vram,
                "workers": [
                    {"service": k.service, "model": k.model, "configuration": dict(k.configuration), "state": s, "copies": n}
                    for (k, s), n in sorted(grouped.items(), key=lambda it: (it[0][0].service, it[0][0].model, it[0][1]))
                ],
            }

    def shutdown(self) -> None:
        stopped: list[_RetiredWorker] = []
        with self.lock:
            self._stopping = True
            for job in tuple(self.jobs.values()):
                job.mark_cancelled()
            for queued in self.queue:
                queued.admitted.set()
            self.queue.clear()
            for wrec in tuple(self.workers):
                if wrec.worker is None:
                    self._discard_worker_locked(wrec)
                elif (retired := self._retire_worker_locked(wrec)) is not None:
                    stopped.append(retired)
            self._workers_stopping += len(self._failed_retirements)
            stopped.extend(self._failed_retirements)
            self._failed_retirements.clear()
            self.jobs.clear()
            self.cancelled_ids.clear()
            self._temporary_bytes, self._temporary_capacity = 0, None
            failure = self._stop_retired_unlocked(stopped)
            self.changed.notify_all()
        with self.changed:
            while self._factories_loading or self._workers_stopping or self._switching_device:
                self.changed.wait()
        self._watchdog.join()
        self.executor.shutdown()
        _raise_if(failure)

    def _reschedule_locked(self, *, clear_barriers: bool = False) -> None:
        if clear_barriers:
            self._clear_barriers_locked()
        self._schedule_locked()
        self.changed.notify_all()

    def _schedule_locked(self) -> None:
        if self._stopping or self._workers_stopping:
            return
        for w in tuple(self.workers):
            if w.busy_job is None and w.worker is not None and not w.worker.healthy():
                _raise_if(self._stop_one_locked(w))
                self._clear_barriers_locked()
        for w in tuple(self.workers):
            if w.busy_job is None:
                self._assign_cohort_locked(w)
        while self.queue:
            barrier = next((j for j in self.queue if j.bypassed), None)
            admitted = False
            for idx, rec in enumerate(tuple(self.queue)):
                if barrier is not None and rec is not barrier:
                    break
                p = rec.profile
                idle = next(
                    (
                        w for w in self.workers
                        if w.busy_job is None and w.key == rec.key and w.profile.same_residency(p)
                        and w.worker is not None and w.worker.healthy()
                        and self._fits_locked(p, w.profile)
                    ),
                    None,
                )
                if idle is not None:
                    idle.cohort_cutoff = self._cohort_cutoff_locked(rec.key, p, rec.sequence)
                    self._assign_locked(rec, idle)
                elif self._fits_locked(p):
                    self._worker_id += 1
                    w = _WorkerRecord(
                        self._worker_id, rec.key, p, worker=None, busy_job=None,
                        cohort_cutoff=self._cohort_cutoff_locked(rec.key, p, rec.sequence),
                    )
                    self.workers.append(w)
                    self._assign_locked(rec, w)
                elif self._cpu_slots + p.cpu_slots <= self.slots and self._evict_idle_for_locked(p):
                    pass
                elif not self.workers and not self._factories_loading:
                    self.queue.remove(rec)
                    rec.job._record, rec.job.state = None, "failed"
                    rec.failure = RuntimeError(
                        f"Insufficient available memory for {rec.key.service}:{rec.key.model}. "
                        "Choose a lower precision or smaller model, or free memory on the selected device."
                    )
                    rec.admitted.set()
                    self._clear_barriers_locked()
                    self._notify_positions_locked()
                elif idx == 0 and not rec.bypassed:
                    rec.bypassed, barrier = True, None
                    continue
                elif idx == 0:
                    return
                else:
                    continue
                admitted = True
                break
            if not admitted:
                return
        self._notify_positions_locked()

    def _cohort_cutoff_locked(self, key: WorkerKey, profile: ResourceProfile, default: int) -> int:
        return max((c.sequence for c in self.queue if c.key == key and c.profile.same_residency(profile)), default=default)

    def _assign_cohort_locked(self, worker: _WorkerRecord) -> bool:
        if self._workers_stopping or worker.busy_job is not None:
            return False
        cand = next((
            j for j in self.queue
            if j.key == worker.key and j.profile.same_residency(worker.profile) and j.sequence <= worker.cohort_cutoff
        ), None)
        if cand is None or not self._fits_locked(cand.profile, worker.profile):
            return False
        self._assign_locked(cand, worker)
        return True

    def _assign_locked(self, job: _JobRecord, worker: _WorkerRecord) -> None:
        p = job.profile
        loaded = worker.profile if worker.worker is not None else None
        ram, vram = p.reservation(loaded)
        if loaded is not None:
            self._cancel_timer(worker)
            # Optional weights stay resident until eviction, even for a job that skips them.
            if loaded.lazy_vram > p.lazy_vram:
                p = replace(p, lazy_vram=loaded.lazy_vram)
        worker.profile = p
        worker.pending_ram, worker.pending_vram = ram, vram
        self._pending_ram += ram
        self._pending_vram += vram
        self._reserved_ram += ram
        self._reserved_vram += vram
        self._cpu_slots += p.cpu_slots
        self.queue.remove(job)
        worker.busy_job, job.assignment = job.job.id, worker
        job.job.state = "loading" if worker.worker is None else "running"
        job.admitted.set()
        self._notify_positions_locked()

    def _sorted_idle_workers_locked(self) -> list[_WorkerRecord]:
        return sorted((w for w in self.workers if w.busy_job is None), key=lambda w: w.profile.resident_ram + w.profile.retained_vram, reverse=True)

    def _evict_idle_for_locked(self, p: ResourceProfile) -> bool:
        evicted = False
        for cand in self._sorted_idle_workers_locked():
            if cand not in self.workers or cand.busy_job is not None:
                continue
            _raise_if(self._stop_one_locked(cand))
            evicted = True
            self._clear_barriers_locked()
            if self._fits_locked(p):
                break
        return evicted

    def _capacity_error_locked(self, p: ResourceProfile) -> str | None:
        if p.cpu_slots > self.slots:
            return f"Needs {p.cpu_slots} CPU slots, but the server has {self.slots}."
        if (limit := total_memory_limit()) is not None and p.total_ram > limit:
            return f"Needs {p.total_ram / 1024**3:.2f} GiB of RAM, but the server allows {limit / 1024**3:.2f} GiB."
        if gpu.device.startswith("cuda:") and p.total_vram > (vram := gpu.total_vram()):
            return f"Needs {p.total_vram / 1024**3:.2f} GiB of VRAM, but {gpu.device} has {vram / 1024**3:.2f} GiB."
        return None

    def _fits_locked(self, profile: ResourceProfile, loaded: ResourceProfile | None = None) -> bool:
        # A resident model keeps a pool thread even while idle. Evict an idle
        # model before assigning another slot so a new worker never waits in the executor.
        if loaded is None and len(self.workers) >= self.slots:
            return False
        ram, vram = profile.reservation(loaded)
        if self._cpu_slots + profile.cpu_slots > self.slots:
            return False
        if (limit := total_memory_limit()) is not None and self._reserved_ram + ram > limit:
            return False
        if (live_ram := available_ram()) is not None and live_ram < self._pending_ram + ram:
            return False
        return not (gpu.device.startswith("cuda:") and (self._reserved_vram + vram > gpu.total_vram() or gpu.available_vram() < self._pending_vram + vram))

    def _release_accounting_locked(self, w: _WorkerRecord, *, active: bool, resident: bool = True) -> None:
        self._clear_pending_locked(w)
        if resident:
            self._reserved_ram -= w.profile.resident_ram
            self._reserved_vram -= w.profile.retained_vram
        if active:
            self._reserved_ram -= w.profile.active_ram
            self._reserved_vram -= w.profile.active_vram
            self._cpu_slots -= w.profile.cpu_slots

    def _remove_worker_locked(self, rec: _WorkerRecord) -> bool:
        self._cancel_timer(rec)
        self.workers.remove(rec)
        active = rec.busy_job is not None
        if rec.busy_job is not None:
            if (job := self.jobs.get(rec.busy_job)) is not None and job._record is not None:
                job._record.assignment = None
            rec.busy_job = None
        return active

    def _discard_worker_locked(self, rec: _WorkerRecord) -> None:
        if rec not in self.workers:
            return
        if rec.worker is not None:
            raise RuntimeError("Attached compute workers must be stopped before release")
        self._release_accounting_locked(rec, active=self._remove_worker_locked(rec))

    def _retire_worker_locked(self, rec: _WorkerRecord) -> _RetiredWorker | None:
        if rec not in self.workers or rec.worker is None:
            return None
        active, worker, rec.worker = self._remove_worker_locked(rec), rec.worker, None
        self._workers_stopping += 1
        return _RetiredWorker(rec, worker, active)

    def _retire_many_locked(self, records: list[_WorkerRecord] | tuple[_WorkerRecord, ...]) -> list[_RetiredWorker]:
        return [r for rec in records if (r := self._retire_worker_locked(rec)) is not None]

    def _stop_one_locked(self, rec: _WorkerRecord) -> BaseException | None:
        return None if (retired := self._retire_worker_locked(rec)) is None else self._stop_retired_unlocked([retired])

    def _stop_retired_unlocked(self, workers: list[_RetiredWorker]) -> BaseException | None:
        if not workers:
            return None
        failure: BaseException | None = None
        stopped, failed = [], []
        self.lock.release()
        try:
            # Wake every producer before joining any one of them. A loader
            # holding the setup lock may be blocked on a full event queue.
            for retired in workers:
                retired.worker.interrupt()
            for retired in workers:
                try:
                    retired.worker.join()
                    stopped.append(retired)
                except BaseException as exc:
                    failed.append(retired)
                    failure = failure or exc
        finally:
            self.lock.acquire()
            for retired in stopped:
                self._release_accounting_locked(retired.record, active=retired.active)
            self._failed_retirements.extend(failed)
            self._workers_stopping -= len(workers)
            self.changed.notify_all()
        return failure

    def _expire_idle_worker(self, worker_id: int) -> None:
        with self.lock:
            if (worker := next((w for w in self.workers if w.id == worker_id), None)) is None or worker.busy_job is not None:
                return
            failure = self._stop_one_locked(worker)
            self._reschedule_locked(clear_barriers=True)
        _raise_if(failure)

    def _notify_positions_locked(self) -> None:
        while True:
            disconnected: list[_JobRecord] = []
            for pos, rec in enumerate(self.queue, 1):
                try:
                    rec.queued(QueuedEvent(position=pos))
                except (OSError, ValueError):
                    rec.job.mark_cancelled()
                    rec.job.state = rec.job.cancel_code or "cancelled"
                    rec.admitted.set()
                    disconnected.append(rec)
            if not disconnected:
                return
            for rec in disconnected:
                if rec in self.queue:
                    self.queue.remove(rec)

    def _clear_barriers_locked(self) -> None:
        for job in self.queue:
            job.bypassed = False

    def _watch_heartbeats(self) -> None:
        while True:
            with self.changed:
                if self._stopping:
                    return
                now = monotonic_ns()
                self._prune_cancelled_locked(now)
                active = [j for j in self.jobs.values() if not j.cancellation.is_set()]
                expired = [(j.id, j.heartbeat_deadline) for j in active if j.heartbeat_deadline <= now]
                next_dl = min((j.heartbeat_deadline for j in active), default=now + HEARTBEAT_TIMEOUT_NS)
            for job_id, dl in expired:
                if self.cancel(job_id, "heartbeat_expired", dl):
                    logger.warning("Compute job heartbeat expired job_id=%s", job_id)
            with self.changed:
                if self._stopping:
                    return
                self.changed.wait(timeout=max(0, next_dl - monotonic_ns()) / NANOSECONDS_PER_SECOND)


def _read_meminfo() -> dict[str, int]:
    try:
        return {k: int(v.strip()) * 1024 for ln in MEMINFO.read_text(encoding="utf-8").splitlines() for k, v in [ln.rstrip(" kB").split(":", maxsplit=1)]}
    except (OSError, ValueError):
        return {}


def _cgroup_limit() -> int | None:
    try:
        raw = CGROUP_MEMORY_MAX.read_text(encoding="utf-8").strip()
        return None if raw == "max" else int(raw)
    except (OSError, ValueError):
        return None


def total_memory_limit() -> int | None:
    total, limit = _read_meminfo().get("MemTotal"), _cgroup_limit()
    return total if limit is None else (limit if total is None else min(limit, total))


def available_ram() -> int | None:
    mem = _read_meminfo()
    avail = mem.get("MemAvailable")
    if avail is not None and "MemTotal" in mem:
        try:
            arc = {f[0]: int(f[2]) for ln in ZFS_ARCSTATS.read_text(encoding="utf-8").splitlines() if len(f := ln.split()) == 3 and f[2].isdigit()}
            avail = min(mem["MemTotal"], avail + max(0, arc["size"] - arc["c_min"]))
        except (OSError, KeyError, ValueError):
            pass
    if (limit := _cgroup_limit()) is None:
        return avail
    try:
        try:
            stats = dict(ln.split(maxsplit=1) for ln in CGROUP_MEMORY_STAT.read_text(encoding="utf-8").splitlines())
            used = int(stats["anon"]) + int(stats["kernel"]) + int(stats["shmem"])
        except (OSError, KeyError, ValueError):
            used = int(CGROUP_MEMORY_CURRENT.read_text(encoding="utf-8").strip())
        cg = max(0, limit - used)
        return cg if avail is None else min(cg, avail)
    except (OSError, ValueError):
        return avail


scheduler = Scheduler()
register_job, heartbeat, cancel, finish_job, shutdown_all = (
    scheduler.register, scheduler.heartbeat, scheduler.cancel, scheduler.unregister, scheduler.shutdown,
)


def run_managed_job(
    job: ManagedJob, key: WorkerKey, profile: ResourceProfile, factory: Callable[[], ModelWorker],
    send_event: Callable[[Any], None], run_attempt: Callable[[WorkerLease, ModelWorker, bool], bool],
    *, retry_progress: Callable[[], BaseModel] | None = None,
) -> None:
    lease, retried = scheduler.acquire(job, key, profile, factory, send_event), False
    try:
        while True:
            if not run_attempt(lease, lease.worker, not retried):
                return
            retried, lease = True, lease.retry_after_oom()
            if retry_progress is not None:
                send_event(retry_progress())
    except Exception:
        job.check_cancelled()
        raise
    finally:
        lease.discard()


def run_worker_job(
    job: ManagedJob, key: WorkerKey, profile: ResourceProfile, module_name: str, worker_args: tuple[object, ...],
    *, name: str, label: str, model_id: str, payload_fn: Callable[[], object],
    validator: TypeAdapter[Any], make_progress: Callable[[str, str], BaseModel],
    send_event: Callable[[Any], None], job_logger: logging.Logger,
    wait_ready: bool = True,
    on_progress: Callable[[WorkerLease, Any], None] | None = None,
) -> None:
    def spawn() -> ModelWorker:
        worker = ModelWorker.start(
            key, profile, module_name, worker_args, name=name, label=label,
        )
        job_logger.info("Started %s worker model=%s", label, model_id)
        return worker

    def attempt(lease: WorkerLease, worker: ModelWorker, can_retry_oom: bool) -> bool:
        payload = payload_fn()
        starting, sent = worker.state == "loading", False

        def send_payload() -> None:
            nonlocal sent
            job.check_cancelled()
            worker.requests.put(payload)
            if wait_ready and on_progress is None:
                lease.set_state("running")
            sent = True

        if wait_ready:
            send_event(make_progress("Starting worker..." if starting else "Worker ready", "loading" if starting else "ready"))
        else:
            lease.set_state("loading" if starting else "running")
            send_event(make_progress(f"Loading {model_id}..." if starting else f"Analyzing with loaded {label} model...", "loading" if starting else "running"))
        if not wait_ready or not starting:
            send_payload()
        while True:
            event = worker.receive(job, validator)
            kind = getattr(event, "kind", None)
            if kind == "result":
                lease.complete()
                send_event(event)
                if wait_ready:
                    job_logger.info("%s worker model=%s completed request", label, model_id)
                return False
            if kind == "error":
                if can_retry_oom and event.code == gpu.OOM_CODE:
                    return True
                send_event(event)
                if wait_ready:
                    job_logger.error("%s worker model=%s failed: %s: %s", label, model_id, event.code, event.message)
                return False
            if not wait_ready:
                # Replaying a stream would send duplicate masks or camera frames.
                if kind != "progress":
                    can_retry_oom = False
                lease.set_state("loading" if kind == "progress" and event.message.startswith("Loading ") else "running")
                send_event(event)
            elif kind == "progress":
                send_event(event)
                if on_progress is not None:
                    on_progress(lease, event)
                else:
                    job_logger.info("%s worker model=%s: %s", label, model_id, event.message)
                if getattr(event, "state", None) == "ready" and not sent:
                    send_payload()

    run_managed_job(
        job, key, profile, spawn, send_event, attempt,
        retry_progress=lambda: make_progress("Retrying after freeing GPU memory...", "loading"),
    )


def run_worker_loop(
    worker: ModelWorker, device_name: str, *, worker_logger: logging.Logger, label: str,
    init: Callable[[Callable[[BaseModel], None]], _StateT],
    handle: Callable[[Any, _StateT, Callable[[BaseModel], None]], BaseModel],
    error_code: str, sanitize_errors: bool = False,
    init_oom_message: str | None = None,
) -> None:
    from api import log_failure, public_error_message

    send = worker.events.put

    def report_error(prefix: str, code: str, exc: Exception, oom_override: str | None = None) -> None:
        if gpu.is_out_of_memory(exc):
            code = gpu.OOM_CODE
        if sanitize_errors:
            log_failure(worker_logger, prefix, exc)
            msg = oom_override if oom_override and code == gpu.OOM_CODE else public_error_message(exc)
        else:
            worker_logger.exception("%s", prefix)
            msg = str(exc)
        send(ErrorEvent(code=code, message=msg))

    try:
        with gpu.import_lock:
            state = init(send)
    except ShutDown:
        raise
    except Exception as exc:
        report_error(f"{label} worker initialization failed", "worker_initialization_failed", exc, init_oom_message)
        return
    while True:
        payload = worker.requests.get()
        try:
            result = handle(payload, state, send)
        except ShutDown:
            raise
        except Exception as exc:
            report_error(f"{label} failed", error_code, exc)
            return
        finally:
            del payload
            gpu.clear_cuda_cache(device_name)
        send(result)
        del result

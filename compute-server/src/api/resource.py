from collections.abc import Callable
from dataclasses import dataclass, field
import importlib
import logging
import multiprocessing
from multiprocessing.connection import Connection
from multiprocessing.process import BaseProcess
import os
from pathlib import Path
import shutil
import tempfile
import threading
from time import monotonic_ns
from typing import Any, Literal, Protocol, TypeVar
from uuid import UUID

import env
import msgspec
from pydantic import BaseModel

from api import gpu

type Service = Literal["3dtracking", "ocr", "pneuma", "sam2", "stt", "tts", "video_generation"]
type WorkerState = Literal["reserved", "loading", "ready", "running", "decoding", "streaming", "stopped"]

JOB_HEADER = "Shrimply-Job-ID"
HEARTBEAT_TIMEOUT_SECONDS = 30
NANOSECONDS_PER_SECOND = 1_000_000_000
HEARTBEAT_TIMEOUT_NS = HEARTBEAT_TIMEOUT_SECONDS * NANOSECONDS_PER_SECOND
WORKER_TERMINATION_GRACE_SECONDS = 5
WORKER_POLL_SECONDS = 0.25
TRANSFER_CHUNK_BYTES = 1024**2
MAXIMUM_TEMPORARY_BYTES = 16 * 1024**3
logger = logging.getLogger("shrimply.resource")
CGROUP_MEMORY_MAX = Path("/sys/fs/cgroup/memory.max")
CGROUP_MEMORY_CURRENT = Path("/sys/fs/cgroup/memory.current")
CGROUP_MEMORY_STAT = Path("/sys/fs/cgroup/memory.stat")
MEMINFO = Path("/proc/meminfo")
ZFS_ARCSTATS = Path("/proc/spl/kstat/zfs/arcstats")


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

    def for_device(self, device: str) -> "ResourceProfile":
        if device.startswith("cuda:"):
            return self
        return ResourceProfile(
            resident_ram=self.resident_ram + self.resident_vram,
            active_ram=self.active_ram + self.active_vram,
            cpu_slots=self.cpu_slots,
        )


class ComputeWorker(Protocol):
    key: WorkerKey
    profile: ResourceProfile
    state: WorkerState
    reusable: bool
    def healthy(self) -> bool: ...
    def force_stop(self) -> None: ...


class QueuedEvent(BaseModel):
    kind: Literal["queued"] = "queued"
    position: int


class InvalidJobId(ValueError): ...
class DuplicateJobId(FileExistsError): ...
class TemporaryStorageUnavailable(OSError): ...


class JobCancelled(InterruptedError):
    def __init__(self, code: Literal["cancelled", "heartbeat_expired"]):
        self.code = code
        super().__init__("Compute job cancelled" if code == "cancelled" else "Compute job heartbeat expired")


@dataclass(slots=True)
class ManagedJob:
    id: str
    cancellation: threading.Event = field(default_factory=threading.Event)
    heartbeat_deadline: int = field(default_factory=lambda: monotonic_ns() + HEARTBEAT_TIMEOUT_NS)
    cancel_code: Literal["cancelled", "heartbeat_expired"] | None = None
    state: str = "accepted"
    temporary_bytes: int = 0
    _record: "_JobRecord | None" = None

    def check_cancelled(self) -> None:
        if self.cancellation.is_set():
            raise JobCancelled(self.cancel_code or "cancelled")


@dataclass(slots=True)
class _WorkerRecord:
    id: int
    key: WorkerKey
    profile: ResourceProfile
    worker: ComputeWorker | None
    busy_job: str | None
    cohort_cutoff: int
    pending_ram: int = 0
    pending_vram: int = 0
    idle_timer: threading.Timer | None = None


@dataclass(frozen=True, slots=True)
class _RetiredWorker:
    record: _WorkerRecord
    worker: ComputeWorker
    active: bool


@dataclass(slots=True)
class _JobRecord:
    job: ManagedJob
    key: WorkerKey
    profile: ResourceProfile
    factory: Callable[[], ComputeWorker]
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
    def worker(self) -> ComputeWorker:
        if self.record.worker is None:
            raise RuntimeError("Compute worker was not attached")
        return self.record.worker

    def set_state(self, state: WorkerState) -> None:
        self.scheduler.set_state(self.job, state)

    def complete(self) -> None:
        self.scheduler.finish_work(self.job, reuse=True)

    def discard(self) -> None:
        self.scheduler.finish_work(self.job, reuse=False)

    def retry_after_oom(self) -> "WorkerLease":
        return self.scheduler.retry_after_oom(self.job)


def _parse_job_uuid(raw_id: str) -> str | None:
    try:
        return str(UUID(raw_id))
    except ValueError:
        return None


class Scheduler:
    def __init__(self) -> None:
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

    def register(self, raw_id: str | None) -> ManagedJob:
        if raw_id is None:
            raise InvalidJobId(f"Missing {JOB_HEADER} header")
        try:
            job_id = str(UUID(raw_id))
        except (ValueError, AttributeError) as exc:
            raise InvalidJobId(f"Malformed {JOB_HEADER} header") from exc
        with self.changed:
            while self._switching_device and not self._stopping:
                self.changed.wait()
            if self._stopping:
                raise RuntimeError("Compute scheduler is shutting down")
            now = monotonic_ns()
            self._prune_cancelled_ids_locked(now)
            if job_id in self.jobs:
                raise DuplicateJobId(f"Compute job {job_id} is already active")
            if self.cancelled_ids.get(job_id, 0) > now:
                raise JobCancelled("cancelled")
            job = ManagedJob(job_id)
            self.jobs[job_id] = job
            return job

    def heartbeat(self, raw_id: str) -> bool:
        if (job_id := _parse_job_uuid(raw_id)) is None:
            return False
        with self.lock:
            job = self.jobs.get(job_id)
            if job is None or job.cancellation.is_set():
                return False
            job.heartbeat_deadline = monotonic_ns() + HEARTBEAT_TIMEOUT_NS
            self._schedule_locked()
            return True

    def cancel(
        self, raw_id: str, code: Literal["cancelled", "heartbeat_expired"] = "cancelled", heartbeat_deadline: int | None = None
    ) -> bool:
        if (job_id := _parse_job_uuid(raw_id)) is None:
            return False
        failure: BaseException | None = None
        with self.lock:
            now = monotonic_ns()
            self._prune_cancelled_ids_locked(now)
            job = self.jobs.get(job_id)
            if code == "heartbeat_expired" and (job is None or heartbeat_deadline != job.heartbeat_deadline or job.heartbeat_deadline > now):
                return False
            self.cancelled_ids[job_id] = now + HEARTBEAT_TIMEOUT_NS
            if job is None:
                return False
            if not job.cancellation.is_set():
                job.cancel_code = code
                job.cancellation.set()
            record = job._record
            if record is not None and record in self.queue:
                self.queue.remove(record)
                job.state = code
                record.admitted.set()
                self._notify_positions_locked()
                self._schedule_locked()
            elif record is not None and record.assignment is not None:
                job.state = code
                record.admitted.set()
                if record.assignment.worker is not None:
                    failure = self._stop_one_locked(record.assignment)
                    self._clear_barriers_locked()
                    self._schedule_locked()
            self.changed.notify_all()
        if failure is not None:
            raise failure
        return True

    def unregister(self, job: ManagedJob) -> None:
        failure: BaseException | None = None
        resources_changed = False
        with self.lock:
            record = job._record
            if record is not None and record in self.queue:
                self.queue.remove(record)
                record.admitted.set()
            elif record is not None and record.assignment is not None:
                if record.assignment.worker is None:
                    self._discard_worker_locked(record.assignment)
                else:
                    failure = self._stop_one_locked(record.assignment)
                resources_changed = True
            job._record = None
            self._temporary_bytes -= job.temporary_bytes
            job.temporary_bytes = 0
            if not self._temporary_bytes:
                self._temporary_capacity = None
            self.jobs.pop(job.id, None)
            self._notify_positions_locked()
            if resources_changed:
                self._clear_barriers_locked()
            self._schedule_locked()
            self.changed.notify_all()
        if failure is not None:
            raise failure

    def acquire(
        self, job: ManagedJob, key: WorkerKey, profile: ResourceProfile,
        factory: Callable[[], ComputeWorker], queued: Callable[[QueuedEvent], None],
    ) -> WorkerLease:
        profile = profile.for_device(gpu.device)
        with self.lock:
            job.check_cancelled()
            if self.jobs.get(job.id) is not job or job._record is not None:
                raise RuntimeError("Compute job cannot be queued twice")
            if not self._possible_locked(profile):
                raise RuntimeError(f"Compute job {key.service}:{key.model} exceeds server capacity")
            self._sequence += 1
            record = _JobRecord(job, key, profile, factory, queued, self._sequence)
            job._record = record
            job.state = "queued"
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
            self._temporary_capacity = capacity
            job.temporary_bytes = size
            self._temporary_bytes += size

    def _wait_for_assignment(self, record: _JobRecord) -> WorkerLease:
        while True:
            record.admitted.wait()
            record.job.check_cancelled()
            with self.lock:
                if record.failure is not None:
                    raise record.failure
                assignment = record.assignment
                if assignment is None:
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
                    valid = (
                        not record.job.cancellation.is_set()
                        and assignment in self.workers
                        and worker.key == record.key
                        and worker.profile.for_device(gpu.device) == record.profile
                    )
                    if valid:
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
                        self._clear_barriers_locked()
                        self._schedule_locked()
                    if failure is not None:
                        raise failure
                else:
                    worker.force_stop()
                record.job.check_cancelled()
                raise RuntimeError("Compute worker does not match its reservation")
            finally:
                with self.changed:
                    self._factories_loading -= 1
                    self.changed.notify_all()

    def finish_work(self, job: ManagedJob, reuse: bool) -> None:
        failure: BaseException | None = None
        with self.lock:
            record = job._record
            if record is None or record.assignment is None:
                return
            wrec = record.assignment
            worker = wrec.worker
            record.assignment = job._record = None
            if reuse and worker is not None and worker.reusable and worker.healthy() and not job.cancellation.is_set():
                self._release_pending_locked(wrec)
                self._release_active_locked(wrec)
                wrec.busy_job = None
                worker.state = "ready"
                job.state = "completed"
                self._assign_cohort_locked(wrec)
                if wrec.busy_job is None:
                    self._schedule_idle_expiration_locked(wrec)
            else:
                failure = self._stop_one_locked(wrec)
                job.state = job.cancel_code or "completed"
            self._clear_barriers_locked()
            self._schedule_locked()
            self.changed.notify_all()
        if failure is not None:
            raise failure

    def retry_after_oom(self, job: ManagedJob) -> WorkerLease:
        with self.lock:
            record = job._record
            if record is None or record.assignment is None:
                job.check_cancelled()
                raise RuntimeError("Compute job has no worker to retry")
            if record.retry_count:
                raise RuntimeError("Compute job already retried after CUDA OOM")
            record.retry_count = 1
            stopped = self._retire_many_locked([record.assignment, *self._sorted_idle_workers_locked()])
            record.assignment = None
            record.admitted.clear()
            record.job.state = "queued"
            self.queue.insert(0, record)
            self._clear_barriers_locked()
            self._notify_positions_locked()
            failure = self._stop_retired_unlocked(stopped)
            job.check_cancelled()
            self._schedule_locked()
            if failure is not None:
                raise failure
        return self._wait_for_assignment(record)

    def set_state(self, job: ManagedJob, state: WorkerState) -> None:
        with self.lock:
            record = job._record
            if record is None or record.assignment is None:
                job.check_cancelled()
                return
            job.state = state
            if state not in {"reserved", "loading"}:
                self._release_pending_locked(record.assignment)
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
                self._schedule_locked()
                self.changed.notify_all()
        if failure is not None:
            raise failure

    def summary(self) -> dict[str, object]:
        with self.lock:
            grouped: dict[tuple[WorkerKey, str], int] = {}
            for rec in self.workers:
                st = rec.worker.state if rec.worker is not None else "reserved"
                grouped[(rec.key, st)] = grouped.get((rec.key, st), 0) + 1
            for retired in self._failed_retirements:
                key = (retired.record.key, "stopped")
                grouped[key] = grouped.get(key, 0) + 1
            terminal = {"queued", "completed", "failed", "cancelled", "heartbeat_expired"}
            return {
                "queued_jobs": len(self.queue),
                "active_jobs": sum(j.state not in terminal for j in self.jobs.values()),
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
                if not job.cancellation.is_set():
                    job.cancel_code = "cancelled"
                    job.cancellation.set()
            for queued in self.queue:
                queued.admitted.set()
            self.queue.clear()
            for wrec in tuple(self.workers):
                if wrec.worker is None:
                    self._discard_worker_locked(wrec)
                elif (retired := self._retire_worker_locked(wrec)) is not None:
                    stopped.append(retired)
            for retired in self._failed_retirements:
                self._workers_stopping += 1
                stopped.append(retired)
            self._failed_retirements.clear()
            self.jobs.clear()
            self.cancelled_ids.clear()
            self._temporary_bytes = 0
            self._temporary_capacity = None
            failure = self._stop_retired_unlocked(stopped)
            self.changed.notify_all()
        with self.changed:
            while self._factories_loading or self._workers_stopping or self._switching_device:
                self.changed.wait()
        self._watchdog.join(timeout=WORKER_TERMINATION_GRACE_SECONDS)
        if failure is not None:
            raise failure

    def _schedule_locked(self) -> None:
        if self._stopping or self._workers_stopping:
            return
        for w in tuple(self.workers):
            if w.busy_job is None and w.worker is not None and not w.worker.healthy():
                if (failure := self._stop_one_locked(w)) is not None:
                    raise failure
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
                if (worker := self._idle_exact_locked(rec.key, rec.profile)) is not None:
                    worker.cohort_cutoff = self._cohort_cutoff_locked(rec.key, rec.profile, rec.sequence)
                    self._assign_locked(rec, worker, new=False)
                    admitted = True
                    break
                p = rec.profile
                if self._fits_delta_locked(p.resident_ram + p.active_ram, p.resident_vram + p.active_vram, p.cpu_slots):
                    self._worker_id += 1
                    worker = _WorkerRecord(
                        self._worker_id, rec.key, p, None, rec.job.id,
                        self._cohort_cutoff_locked(rec.key, p, rec.sequence),
                        p.resident_ram + p.active_ram, p.resident_vram + p.active_vram,
                    )
                    self.workers.append(worker)
                    self._pending_ram += worker.pending_ram
                    self._pending_vram += worker.pending_vram
                    self._reserve_locked(p, include_resident=True)
                    self._assign_locked(rec, worker, new=True)
                    admitted = True
                    break
                if self._cpu_slots + p.cpu_slots <= (os.process_cpu_count() or 1) and self._evict_idle_for_locked(p):
                    admitted = True
                    break
                if not self.workers and not self._factories_loading:
                    self.queue.remove(rec)
                    rec.job._record = None
                    rec.job.state = "failed"
                    rec.failure = RuntimeError(
                        f"Insufficient available memory for {rec.key.service}:{rec.key.model}. "
                        "Choose a lower precision or smaller model, or free memory on the selected device."
                    )
                    rec.admitted.set()
                    self._clear_barriers_locked()
                    self._notify_positions_locked()
                    admitted = True
                    break
                if idx == 0 and not rec.bypassed:
                    rec.bypassed = True
                    barrier = None
                    continue
                if idx == 0:
                    return
            if not admitted:
                return
        self._notify_positions_locked()

    def _cohort_cutoff_locked(self, key: WorkerKey, profile: ResourceProfile, default: int) -> int:
        return max((c.sequence for c in self.queue if c.key == key and c.profile == profile), default=default)

    def _assign_cohort_locked(self, worker: _WorkerRecord) -> bool:
        if self._workers_stopping or worker.busy_job is not None:
            return False
        cand = next(
            (j for j in self.queue if j.key == worker.key and j.profile == worker.profile and j.sequence <= worker.cohort_cutoff),
            None,
        )
        if cand is None or not self._fits_delta_locked(worker.profile.active_ram, worker.profile.active_vram, worker.profile.cpu_slots):
            return False
        self._assign_locked(cand, worker, new=False)
        return True

    def _assign_locked(self, job: _JobRecord, worker: _WorkerRecord, new: bool) -> None:
        if not new:
            self._cancel_idle_timer(worker)
            if worker.busy_job is None and worker.worker is not None:
                self._reserve_locked(worker.profile, include_resident=False)
                worker.pending_ram, worker.pending_vram = worker.profile.active_ram, worker.profile.active_vram
                self._pending_ram += worker.pending_ram
                self._pending_vram += worker.pending_vram
        self.queue.remove(job)
        worker.busy_job = job.job.id
        job.assignment = worker
        job.job.state = "loading" if worker.worker is None else "running"
        job.admitted.set()
        self._notify_positions_locked()

    def _idle_exact_locked(self, key: WorkerKey, profile: ResourceProfile) -> _WorkerRecord | None:
        return next(
            (
                w for w in self.workers
                if w.busy_job is None and w.key == key and w.profile == profile
                and w.worker is not None and w.worker.healthy()
                and self._fits_delta_locked(w.profile.active_ram, w.profile.active_vram, w.profile.cpu_slots)
            ),
            None,
        )

    def _sorted_idle_workers_locked(self) -> list[_WorkerRecord]:
        return sorted(
            (w for w in self.workers if w.busy_job is None),
            key=lambda w: w.profile.resident_ram + w.profile.resident_vram,
            reverse=True,
        )

    def _evict_idle_for_locked(self, p: ResourceProfile) -> bool:
        evicted = False
        for cand in self._sorted_idle_workers_locked():
            if cand not in self.workers or cand.busy_job is not None:
                continue
            if (failure := self._stop_one_locked(cand)) is not None:
                raise failure
            evicted = True
            self._clear_barriers_locked()
            if self._fits_delta_locked(p.resident_ram + p.active_ram, p.resident_vram + p.active_vram, p.cpu_slots):
                break
        return evicted

    def _possible_locked(self, p: ResourceProfile) -> bool:
        if p.cpu_slots > (os.process_cpu_count() or 1):
            return False
        limit = total_memory_limit()
        if limit is not None and p.resident_ram + p.active_ram > limit:
            return False
        return not gpu.device.startswith("cuda:") or p.resident_vram + p.active_vram <= gpu.total_vram()

    def _fits_delta_locked(self, ram: int, vram: int, cpu: int) -> bool:
        if self._cpu_slots + cpu > (os.process_cpu_count() or 1):
            return False
        limit = total_memory_limit()
        if limit is not None and self._reserved_ram + ram > limit:
            return False
        live_ram = available_ram()
        if live_ram is not None and live_ram < self._pending_ram + ram:
            return False
        return not (
            gpu.device.startswith("cuda:")
            and (self._reserved_vram + vram > gpu.total_vram() or gpu.available_vram() < self._pending_vram + vram)
        )

    def _reserve_locked(self, p: ResourceProfile, include_resident: bool) -> None:
        self._reserved_ram += p.active_ram + (p.resident_ram if include_resident else 0)
        self._reserved_vram += p.active_vram + (p.resident_vram if include_resident else 0)
        self._cpu_slots += p.cpu_slots

    def _release_active_locked(self, w: _WorkerRecord) -> None:
        self._reserved_ram -= w.profile.active_ram
        self._reserved_vram -= w.profile.active_vram
        self._cpu_slots -= w.profile.cpu_slots

    def _release_pending_locked(self, w: _WorkerRecord) -> None:
        self._pending_ram -= w.pending_ram
        self._pending_vram -= w.pending_vram
        w.pending_ram = w.pending_vram = 0

    def _release_worker_accounting_locked(self, rec: _WorkerRecord, active: bool) -> None:
        self._release_pending_locked(rec)
        self._reserved_ram -= rec.profile.resident_ram
        self._reserved_vram -= rec.profile.resident_vram
        if active:
            self._release_active_locked(rec)

    @staticmethod
    def _cancel_idle_timer(rec: _WorkerRecord) -> None:
        if rec.idle_timer is not None:
            rec.idle_timer.cancel()
            rec.idle_timer = None

    def _detach_busy_job_locked(self, rec: _WorkerRecord) -> bool:
        active = rec.busy_job is not None
        if rec.busy_job is not None:
            job = self.jobs.get(rec.busy_job)
            if job is not None and job._record is not None:
                job._record.assignment = None
            rec.busy_job = None
        return active

    def _discard_worker_locked(self, rec: _WorkerRecord) -> None:
        if rec not in self.workers:
            return
        if rec.worker is not None:
            raise RuntimeError("Attached compute workers must be stopped before release")
        self._cancel_idle_timer(rec)
        self.workers.remove(rec)
        self._release_worker_accounting_locked(rec, self._detach_busy_job_locked(rec))

    def _retire_worker_locked(self, rec: _WorkerRecord) -> _RetiredWorker | None:
        if rec not in self.workers or rec.worker is None:
            return None
        self._cancel_idle_timer(rec)
        self.workers.remove(rec)
        active = self._detach_busy_job_locked(rec)
        worker, rec.worker = rec.worker, None
        self._workers_stopping += 1
        return _RetiredWorker(rec, worker, active)

    def _retire_many_locked(self, records: list[_WorkerRecord] | tuple[_WorkerRecord, ...]) -> list[_RetiredWorker]:
        return [r for rec in records if (r := self._retire_worker_locked(rec)) is not None]

    def _stop_one_locked(self, rec: _WorkerRecord) -> BaseException | None:
        retired = self._retire_worker_locked(rec)
        return None if retired is None else self._stop_retired_unlocked([retired])

    def _stop_retired_unlocked(self, workers: list[_RetiredWorker]) -> BaseException | None:
        if not workers:
            return None
        failure: BaseException | None = None
        stopped: list[_RetiredWorker] = []
        failed: list[_RetiredWorker] = []
        self.lock.release()
        try:
            for retired in workers:
                try:
                    retired.worker.force_stop()
                    stopped.append(retired)
                except BaseException as exc:
                    failed.append(retired)
                    failure = failure or exc
        finally:
            self.lock.acquire()
            for retired in stopped:
                self._release_worker_accounting_locked(retired.record, retired.active)
            self._failed_retirements.extend(failed)
            self._workers_stopping -= len(workers)
            self.changed.notify_all()
        return failure

    def _schedule_idle_expiration_locked(self, worker: _WorkerRecord) -> None:
        timer = threading.Timer(env.MODEL_IDLE_TTL_SECONDS, self._expire_idle_worker, (worker.id,))
        timer.daemon = True
        worker.idle_timer = timer
        timer.start()

    def _expire_idle_worker(self, worker_id: int) -> None:
        failure: BaseException | None = None
        with self.lock:
            worker = next((w for w in self.workers if w.id == worker_id), None)
            if worker is None or worker.busy_job is not None:
                return
            failure = self._stop_one_locked(worker)
            self._clear_barriers_locked()
            self._schedule_locked()
        if failure is not None:
            raise failure

    def _notify_positions_locked(self) -> None:
        while True:
            disconnected: list[_JobRecord] = []
            for pos, rec in enumerate(self.queue, 1):
                try:
                    rec.queued(QueuedEvent(position=pos))
                except (OSError, ValueError):
                    if not rec.job.cancellation.is_set():
                        rec.job.cancel_code = "cancelled"
                        rec.job.cancellation.set()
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

    def _prune_cancelled_ids_locked(self, now: int) -> None:
        self.cancelled_ids = {jid: dl for jid, dl in self.cancelled_ids.items() if dl > now}

    def _watch_heartbeats(self) -> None:
        while True:
            with self.changed:
                if self._stopping:
                    return
                now = monotonic_ns()
                self._prune_cancelled_ids_locked(now)
                active = [j for j in self.jobs.values() if not j.cancellation.is_set()]
                expired = [(j.id, j.heartbeat_deadline) for j in active if j.heartbeat_deadline <= now]
                next_deadline = min((j.heartbeat_deadline for j in active), default=now + HEARTBEAT_TIMEOUT_NS)
            for job_id, dl in expired:
                if self.cancel(job_id, "heartbeat_expired", dl):
                    logger.warning("Compute job heartbeat expired job_id=%s", job_id)
            with self.changed:
                if self._stopping:
                    return
                self.changed.wait(timeout=max(0, next_deadline - monotonic_ns()) / NANOSECONDS_PER_SECOND)


def force_stop_process(process: BaseProcess | None, connection: Connection | None = None) -> None:
    failure: BaseException | None = None
    if connection is not None:
        try:
            connection.close()
        except BaseException as exc:
            failure = exc
    if process is None:
        if failure is not None:
            raise failure
        return
    try:
        process.join(timeout=0)
        if process.is_alive():
            process.terminate()
            process.join(timeout=WORKER_TERMINATION_GRACE_SECONDS)
    except BaseException as exc:
        failure = failure or exc
    try:
        if process.is_alive():
            process.kill()
            process.join()
    except BaseException as exc:
        failure = failure or exc
    try:
        alive = process.is_alive()
    except BaseException as exc:
        raise RuntimeError("Could not verify compute worker termination") from exc
    if alive:
        raise RuntimeError(f"Compute worker process {process.pid} did not stop") from failure
    if failure is not None:
        logger.warning("Compute worker pid=%s required termination fallback: %s", process.pid, failure)


def _read_meminfo() -> dict[str, int]:
    try:
        return {
            k: int(v.strip()) * 1024
            for ln in MEMINFO.read_text(encoding="utf-8").splitlines()
            for k, v in [ln.rstrip(" kB").split(":", maxsplit=1)]
        }
    except (OSError, ValueError):
        return {}


def total_memory_limit() -> int | None:
    total = _read_meminfo().get("MemTotal")
    try:
        limit = CGROUP_MEMORY_MAX.read_text(encoding="utf-8").strip()
        return total if limit == "max" else (int(limit) if total is None else min(int(limit), total))
    except (OSError, ValueError):
        return total


def available_ram() -> int | None:
    mem = _read_meminfo()
    avail = mem.get("MemAvailable")
    if avail is not None and "MemTotal" in mem:
        try:
            arc = {f[0]: int(f[2]) for ln in ZFS_ARCSTATS.read_text(encoding="utf-8").splitlines() if len(f := ln.split()) == 3 and f[2].isdigit()}
            avail = min(mem["MemTotal"], avail + max(0, arc["size"] - arc["c_min"]))
        except (OSError, KeyError, ValueError):
            pass
    try:
        limit = CGROUP_MEMORY_MAX.read_text(encoding="utf-8").strip()
        if limit == "max":
            return avail
        try:
            stats = dict(ln.split(maxsplit=1) for ln in CGROUP_MEMORY_STAT.read_text(encoding="utf-8").splitlines())
            used = int(stats["anon"]) + int(stats["kernel"]) + int(stats["shmem"])
        except (OSError, KeyError, ValueError):
            used = int(CGROUP_MEMORY_CURRENT.read_text(encoding="utf-8").strip())
        cg = max(0, int(limit) - used)
        return cg if avail is None else min(cg, avail)
    except (OSError, KeyError, ValueError):
        return avail


scheduler = Scheduler()
register_job = scheduler.register
heartbeat = scheduler.heartbeat
cancel = scheduler.cancel
finish_job = scheduler.unregister
shutdown_all = scheduler.shutdown

spawn_context = multiprocessing.get_context("spawn")
_EventT = TypeVar("_EventT")


def run_module_worker(connection: Connection, module_name: str, *args: object) -> None:
    importlib.import_module(module_name).run(connection, *args)


def send_worker_event(connection: Connection, event: BaseModel) -> None:
    connection.send_bytes(msgspec.msgpack.encode(event.model_dump(mode="python")))


def _spawn_process(target: Callable[..., None], args: tuple[object, ...], name: str) -> tuple[BaseProcess, Connection]:
    parent, child = spawn_context.Pipe()
    process = spawn_context.Process(target=target, args=(child, *args), name=name)
    try:
        process.start()
    except Exception:
        parent.close()
        raise
    finally:
        child.close()
    return process, parent


@dataclass(slots=True)
class ManagedProcessWorker:
    key: WorkerKey
    profile: ResourceProfile
    process: BaseProcess | None
    connection: Connection | None
    pid: int | None = None
    state: WorkerState = "loading"
    reusable: bool = True
    label: str = "Compute"
    graceful_on_ready: bool = False
    stop_logger: logging.Logger | None = None
    stopped: bool = False
    lock: threading.Lock = field(default_factory=threading.Lock)

    @classmethod
    def spawn(
        cls, key: WorkerKey, profile: ResourceProfile, target: Callable[..., None], args: tuple[object, ...],
        *, name: str, reusable: bool = True, label: str = "Compute", graceful_on_ready: bool = False,
        stop_logger: logging.Logger | None = None,
    ) -> "ManagedProcessWorker":
        process, connection = _spawn_process(target, args, name)
        return cls(key, profile, process, connection, process.pid, "loading", reusable, label, graceful_on_ready, stop_logger)

    @classmethod
    def spawn_module(
        cls, key: WorkerKey, profile: ResourceProfile, module_name: str, args: tuple[object, ...],
        *, name: str, reusable: bool = True, label: str = "Compute", graceful_on_ready: bool = False,
        stop_logger: logging.Logger | None = None,
    ) -> "ManagedProcessWorker":
        return cls.spawn(
            key, profile, run_module_worker, (module_name, *args),
            name=name, reusable=reusable, label=label, graceful_on_ready=graceful_on_ready, stop_logger=stop_logger,
        )

    def healthy(self) -> bool:
        with self.lock:
            return not self.stopped and self.process is not None and self.process.is_alive() and self.connection is not None and not self.connection.closed

    def send_bytes(self, payload: bytes | bytearray) -> None:
        with self.lock:
            conn = self.connection
        if conn is None:
            raise RuntimeError(f"{self.label} worker connection is closed")
        conn.send_bytes(payload)

    def receive(self, job: ManagedJob, decode: Callable[[bytes], _EventT], *, exit_error: Callable[[], Exception] | None = None) -> _EventT:
        while True:
            job.check_cancelled()
            with self.lock:
                conn = self.connection
            if conn is not None and conn.poll(WORKER_POLL_SECONDS):
                return decode(conn.recv_bytes())
            if conn is None or not self.healthy():
                raise (exit_error() if exit_error is not None else RuntimeError(f"{self.label} worker stopped unexpectedly"))

    def replace_process(self, target: Callable[..., None], args: tuple[object, ...], *, name: str) -> int | None:
        with self.lock:
            if self.stopped:
                raise RuntimeError(f"{self.label} worker was cancelled")
            proc, self.process = self.process, None
            conn, self.connection = self.connection, None
        force_stop_process(proc, conn)
        proc, conn = _spawn_process(target, args, name)
        with self.lock:
            cancelled = self.stopped
            if not cancelled:
                self.process, self.connection, self.pid, self.state = proc, conn, proc.pid, "loading"
        if cancelled:
            force_stop_process(proc, conn)
            raise RuntimeError(f"{self.label} worker was cancelled")
        return proc.pid

    def force_stop(self) -> None:
        with self.lock:
            self.stopped = True
            prev = self.state
            proc, self.process = self.process, None
            conn, self.connection = self.connection, None
            self.state = "stopped"
        pid = proc.pid if proc is not None else None
        if self.graceful_on_ready and prev == "ready" and conn is not None and proc is not None:
            conn.close()
            proc.join(timeout=WORKER_TERMINATION_GRACE_SECONDS)
        force_stop_process(proc, conn)
        if self.stop_logger is not None and proc is not None:
            self.stop_logger.info("Stopped %s worker pid=%s exit_code=%s", self.label, pid, proc.exitcode)


def run_managed_job(
    job: ManagedJob, key: WorkerKey, profile: ResourceProfile, factory: Callable[[], ManagedProcessWorker],
    send_event: Callable[[Any], None], run_attempt: Callable[[WorkerLease, ManagedProcessWorker, bool], bool],
    *, prepare: Callable[[], None] | None = None, retry_progress: Callable[[], BaseModel] | None = None,
) -> None:
    lease = scheduler.acquire(job, key, profile, factory, send_event)
    retried = False
    try:
        if prepare is not None:
            prepare()
        while True:
            worker = lease.worker
            if not isinstance(worker, ManagedProcessWorker):
                raise TypeError(f"Scheduler returned an invalid {key.service} worker")
            if run_attempt(lease, worker, not retried):
                retried = True
                lease = lease.retry_after_oom()
                if retry_progress is not None:
                    send_event(retry_progress())
                continue
            return
    except Exception:
        lease.discard()
        job.check_cancelled()
        raise
    finally:
        lease.discard()


def run_ready_worker_job(
    job: ManagedJob, key: WorkerKey, profile: ResourceProfile, module_name: str, worker_args: tuple[object, ...],
    *, name: str, label: str, model_id: str, payload_fn: Callable[[], bytes | bytearray],
    decode: Callable[[bytes], Any], make_progress: Callable[[str, str], BaseModel],
    send_event: Callable[[Any], None], job_logger: logging.Logger,
    prepare: Callable[[], None] | None = None, on_progress: Callable[[WorkerLease, Any, bool], bool] | None = None,
) -> None:
    def spawn() -> ManagedProcessWorker:
        worker = ManagedProcessWorker.spawn_module(key, profile, module_name, worker_args, name=name, label=label, stop_logger=job_logger)
        job_logger.info("Started %s worker pid=%s model=%s", label, worker.pid, model_id)
        return worker

    def attempt(lease: WorkerLease, worker: ManagedProcessWorker, can_retry_oom: bool) -> bool:
        starting = worker.state == "loading"
        send_event(make_progress("Starting worker..." if starting else "Worker ready", "loading" if starting else "ready"))
        sent = False
        if not starting:
            job.check_cancelled()
            worker.send_bytes(payload_fn())
            if on_progress is None:
                lease.set_state("running")
            sent = True
        while True:
            event = worker.receive(job, decode, exit_error=lambda: RuntimeError(f"{label} worker stopped unexpectedly"))
            kind = getattr(event, "kind", None)
            if kind == "progress":
                send_event(event)
                if on_progress is not None:
                    sent = on_progress(lease, event, sent)
                else:
                    job_logger.info("%s worker pid=%s model=%s: %s", label, worker.pid, model_id, event.message)
                if getattr(event, "state", None) == "ready" and not sent:
                    job.check_cancelled()
                    worker.send_bytes(payload_fn())
                    if on_progress is None:
                        lease.set_state("running")
                    sent = True
            elif kind == "result":
                lease.complete()
                send_event(event)
                job_logger.info("%s worker pid=%s model=%s completed request", label, worker.pid, model_id)
                return False
            elif kind == "error":
                if can_retry_oom and gpu.is_out_of_memory(event.message):
                    return True
                send_event(event)
                job_logger.error("%s worker pid=%s model=%s failed: %s: %s", label, worker.pid, model_id, event.code, event.message)
                return False

    run_managed_job(
        job, key, profile, spawn, send_event, attempt,
        prepare=prepare, retry_progress=lambda: make_progress("Retrying after freeing GPU memory...", "loading"),
    )


def run_archive_worker_job(
    job: ManagedJob, key: WorkerKey, profile: ResourceProfile, module_name: str, model_id: str, path: str,
    *, name: str, label: str, decode: Callable[[bytes], Any], make_progress: Callable[[str], BaseModel],
    send_event: Callable[[Any], None], job_logger: logging.Logger,
) -> None:
    def spawn() -> ManagedProcessWorker:
        worker = ManagedProcessWorker.spawn_module(key, profile, module_name, (model_id, gpu.device), name=name, label=label)
        job_logger.info("Started %s worker pid=%s model=%s", label, worker.pid, model_id)
        return worker

    def attempt(lease: WorkerLease, worker: ManagedProcessWorker, can_retry_oom: bool) -> bool:
        loading = worker.state == "loading"
        lease.set_state("loading" if loading else "running")
        send_event(make_progress(f"Loading {model_id}..." if loading else f"Analyzing with loaded {label} model..."))
        worker.send_bytes(path.encode())
        while True:
            event = worker.receive(job, decode, exit_error=lambda: EOFError(f"{label} worker exited without a result"))
            kind = getattr(event, "kind", None)
            if kind == "result":
                lease.complete()
                send_event(event)
                return False
            if kind == "error":
                if can_retry_oom and gpu.is_out_of_memory(event.message):
                    return True
                send_event(event)
                return False
            lease.set_state("loading" if kind == "progress" and event.message.startswith("Loading ") else "running")
            send_event(event)

    run_managed_job(
        job, key, profile, spawn, send_event, attempt,
        retry_progress=lambda: make_progress("Retrying after freeing GPU memory..."),
    )

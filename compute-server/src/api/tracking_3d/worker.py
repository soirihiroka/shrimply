from importlib.machinery import ModuleSpec
import logging
from multiprocessing.connection import Connection
from pathlib import Path
import sys
import tempfile
import types

import numpy as np
import torch

from api import gpu
from api.media import read_exact, scan_archive
from api.resource import run_worker_loop
from api.tracking_3d.protocol import (
    ANALYSIS_REQUEST_VALIDATOR, ARCHIVE_MAGIC, MAXIMUM_HEADER_BYTES, MAXIMUM_JPEG_BYTES,
    AnalysisRequest, CameraEvent, ModelId, ProgressEvent, Projection, ResultEvent,
)

logger = logging.getLogger("shrimply.3dtracking.worker")
SUBMAP_SIZE = 4
OVERLAPPING_WINDOW_SIZE = 1
MAXIMUM_LOOPS = 1
CONFIDENCE_THRESHOLD = 25.0
LOOP_CLOSURE_THRESHOLD = 0.95
SALAD_CHECKPOINT_URL = "https://github.com/serizba/salad/releases/download/v1.0.0/dino_salad.ckpt"
type ColmapOptionValue = bool | int | float | str | dict[str, bool | int]
_CAMERA_MODELS = {
    "simple_radial": "SIMPLE_RADIAL", "pinhole": "PINHOLE", "open_cv": "OPENCV",
    "open_cv_fisheye": "OPENCV_FISHEYE", "equirectangular": "EQUIRECTANGULAR",
}


def unpack_archive(path: str, image_path: Path) -> tuple[AnalysisRequest, list[Path]]:
    images: list[Path] = []

    def on_frame(idx: int, _off: int, length: int, file) -> None:
        if length:
            img = image_path / f"frame_{idx:010}.jpg"
            img.write_bytes(read_exact(file, length, "3D tracking"))
            images.append(img)

    req = scan_archive(
        path, magic=ARCHIVE_MAGIC, max_header=MAXIMUM_HEADER_BYTES, max_frame=MAXIMUM_JPEG_BYTES,
        validator=ANALYSIS_REQUEST_VALIDATOR, label="3D tracking", indexed=True, on_frame=on_frame,
    )
    if len(images) < 2:
        raise ValueError("3D tracking requires at least two visible frames")
    return req, images


def colmap_options(pycolmap, request: AnalysisRequest, device_index: str | None):
    q = request.quality
    assert q is not None
    high = q in ("high", "extreme")
    presets: dict[str, dict[str, ColmapOptionValue]] = {
        "low": {"max_image_size": 1000, "sift": {"max_num_features": 2048}},
        "medium": {"max_image_size": 1600, "sift": {"max_num_features": 4096}},
        "high": {"max_image_size": 2400, "sift": {"max_num_features": 8192, "estimate_affine_shape": True}},
        "extreme": {"sift": {"max_num_features": 8192, "estimate_affine_shape": True, "domain_size_pooling": True}},
    }
    ext = presets[q].copy()
    match: dict[str, ColmapOptionValue] = {"guided_matching": high}
    ratio = {"low": 1.32, "medium": 1.21}.get(q, 1.1)
    mapping: dict[str, ColmapOptionValue] = {
        "ba_local_max_num_iterations": {"low": 12, "medium": 16, "high": 30, "extreme": 40}[q],
        "ba_local_max_refinements": 3 if high else 2,
        "ba_global_max_num_iterations": {"low": 25, "medium": 33, "high": 75, "extreme": 100}[q],
        "ba_global_frames_ratio": ratio, "ba_global_points_ratio": ratio,
        "ba_global_max_refinements": 5 if high else 2,
    }
    ext["use_gpu"] = match["use_gpu"] = device_index is not None
    if device_index is not None:
        ext["gpu_index"] = match["gpu_index"] = mapping["ba_gpu_index"] = device_index
        mapping["ba_use_gpu"] = True
    return (
        pycolmap.FeatureExtractionOptions(ext), pycolmap.FeatureMatchingOptions(match),
        pycolmap.SequentialPairingOptions({}), pycolmap.IncrementalPipelineOptions(mapping),
    )


def analyze_colmap(send, pycolmap, request: AnalysisRequest, images: list[Path], work: Path, device_name: str) -> int:
    database, models = work / "database.db", work / "models"
    models.mkdir()
    dev_idx = device_name.removeprefix("cuda:") if device_name.startswith("cuda:") else None
    device = pycolmap.Device.cuda if dev_idx is not None else pycolmap.Device.cpu
    extraction, matching, pairing, mapping = colmap_options(pycolmap, request, dev_idx)
    assert request.camera_model is not None
    send(ProgressEvent(message="Extracting COLMAP features...", completed_frames=0, total_frames=request.frame_count))
    pycolmap.extract_features(
        database, images[0].parent, image_names=[i.name for i in images], camera_mode=pycolmap.CameraMode.SINGLE,
        reader_options=pycolmap.ImageReaderOptions(camera_model=_CAMERA_MODELS[request.camera_model]),
        extraction_options=extraction, device=device,
    )
    send(ProgressEvent(message="Matching COLMAP frames...", completed_frames=0, total_frames=request.frame_count))
    pycolmap.match_sequential(database, matching_options=matching, pairing_options=pairing, device=device)
    registered = 0

    def on_reg() -> None:
        nonlocal registered
        registered += 1
        send(ProgressEvent(message="Reconstructing COLMAP cameras...", completed_frames=min(registered, request.frame_count), total_frames=request.frame_count))

    recs = pycolmap.incremental_mapping(database, images[0].parent, models, options=mapping, next_image_callback=on_reg)
    if not recs:
        raise ValueError("COLMAP did not produce a reconstruction")
    rec = max(recs.values(), key=lambda v: v.num_reg_images())
    if rec.num_reg_images() < 2:
        raise ValueError("COLMAP registered fewer than two cameras")
    projections: dict[str, Projection] = {"OPENCV_FISHEYE": "fisheye", "EQUIRECTANGULAR": "equirectangular"}
    count = 0
    for image_id in rec.reg_image_ids():
        img = rec.image(image_id)
        if (cam := img.camera) is None:
            raise ValueError("Registered COLMAP image has no camera")
        pose = img.cam_from_world()
        proj: Projection = projections.get(cam.model_name, "perspective")
        send(CameraEvent(
            frame_index=int(Path(img.name).stem.removeprefix("frame_")),
            camera_from_world_rotation=pose.rotation.quat.tolist(),
            camera_from_world_translation=pose.translation.tolist(),
            projection=proj, image_width=int(cam.width), image_height=int(cam.height),
            focal_y=None if proj == "equirectangular" else float(cam.focal_length_y),
        ))
        count += 1
    return count


class HeadlessViewer: ...


def install_headless_vggt_modules() -> None:
    def stub(name: str, *, package: bool = False, **attrs: object) -> types.ModuleType:
        mod = types.ModuleType(name)
        mod.__spec__ = ModuleSpec(name, loader=None, is_package=package)
        if package:
            mod.__path__ = []
        for k, v in attrs.items():
            setattr(mod, k, v)
        return sys.modules.setdefault(name, mod)

    stub("open3d")
    mpl = stub("matplotlib", package=True)
    for sub in ("pyplot", "colors", "cm"):
        setattr(mpl, sub, stub(f"matplotlib.{sub}"))
    stub("mpl_toolkits", package=True)
    stub("mpl_toolkits.mplot3d", Axes3D=HeadlessViewer)
    stub("vggt_slam.viewer", Viewer=HeadlessViewer)


def load_vggt_slam(device: torch.device):
    __import__("pytorch_lightning")
    install_headless_vggt_modules()
    from huggingface_hub import hf_hub_download
    from vggt.models.vggt import VGGT
    from vggt_slam.solver import Solver

    torch.cuda.set_device(device)
    dtype = gpu.inference_dtype(device)
    persistent = Path.home() / ".cache" / "huggingface" / "dino_salad.ckpt"
    if not persistent.exists():
        persistent.parent.mkdir(parents=True, exist_ok=True)
        torch.hub.download_url_to_file(SALAD_CHECKPOINT_URL, str(persistent))
    salad = Path(torch.hub.get_dir()) / "checkpoints" / "dino_salad.ckpt"
    if not salad.exists():
        salad.parent.mkdir(parents=True, exist_ok=True)
        salad.symlink_to(persistent)
    model = VGGT()
    model.load_state_dict(torch.load(hf_hub_download(repo_id="facebook/VGGT-1B", filename="model.pt"), map_location="cpu", weights_only=True))
    model.eval().to(device=device, dtype=dtype)
    cam_head, depth_head = model.camera_head, model.depth_head
    assert cam_head is not None and depth_head is not None

    def infer(images: torch.Tensor, compute_similarity: bool = False):
        images = (images.unsqueeze(0) if images.ndim == 4 else images).to(dtype=dtype)
        with torch.inference_mode(), torch.autocast(device_type="cuda", dtype=dtype):
            tokens, patch_idx, target_tokens, match_ratio = model.aggregator(images, compute_similarity)
            pose_enc = cam_head(tokens)[-1]
            depth, depth_conf = depth_head(tokens, images=images, patch_start_idx=patch_idx)
        return {
            "pose_enc": pose_enc, "depth": depth, "depth_conf": depth_conf,
            "images": images, "target_tokens": target_tokens, "image_match_ratio": match_ratio,
        }

    return infer, Solver(init_conf_threshold=CONFIDENCE_THRESHOLD, lc_thres=LOOP_CLOSURE_THRESHOLD, vis_imgs=False)


def reset_solver(solver) -> None:
    from vggt_slam.frame_overlap import FrameTracker
    from vggt_slam.graph import PoseGraph
    from vggt_slam.map import GraphMap
    from vggt_slam.slam_utils import Accumulator

    solver.flow_tracker, solver.map, solver.graph = FrameTracker(), GraphMap(), PoseGraph()
    solver.current_working_submap, solver.temp_count = None, 0
    solver.vggt_timer, solver.loop_closure_timer, solver.clip_timer = Accumulator(), Accumulator(), Accumulator()


def analyze_vggt_slam(send, model, solver, images: list[Path]) -> int:
    from scipy.spatial.transform import Rotation
    from vggt_slam.slam_utils import decompose_camera

    send(ProgressEvent(message="Analyzing VGGT-SLAM frames...", completed_frames=0, total_frames=len(images)))
    reset_solver(solver)
    selected: list[str] = []
    processed = 0
    for pos, img_path in enumerate(images):
        selected.append(str(img_path))
        if len(selected) == SUBMAP_SIZE + OVERLAPPING_WINDOW_SIZE or (pos == len(images) - 1 and len(selected) >= 2):
            solver.add_points(solver.run_predictions(selected, model, MAXIMUM_LOOPS, None, None))
            solver.graph.optimize()
            processed += len(selected) - (OVERLAPPING_WINDOW_SIZE if processed else 0)
            send(ProgressEvent(message="Analyzing VGGT-SLAM frames...", completed_frames=min(processed, len(images)), total_frames=len(images)))
            selected = selected[-OVERLAPPING_WINDOW_SIZE:]
    send(ProgressEvent(message="Finalizing VGGT-SLAM trajectory...", completed_frames=len(images), total_frames=len(images)))
    cameras: dict[int, CameraEvent] = {}
    for submap in solver.map.ordered_submaps_by_key():
        if submap.get_lc_status():
            continue
        h, w = submap.get_all_frames().shape[-2:]
        for fid, proj in zip(submap.get_frame_ids(), submap.get_all_poses_world(solver.graph, give_camera_mat=True), strict=True):
            intrinsic, rot, trans, _ = decompose_camera(proj)
            c2w = np.eye(4)
            c2w[:3, :3], c2w[:3, 3] = rot, trans
            w2c = np.linalg.inv(c2w)
            cameras[int(fid)] = CameraEvent(
                frame_index=int(fid), camera_from_world_rotation=Rotation.from_matrix(w2c[:3, :3]).as_quat().tolist(),
                camera_from_world_translation=w2c[:3, 3].tolist(), projection="perspective",
                image_width=int(w), image_height=int(h), focal_y=float(intrinsic[1, 1]),
            )
    if len(cameras) < 2:
        raise ValueError("VGGT-SLAM produced fewer than two camera poses")
    for cam in cameras.values():
        send(cam)
    reset_solver(solver)
    return len(cameras)


def run(connection: Connection, model_id: ModelId, device_name: str) -> None:
    device = torch.device(device_name)

    def init(send):
        send(ProgressEvent(message=f"Loading {model_id}...", completed_frames=0, total_frames=1))
        if model_id == "colmap/colmap":
            import pycolmap
            backend = pycolmap
        else:
            if device.type != "cuda":
                raise ValueError("MIT-SPARK/VGGT-SLAM requires CUDA")
            backend = load_vggt_slam(device)
        logger.info("3D tracking backend ready model=%s device=%s", model_id, device)
        return backend

    def handle(payload: bytes, backend, send) -> None:
        with tempfile.TemporaryDirectory(prefix="shrimply-3dtracking-worker-") as directory:
            work = Path(directory)
            (img_dir := work / "images").mkdir()
            request, images = unpack_archive(payload.decode(), img_dir)
            if request.model != model_id:
                raise ValueError("3D tracking archive backend does not match worker")
            count = (
                analyze_colmap(send, backend, request, images, work, device_name)
                if not isinstance(backend, tuple)
                else analyze_vggt_slam(send, backend[0], backend[1], images)
            )
        send(ResultEvent(camera_count=count))

    run_worker_loop(connection, device_name, worker_logger=logger, label="3D tracking", init=init, handle=handle, error_code="analysis_failed")

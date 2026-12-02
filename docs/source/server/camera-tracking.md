# 3D Camera Tracking

<a id="d-camera-tracking"></a>

Camera tracking reads a visual track and builds a camera path for a 3D scene.

## Track a camera

1. Place the source footage on a visual track.
1. Select the 3D item that should use the tracked camera.
1. In the camera controls, set <span class="guilabel">Camera source</span> to the source visual
   track instead of <span class="guilabel">Custom</span>.
1. Choose a tracking method and analysis frame rate.
1. Select <span class="guilabel">Analyze</span> and keep the compute server running until the
   camera path is ready.

## Available methods

* `COLMAP` — Works on CUDA or CPU. Provides extra controls for quality and the camera
  model.

* `VGGT-SLAM` — Requires an **NVIDIA CUDA** device on the compute server. Hidden when the
  server is set to CPU.

## Requirements and limits

* A lower analysis frame rate is faster and can miss quick camera moves. If the
  footage or the settings change, select <span class="guilabel">Analyze Again</span>.
* Very long clips are bounded by the server's 8 GiB frame archive limit.

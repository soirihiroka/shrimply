# Transcription

Selected audio becomes timed captions on a new caption track.

## Create captions

1. Select one or more audio clips, or select an audio track.
1. Open the timeline context menu and choose <span class="guilabel">Transcribe</span>.
1. Choose a speech-to-text model. The server can offer Parakeet, Qwen3 ASR,
   Whisper, and Distil-Whisper.
1. Select <span class="guilabel">Transcribe</span> and wait for it to finish.

If no models appear, check the [inference server connection](install.md#connect-shrimply).

## Follow edit points

<span class="guilabel">Follow cuts</span> snaps a caption boundary to a nearby edit.
<span class="guilabel">Snap source</span> chooses which edits count.
<span class="guilabel">Snap tolerance</span> is how close the boundary has to be.

Turn <span class="guilabel">Follow cuts</span> off to keep the model's own timing.

## Requirements and limits

* Runs on **CUDA or CPU**.
* **Audio limit**: up to 512 MiB for both the uploaded audio buffer and the
  decoded mono audio.
* If no speech is found, the project stays unchanged.

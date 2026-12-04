# Voice Conversion

The <span class="guilabel">Voice Change</span> modifier replaces recorded speech with an
installed Pneuma voice.

## Install voice models

Put `.safetensors` or `.pth` models in `.docker/pneuma/models` next to
`compose.yaml`.

## Change a voice

1. Select an audio clip that contains speech.
1. Add the <span class="guilabel">Voice Change</span> modifier.
1. Choose a model from the server.
1. Preview the clip and adjust pitch, speed, or the F0 method if you need to.

## Requirements and limits

* Runs on **CUDA or CPU**.
* **Audio limit**: up to **64 MiB** per uploaded clip and **512 MiB** decoded
  audio. Converted audio is returned as WAV.

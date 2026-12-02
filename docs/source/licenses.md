# Licenses

Shrimply is licensed under the GNU General Public License, version 3 or later.
The compute server is licensed separately under the GNU Affero General Public
License, version 3 or later.

The stabilization vision primitives are translated from OpenCV 4.13.0 into
Rust and Slang. Their Apache-2.0 license and original legacy notices are
retained in the [vision license](https://github.com/soirihiroka/shrimply/blob/main/vendor/vision/LICENSE)
and included with application packages. The [source map](https://github.com/soirihiroka/shrimply/blob/main/vendor/vision/README.md)
identifies the translated upstream routines.

## Non-free and separately licensed components

Shrimply and the compute server are free software, but some features depend on
components that are not free software or have additional use restrictions.
Those terms apply to the individual components and are not replaced by
Shrimply's GPL or AGPL licenses.

GPU features use NVIDIA's [CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk), and [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) interfaces. Review NVIDIA's
terms before building or using those features. The NVIDIA Image Scaling code
included by Shrimply is separately available under the MIT License and is
listed in the repository's third-party notices.

The compute server can also download model weights governed by separate terms,
including MiniMax H3 and IndexTTS below. Additional model notices are listed in
the [server third-party notices](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

<a id="minimax-h3-license"></a>

## MiniMax H3

The MiniMax H3 model weights are under the **MiniMax H3 Community License
Agreement**. Use is limited to its Applicable Territory, which excludes the
European Union, the United Kingdom, South Korea, and the United States. The
agreement has further limits on use, distribution, and commercial use. Read it
before downloading the model.

See the [upstream MiniMax H3 license](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE).

<a id="indextts-license"></a>

## IndexTTS

IndexTTS 2 and 2.5 are under the **bilibili Model Use License Agreement**.
Read it before downloading the models. Shrimply keeps a copy with its IndexTTS
runtime and lists the models in the server's third-party notices.

See the [upstream IndexTTS license](https://github.com/index-tts/index-tts/blob/main/LICENSE), Shrimply's
[included copy](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE),
and the [server third-party notices](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

See the repository's [main license](https://github.com/soirihiroka/shrimply/blob/main/LICENSE), [server license](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE), and
[third-party notices](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md) for the
complete terms.

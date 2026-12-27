# syntax=docker/dockerfile:1
ARG CUDA_VERSION=12.6

FROM nvidia/cuda:12.6.3-devel-ubuntu24.04 AS toolkit-12.6
FROM nvidia/cuda:13.0.2-devel-ubuntu24.04 AS toolkit-13.0
FROM toolkit-${CUDA_VERSION} AS toolkit

FROM toolkit-13.0 AS pycolmap-cuda13
COPY --from=ghcr.io/astral-sh/uv:0.13.5 /uv /usr/local/bin/uv
ENV DEBIAN_FRONTEND=noninteractive UV_PYTHON=3.14 UV_LINK_MODE=copy
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates cmake git ninja-build patchelf \
    libboost-program-options-dev libboost-graph-dev libboost-system-dev \
    libeigen3-dev libopenimageio-dev openimageio-tools libmetis-dev libgoogle-glog-dev \
    libgtest-dev libgmock-dev libsqlite3-dev libglew-dev libceres-dev libcurl4-openssl-dev \
    libssl-dev libopenblas-openmp-dev \
    && mkdir -p /usr/include/opencv4 \
    && rm -rf /var/lib/apt/lists/*
# This stage depends only on the pinned source and build configuration, so app
# changes reuse the completed wheel through CI's mode=max BuildKit cache.
RUN git clone https://github.com/colmap/colmap.git /colmap \
    && git -C /colmap checkout bd1fcf654d2dd8fefa1466999c190a246f83f4b9
ARG BUILD_JOBS=2
# Ubuntu 24.04's CMake predates CUDA 13 and all-major still includes removed GPUs.
RUN cmake -S /colmap -B /colmap/build -GNinja \
    -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/opt/colmap \
    -DCUDA_ENABLED=ON -DCMAKE_CUDA_ARCHITECTURES="75-real;80-real;90-real;100-real;110-real;120" \
    -DGUI_ENABLED=OFF -DONNX_ENABLED=OFF -DCGAL_ENABLED=OFF \
    -DLSD_ENABLED=OFF -DTESTS_ENABLED=OFF -DCOLMAP_HASH_MAP_BACKEND=STD \
    -DBLA_VENDOR=OpenBLAS \
    && cmake --build /colmap/build --target install --parallel "${BUILD_JOBS}"
ENV CMAKE_PREFIX_PATH=/opt/colmap LD_LIBRARY_PATH=/opt/colmap/lib:/usr/local/cuda/lib64 \
    CMAKE_BUILD_PARALLEL_LEVEL=${BUILD_JOBS}
RUN --mount=type=cache,target=/root/.cache/uv \
    cd /colmap && uv build --wheel --out-dir /tmp/wheels
# Ubuntu's patchelf corrupts OpenBLAS segment mappings during wheel repair.
ADD --checksum=sha256:2abdc34fbe949c995a1baa4ec310896a085588a45a99cd0d726851bdfac2a4bb \
    https://github.com/NixOS/patchelf/releases/download/0.19.2/patchelf-0.19.2-x86_64.tar.gz /tmp/patchelf.tar.gz
RUN tar -xzf /tmp/patchelf.tar.gz -C /usr/local ./bin/patchelf
RUN --mount=type=cache,target=/root/.cache/uv \
    uv tool run --from auditwheel==6.8.2 auditwheel repair --plat manylinux_2_39_x86_64 \
       --exclude libcuda.so.1 --exclude libGLX.so.0 --exclude libOpenGL.so.0 \
       --exclude libGLdispatch.so.0 --wheel-dir /wheels /tmp/wheels/*.whl

FROM registry.access.redhat.com/ubi10/ubi-minimal:10.2 AS base
COPY --from=ghcr.io/astral-sh/uv:0.13.5 /uv /usr/local/bin/uv
ENV UV_PYTHON=3.14 UV_PYTHON_INSTALL_DIR=/opt/python UV_LINK_MODE=copy
# Native Git dependencies need a compiler; PyCOLMAP also links X11 libraries.
RUN microdnf install -y --setopt=install_weak_deps=0 gcc-c++ git-core libSM libX11 libXext \
    && microdnf clean all
RUN uv python install 3.14
WORKDIR /app
COPY pyproject.toml uv.lock .python-version ./

FROM base AS cuda-12.6
RUN --mount=type=cache,target=/root/.cache/uv uv sync --locked --no-dev

FROM base AS cuda-13.0
RUN microdnf install -y --setopt=install_weak_deps=0 libglvnd-glx libglvnd-opengl libXrender \
    && microdnf clean all
COPY --from=pycolmap-cuda13 /wheels /opt/wheels
COPY docker/cuda13.py /opt/cuda13.py
RUN uv run --no-project python /opt/cuda13.py
RUN --mount=type=cache,target=/root/.cache/uv \
    uv lock && uv sync --locked --no-dev

FROM rust:1-trixie AS native
ARG CUDA_VERSION
RUN apt-get update && apt-get install -y --no-install-recommends libfst-dev \
    && rm -rf /var/lib/apt/lists/*
COPY --from=toolkit /usr/local/cuda/targets/x86_64-linux/include /opt/cuda/include
COPY --from=toolkit /usr/local/cuda/targets/x86_64-linux/lib/libnvrtc*.so* /opt/cuda/lib/
ENV CUDA_HOME=/opt/cuda LD_LIBRARY_PATH=/opt/cuda/lib PYO3_NO_PYTHON=1
WORKDIR /repo
COPY --from=shrimply /Cargo.toml .
COPY --from=shrimply /core/crates/panko/src/adw.toml core/crates/panko/src/
COPY --from=shrimply /editor/crates/gpu/slang/slang-build editor/crates/gpu/slang/slang-build
WORKDIR /repo/compute-server
COPY Makefile ./
COPY native ./native
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    mkdir src /fst && make native native-test CUDA_VERSION="${CUDA_VERSION}" \
    && cp -L "$(ldd src/_shrimply_inference.so | awk '/libfst\.so/{print $3}')" /fst/

FROM cuda-${CUDA_VERSION} AS runtime
ENV NVIDIA_DRIVER_CAPABILITIES=compute,utility,video MALLOC_ARENA_MAX=2 TOKENIZERS_PARALLELISM=false
ARG SHRIMPLY_SERVER_GIT_HASH=""
ENV SHRIMPLY_SERVER_GIT_HASH=${SHRIMPLY_SERVER_GIT_HASH}
ENV LD_LIBRARY_PATH=/app/.venv/lib/python3.14/site-packages/nvidia/cublas/lib:/app/.venv/lib/python3.14/site-packages/nvidia/cu13/lib:/usr/local/nvidia/lib:/usr/local/nvidia/lib64
COPY --from=native /fst/ /usr/lib64/
COPY --from=native /repo/compute-server/src/_shrimply_inference.so ./src/
RUN /app/.venv/bin/python -c "from src import _shrimply_inference"
COPY src ./src
COPY scripts ./scripts
RUN /app/.venv/bin/python scripts/face_models.py
CMD ["/app/.venv/bin/python", "src/main.py"]

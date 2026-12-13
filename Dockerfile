FROM fedora:44 AS builder
WORKDIR /src

RUN dnf install -y curl git make patchelf rustup && dnf clean all

RUN rustup-init -y --default-toolchain none --profile minimal
ENV PATH="/root/.cargo/bin:${PATH}"

# ffmepg from RPMFusion
RUN dnf install -y \
        "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm" \
        "https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$(rpm -E %fedora).noarch.rpm" \
    && dnf clean all

COPY Makefile ./
RUN make deps-fedora DNF="dnf -y"

# Add CUDA from Nvidia source
RUN . /etc/os-release && \
    curl -fsSL -o /etc/yum.repos.d/cuda-fedora.repo \
        "https://developer.download.nvidia.com/compute/cuda/repos/fedora${VERSION_ID}/x86_64/cuda-fedora${VERSION_ID}.repo" && \
    dnf install -y cuda-toolkit && \
    dnf clean all

COPY . .


RUN rustup toolchain install --no-self-update

ENV CUDA_HOME=/usr/local/cuda
ENV CUDA_TOOLKIT_PATH=/usr/local/cuda

# We have to do this to compile since Docker doesnt have a nvidia driver. 
RUN ln -sf libcuda.so /usr/local/cuda/lib64/stubs/libcuda.so.1
ENV LD_LIBRARY_PATH=/usr/local/cuda/lib64/stubs:${LD_LIBRARY_PATH}
ENV LIBRARY_PATH=/usr/local/cuda/lib64/stubs:${LIBRARY_PATH}

RUN make install DESTDIR=/stage PREFIX=/usr

# --- Bundle the runtime libraries
RUN mkdir -p /stage/usr/lib/shrimply && \
    ldd /stage/usr/bin/shrimply | awk '{print $3}' | grep '^/' | sort -u \
      | grep -Ev '/(ld-linux[^/]*|libc|libm|libdl|libpthread|librt|libresolv)\.so' \
      | grep -Ev '/lib(GL|EGL|GLX|GLdispatch|drm|gbm)\.so' \
      | grep -Ev '/libcuda\.so|/libnvidia-' \
      | xargs -r -I{} cp -Ln --remove-destination {} /stage/usr/lib/shrimply/

# Fixes issue shrimply.bin: error while loading shared libraries: libxml2.so.2: cannot open shared object file: No such file or directory
# Adds the dependencies of dependencies to the ORIGIN
RUN for lib in /stage/usr/lib/shrimply/*.so*; do \
        patchelf --set-rpath '$ORIGIN' "$lib"; \
    done

# Fixes issue: flexiblas Failed to load the BLAS fallback library. Abort!.
# NOTE: Claude helped troubleshooting this one
# This is related to FlexiBLAS linking to any real BLAS Implementation
RUN mkdir -p /stage/usr/lib/shrimply/flexiblas && \
    cp -aL /usr/lib64/flexiblas/. /stage/usr/lib/shrimply/flexiblas/ && \
    cp -a /etc/flexiblasrc /stage/usr/lib/shrimply/flexiblasrc && \
    ldd /stage/usr/lib/shrimply/flexiblas/*.so* | awk '{print $3}' | grep '^/' | sort -u \
      | grep -Ev '/(ld-linux[^/]*|libc|libm|libdl|libpthread|librt|libresolv)\.so' \
      | grep -Ev '/lib(GL|EGL|GLX|GLdispatch|drm|gbm)\.so' \
      | grep -Ev '/libcuda\.so|/libnvidia-' \
      | xargs -r -I{} cp -Ln --remove-destination {} /stage/usr/lib/shrimply/ && \
    for lib in /stage/usr/lib/shrimply/*.so*; do \
        patchelf --set-rpath '$ORIGIN' "$lib"; \
    done && \
    for lib in /stage/usr/lib/shrimply/flexiblas/*.so*; do \
        patchelf --set-rpath '$ORIGIN:$ORIGIN/..' "$lib"; \
    done

# Wrap the executable with its installed runtime paths
RUN patchelf --set-rpath '$ORIGIN/../lib/shrimply' /stage/usr/bin/shrimply && \
    mv /stage/usr/bin/shrimply /stage/usr/bin/shrimply.bin && \
    printf '#!/bin/sh\nhere="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"\nprefix="$(CDPATH= cd -- "$here/.." && pwd)"\nexport XDG_DATA_DIRS="$prefix/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"\nexport FLEXIBLASRC="$prefix/lib/shrimply/flexiblasrc"\nexport FLEXIBLAS_LIBRARY_PATH="$prefix/lib/shrimply/flexiblas"\nexec "$here/shrimply.bin" "$@"\n' > /stage/usr/bin/shrimply && \
    chmod 0755 /stage/usr/bin/shrimply

FROM scratch AS export
COPY --from=builder /stage /

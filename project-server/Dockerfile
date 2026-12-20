FROM alpine:edge AS base

FROM base AS builder
WORKDIR /src

RUN apk add --no-cache build-base ca-certificates clang-dev cmake curl \
    ffmpeg-dev linux-headers nasm pkgconf python3

ENV PATH="/root/.cargo/bin:${PATH}"
COPY rust-toolchain.toml ./
RUN curl -fsSL https://sh.rustup.rs -o /tmp/rustup.sh \
    && sh /tmp/rustup.sh -y --default-toolchain none --profile minimal \
    && rustup toolchain install --no-self-update \
    && rm /tmp/rustup.sh

COPY Cargo.toml Makefile ./
COPY core core
COPY project-server project-server
COPY vendor vendor
RUN --mount=type=cache,target=/root/.cargo/registry --mount=type=cache,target=/src/target,sharing=locked <<'SH'
set -eu
export SHRIMPLY_FFMPEG_PREFIX=/usr RUSTFLAGS="-C target-feature=-crt-static"
make project-server-release
make project-server-check ARGS=--release
make project-server-smoke ARGS="--release --no-run --message-format=json" > /tmp/smoke-build.jsonl
python3 - <<'PY'
import json
import shutil

with open("/tmp/smoke-build.jsonl") as log:
    for line in log:
        if line.startswith("{"):
            entry = json.loads(line)
            if entry.get("reason") == "compiler-artifact" and entry["target"]["name"] == "grpc_smoke":
                shutil.copy2(entry["executable"], "/tmp/grpc_smoke")
                break
    else:
        raise SystemExit("Missing project server smoke test executable")
PY
install -s target/release/shrimply-project-server /usr/local/bin/shrimply-project-server
SH

FROM base AS runtime
RUN apk add --no-cache ffmpeg-libs libgcc libstdc++ \
    && install -d -o 10001 -g 10001 /data
COPY --from=builder /usr/local/bin/shrimply-project-server /usr/local/bin/shrimply-project-server
USER 10001:10001
WORKDIR /data
EXPOSE 27486
RUN --mount=type=bind,from=builder,source=/tmp/grpc_smoke,target=/tmp/grpc_smoke <<'SH'
set -eu
export SHRIMPLY_PROJECT_SERVER_NAME=project-server-smoke
export SHRIMPLY_PROJECT_SERVER_USERNAME=editor SHRIMPLY_PROJECT_SERVER_PASSWORD=smoke
export SHRIMPLY_SMOKE_ENDPOINT=http://127.0.0.1:27486
directory="$(mktemp -d)"
shrimply-project-server 127.0.0.1:27486 "$directory/projects.sqlite" &
server=$!
trap 'kill "$server"; wait "$server" || true; rm -rf "$directory"' EXIT
for attempt in 1 2 3 4 5; do
    if wget -qO /dev/null "$SHRIMPLY_SMOKE_ENDPOINT/v1"; then break; fi
    sleep 1
done
/tmp/grpc_smoke --ignored --test-threads=1 --nocapture
SH
ARG SHRIMPLY_BUILD_GIT_HASH
ENV SHRIMPLY_BUILD_GIT_HASH=$SHRIMPLY_BUILD_GIT_HASH
ENTRYPOINT ["/usr/local/bin/shrimply-project-server"]
CMD ["/data/projects.sqlite"]

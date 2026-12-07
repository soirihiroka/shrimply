#!/usr/bin/env bash
set -euo pipefail
umask 077
export -n SDK_CACHE_KEY RED_SDK_URL BRAW_SDK_URL RED_CODEC_EULA BRAW_CODEC_EULA

if [[ $# != 1 || ( -z "${RED_EULA:-}" && -z "${BRAW_EULA:-}" ) ]]; then
    echo "Usage: set RED_EULA and/or BRAW_EULA, then run $0 OUTPUT_DIRECTORY" >&2
    exit 2
fi

source=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
install -d -m700 "$1"
output=$(cd -- "$1" && pwd)
cache="${XDG_CACHE_HOME:-$HOME/.cache}/shrimply/vendor-sdk"
install -d -m700 "$cache"
scratch=$(mktemp -d "$cache/build.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
build=(flatpak run --arch=x86_64 --unshare=network --command=make
    --filesystem="$scratch" --filesystem="$source:ro")
sdk=(org.gnome.Sdk//51 -C "$source")
python=${PYTHON:-python3}

verify_sdk() {
    "$python" - "$@" <<'PY'
import hashlib
import sys

path, expected = sys.argv[1:]
with open(path, "rb") as archive:
    if hashlib.file_digest(archive, "sha256").hexdigest() != expected:
        sys.exit("The SDK archive did not match the pinned checksum")
PY
}

fetch_sdk() {
    local url=$1 sha256=$2 archive=$3
    [[ "$sha256" =~ ^[[:xdigit:]]{64}$ ]]
    local encrypted=
    if [[ -n "${SDK_ENCRYPTED_CACHE_DIR:-}" ]]; then
        : "${SDK_CACHE_KEY:?Missing SDK cache key}"
        install -d -m700 "$SDK_ENCRYPTED_CACHE_DIR" "$scratch/gnupg"
        encrypted="$SDK_ENCRYPTED_CACHE_DIR/$sha256.gpg"
        if [[ ! -f "$archive" && -f "$encrypted" ]]; then
            if gpg --homedir "$scratch/gnupg" --batch --yes --pinentry-mode loopback \
                --no-symkey-cache --passphrase-fd 0 --output "$scratch/decrypted" \
                --decrypt "$encrypted" <<< "$SDK_CACHE_KEY" &&
                verify_sdk "$scratch/decrypted" "$sha256"; then
                mv -- "$scratch/decrypted" "$archive"
                echo "Restored verified SDK archive from encrypted cache"
            else
                unlink "$encrypted"
            fi
        fi
    fi
    if [[ ! -f "$archive" ]]; then
        echo "Downloading SDK archive"
        curl --fail --show-error --silent --location --retry 3 --proto '=https' --proto-redir '=https' \
            "$url" --output "$scratch/download"
        verify_sdk "$scratch/download" "$sha256"
        mv -- "$scratch/download" "$archive"
    fi
    verify_sdk "$archive" "$sha256"
    if [[ -n "$encrypted" && ! -f "$encrypted" ]]; then
        gpg --homedir "$scratch/gnupg" --batch --yes --pinentry-mode loopback \
            --no-symkey-cache --passphrase-fd 0 --cipher-algo AES256 --compress-algo none \
            --output "$scratch/encrypted" --symmetric "$archive" <<< "$SDK_CACHE_KEY"
        install -m600 "$scratch/encrypted" "$encrypted"
    fi
}

package() {
    "$python" - "$1" "$2" "$3" "$output" <<'PY'
import hashlib
import json
from pathlib import Path
import shutil
import sys
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

codec, stage, eula, output = sys.argv[1:]
stage, eula, output = Path(stage), Path(eula), Path(output)
agreement = eula.read_text(encoding="utf-8")
if not agreement.strip() or len(agreement.encode()) > 60 * 1024:
    raise ValueError("The end-user agreement must be a nonempty text file under 60 KiB")
archive = stage.parent / f"{codec}.zip"
with ZipFile(archive, "w", compression=ZIP_DEFLATED) as bundle:
    bundle.writestr(ZipInfo("END-USER-LICENSE.txt"), agreement.encode(), compress_type=ZIP_DEFLATED)
    for path in sorted(stage.rglob("*")):
        if path.is_file():
            name = path.relative_to(stage).as_posix()
            bundle.writestr(ZipInfo(name), path.read_bytes(), compress_type=ZIP_DEFLATED)
with archive.open("rb") as data:
    sha256 = hashlib.file_digest(data, "sha256").hexdigest()
size = archive.stat().st_size
if size > 128 * 1024 * 1024:
    raise ValueError("Codec archive exceeds the client download limit")
metadata = (json.dumps({"agreement": agreement, "sha256": sha256, "size": size}, ensure_ascii=False) + "\n").encode()
if len(metadata) > 64 * 1024:
    raise ValueError("Codec metadata exceeds the client download limit")
shutil.copyfile(archive, output / f"{codec}-{sha256}.zip")
(output / f"{codec}.json").write_bytes(metadata)
PY
}

if [[ -n "${RED_EULA:-}" ]]; then
    red_archive="$cache/R3DSDKv9_2_1.zip"
    fetch_sdk "${RED_SDK_URL:-https://downloads.reddigitalcinema.com/software/sdk/R3D/9.2/R3DSDKv9_2_1.zip}" \
        4da91e3394718afbeec701ccc547bc03644e4a2a1c8d7819a7664c8338cbc3df "$red_archive"
    unzip -q "$red_archive" -d "$scratch/red-sdk"
    red_sdk="$scratch/red-sdk/R3DSDKv9_2_1"
    stage="$scratch/r3d"
    adapter_build="$scratch/red-adapter"
    install -d "$stage/RED"
    if [[ "${OS:-}" == Windows_NT ]]; then
        package_name=r3d-windows-x86_64
        platform=win
        adapter=shrimply-red.dll
        libraries=(REDR3D-x64.dll REDDecoder-x64.dll REDCuda-x64.dll REDOpenCL-x64.dll)
        make -C "$source" red-adapter "BUILD=$adapter_build" "RED_SDK=$red_sdk"
    elif [[ $(uname -s) == Darwin ]]; then
        test "$(uname -m)" = arm64
        package_name=r3d-macos-arm64
        platform=mac
        adapter=libshrimply-red.dylib
        libraries=(REDR3D.dylib REDDecoder.dylib REDMetal.dylib REDOpenCL.dylib)
        MACOSX_DEPLOYMENT_TARGET=15.0 make -C "$source" red-adapter "BUILD=$adapter_build" "RED_SDK=$red_sdk"
    else
        package_name=r3d
        platform=linux
        adapter=libshrimply-red.so
        libraries=(REDR3D-x64.so REDDecoder-x64.so REDCuda-x64.so REDOpenCL-x64.so)
        "${build[@]}" "${sdk[@]}" red-adapter "BUILD=$adapter_build" "RED_SDK=$red_sdk"
        if [[ -n "${RED_CUDA_ADAPTER:-}" ]]; then
            install -m755 "$RED_CUDA_ADAPTER" "$stage/libshrimply-red-cuda.so"
        elif [[ -n "${NVCC:-}" ]]; then
            make -C "$source" red-cuda-adapter "BUILD=$stage" "RED_SDK=$red_sdk"
        fi
    fi
    install -m755 "$adapter_build/$adapter" "$stage/$adapter"
    for library in "${libraries[@]}"; do
        install -m755 "$red_sdk/Redistributable/$platform/$library" "$stage/RED/$library"
    done
    install -m644 "$source/LICENSE" "$stage/LICENSE"
    package "$package_name" "$stage" "$RED_EULA"
fi

if [[ -n "${BRAW_EULA:-}" ]]; then
    braw_sdk="$scratch/braw-sdk"
    if [[ -n "${BRAW_SDK_URL:-}" ]]; then
        braw_archive="$cache/braw-${BRAW_SDK_SHA256:?}"
        fetch_sdk "$BRAW_SDK_URL" "$BRAW_SDK_SHA256" "$braw_archive"
        mkdir "$braw_sdk"
        if unzip -Z -1 "$braw_archive" >/dev/null 2>&1; then
            unzip -q "$braw_archive" -d "$braw_sdk"
        else
            tar -xf "$braw_archive" -C "$braw_sdk"
        fi
    fi
    headers=$(cd "$braw_sdk" 2>/dev/null && realpath -e "${BRAW_HEADERS:?}" || realpath -e "${BRAW_HEADERS:?}")
    runtime=$(cd "$braw_sdk" 2>/dev/null && realpath -e "${BRAW_REDISTRIBUTABLES:?}" || realpath -e "${BRAW_REDISTRIBUTABLES:?}")
    stage="$scratch/braw"
    # The headers are inside the SDK cache when downloaded, or in a local SDK directory.
    "${build[@]}" --filesystem="$headers:ro" "${sdk[@]}" \
        braw-adapter "BUILD=$stage" "BRAW_HEADERS=$headers"
    make -C "$source" install-braw-runtime "BRAW_DEST=$stage" \
        "BRAW_REDISTRIBUTABLES=$runtime"
    install -m644 "$source/LICENSE" "$stage/LICENSE"
    package braw "$stage" "$BRAW_EULA"
fi

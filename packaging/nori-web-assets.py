"""Stage fonts, licenses and optional audio model data for the web editor."""

from hashlib import sha256
from http.client import HTTPException
from pathlib import Path
from sys import argv
from time import sleep
from urllib.error import HTTPError
from urllib.request import Request, urlopen

FONT_MIRRORS = (
    "https://cdn.jsdelivr.net/gh/google/fonts@main/ofl/{remote}",
    "https://raw.githubusercontent.com/google/fonts/main/ofl/{remote}",
)


def fetch_verified(name: str, remote: str, digest: str) -> bytes:
    last_error: Exception | None = None
    attempts = 4
    for attempt in range(attempts):
        retry_after_delay = 0
        for template in FONT_MIRRORS:
            url = template.format(remote=remote)
            req = Request(url, headers={"User-Agent": "shrimply-web-assets"})
            try:
                with urlopen(req, timeout=60) as response:
                    data = response.read()
                if sha256(data).hexdigest() != digest:
                    raise ValueError(
                        f"Unexpected font resource checksum for {name} from {url}"
                    )
                return data
            except HTTPError as err:
                last_error = err
                if err.code in (408, 429) or err.code >= 500:
                    header = err.headers.get("Retry-After") if err.headers else None
                    if header and header.isdigit():
                        retry_after_delay = max(retry_after_delay, min(int(header), 15))
            except (OSError, HTTPException, ValueError) as err:
                last_error = err
        if attempt + 1 < attempts:
            sleep(max(retry_after_delay, min(2**attempt, 10)))
    raise RuntimeError(f"Failed to download {name}: {last_error}") from last_error


for name, remote, digest in (
    ("web-font.ttf", "notosans/NotoSans%5Bwdth,wght%5D.ttf", "bfb7bb691513f12e734dc346c03a03f784912432d7e3fa8e56efcf906fe86b3d"),
    ("notosansjp.ttf", "notosansjp/NotoSansJP%5Bwght%5D.ttf", "c2f3b4d463500a2ddcd3849cded1fceeb9fd6d1c32e6cbecd568453ba50fc68f"),
    ("notosansjp-OFL.txt", "notosansjp/OFL.txt", "1c05c68c34f9708415aada51f17e1b0092d2cea709bf4a94cd38114f9e73d7d9"),
    ("OFL.txt", "notosans/OFL.txt", "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a"),
    ("jetbrainsmono.ttf", "jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf", "48715a42ec242c21e9f02692891e147d022299a52e48d5e413e1a942193ffeda"),
    ("jetbrainsmono-OFL.txt", "jetbrainsmono/OFL.txt", "b2fe5e8987594e9ffd1d2ca52a2f5d73eb8335243893c5d6254b5ad69269591d"),
    ("urbanist-OFL.txt", "urbanist/OFL.txt", "ee1221b1c2d08920e5f9ca764eb228dafa5c8090df9cf665373c2287b9cb8f49"),
    ("urbanist.ttf", "urbanist/Urbanist%5Bwght%5D.ttf", "748362d51eb276840e9f0023cd2d98299bf709a95fb3a5ae4ffcb624c638ebb9"),
):
    path = Path(argv[1]) / name
    if path.exists() and sha256(path.read_bytes()).hexdigest() == digest:
        continue
    path.write_bytes(fetch_verified(name, remote, digest))

# Serve model weights separately so ordinary projects do not download them.
# Two halves of the current 35 MiB model fit the 25 MiB per-file Pages limit.
(Path(argv[1]) / "DeepFilterNet-LICENSE").write_bytes(Path("vendor/deepfilternet/LICENSE-MIT").read_bytes())
model = Path("vendor/deepfilternet/models/DeepFilterNet3_ll_onnx.tar.gz").read_bytes()
digest = sha256(model).hexdigest()
middle = len(model) // 2
for index, part in enumerate((model[:middle], model[middle:])):
    (Path(argv[1]) / f"denoise-{digest}.{index}").write_bytes(part)
(Path(argv[1]) / "denoise.sha256").write_text(digest)

"""Cache a verified local copy of Noto Sans and its license in the static site."""

from hashlib import sha256
from pathlib import Path
from sys import argv
from urllib.request import urlopen

for name, remote, digest in (
    ("web-font.ttf", "NotoSans%5Bwdth,wght%5D.ttf", "bfb7bb691513f12e734dc346c03a03f784912432d7e3fa8e56efcf906fe86b3d"),
    ("OFL.txt", "OFL.txt", "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a"),
):
    path = Path(argv[1]) / name
    if path.exists() and sha256(path.read_bytes()).hexdigest() == digest:
        continue
    with urlopen(f"https://raw.githubusercontent.com/google/fonts/main/ofl/notosans/{remote}", timeout=60) as response:
        data = response.read()
    if sha256(data).hexdigest() != digest:
        raise ValueError(f"Unexpected Noto Sans checksum for {name}")
    path.write_bytes(data)

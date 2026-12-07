"""Build the installer catalog and its content-addressed codec archive."""

import hashlib
import json
from pathlib import Path
import shutil
import stat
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
            entry = ZipInfo(name)
            entry.create_system = 3
            permissions = 0o755 if path.stat().st_mode & stat.S_IXUSR else 0o644
            entry.external_attr = (stat.S_IFREG | permissions) << 16
            bundle.writestr(entry, path.read_bytes(), compress_type=ZIP_DEFLATED)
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

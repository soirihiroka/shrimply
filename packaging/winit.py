"""Build Nori's patched source tree without modifying the pinned submodule."""
import hashlib
import shutil
import subprocess
import tempfile
from pathlib import Path

source = Path("external/winit")
patch = source.with_suffix(".patch")
if not (source / "Cargo.toml").exists():
    subprocess.run(["git", "submodule", "update", "--init", str(source)], check=True)
if (source / ".git").exists():
    revision = subprocess.check_output(["git", "-C", source, "rev-parse", "HEAD"])
else:
    revision = (source / "Cargo.toml").read_bytes()
version = hashlib.sha256(revision + patch.read_bytes()).hexdigest()
destination = Path("target/winit")
stamp = destination / ".patched"
if not stamp.exists() or stamp.read_text() != version:
    destination.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as tmp:
        tree = Path(tmp) / "winit"
        shutil.copytree(source, tree, ignore=shutil.ignore_patterns(".git", "target"))
        if shutil.which("git"):
            subprocess.run(["git", "apply", "--directory", tree.relative_to(Path.cwd()).as_posix(), str(patch)], check=True)
        else:
            subprocess.run(["patch", "-p1", "-d", str(tree)], input=patch.read_bytes(), check=True)
        (tree / stamp.name).write_text(version)
        if destination.exists():
            shutil.rmtree(destination)
        tree.rename(destination)

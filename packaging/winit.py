"""Build patched submodule source trees under target/ without modifying pinned submodules."""
import hashlib
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]


def prepare(name: str) -> None:
    source = REPO / "external" / name
    patch = source.with_suffix(".patch")
    if not (source / "Cargo.toml").exists():
        subprocess.run(["git", "-C", str(REPO), "submodule", "update", "--init", f"external/{name}"], check=True)
    if (source / ".git").exists():
        revision = subprocess.check_output(["git", "-C", str(source), "rev-parse", "HEAD"])
    else:
        revision = (source / "Cargo.toml").read_bytes()
    version = hashlib.sha256(revision + patch.read_bytes()).hexdigest()
    destination = REPO / "target" / name
    stamp = destination / ".patched"
    if not stamp.exists() or stamp.read_text() != version:
        destination.parent.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=destination.parent) as tmp:
            tree = Path(tmp) / name
            shutil.copytree(source, tree, ignore=shutil.ignore_patterns(".git", "target"))
            if shutil.which("git"):
                subprocess.run(
                    ["git", "-C", str(REPO), "apply", "--directory", tree.relative_to(REPO).as_posix(), str(patch)],
                    check=True,
                )
            else:
                subprocess.run(["patch", "-p1", "-d", str(tree)], input=patch.read_bytes(), check=True)
            (tree / stamp.name).write_text(version)
            if destination.exists():
                shutil.rmtree(destination)
            tree.rename(destination)


for name in sys.argv[1:] or ["winit"]:
    prepare(name)

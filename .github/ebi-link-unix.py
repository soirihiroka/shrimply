import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory

installer = Path("crates/application/preferences-core/src/cli-unix.sh").resolve()
source = installer.with_name("cli.rs").read_text()
literal = re.search(r'fn flatpak_launcher.*?format!\(\s*("(?:\\.|[^"\\])*")', source, re.S)[1]
flatpak = json.loads(literal).format("'--user'", "'dev.shrimply.Shrimply/x86_64/master'")

with TemporaryDirectory() as directory:
    root = Path(directory).resolve()
    commands = root / "command stubs"
    commands.mkdir()
    for name in ("shrimply", "flatpak"):
        command = commands / name
        command.write_text('#!/bin/sh\nprintf "%s\\n" "${0##*/}" "$@"\n')
        command.chmod(0o755)
    def home(name):
        path = root / name
        path.mkdir()
        return path
    def env(path):
        return os.environ | {"HOME": str(path), "ZDOTDIR": str(path),
            "XDG_CONFIG_HOME": str(path / "config"), "PATH": f"{commands}:/usr/bin:/bin"}
    def install(path, wrapper, target="", action="install"):
        return subprocess.run(["/bin/sh", "-c", installer.read_text(), "shrimply-cli", action, wrapper, str(target)],
            cwd=root, env=env(path), text=True, capture_output=True)
    def launch(path, name, *args, data=None):
        return subprocess.run([path / ".local/bin" / name, *args], cwd=root, env=env(path),
            input=data, text=True, capture_output=True, timeout=15)

    native = home("native install")
    executable = commands / "shrimply"
    local_bin = native / ".local/bin"
    for _ in range(2):
        result = install(native, "", executable)
        assert result.returncode == 0 and result.stdout.strip() == str(local_bin / "shrimply"), result
        assert (local_bin / "ebi").readlink() == Path("shrimply")
        assert (local_bin / "shrimply").readlink() == executable
    assert launch(native, "shrimply", "one two").stdout.splitlines() == ["shrimply", "one two"]
    assert launch(native, "ebi", "run", "one two").stdout.splitlines() == ["ebi", "run", "one two"]
    assert install(native, "", action="status").stdout.strip() == str(local_bin / "shrimply")
    assert (native / ".profile").read_text().count("Shrimply CLI PATH") == 1

    standalone = home("already installed")
    already = standalone / ".local/bin/shrimply"
    already.parent.mkdir(parents=True)
    already.write_bytes(executable.read_bytes())
    already.chmod(0o755)
    result = install(standalone, "", already)
    assert result.returncode == 0 and not already.is_symlink(), result
    assert (already.parent / "ebi").samefile(already)

    wrapped = home("Flatpak installation")
    for name in ("shrimply", "ebi"):
        result = install(wrapped, flatpak)
        assert result.returncode == 0, result
        launch_result = launch(wrapped, name, "run", "source file.ebi")
        assert f"--command={name}" in launch_result.stdout.splitlines(), launch_result
        assert launch_result.stdout.splitlines()[-2:] == ["run", "source file.ebi"], launch_result
        assert f"--cwd={root}" in launch_result.stdout.splitlines(), launch_result

    conflict = home("existing Ebi")
    other = conflict / ".local/bin/ebi"
    other.parent.mkdir(parents=True)
    other.write_text("another command")
    result = install(conflict, "", executable)
    assert result.returncode != 0 and other.read_text() == "another command", result
    assert not (other.parent / "shrimply").exists()
    print("Native links, idempotent install, Flatpak command selection, and collision handling passed")

    if len(sys.argv) > 1:
        app = home("actual launcher")
        result = install(app, "", Path(sys.argv[1]))
        assert result.returncode == 0, result
        help_text = launch(app, "ebi")
        assert help_text.returncode == 0 and "Ebi development tools" in help_text.stdout, help_text
        result = launch(app, "ebi", "run", "-", data="let total = [10, 20, 30][1:]\ntotal[0] + total[1]\n")
        assert result.returncode == 0 and result.stdout.strip() == "50", result
        result = launch(app, "ebi", "repl", data="let value = 21\nvalue * 2\n")
        assert result.returncode == 0 and result.stdout.strip() == "42", result
        result = launch(app, "shrimply", "ebi", "run", "-", data="9 * 9\n")
        assert result.returncode == 0 and result.stdout.strip() == "81", result
        result = launch(app, "shrimply", "--help")
        assert result.returncode == 0 and "Usage: shrimply" in result.stdout, result
        print("Actual Shrimply executable dispatch through ebi and shrimply passed")

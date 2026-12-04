#!/usr/bin/env python3
"""Stage a Docker Compose project-server image and activate it on request."""

import argparse
import os
from pathlib import Path
import re
import signal
import socket
import socketserver
import struct
import subprocess
import sys
import threading
import time


def docker(*args, stdin=None, timeout=90):
    return subprocess.run(
        ["docker", *args], input=stdin, text=True, stdout=subprocess.PIPE,
        check=True, timeout=timeout,
    ).stdout.strip()


def terminate(_signal, _frame):
    raise SystemExit(0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compose-file", required=True, type=Path)
    parser.add_argument("--service", default="shrimply-project-server")
    parser.add_argument("--socket", required=True, type=Path)
    parser.add_argument("--server-uid", type=int, default=10001)
    parser.add_argument("--pull", action="store_true", help="stage newer registry builds")
    args = parser.parse_args()
    if not re.fullmatch(r"[\w.-]+", args.service, re.ASCII):
        parser.error("invalid Compose service name")

    compose = ("compose", "-f", str(args.compose_file.resolve()))
    image = docker(*compose, "config", "--images", args.service)
    if not image or len(image.splitlines()) != 1:
        parser.error("the project server service must declare one image")

    lock = threading.Lock()
    staged = None
    applying = False

    def refresh():
        nonlocal staged
        while True:
            try:
                if args.pull:
                    docker("pull", image, timeout=240)
                image_id = docker("image", "inspect", "--format", "{{.Id}}", image)
                if not re.fullmatch(r"sha256:[0-9a-f]{64}", image_id):
                    raise ValueError("invalid project server image ID")
                with lock:
                    current = staged
                if current is None or current[1] != image_id:
                    protocol, version, revision = docker(
                        "run", "--rm", "--network", "none", "--pull", "never",
                        image_id, "--build-info",
                    ).split("\t")
                    if not re.fullmatch(r"[0-9a-f]{40}", revision):
                        raise ValueError("project server image has no full build revision")
                    action = "upgrade" if args.pull else "restart"
                    with lock:
                        staged = ((action, protocol, version, revision), image_id)
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                print(f"Could not stage a project server build: {error}", file=sys.stderr)
            time.sleep(300 if args.pull else 15)

    def apply(image_id):
        nonlocal applying
        try:
            time.sleep(1)
            override = f"services:\n  {args.service}:\n    image: {image_id}\n"
            docker(*compose, "-f", "-", "up", "-d", "--no-deps", "--pull", "never",
                   args.service, stdin=override, timeout=40)
        except (OSError, subprocess.SubprocessError) as error:
            print(f"Could not restart the project server: {error}", file=sys.stderr)
        finally:
            with lock:
                applying = False

    class Handler(socketserver.StreamRequestHandler):
        def handle(self):
            nonlocal applying
            _, uid, _ = struct.unpack("3i", self.request.getsockopt(
                socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i"),
            ))
            if uid not in (os.getuid(), args.server_uid):
                return
            self.request.settimeout(2)
            request = self.rfile.readline(512).decode("ascii", errors="replace").rstrip("\n")
            reply = "unavailable"
            with lock:
                if staged is not None and not applying:
                    plan, image_id = staged
                    if request == "available":
                        reply = "\t".join(plan)
                    elif tuple(request.split("\t")) == ("apply", *plan):
                        applying = True
                        threading.Thread(target=apply, args=(image_id,), daemon=True).start()
                        reply = "accepted"
            self.wfile.write((reply + "\n").encode("ascii"))

    with socketserver.UnixStreamServer(str(args.socket), Handler) as server:
        try:
            signal.signal(signal.SIGTERM, terminate)
            args.socket.chmod(0o666)
            threading.Thread(target=refresh, daemon=True).start()
            server.serve_forever()
        finally:
            args.socket.unlink()


if __name__ == "__main__":
    main()

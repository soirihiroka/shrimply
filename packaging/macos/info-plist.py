"""Generate macOS bundle metadata from the Cargo workspace version."""

import argparse
import plistlib
import tomllib
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--build-number")
    parser.add_argument("--app-name")
    parser.add_argument("--bundle-id")
    args = parser.parse_args()

    template = Path(__file__).resolve().with_name("Info.plist")
    manifest = template.parents[2] / "Cargo.toml"
    with template.open("rb") as stream:
        info = plistlib.load(stream)
    with manifest.open("rb") as stream:
        info["CFBundleShortVersionString"] = tomllib.load(stream)["workspace"]["package"]["version"]
    if args.build_number is not None:
        info["CFBundleVersion"] = args.build_number
    if args.app_name is not None:
        info["CFBundleName"] = args.app_name
        info["CFBundleDisplayName"] = args.app_name
    if args.bundle_id is not None:
        info["CFBundleIdentifier"] = args.bundle_id
    with args.output.open("wb") as stream:
        plistlib.dump(info, stream)


if __name__ == "__main__":
    main()

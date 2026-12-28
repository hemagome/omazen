#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Review stylesheet and native window drift in the packaged Zen browser."""

import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "tests/fixtures/zen-css.json"
VARIABLE = re.compile(rb"--zen-[\w-]+")
SELECTOR = re.compile(rb"[.#]((?:zen[-A-Z]|urlbarView|zbs-)[\w-]+)")


def open_omni(path):
    # Mozilla's optimized ZIP puts its directory at byte 4 and the first
    # end-of-directory record before the payload. Keep file offsets intact.
    data = path.read_bytes()
    if data[4:8] != b"PK\x01\x02":
        return zipfile.ZipFile(io.BytesIO(data))
    end = data.index(b"PK\x05\x06", 8)
    size, offset = struct.unpack_from("<II", data, end + 12)
    if offset != 4 or size + offset != end:
        raise ValueError("unexpected optimized omni.ja directory")
    archive = zipfile.ZipFile(io.BytesIO(data[:end + 22]))
    archive.fp = io.BytesIO(data)
    return archive


def inventory(program):
    version = next(line.split("=", 1)[1] for line in
                   (program / "application.ini").read_text().splitlines()
                   if line.startswith("Version="))
    used = set()
    selectors = set()
    for sheet in (ROOT / "zen/Omazen").glob("*.css"):
        css = re.sub(rb"/\*.*?\*/", b"", sheet.read_bytes(), flags=re.S)
        used.update(VARIABLE.findall(css))
        selectors.update(SELECTOR.findall(css))
    # Keep legacy about:preferences rules for supported pre-native Settings builds.
    selectors = {key for key in selectors if not key.startswith(b"zenCKS")
                 and key != b"zenThemeMarketplaceAutoUpdate"}
    missing_selectors = selectors.copy()
    files = {}
    styles = []
    with open_omni(program / "browser/omni.ja") as archive:
        for name in archive.namelist():
            if not name.endswith((".css", ".xhtml", ".html", ".js", ".mjs")):
                continue
            data = archive.read(name)
            if missing_selectors:
                missing_selectors = {key for key in missing_selectors if key not in data}
            if name.endswith(".css"):
                styles.append(data)
            elif not (name.endswith(".xhtml") and "/zen-components/windows/" in name):
                continue
            files[name] = hashlib.sha256(data).hexdigest()
    if not any("/zen-styles/" in key for key in files):
        raise ValueError("missing Zen styles")
    upstream = set(VARIABLE.findall(b"\n".join(styles)))
    missing = sorted(key.decode() for key in (used - upstream) | missing_selectors)
    if missing:
        raise SystemExit("Review missing CSS names: " + ", ".join(missing))
    print(f"Zen {version}: {len(styles)} stylesheets, {len(used)} variables, "
          f"{len(selectors)} component names found")
    return {"version": version, "files": files}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("program", nargs="?", type=Path, default=Path("/opt/zen-browser-bin"))
    parser.add_argument("--write-baseline", action="store_true", help="record reviewed package")
    args = parser.parse_args()
    current = inventory(args.program)
    if args.write_baseline:
        BASELINE.write_text(json.dumps(current, indent=2, sort_keys=True) + "\n")
        return
    previous = json.loads(BASELINE.read_text())
    if current != previous:
        old, new = previous["files"], current["files"]
        for path in sorted(old.keys() | new.keys()):
            if old.get(path) != new.get(path):
                status = "added" if path not in old else "removed" if path not in new else "changed"
                print(status, path)
        raise SystemExit(f"Review changes from Zen {previous['version']} before updating the baseline")


if __name__ == "__main__":
    main()

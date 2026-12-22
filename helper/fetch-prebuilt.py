#!/usr/bin/env python3
"""The released helper of helper/prebuilt.json for one platform, checked, for the release build to bundle.

    python3 helper/fetch-prebuilt.py <platform> <output file>      (platform: linux-x86_64, macos-arm64, ...)

Fails when prebuilt.json is for another source than helper/viber_see.cpp (release a new helper-N first),
has no file for the platform, or the download has another sha256.
"""
import hashlib
import json
import pathlib
import sys
import urllib.request

target, out = sys.argv[1], pathlib.Path(sys.argv[2])
here = pathlib.Path(__file__).resolve().parent
prebuilt = json.loads((here / "prebuilt.json").read_text())
source = hashlib.sha256((here / "viber_see.cpp").read_bytes()).hexdigest()
if prebuilt["source_sha256"] != source:
    sys.exit(f"helper/prebuilt.json is for another source ({prebuilt['source_sha256'][:12]}, "
             f"viber_see.cpp is {source[:12]}): release a new helper-N and update prebuilt.json first")
asset = prebuilt["assets"].get(target)
if not asset:
    sys.exit(f"helper/prebuilt.json has no helper for {target}")
request = urllib.request.Request(asset["url"], headers={"User-Agent": "viberdb-release"})
data = urllib.request.urlopen(request, timeout=120).read()
got = hashlib.sha256(data).hexdigest()
if got != asset["sha256"]:
    sys.exit(f"{asset['url']}: sha256 {got}, prebuilt.json has {asset['sha256']}")
out.write_bytes(data)
print(f"{target}: {asset['url']} ({len(data)} bytes, sha256 {got})")

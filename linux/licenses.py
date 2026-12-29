"""Prints the licenses of the crates that are in Lys for Linux, or for Android from its folder. A crate without the text gets the usual one."""

import json
import pathlib
import subprocess

COMMON = pathlib.Path("/usr/share/common-licenses")
NAMES = ("license", "licence", "copying", "notice", "unlicense")
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
"""


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    found = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(NAMES)]
    if found:
        return [f.read_text(errors="replace") for f in found]
    license = package["license"] or ""
    for name in ("Apache-2.0", "MPL-2.0"):
        if name in license:
            return [(COMMON / name).read_text()]
    if "MIT" in license:
        return ["Copyright (c) " + ", ".join(package["authors"] or [package["name"]]) + "\n\n" + MIT]
    raise SystemExit(f"No license text for {package['name']}")


command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", "x86_64-unknown-linux-gnu"]
for package in json.loads(subprocess.check_output(command))["packages"]:
    if package["name"] in ("lys", "lys-android"):
        continue
    print("=" * 80)
    print(package["name"], package["version"], "-", package["license"] or "see below")
    print(package["repository"] or f"https://crates.io/crates/{package['name']}")
    for text in texts(package):
        print("-" * 80)
        print(text.strip())

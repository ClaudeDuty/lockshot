"""Builds the Windows release and packs it for download.

    docker compose exec build python3 scripts/package-windows.py

Writes to target/dist/:

    lockshot-<version>-windows-x64.zip          the programs, the licenses and a short README
    lockshot-<version>-windows-x64.zip.sha256   its SHA-256, in the format of sha256sum

The version is the one in Cargo.toml. The programs come straight from the compiler's output, not
from the copies in target/, which may be older when Lockshot was running during a build. Only the
files named here go in, so the settings of whoever builds it never do.
"""

import hashlib
import os
import subprocess
import sys
import time
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-gnu"
PROGRAMS = ["lockshot.exe", "lockshot-gallery.exe", "lockshot-cli.exe"]


def windows_text(text):
    """Windows line endings, and the mark that tells old editors the text is UTF-8."""
    return b"\xef\xbb\xbf" + "\r\n".join(text.splitlines()).encode() + b"\r\n"


def main():
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    if f'name="Lockshot" version="{version}.0"' not in (ROOT / "assets/lockshot.manifest").read_text(encoding="utf-8"):
        sys.exit(f"assets/lockshot.manifest is not at version {version}: Cargo.toml and it change together")
    subprocess.run(["cargo", "build", "--release", "--locked", "--target", TARGET], cwd=ROOT, check=True)
    built = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / TARGET / "release"

    dist = ROOT / "target" / "dist"
    dist.mkdir(parents=True, exist_ok=True)
    notices = dist / "THIRD-PARTY-LICENSES.txt"
    subprocess.run([sys.executable, ROOT / "scripts/third-party-licenses.py", notices], cwd=ROOT, check=True)

    files = {name: (built / name).read_bytes() for name in PROGRAMS}
    readme = (ROOT / "assets/package-readme.txt").read_text(encoding="utf-8")
    files["README.txt"] = windows_text(readme.replace("{version}", version))
    files["LICENSE.txt"] = windows_text((ROOT / "LICENSE").read_text(encoding="utf-8"))
    files["THIRD-PARTY-LICENSES.txt"] = windows_text(notices.read_text(encoding="utf-8"))
    notices.unlink()

    # A zip has no time zone. Twelve hours behind UTC, the files are not in anyone's future.
    date = time.gmtime(time.time() - 12 * 3600)[:6]
    package = dist / f"lockshot-{version}-windows-x64.zip"
    with zipfile.ZipFile(package, "w") as archive:
        for name, content in files.items():
            entry = zipfile.ZipInfo(f"Lockshot/{name}", date)
            entry.external_attr = 0o644 << 16
            archive.writestr(entry, content, zipfile.ZIP_DEFLATED, 9)
    digest = hashlib.sha256(package.read_bytes()).hexdigest()
    Path(f"{package}.sha256").write_text(f"{digest}  {package.name}\n", encoding="ascii", newline="\n")

    for name, content in files.items():
        print(f"  {len(content):>10,}  {name}")
    print(f"{package.relative_to(ROOT)}: {package.stat().st_size:,} bytes\nSHA-256 {digest}")


if __name__ == "__main__":
    main()

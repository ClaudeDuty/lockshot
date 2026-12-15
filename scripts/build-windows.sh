#!/bin/sh
# Builds the Windows release and copies the executables into the project's target folder, with
# THIRD-PARTY-LICENSES.txt, the notices that must go wherever the executables go.
# Run inside the build container: docker compose exec build sh scripts/build-windows.sh
# An executable that is running on Windows cannot be replaced: it is skipped with a message, and
# the others are still copied. The script then exits with status 2.
set -eu

cargo build --release --locked --target x86_64-pc-windows-gnu
mkdir -p target/x86_64-pc-windows-gnu/release
python3 scripts/third-party-licenses.py target/x86_64-pc-windows-gnu/release/THIRD-PARTY-LICENSES.txt
skipped=0
for exe in lockshot.exe lockshot-gallery.exe lockshot-cli.exe; do
    if ! cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/$exe" target/x86_64-pc-windows-gnu/release/ 2>/dev/null; then
        echo "skipped $exe: it is probably running on Windows; close it and run this script again" >&2
        skipped=1
    fi
done
if [ "$skipped" -ne 0 ]; then
    exit 2
fi

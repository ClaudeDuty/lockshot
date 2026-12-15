"""Writes the notices of everything other people wrote that is inside the Windows executables.

    python3 scripts/third-party-licenses.py <output.txt>

Run inside the build container; scripts/build-windows.sh does it on every build, so the file
always matches the executables next to it. It covers the crates Cargo links into them, the C
code some of those crates carry, Rust's standard library and the MinGW-w64 runtime.

It stops, instead of writing an incomplete file, when a crate has a license that is not in
ACCEPTED, when a license text is missing, or when the standard library has a crate not in STD.
A text that a crate left out of its package goes in licenses/<crate>-<version>.txt, copied from
the crate's own repository at that version.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-gnu"
PROGRAMS = ["lockshot-app", "lockshot-gallery-app", "lockshot-cli"]

# Licenses that may be combined with the GPL version 3, the preferred first: a crate that offers
# a choice is used under the earliest one here.
ACCEPTED = [
    "Apache-2.0",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "ISC",
    "Unicode-3.0",
    "Zlib",
    "GPL-3.0-only",
]

# These texts name no copyright holder of their own, so one copy serves every crate.
SHARED = {"Apache-2.0", "BSL-1.0", "GPL-3.0-only"}

# The license file a crate with a choice keeps for each license.
NAMED = {"Apache-2.0": r"apache", "MIT": r"mit", "Zlib": r"zlib"}

LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|unlicense)", re.IGNORECASE)
NOTICE_FILE = re.compile(r"^notices?(\.|$)", re.IGNORECASE)

# License texts of code a crate carries inside it, which its own license file does not cover.
CARRIED = {
    "dpi": ["LICENSE-LIBM-MIT"],
    "libdeflate-sys": ["libdeflate/COPYING"],
    "tracing-core": ["src/spin/LICENSE"],
}

# The crates Rust's standard library is made of, as found next to it in the toolchain.
STD = {
    "Apache-2.0": {
        "addr2line", "adler2", "alloc", "cfg_if", "compiler_builtins", "core", "getopts", "gimli",
        "hashbrown", "libc", "miniz_oxide", "object", "panic_abort", "panic_unwind", "proc_macro",
        "rustc_demangle", "rustc_literal_escaper", "rustc_std_workspace_alloc",
        "rustc_std_workspace_core", "rustc_std_workspace_std", "std", "std_detect", "sysroot",
        "test", "unwind", "windows_link",
    },
    "MIT": {"memchr"},
}

MINGW_NOTICE = Path("/usr/share/doc/mingw-w64-common/copyright")

RULE = "=" * 80
THIN = "-" * 80


def fail(message):
    sys.exit(f"third-party licenses: {message}")


def run(*arguments):
    done = subprocess.run(arguments, cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if done.returncode != 0:
        fail(f"{' '.join(arguments[:2])} failed:\n{done.stderr}")
    return done.stdout


def linked():
    """The packages from others that end up in the executables, as Cargo describes them."""
    programs = [argument for program in PROGRAMS for argument in ("-p", program)]
    tree = run(
        "cargo", "tree", "--locked", "--target", TARGET, "-e", "normal,no-proc-macro",
        "--prefix", "none", "--format", "{p}", *programs,
    )
    names = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    metadata = json.loads(
        run("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET)
    )
    packages = [
        package
        for package in metadata["packages"]
        if (package["name"], f"v{package['version']}") in names and package["source"] is not None
    ]
    return sorted(packages, key=lambda package: (package["name"], package["version"]))


def chosen(expression, name):
    """The licenses `name` is used under, from its SPDX expression."""
    if not expression:
        fail(f"{name} does not say its license")
    result = []
    for part in re.split(r"\s+AND\s+", expression.replace("/", " OR ")):
        options = [option.strip(" ()") for option in re.split(r"\s+OR\s+", part)]
        usable = [license for license in ACCEPTED if license in options]
        if not usable:
            fail(f"{name} has a license nobody has looked at yet: {expression}")
        if usable[0] not in result:
            result.append(usable[0])
    return result


def read(path):
    text = path.read_text(encoding="utf-8", errors="replace").lstrip("﻿")
    lines = [line.rstrip() for line in text.splitlines()]
    return "\n".join(lines).strip("\n")


def texts_of(package, licenses):
    """The notices that go with one package: those of the licenses it is used under, when they
    name their holders, and those of the code it carries."""
    folder = Path(package["manifest_path"]).parent
    name = f"{package['name']} {package['version']}"
    files = sorted(file for file in folder.iterdir() if file.is_file() and LICENSE_FILE.match(file.name))
    added = ROOT / "licenses" / f"{package['name']}-{package['version']}.txt"
    carried = [folder / path for path in CARRIED.get(package["name"], [])]
    wanted = []
    for license in licenses:
        if license in SHARED:
            continue
        pattern = NAMED.get(license)
        named = [file for file in files if pattern and re.search(pattern, file.name, re.IGNORECASE)]
        named = named or files
        if not named and added.is_file():
            named = [added]
        if not named:
            fail(f"{name} has no {license} text: copy it from {package['repository']} to licenses/{added.name}")
        wanted += named
    wanted += carried
    wanted += sorted(file for file in folder.iterdir() if NOTICE_FILE.match(file.name))
    missing = [str(file) for file in wanted if not file.is_file()]
    if missing:
        fail(f"{name} no longer has {', '.join(missing)}")
    return list(dict.fromkeys(read(file) for file in wanted))


def shared_texts(packages):
    """One copy of the Apache and of the Boost licenses, taken from packages that have them."""
    starts = {"Apache-2.0": "Apache License", "BSL-1.0": "Boost Software License"}
    found = {}
    for package in packages:
        for file in sorted(Path(package["manifest_path"]).parent.iterdir()):
            if not file.is_file() or not LICENSE_FILE.match(file.name):
                continue
            text = read(file)
            for license, start in starts.items():
                whole = license != "Apache-2.0" or "END OF TERMS AND CONDITIONS" in text
                if license not in found and text.lstrip().startswith(start) and whole:
                    found[license] = text
    if found.keys() != starts.keys():
        fail("no package has the whole text of the Apache or the Boost license")
    return found


def standard_library():
    """Checks what the standard library is made of and returns the notice of its one crate that
    is not used under the Apache license."""
    sysroot = Path(run("rustc", "--print", "sysroot").strip())
    libraries = (sysroot / "lib/rustlib" / TARGET / "lib").glob("lib*.rlib")
    names = {re.fullmatch(r"lib(.+)-[0-9a-f]+\.rlib", file.name)[1] for file in libraries}
    unknown = names - STD["Apache-2.0"] - STD["MIT"]
    if unknown or "std" not in names:
        fail(f"look at the licenses of the standard library again: {', '.join(sorted(unknown))}")
    return run("rustc", "--version").split()[1]


def title(text):
    return f"{RULE}\n{text}\n{RULE}\n"


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    packages = linked()
    rust = standard_library()
    if not MINGW_NOTICE.is_file():
        fail(f"{MINGW_NOTICE} is missing: run this in the build container")

    rows = []
    notices = {}
    for package in packages:
        name = f"{package['name']} {package['version']}"
        licenses = chosen(package["license"], name)
        rows.append((name, " and ".join(licenses), package["repository"] or package["homepage"] or ""))
        for text in texts_of(package, licenses):
            notices.setdefault(text, []).append(name)
    shared = shared_texts(packages)
    memchr = next((p for p in packages if p["name"] == "memchr"), None)
    if memchr is None:
        fail("memchr, which the standard library also has, is no longer among the packages")
    memchr_text = read(Path(memchr["manifest_path"]).parent / "LICENSE-MIT")
    notices.setdefault(memchr_text, []).append("memchr (in Rust's standard library)")

    name_width = max(len(name) for name, _, _ in rows)
    license_width = max(len(license) for _, license, _ in rows)
    out = [
        "THIRD-PARTY LICENSES",
        "",
        "Lockshot is free software under the GNU General Public License, version 3 or later, whose",
        "text is in the LICENSE file. Its programs also contain the work of other people, listed",
        "here with their licenses. Where a work offers more than one license, the one shown is the",
        "one Lockshot uses it under.",
        "",
        "  1. Libraries",
        "  2. Parts that come from the compiler",
        "  3. Notices of each work",
        "  4. Apache License, version 2.0",
        "  5. Boost Software License, version 1.0",
        "  6. MinGW-w64 notices",
        "",
        title("1. Libraries"),
    ]
    out += [f"{name:<{name_width}}  {license:<{license_width}}  {url}".rstrip() for name, license, url in rows]
    out += [
        "",
        "The packages under GPL-3.0-only are Slint (https://slint.dev), which draws the gallery.",
        "The text of that license is in the LICENSE file.",
        "",
        "libsqlite3-sys contains SQLite (https://sqlite.org), which its authors placed in the public",
        "domain.",
        "",
        title("2. Parts that come from the compiler"),
        f"Rust's standard library, version {rust} (https://www.rust-lang.org)",
        "  Copyright (c) The Rust Project Developers (see https://thanks.rust-lang.org), and others.",
        "  Used under the Apache License, version 2.0, as are the packages it contains, except",
        "  memchr, under the MIT license in part 3, and its Unicode tables, under the Unicode",
        "  License v3, also in part 3. Parts of it come from LLVM, under the Apache License,",
        "  version 2.0, with the LLVM exception.",
        "",
        "MinGW-w64 runtime (https://www.mingw-w64.org)",
        "  Several authors. Their notices are in part 6.",
        "",
        "GCC runtime library, libgcc (https://gcc.gnu.org)",
        "  Copyright (c) Free Software Foundation, Inc. GNU General Public License, version 3 or",
        "  later, with the GCC Runtime Library Exception, version 3.1.",
        "",
        title("3. Notices of each work"),
    ]
    for text, names in sorted(notices.items(), key=lambda item: item[1][0].lower()):
        out += [", ".join(names) + ":", "", text, "", THIN, ""]
    out += [title("4. Apache License, version 2.0"), shared["Apache-2.0"], ""]
    out += [title("5. Boost Software License, version 1.0"), shared["BSL-1.0"], ""]
    out += [
        title("6. MinGW-w64 notices"),
        "This is the notice of the whole MinGW-w64 project. Only its start-up code and parts of its",
        "C and thread libraries are in the programs.",
        "",
        read(MINGW_NOTICE),
        "",
    ]
    if not any("UNICODE LICENSE V3" in text.upper() for text in notices):
        fail("the Unicode license, which the standard library needs, is in no package any more")
    output = Path(sys.argv[1])
    output.write_text("\n".join(out), encoding="utf-8", newline="\r\n")
    print(f"{output}: {len(packages)} libraries, {len(notices)} different notices")


if __name__ == "__main__":
    main()

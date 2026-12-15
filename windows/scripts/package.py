"""Build a Windows TSF bundle using the workspace's compiled dictionaries."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tomllib
from zipfile import ZipFile, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "windows/scripts"
sys.path.insert(0, str(ROOT / "mac/scripts"))
import notices  # noqa: E402

DICTS = (ROOT / "data/dictionary-files.txt").read_text(encoding="ascii").splitlines()
TARGETS = ("x86_64-pc-windows-msvc", "x86_64-pc-windows-gnullvm")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, default=TARGETS[0])
    parser.add_argument("--llvm-license", type=Path)
    parser.add_argument("--out", type=Path, default=ROOT / "windows/build")
    args = parser.parse_args()
    target = args.target
    llvm = target.endswith("gnullvm")
    if llvm and (not args.llvm_license or not args.llvm_license.is_file()):
        parser.error("The static LLVM runtime requires --llvm-license PATH/TO/LICENSE.TXT")
    sources = [SCRIPTS / f"{script}.ps1" for script in ("install", "uninstall", "settings", "smoke")]
    sources.append(ROOT / "windows/README.md")
    data = ROOT / "data/dict"
    dictionaries = [data / name for name in DICTS]
    for path in sources + dictionaries:
        if path.is_symlink() or not path.is_file() or path.stat().st_size == 0:
            parser.error(f"Missing {path.relative_to(ROOT)}")
    env = os.environ.copy()
    # Preserve existing target flags, including paths for static runtimes.
    name = "CARGO_TARGET_" + target.upper().replace("-", "_") + "_RUSTFLAGS"
    if "CARGO_ENCODED_RUSTFLAGS" not in env:
        flags = env.get("RUSTFLAGS", env.get(name, "")).split()
    else:
        flags = env["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
    flags += [f"--remap-path-prefix={Path.home()}=/build", f"--remap-path-prefix={ROOT}=/hoho-type"]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    subprocess.run(["cargo", "build", "--locked", "--release", "-p", "hoho-windows",
                    "--target", target], cwd=ROOT, env=env, check=True)
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--locked", "--format-version", "1"], cwd=ROOT))
    dll = Path(meta["target_directory"]) / target / "release/hoho_type.dll"
    image = dll.read_bytes()
    if not image.startswith(b"MZ") or b"libunwind.dll" in image.lower():
        parser.error("Expected a Windows DLL with a statically linked LLVM runtime")
    for export in (b"DllRegisterServer", b"DllUnregisterServer", b"DllCanUnloadNow", b"DllGetClassObject"):
        if export + b"\0" not in image:
            parser.error(f"Missing {export.decode()}")
    credits = notices.source_notices() + notices.crate_notices(target, "hoho-windows")
    if llvm:
        credits.append({"kind": "code", "name": "LLVM runtime",
                        "license": "Apache-2.0 WITH LLVM-exception",
                        "url": "https://llvm.org/", "text": args.llvm_license.read_text(encoding="utf-8")})
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    args.out.mkdir(parents=True, exist_ok=True)
    archive = args.out / f"hoho-type-{version}-windows-x64.zip"
    with ZipFile(archive.with_suffix(".part"), "w", ZIP_DEFLATED) as z:
        z.write(dll, dll.name)
        for path in sources:
            z.write(path, path.name)
        for path in dictionaries:
            z.write(path, "dict/" + path.name)
        z.writestr("notices.json", json.dumps(credits, ensure_ascii=False, indent=1))
    archive.with_suffix(".part").replace(archive)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_suffix(".zip.sha256").write_text(digest + "  " + archive.name + "\n", encoding="ascii")
    print(f"{archive.name}   {len(credits)} notices   {digest}")


if __name__ == "__main__":
    main()

#!/bin/bash
# Build a native Debian package from a completed Fcitx 5 build. No root needed.
set -euo pipefail
export LC_ALL=C
umask 022

if [[ $# -ne 2 ]]; then
    echo "Usage: $0 <configured-build-dir> <output-directory>" >&2
    exit 2
fi

root=$(cd "$(dirname "$0")/.." && pwd)
build=$(realpath -- "$1")
if ! grep -Fxq 'CMAKE_INSTALL_PREFIX:PATH=/usr' "$build/CMakeCache.txt"; then
    echo "Configure the Linux build with -DCMAKE_INSTALL_PREFIX=/usr" >&2
    exit 1
fi
mkdir -p -- "$2"
out=$(realpath -- "$2")
package=fcitx5-hoho-type
arch=$(dpkg --print-architecture)
triplet=$(dpkg-architecture -f -a"$arch" -qDEB_HOST_MULTIARCH)
module="usr/lib/$triplet/fcitx5/hohotype.so"
work=$(mktemp -d "$out/.hoho-deb.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
stage="$work/debian/$package"

DESTDIR="$stage" cmake --install "$build" --strip

# Restrict the payload to the public dictionary manifest and the addon files.
# Reject links and special files even at paths that would normally be allowed.
version=$(python3 -I - "$root" "$stage" "$module" <<'PY'
import json
from pathlib import Path
import sys
import tomllib

root, stage, module = map(Path, sys.argv[1:])
docs = Path("usr/share/doc/fcitx5-hoho-type")
expected = {
    module, docs / "copyright", docs / "notices.json", docs / "README.md",
    Path("usr/share/fcitx5/addon/hohotype.conf"),
    Path("usr/share/fcitx5/inputmethod/hohotype.conf"),
}
names = (root / "data/dictionary-files.txt").read_text("ascii").splitlines()
expected.update(Path("usr/share/hoho-type/dict") / name for name in names)
dirs = {d for path in expected for d in path.parents}
for item in stage.rglob("*"):
    path = item.relative_to(stage)
    if item.is_symlink() or (path not in dirs and path not in expected):
        sys.exit(f"Unexpected package entry: {path}")
    if path in dirs and not item.is_dir():
        sys.exit(f"Expected a directory: {path}")
for path in expected:
    if not (stage / path).is_file() or not (stage / path).stat().st_size:
        sys.exit(f"Missing or empty package file: {path}")

def elf_arch(path):
    with path.open("rb") as f:
        header = f.read(20)
    return header[:6], header[18:20]  # magic, word size, byte order, machine

if elf_arch(stage / module) != elf_arch(Path("/usr/bin/dpkg")):
    sys.exit("The addon must be built for the native Debian architecture")
credits = json.loads((stage / docs / "notices.json").read_bytes())
sources = tomllib.loads((root / "data/sources.toml").read_text("utf-8"))["source"]
required = [s["id"] for s in sources if s["used_for"] and not s["url"].startswith("data/own/")]
if sorted(row["sourceID"] for row in credits if row["kind"] == "data") != sorted(required):
    sys.exit("Third-party notices do not match the dictionary sources")
version = tomllib.loads((root / "Cargo.toml").read_text("utf-8"))["workspace"]["package"]["version"]
print(version.replace("-", "~", 1) + "+linux1")
PY
)
dpkg --validate-version "$version"

# dpkg-shlibdeps reads debian/control in the current directory.
cd "$work"
mkdir "$stage/DEBIAN"
printf 'Source: %s\n\nPackage: %s\nArchitecture: any\n' "$package" "$package" >debian/control
libs=$(dpkg-shlibdeps -O -e"$stage/$module" | sed -n 's/^shlibs:Depends=//p')
if [[ $libs != *libfcitx5core* ]]; then
    echo "Could not determine shared library dependencies" >&2
    exit 1
fi
cat >"$stage/DEBIAN/control" <<EOF
Package: $package
Version: $version
Architecture: $arch
Maintainer: HoHo Type contributors
Section: utils
Priority: optional
Installed-Size: $(du -ks --apparent-size "$stage/usr" | cut -f1)
Depends: fcitx5, $libs
Description: HoHo Type multilingual input method for Fcitx 5
 Type Chinese, English and Japanese in one input method using the
 HoHo Type engine and bundled dictionaries.
EOF

# GitHub Releases replaces ~ with . in asset names. Hash the public filename
# but retain Debian's prerelease ordering in the package control file.
file="${package}_${version//[~]/.}_${arch}.deb"
dpkg-deb --root-owner-group --threads-max=2 -Zzstd --build "$stage" "$file"
sha256sum "$file" >"$file.sha256"
mv -- "$file" "$file.sha256" "$out/"
printf '%s\n' "$out/$file" "$out/$file.sha256"

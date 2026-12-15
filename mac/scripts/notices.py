"""Writes the third-party notices the app shows on its About page.

    python3 -I mac/scripts/notices.py OUT.json

Lists every data source in data/sources.toml whose data goes into the app
(it has `used_for`), the Rust crates linked into the engine, and the fonts,
each with its licence text when there is a file for it. Fails when a
licence file that should be there is missing, so a build never ships
without it.
"""

import json
import pathlib
import re
import subprocess
import sys
import tomllib
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]


# The sentence in an attribution that points developers at the full text.
FULL_TEXT = re.compile(r"授權和免責條款全文見 (data/own/[A-Z-]+\.txt)[^。]*。")


def for_readers(source):
    """The attribution as the app shows it, and the licence file it names."""
    text = source.get("attribution", "")
    named = FULL_TEXT.search(text)
    text = FULL_TEXT.sub("", text)
    if re.search(r"(?<![/a-z])data/(own|raw|tsv|dict)", text):
        sys.exit(f"the attribution of {source['id']} names a repo path: {text}")
    return text.strip(), named.group(1) if named else None


def source_license(source, name):
    """Use the exact local file declared by the source. Never drop a missing notice."""
    if name.startswith("https://"):
        return name
    path = ROOT / name if name.startswith("data/") else ROOT / "data/raw" / source["id"] / name
    if not path.is_file():
        sys.exit(f"missing licence file for {source['id']}: {path}")
    if name == "README.md":
        # The source card identifies the licence. The attribution already
        # includes its link; the rest of the README is not a licence.
        return ""
    if "license_header" in source:
        with zipfile.ZipFile(path) as z, z.open(source["license_header"]) as f:
            text = f.read(4096).decode("utf-8-sig", errors="ignore").replace("\r\n", "\n")
        head, divider, _ = text.partition("［粵語詞彙］")
        if not divider or "creativecommons.org/licenses/by/3.0/" not in head:
            sys.exit("missing KFCD licence header")
        return head.strip()
    text = path.read_text(encoding="utf-8-sig")
    if source["id"] == "hkcancor" and name == "LICENSE.txt":
        # Repair the three Windows-1252 sequences in the pinned CHAT copy.
        # The resulting text matches fcbond/hkcancor data/LICENSE.
        text = text.replace("â€“", "–").replace("â€œ", "“").replace("â€\x9d", "”")
    return text.strip()


def source_notices():
    sources = tomllib.loads((ROOT / "data/sources.toml").read_text(encoding="utf-8"))["source"]
    notices = []
    for source in sources:
        if not source.get("used_for") or source["license"].startswith("hoho type"):
            continue
        attribution, full = for_readers(source)
        files = [full or source.get("license_file"), *source.get("additional_licenses", [])]
        text = "\n\n".join(source_license(source, name) for name in files if name)
        notices.append({
            "kind": "data",
            "sourceID": source["id"],
            "name": source["name"],
            "url": source["url"],
            "version": source.get("version", ""),
            "license": source["license"],
            "attribution": attribution,
            "text": text,
        })
    return notices


def crate_notices(platform="aarch64-apple-darwin", crate="hoho-ffi"):
    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked",
         "--manifest-path", str(ROOT / "Cargo.toml"),
         "--filter-platform", platform],
        check=True, capture_output=True, encoding="utf-8").stdout)
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    members = set(metadata["workspace_members"])
    start = next(i for i in members if packages[i]["name"] == crate)
    linked, todo = set(), [start]
    while todo:
        node = nodes[todo.pop()]
        for dep in node["deps"]:
            if not any(k["kind"] is None for k in dep["dep_kinds"]):
                continue
            package = packages[dep["pkg"]]
            # Proc macros run at build time; nothing of theirs is linked.
            if any("proc-macro" in t["kind"] for t in package["targets"]):
                continue
            if dep["pkg"] not in linked:
                linked.add(dep["pkg"])
                todo.append(dep["pkg"])
    notices = []
    # The public desktop workspace identifies its own code as MIT.
    if packages[start].get("license") == "MIT":
        notices.append({
            "kind": "code", "name": "HoHo Type",
            "url": "https://opensource.org/license/mit",
            "version": packages[start]["version"], "license": "MIT",
            "attribution": "", "text": (ROOT / "LICENSE").read_text(encoding="utf-8"),
        })
    for package_id in sorted(linked - members, key=lambda i: packages[i]["name"]):
        package = packages[package_id]
        folder = pathlib.Path(package["manifest_path"]).parent
        files = sorted(p for p in folder.iterdir()
                       if p.is_file() and p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "UNLICENSE")))
        mit = [p for p in files if "MIT" in p.name.upper()]
        chosen = mit or files
        if not chosen:
            sys.exit(f"no licence file in {folder}")
        notices.append({
            "kind": "code",
            "name": f"{package['name']} {package['version']}",
            "url": package.get("repository") or f"https://crates.io/crates/{package['name']}",
            "version": package["version"],
            "license": package.get("license") or "",
            "attribution": "",
            "text": chosen[0].read_text(encoding="utf-8", errors="replace"),
        })
    return notices


def font_notices():
    text = (ROOT / "mac/Resources/Fonts/Barlow-OFL.txt").read_text(encoding="utf-8")
    return [{
        "kind": "font",
        "name": "Barlow",
        "url": "https://github.com/jpt/barlow",
        "version": "",
        "license": "OFL-1.1",
        "attribution": "",
        "text": text,
    }]


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: notices.py OUT.json")
    notices = source_notices() + crate_notices() + font_notices()
    pathlib.Path(sys.argv[1]).write_text(json.dumps(notices, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"{len(notices)} notices")


if __name__ == "__main__":
    main()

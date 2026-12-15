#!/usr/bin/env python3
"""Verify reviewed source files, generated credits and optional release bundles.

Run from the repository root after fetch.py and build.py. Standard library only.
Pass --ecdict-csv PATH to repeat the historical spelling comparison offline.
"""
import argparse
import csv
import json
import sys
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "mac/scripts"))
sys.path.insert(0, str(ROOT / "data/scripts"))
from common import read_tsv, source_header  # noqa: E402
from fetch import local_path, sha256_of  # noqa: E402
from notices import for_readers, source_notices  # noqa: E402

DATA = ROOT / "data"
REVIEWED = ("aosp-latinime", "jieba", "ecdict", "kfcd", "gatitos")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def verify_files(manifest, sources):
    for name, digest in manifest["local_origin"]["sha256"].items():
        require(sha256_of(DATA / "own" / name) == digest, f"review changed local file: {name}")
    for key in REVIEWED:
        entry = sources[key]
        for record in entry.get("file", []):
            path = local_path(entry, record)
            require(sha256_of(path) == record["sha256"], f"source mismatch: {key}/{record['path']}")
        declared = set(entry["used_for"])
        # Every listed table must have exactly one current attribution, including
        # reverse translations. An outdated version in a header must fail too.
        credit, = source_header(key)
        for name in declared:
            with (DATA / "tsv" / name).open(encoding="utf-8") as table:
                matches = []
                for line in table:
                    if not line.startswith("#"):
                        break
                    if line.endswith(entry["url"] + "\n"):
                        matches.append(line.rstrip("\n"))
            require(matches == [credit], f"{name}: missing, stale or repeated credit for {key}")


def check_ecdict(reference, entry):
    require(sha256_of(reference) == entry["reference_sha256"], "ECDICT CSV hash mismatch")
    words = {row[0] for row in read_tsv(DATA / "own/translations.tsv")}
    forms = {tuple(row) for row in read_tsv(DATA / "own/inflections.tsv")}
    missing = words.copy()
    outstanding = forms.copy()
    with reference.open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            word = row["word"].casefold()
            missing.discard(word)
            for relation in row["exchange"].casefold().split("/"):
                kind, _, value = relation.partition(":")
                if kind == "0":
                    outstanding.discard((word, value))
                elif kind in {"p", "d", "i", "3", "r", "t", "s"}:
                    outstanding.discard((value, word))
    require(missing == set(entry["supplemental_keys"]), "review the ECDICT supplement list")
    require(not outstanding, f"{len(outstanding)} unverified ECDICT inflections")
    print(f"ECDICT: {len(words)-len(missing)} direct, {len(missing)} supplemental, {len(forms)} inflections")


def check_credits(rows, sources):
    expected = {s["id"] for s in sources.values()
                if s["used_for"] and not s["url"].startswith("data/own/")}
    index = {row["sourceID"]: row for row in rows}
    require(len(rows) == len(index) and index.keys() == expected, "missing, duplicate or unexpected source")
    for key, row in index.items():
        credit, _ = for_readers(sources[key])
        require(credit and row.get("attribution") == credit and all(
            row.get(f) == sources[key][f] and row[f] for f in ("name", "license", "version", "url")),
                f"{key}: stale or incomplete attribution")
    for key in ("aosp-latinime", "jieba", "ecdict"):
        license_name = sources[key]["license_file"]
        path = ROOT / license_name if license_name.startswith("data/") else DATA / "raw" / key / license_name
        require(path.read_text(encoding="utf-8-sig").strip() == index[key]["text"], f"{key}: incomplete license")
    require("Lexiteria LLC" in index["aosp-latinime"]["text"], "missing Lexiteria notice")
    require("creativecommons.org/licenses/by/3.0/" in index["kfcd"]["text"]
            and "kaifangcidian.com" in index["kfcd"]["text"], "incomplete KFCD credit")


def check_bundle(path, credits):
    if path.suffix.lower() == ".zip":
        with zipfile.ZipFile(path) as archive:
            require(archive.namelist().count("notices.json") == 1, "expected one notices.json")
            rows = json.loads(archive.read("notices.json"))
    else:
        rows = json.loads(path.read_bytes())
    data = [row for row in rows if row["kind"] == "data"]
    require(data == credits, f"{path.name}: bundled credits differ from current sources")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ecdict-csv", type=Path)
    parser.add_argument("--bundle", action="append", default=[], type=Path,
                        help="Mac notices.json or Windows ZIP, repeatable")
    args = parser.parse_args()
    with (DATA / "sources.toml").open("rb") as f:
        manifest = tomllib.load(f)
    sources = {s["id"]: s for s in manifest["source"]}
    require(len(sources) == len(manifest["source"]), "duplicate source ID")
    verify_files(manifest, sources)
    credits = source_notices()
    check_credits(credits, sources)
    if args.ecdict_csv:
        check_ecdict(args.ecdict_csv, sources["ecdict"])
    for path in args.bundle:
        check_bundle(path, credits)
    print(f"Verified {len(credits)} source credits and {len(args.bundle)} supplied bundles.")


if __name__ == "__main__":
    try:
        main()
    except (KeyError, OSError, ValueError, zipfile.BadZipFile) as error:
        raise SystemExit(f"Attribution check failed: {error}") from error

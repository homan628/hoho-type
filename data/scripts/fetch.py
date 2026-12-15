#!/usr/bin/env python3
"""按 data/sources.toml 下載原始檔到 data/raw/<來源>/，並核對 sha256。

用法（在任何目錄）：
    python3 -I data/scripts/fetch.py            下載缺少的檔，全部核對 sha256
    python3 -I data/scripts/fetch.py --show-sha 新增來源時用：列出下載到的 sha256，不核對
    python3 -I data/scripts/fetch.py --wikidata 重取 Wikidata（要兩三個鐘頭）；之後把印出的 sha256 和日期填入 sources.toml
    python3 -I data/scripts/fetch.py --wikidata-ja 只為 labels.jsonl 已有的項目重取日文標籤（labels_ja.jsonl）

下載回來的檔只當位元組儲存，不解壓、不執行。只用標準庫（Python 3.11 以上，因為要用 tomllib）。

Wikidata（kind = "query"）和日本郵便（kind = "snapshot"）缺檔時從隨附快照還原並核對 sha256。
"""

import base64
import gzip
import hashlib
import os
import ssl
import sys
import tempfile
import tomllib
import urllib.request
import zlib

# -I 之下 Python 不會把腳本的資料夾加入搜尋路徑，這裏只加自己的 data/scripts。
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import wikidata  # noqa: E402

DATA = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(DATA, "raw")
SOURCES = os.path.join(DATA, "sources.toml")


def load_sources():
    with open(SOURCES, "rb") as f:
        return tomllib.load(f)["source"]


def local_path(source, entry):
    name = entry.get("save_as") or entry["path"].rsplit("/", 1)[-1]
    if "/" in name or name.startswith("."):
        raise SystemExit(f"不接受的檔名：{name}")
    return os.path.join(RAW, source["id"], name)


def sha256_of(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def tls_context():
    """照常核對憑證。python.org 版的 Python 在 macOS 可能沒有根憑證，這時改用系統的 /etc/ssl/cert.pem。"""
    ctx = ssl.create_default_context()
    if ctx.cert_store_stats()["x509_ca"] == 0 and os.path.exists("/etc/ssl/cert.pem"):
        ctx.load_verify_locations("/etc/ssl/cert.pem")
    return ctx


TLS = tls_context()


def download(url):
    req = urllib.request.Request(url, headers={"User-Agent": "hoho-type-data-fetch"})
    with urllib.request.urlopen(req, timeout=120, context=TLS) as r:
        return r.read()


def restore_snapshot(name, path, expected, compressed):
    """核對快照，Wikidata 查詢結果要先解開 gzip。"""
    archive = os.path.join(DATA, "snapshots", name + (".gz" if compressed else ""))
    opener = gzip.open if compressed else open
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with tempfile.TemporaryDirectory(dir=os.path.dirname(path)) as folder:
        tmp = os.path.join(folder, "verified")
        with opener(archive, "rb") as src, open(tmp, "wb") as dst:
            for block in iter(lambda: src.read(1 << 20), b""):
                dst.write(block)
        if sha256_of(tmp) != expected:
            raise ValueError("快照的 sha256 和 sources.toml 不符")
        os.replace(tmp, path)


def check_snapshot_source(source, show):
    """缺檔才還原，已存在的原始查詢檔和快照各按其雜湊核對。"""
    bad = 0
    for entry in source.get("file", []):
        path = local_path(source, entry)
        name = f"{source['id']}/{os.path.basename(path)}"
        expected = entry.get("snapshot_sha256", entry["sha256"])
        if not os.path.exists(path):
            try:
                restore_snapshot(name, path, expected, source["kind"] == "query")
            except (OSError, EOFError, zlib.error, ValueError) as error:
                print(f"無法還原 {name}：{error}", file=sys.stderr)
                bad += 1
                continue
        if show:
            print(f"{name}\n  sha256 = \"{sha256_of(path)}\"")
        elif sha256_of(path) not in (entry["sha256"], expected):
            print(f"{name} 的 sha256 和 sources.toml 不符（重取過就要把新的填入）", file=sys.stderr)
            bad += 1
    return bad


def main():
    args = sys.argv[1:]
    show = "--show-sha" in args
    if "--wikidata" in args or "--wikidata-labels" in args or "--wikidata-ja" in args:
        # --wikidata-labels：items.tsv 和 classes.tsv 不重取，只按現在的門檻重取標籤
        # --wikidata-ja：只為 labels.jsonl 已有的項目取日文標籤（labels_ja.jsonl）
        wikidata.fetch(TLS, labels_only="--wikidata-labels" in args, ja_only="--wikidata-ja" in args)
        show = True
    bad = 0
    count = 0
    for source in load_sources():
        if source.get("kind") in ("query", "snapshot"):
            count += len(source.get("file", []))
            bad += check_snapshot_source(source, show)
            continue
        for entry in source.get("file", []):
            count += 1
            path = local_path(source, entry)
            want = entry.get("sha256", "")
            if os.path.exists(path) and want and sha256_of(path) == want:
                continue
            url = source["base_url"] + entry["path"] + source.get("url_suffix", "")
            print(f"下載 {source['id']}/{os.path.basename(path)}", flush=True)
            body = download(url)
            if source.get("encoding") == "base64":
                body = base64.b64decode(body)
            got = hashlib.sha256(body).hexdigest()
            if show:
                print(f"  sha256 = \"{got}\"")
            elif got != want:
                print(f"  sha256 不符：要 {want}，下載到 {got}。沒有儲存。", file=sys.stderr)
                bad += 1
                continue
            os.makedirs(os.path.dirname(path), exist_ok=True)
            tmp = path + ".part"
            with open(tmp, "wb") as f:
                f.write(body)
            os.replace(tmp, path)
    if bad:
        raise SystemExit(f"{bad} 個檔的 sha256 不符")
    print(f"完成：{count} 個檔" + ("（未核對 sha256）" if show else "，sha256 全部相符"))


if __name__ == "__main__":
    main()

"""各腳本共用的東西：路徑、讀檔、寫表、字形轉換。只用標準庫。

data/raw 裏的檔是下載回來的，只當文字讀，不執行。
"""

import os
import re
import tomllib

DATA = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(DATA, "raw")
OWN = os.path.join(DATA, "own")
TSV = os.path.join(DATA, "tsv")
SOURCES = os.path.join(DATA, "sources.toml")

# 漢字：基本區、擴展 A 區、擴展 B 區以後（不含兼容漢字）。
HAN_CLASS = "㐀-䶿一-鿿\U00020000-\U0002f7ff\U00030000-\U0003ffff"
HAN_CHAR = re.compile(f"[{HAN_CLASS}]")
HAN_WORD = re.compile(f"[{HAN_CLASS}]+")


def is_han_char(s):
    return len(s) == 1 and HAN_CHAR.fullmatch(s) is not None


def is_han_word(s):
    return HAN_WORD.fullmatch(s) is not None


def raw(source, name):
    return os.path.join(RAW, source, name)


def own(name):
    return os.path.join(OWN, name)


def source_header(*ids):
    """表頭的註解：這張表出自哪些來源、甚麼授權。內容全部來自 sources.toml。"""
    with open(SOURCES, "rb") as f:
        sources = {s["id"]: s for s in tomllib.load(f)["source"]}
    lines = []
    for i in ids:
        if i == "own":
            lines.append("# 來源：data/own（專案整理的詞表及改寫，詳見 data/sources.toml）")
        else:
            s = sources[i]
            lines.append(f"# 來源：{s['name']}，{s['version']}，{s['license']}，{s['url']}")
    return lines


def write_tsv(name, header, rows):
    """rows 是一串 tuple；次序由呼叫的一方排好。"""
    os.makedirs(TSV, exist_ok=True)
    path = os.path.join(TSV, name)
    n = 0
    with open(path + ".part", "w", encoding="utf-8", newline="\n") as f:
        f.write("# 由 data/scripts/build.py 產生，不要手改。\n")
        for line in header:
            f.write(line + "\n")
        for row in rows:
            f.write("\t".join(row) + "\n")
            n += 1
    os.replace(path + ".part", path)
    return n


def read_tsv(path):
    """讀 tab 分隔的表，略過 # 開頭的註解和空行。"""
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if line and not line.startswith("#"):
                yield line.split("\t")


def read_opencc(name):
    """OpenCC 的字表：原字<Tab>轉換後（空格分隔，第一個是首選）。"""
    table = {}
    for cols in read_tsv(raw("opencc", name)):
        table[cols[0]] = cols[1].split(" ")
    return table


def read_rime_dict(name):
    """Rime 字典的內文（`...` 一行之後）。只當 tab 分隔的文字讀，不解析 YAML。"""
    rows = []
    body = False
    with open(raw("rime-cantonese", name), encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if not body:
                body = line == "..."
                continue
            if line and not line.startswith("#"):
                rows.append(line.split("\t"))
    return rows


def fmt(x):
    """數字寫成最多六位小數、不用科學記數法的文字。"""
    s = f"{x:.6f}".rstrip("0").rstrip(".")
    return s if s else "0"


class Script:
    """字形：簡轉繁、統一異體字、判斷簡體字。"""

    def __init__(self):
        self.st_chars = read_opencc("STCharacters.txt")
        self.st_phrases = read_opencc("STPhrases.txt")
        self.st_max = max(len(k) for k in self.st_phrases)
        self.variants = {a: b for a, b in read_tsv(own("variants.tsv"))}
        preferred = set(self.variants.values())
        # OpenCC 當作簡體的字：在 STCharacters 有對應、而且繁體寫法不包括自己。
        self.simplified = {
            k for k, v in self.st_chars.items() if k not in v and k not in preferred
        }
        self.kept = set()

    def keep_local_chars(self, counts, own_chars):
        """香港的來源自己常用的字（晒、吓、霉、恒）不當簡體。

        counts 是 rime-cantonese 詞表和 HKCanCor 裏每個字的出現次數，own_chars 是 data/own 用到的字。
        在詞表和語料合共出現三次以上，或者 data/own 用到的，就保留。
        """
        self.kept = {c for c in self.simplified if counts.get(c, 0) >= 3 or c in own_chars}
        self.simplified -= self.kept

    def norm(self, word):
        """統一異體字（data/own/variants.tsv）。"""
        v = self.variants
        return "".join(v.get(c, c) for c in word)

    def to_trad(self, word):
        """簡體來源的詞轉成繁體：先用 OpenCC 的詞表（最長的先配），再逐字轉，最後統一異體字。"""
        out = []
        i = 0
        n = len(word)
        while i < n:
            for size in range(min(self.st_max, n - i), 1, -1):
                hit = self.st_phrases.get(word[i : i + size])
                if hit:
                    out.append(hit[0])
                    i += size
                    break
            else:
                c = word[i]
                out.append(self.st_chars.get(c, [c])[0])
                i += 1
        out = "".join(out)
        if "瞭" in out and len(out) == len(word):
            # OpenCC 把「了解、明了」轉成「瞭解、明瞭」；GUIDE.md 第 3 條用「了」。
            out = "".join("了" if a == "了" else b for a, b in zip(word, out))
        return self.norm(out)

    def has_simplified(self, word):
        s = self.simplified
        return any(c in s for c in word)

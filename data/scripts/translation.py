"""翻譯的五張表：zh2en.tsv、zh2ja.tsv、ja2zh.tsv、ja2en.tsv、en2ja.tsv。

build.py 在 freq.tsv、english.tsv、ja_words.tsv 產生之後叫 build_translation()。
check.py 叫 check_translation()。下載回來的檔只當文字讀：壓縮檔用 tarfile、zipfile 在記憶體裏讀，不解開到磁碟。

單獨跑這個檔是量度排序的準確程度（不寫任何表）：
    python3 -I data/scripts/translation.py --measure

做法見 data/README.md 的「翻譯」一節。只用標準庫。
"""

import collections
import hashlib
import io
import json
import math
import os
import re
import sys
import tarfile
import xml.etree.ElementTree as ET
import zipfile

if __name__ == "__main__":
    # -I 之下 Python 不會把腳本的資料夾加入搜尋路徑，這裏只加自己的 data/scripts。
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from common import TSV, is_han_char, is_han_word, own, raw, read_tsv, source_header, write_tsv
from tables import english_key

MAX_TRANSLATIONS = 5
TABLES = ("zh2en.tsv", "zh2ja.tsv", "ja2zh.tsv", "ja2en.tsv", "en2ja.tsv")
FIXES = "translation-fixes.tsv"

# ---------- 字的種類 ----------

KANA = "ぁ-ゖァ-ヺー・ヽヾゝゞ"
JA_WORD = re.compile(f"[{KANA}々〆ヶ㐀-䶿一-鿿\U00020000-\U0003ffff]+")
JA_NAME = re.compile(f"[{KANA}々〆ヶ㐀-䶿一-鿿\U00020000-\U0003ffffA-Za-z0-9＆&・ 　\\-]+")
HAS_KANA = re.compile(f"[{KANA}]")
LOWER_KEY = re.compile(r"[a-z]+")
EN_WORD = re.compile(r"[A-Za-z][A-Za-z'\-\.]*(?: [A-Za-z][A-Za-z'\-\.]*){0,3}")


def ja_ok(word):
    return JA_WORD.fullmatch(word) is not None


def en_ok(word):
    return EN_WORD.fullmatch(word) is not None and len(word) <= 30 and not word.endswith("-")


# ---------- WordNet（WN-LMF 的 XML） ----------

SYNSET = re.compile(r"(\d{8})-([nvarsp])$")


def synset_key(text):
    """各份 WordNet 的 synset 都用 WordNet 3.0 的編號；omw-en 的 satellite adjective 寫成 s，其他寫成 a，統一成 a。"""
    m = SYNSET.search(text)
    if not m:
        return None
    pos = "a" if m.group(2) == "s" else m.group(2)
    return f"{m.group(1)}-{pos}"


def read_lmf(stream, min_confidence=0.0):
    """回傳 [(詞, synset, sense 次序 n, 語料次數)]。n 是這個詞的第幾個意思（omw-en 才有，其他是 0）。"""
    out = []
    for _, el in ET.iterparse(stream, events=("end",)):
        if el.tag != "LexicalEntry":
            continue
        lemma = el.find("Lemma")
        word = (lemma.get("writtenForm") or "").strip()
        for sense in el.findall("Sense"):
            if float(sense.get("confidenceScore") or 1.0) < min_confidence:
                continue
            key = synset_key(sense.get("synset") or "")
            if key is None or not word:
                continue
            count = sum(int(c.text or 0) for c in sense.findall("Count"))
            out.append((word, key, int(sense.get("n") or 0), count))
        el.clear()
    return out


def read_tar_member(source, archive, member):
    with tarfile.open(raw(source, archive), "r:xz") as t:
        return t.extractfile(member).read()


class WordNet:
    """四份 WordNet 經 synset 編號連起來。"""

    def __init__(self, script):
        self.en = collections.defaultdict(dict)  # synset → {英文: (n, 次數)}
        self.en_syn = collections.defaultdict(set)  # 英文（小寫）→ synsets
        for word, key, n, count in read_lmf(io.BytesIO(read_tar_member("omw-en", "omw-en-2.0.tar.xz", "omw-en/omw-en.xml"))):
            if en_ok(word):
                old = self.en[key].get(word)
                if old is None or (n or 99) < (old[0] or 99):
                    self.en[key][word] = (n, count)
                self.en_syn[word.lower()].add(key)
        self.zh = collections.defaultdict(dict)  # synset → {中文: 來源}
        self.zh_syn = collections.defaultdict(set)
        cow = read_lmf(io.BytesIO(read_tar_member("cow", "cow-1.1.tar.xz", "cow/cow-1.1.xml")))
        with open(raw("cantonese-wordnet", "cantown.xml"), "rb") as f:
            canto = [r for r in read_lmf(f) if not r[1].startswith("9")]
        for rows, convert, suffix, tag in ((cow, script.to_trad, "的", "cow"), (canto, script.norm, "嘅", "yue")):
            for word, key, _, _ in rows:
                word = convert(word.strip())
                if len(word) > 2 and word.endswith(suffix):
                    word = word[:-1]  # 形容詞的解釋式寫法：「不乾淨的」→「不乾淨」
                if not is_han_word(word) or script.has_simplified(word):
                    continue
                if key not in self.en and tag == "cow":
                    continue
                self.zh[key].setdefault(word, tag)
                if tag == "yue":
                    self.zh[key][word] = "yue"
                self.zh_syn[word].add(key)
        self.ja = collections.defaultdict(dict)  # synset → {日文: 次數}
        self.ja_syn = collections.defaultdict(set)
        # 只用人手核對的 sense（可信度 0.8 以上）；0.71、0.72 是自動產生的，0.5 是覆核時存疑的。
        data = read_tar_member("wnja", "wnja-2.1.tar.xz", "wnja/wnja-2.1.xml")
        for word, key, _, count in read_lmf(io.BytesIO(data), min_confidence=0.8):
            if ja_ok(word):
                self.ja[key][word] = self.ja[key].get(word, 0) + count
                self.ja_syn[word].add(key)


# ---------- 其他來源 ----------


def read_gatitos(script):
    """GATITOS：粵語詞 → 英文（人手譯）、英文 → 粵語詞、粵語詞 → 書面語詞。src 可以是「a; b; c」幾個寫法。"""
    yue_en = collections.defaultdict(list)
    en_yue = collections.defaultdict(list)
    yue_zh = collections.defaultdict(list)

    def lines(name):
        with open(raw("gatitos", name), encoding="utf-8") as f:
            for line in f:
                if line.strip():
                    yield json.loads(line)

    for row in lines("yue_en.jsonl"):
        for src in row["src"].split(";"):
            src = script.norm(src.strip())
            if is_han_word(src):
                for t in row["trgs"]:
                    t = t.strip()
                    if en_ok(t) and t not in yue_en[src]:
                        yue_en[src].append(t)
    for row in lines("en_yue.jsonl"):
        en = row["src"].strip()
        if en_ok(en):
            for t in row["trgs"]:
                t = script.norm(t.strip())
                if is_han_word(t) and t not in en_yue[en]:
                    en_yue[en].append(t)
    for row in lines("yue_zh-Hant.jsonl"):
        for src in row["src"].split(";"):
            src = script.norm(src.strip())
            if is_han_word(src):
                for t in row["trgs"]:
                    t = script.norm(t.strip())
                    if is_han_word(t) and t != src and t not in yue_zh[src]:
                        yue_zh[src].append(t)
    return yue_en, en_yue, yue_zh


JYUTPING_SYLLABLE = re.compile(r"[a-z]+[1-6]?")


def read_kfcd(script):
    """開放粵語詞典（繁體粵拼版）：粵語詞 → 國語解釋裏的詞。

    檔是「詞, 音節…, [解釋]」攤平成的一個 JSON 陣列；解釋只在部份詞條有。
    只取解釋裏用「，」「、」「；」分開、每段是一至四個漢字的詞。
    """
    with zipfile.ZipFile(raw("kfcd", "cidian_zhyue-kfcd.zip")) as z:
        text = z.read("cidian_zhyue-ft-kfcd-yp-2021714.txt").decode("utf-8-sig")
    arr = json.loads(text[text.index('["'):])
    out = collections.defaultdict(list)
    k, n = 0, len(arr)
    while k < n:
        word = arr[k]
        k += 1
        while k < n and JYUTPING_SYLLABLE.fullmatch(arr[k]):
            k += 1
        exp = None
        if k < n and not JYUTPING_SYLLABLE.fullmatch(arr[k]) and (k + 1 == n or not JYUTPING_SYLLABLE.fullmatch(arr[k + 1])):
            exp = arr[k]
            k += 1
        if not exp:
            continue
        word = script.norm(word)
        if not is_han_word(word):
            continue
        for part in re.split(r"[，、；,;]", exp):
            part = script.norm(part.strip())
            if is_han_word(part) and 1 <= len(part) <= 4 and part != word and part not in out[word]:
                out[word].append(part)
    return out


CLDR_LOCALES = ("en", "ja", "zh-Hant-HK", "zh-Hant")


def cldr_names(locales=CLDR_LOCALES):
    """CLDR：(類別, 編號) → {locale: 名稱}。zh-Hant-HK 沒有的名稱用 zh-Hant（CLDR 的繼承）。"""

    def load(loc, name):
        with open(raw("cldr", f"{loc}-{name}.json"), encoding="utf-8") as f:
            return json.load(f)["main"][loc]

    names = collections.defaultdict(dict)
    for loc in locales:
        d = load(loc, "territories")["localeDisplayNames"]["territories"]
        for k, v in d.items():
            if "-alt-" not in k and not k.isdigit():
                names[("territory", k)][loc] = v
        d = load(loc, "languages")["localeDisplayNames"]["languages"]
        for k, v in d.items():
            if "-alt-" not in k:
                names[("language", k)][loc] = v
        d = load(loc, "currencies")["numbers"]["currencies"]
        for k, v in d.items():
            if isinstance(v, dict) and v.get("displayName"):
                names[("currency", k)][loc] = v["displayName"]
        d = load(loc, "units")["units"]["long"]
        for k, v in d.items():
            if isinstance(v, dict) and v.get("displayName"):
                names[("unit", k)][loc] = v["displayName"]
        greg = load(loc, "ca-gregorian")["dates"]["calendars"]["gregorian"]
        for k, v in greg["days"]["stand-alone"]["wide"].items():
            names[("day", k)][loc] = v
        for k, v in greg["months"]["stand-alone"]["wide"].items():
            names[("month", k)][loc] = v
        d = load(loc, "dateFields")["dates"]["fields"]
        for k, v in d.items():
            if "-" not in k and isinstance(v, dict) and v.get("displayName"):
                names[("field", k)][loc] = v["displayName"]
            for rel in ("-1", "0", "1"):
                if "-" not in k and isinstance(v, dict) and v.get(f"relative-type-{rel}"):
                    names[("relative", f"{k}{rel}")][loc] = v[f"relative-type-{rel}"]
    return names


def read_cldr():
    names = cldr_names()
    out = []
    for key in sorted(names):
        d = names[key]
        zh = d.get("zh-Hant-HK") or d.get("zh-Hant")
        if d.get("en") and d.get("ja") and zh:
            out.append((key[0], d["en"], zh, d["ja"]))
    return out


def read_unihan():
    """Unihan：繁體字 → 日本新字體（kJapaneseNewVariant），單字的英文解釋（kDefinition）。"""
    new = {}
    definition = {}
    with zipfile.ZipFile(raw("unihan", "Unihan.zip")) as z:
        for line in z.read("Unihan_Variants.txt").decode("utf-8").splitlines():
            cols = line.split("\t")
            if len(cols) == 3 and cols[1] == "kJapaneseNewVariant":
                a = chr(int(cols[0][2:], 16))
                b = chr(int(cols[2].split()[0].split("<")[0][2:], 16))
                new.setdefault(a, b)
        for line in z.read("Unihan_Readings.txt").decode("utf-8").splitlines():
            cols = line.split("\t")
            if len(cols) == 3 and cols[1] == "kDefinition":
                definition[chr(int(cols[0][2:], 16))] = cols[2]
    return new, definition


class JapaneseForms:
    """中文詞和日文詞的字形對應（同形詞）：繁體字轉日本新字體，反過來也一樣。

    先用 Unihan 的 kJapaneseNewVariant，再用 OpenCC 的 JPShinjitaiCharacters 補 Unihan 沒有的字
    （內→内、說→説 這類印刷字形）。OpenCC 的 JPShinjitaiPhrases 是改了用字的詞（預定→予定）。
    """

    def __init__(self, unihan_new, script):
        self.to_new = dict(unihan_new)
        to_old = collections.defaultdict(list)
        for line in open(raw("opencc", "JPShinjitaiCharacters.txt"), encoding="utf-8"):
            cols = line.rstrip("\n").split("\t")
            if len(cols) == 2 and len(cols[0]) == 1:
                for old in cols[1].split(" "):
                    if len(old) == 1:
                        self.to_new.setdefault(old, cols[0])
        for old, newc in sorted(self.to_new.items()):
            to_old[newc].append(old)
        self.to_old = dict(to_old)
        self.phrase_new = {}
        self.phrase_old = {}
        for line in open(raw("opencc", "JPShinjitaiPhrases.txt"), encoding="utf-8"):
            cols = line.rstrip("\n").split("\t")
            if len(cols) == 2 and not cols[0].startswith("#"):
                for old in cols[1].split(" "):
                    self.phrase_new.setdefault(old, cols[0])
                    self.phrase_old.setdefault(cols[0], old)
        self.script = script

    def japanese(self, zh):
        """中文詞的日本字形。"""
        if zh in self.phrase_new:
            return self.phrase_new[zh]
        return "".join(self.to_new.get(c, c) for c in zh)

    def chinese(self, ja, freq):
        """日文詞（只有漢字的）可能的中文寫法，要是 freq.tsv 有的詞。"""
        if not is_han_word(ja.replace("々", "")):
            return []
        chars = []
        for i, c in enumerate(ja):
            if c == "々" and i:
                c = ja[i - 1]
            chars.append(c)
        ja = "".join(chars)
        out = []
        if ja in self.phrase_old:
            out.append(self.script.norm(self.phrase_old[ja]))
        options = [[c] + self.to_old.get(c, []) for c in ja]
        combos = [""]
        for opts in options:
            combos = [a + b for a in combos for b in opts][:64]
        for c in combos:
            c = self.script.norm(c)
            if c in freq and c not in out:
                out.append(c)
        return out


# ---------- 自己的資料和產生了的表 ----------


def read_freq():
    return {r[0]: float(r[1]) for r in read_tsv(os.path.join(TSV, "freq.tsv"))}


def read_english():
    """english.tsv：寫法 → 次數；小寫的鍵 → 各寫法（常用的先）。"""
    counts = {}
    forms = collections.defaultdict(list)
    for word, n in read_tsv(os.path.join(TSV, "english.tsv")):
        counts[word] = float(n)
        forms[word.replace("'", "").lower()].append(word)
    return counts, forms


def read_ja_words():
    """ja_words.tsv：表記 → 最低的成本；表記 → 品詞 id 的集合。"""
    cost = {}
    pos = collections.defaultdict(set)
    for _, left, right, c, surface in read_tsv(os.path.join(TSV, "ja_words.tsv")):
        c = int(c)
        if c < cost.get(surface, 10**9):
            cost[surface] = c
        pos[surface].add(int(left))
    return cost, pos


def read_ja_pos():
    return {int(r[0]): r[1] for r in read_tsv(os.path.join(TSV, "ja_pos.tsv"))}


def read_own():
    """translations.tsv 和 places.tsv：英文鍵 → 中文（最常用的先）；地名的鍵；鍵是不是只寫了「-」（不出中文）。"""
    table = {}
    dash = {}
    for name in ("translations.tsv", "places.tsv"):
        for key, value in read_tsv(own(name)):
            if value == "-":
                dash.setdefault(key, True)
                continue
            dash[key] = False
            words = table.setdefault(key, [])
            for w in value.split(" "):
                if w and w not in words:
                    words.append(w)
    places = {key for key, _ in read_tsv(own("places.tsv"))}
    return table, places, dash


def read_fixes():
    """translation-fixes.tsv：(表, 詞, 做法, [翻譯…])。格式見 data/README.md。"""
    out = []
    path = own(FIXES)
    if not os.path.exists(path):
        return out
    for cols in read_tsv(path):
        if len(cols) < 3 or cols[0] + ".tsv" not in TABLES or cols[2] not in ("=", "+", "-"):
            raise SystemExit(f"{FIXES} 的格式不對：{cols}")
        values = [c.strip() for c in cols[3:] if c.strip()]
        if cols[2] != "-" and not values:
            raise SystemExit(f"{FIXES}：{cols[1]} 沒有翻譯")
        out.append((cols[0], cols[1], cols[2], values))
    return out


def held_out(word):
    """量度時留起不用的自己的詞：按詞的 sha256 分，約五分之一。"""
    return hashlib.sha256(word.encode("utf-8")).digest()[0] % 5 == 0


# ---------- 排次序 ----------


def top(scores, limit=MAX_TRANSLATIONS, floor=0.04):
    """分數由高到低，同分按寫法；低過第一個的 floor 倍的不要。"""
    ranked = sorted(scores.items(), key=lambda kv: (-kv[1], kv[0]))
    if not ranked or ranked[0][1] <= 0:
        return []
    best = ranked[0][1]
    return [w for w, s in ranked if s >= best * floor][:limit]


class Builder:
    def __init__(self, script, exclude_own=None):
        """exclude_own：量度時不用的自己的詞（中文）。"""
        self.script = script
        self.freq = read_freq()
        self.english, self.english_forms = read_english()
        self.ja_cost, self.ja_pos_ids = read_ja_words()
        self.ja_pos = read_ja_pos()
        self.wn = WordNet(script)
        self.yue_en, self.en_yue, self.yue_zh = read_gatitos(script)
        self.kfcd = read_kfcd(script)
        self.cldr = read_cldr()
        unihan_new, self.definition = read_unihan()
        self.forms = JapaneseForms(unihan_new, script)
        own_table, self.places, self.own_dash = read_own()
        self.en2zh = {r[0] for r in read_tsv(os.path.join(TSV, "en2zh.tsv"))}
        self.exclude = exclude_own or set()
        # 自己的表反過來：中文 → [(英文鍵, 中文在該行的位置)]
        self.own_rev = collections.defaultdict(list)
        self.own_en = {}
        for key in sorted(own_table):
            words = [w for w in own_table[key] if w not in self.exclude]
            self.own_en[key] = words
            for i, w in enumerate(own_table[key]):
                if w in self.exclude:
                    continue
                w = script.norm(w)
                self.own_rev[w].append((key, i))
        # GATITOS 的英文 → 粵語詞，反過來查
        self.en_yue_index = collections.defaultdict(list)
        for e in sorted(self.en_yue):
            for w in self.en_yue[e]:
                if e not in self.en_yue_index[w]:
                    self.en_yue_index[w].append(e)
        # 粵語詞 → 書面語詞（只要書面語詞在 WordNet 或 GATITOS 有翻譯）
        self.bridge = collections.defaultdict(list)
        for table in (self.yue_zh, self.kfcd):
            for w in sorted(table):
                for m in table[w]:
                    if m != w and (m in self.wn.zh_syn or m in self.yue_en) and m not in self.bridge[w]:
                        self.bridge[w].append(m)
        self.load_labels()
        # places.tsv 的中文地名和它們的日本字形（千葉、鹿兒島→鹿児島），用來收日文的地名
        self.place_zh = set()
        for key in sorted(self.places):
            for w in own_table.get(key, []):
                self.place_zh.add(script.norm(w))
        self.place_ja = {self.forms.japanese(w) for w in self.place_zh}

    # ----- 專有名詞和 CLDR -----

    def load_labels(self):
        """Wikidata 和 CLDR 的名稱：中文 → {英文: 分}、中文 → {日文: 分}、日文 → {中文: 分}、日文 → {英文: 分}。"""
        self.label_en = collections.defaultdict(dict)
        self.label_ja = collections.defaultdict(dict)
        self.label_ja_zh = collections.defaultdict(dict)
        self.label_ja_en = collections.defaultdict(dict)
        self.label_en_ja = collections.defaultdict(dict)  # 英文的鍵（小寫字母）→ {日文: 分}

        def add(table, key, value, weight):
            table[key][value] = max(table[key].get(value, 0.0), weight)

        for kind, en, zh, ja in self.cldr:
            zh = self.script.norm(zh)
            if not is_han_word(zh) or self.script.has_simplified(zh) or kind == "month":
                continue
            weight = 4.0 if len(zh) > 1 else 1.0
            if kind == "unit":
                weight = 1.0  # 單位名稱多數是普通字（米、克），只當候選
            if en_ok(en):
                add(self.label_en, zh, en, weight)
                if ja_ok(ja):
                    add(self.label_ja_en, ja, en, weight)
                    add(self.label_en_ja, english_key(en), ja, weight)
            if ja_ok(ja):
                add(self.label_ja, zh, ja, weight)
                add(self.label_ja_zh, ja, zh, weight)
        for en, zh, ja, sitelinks in wikidata_names(self.script):
            weight = 1.0 + math.log10(sitelinks)
            if en:
                add(self.label_en, zh, en, weight)
            if ja:
                add(self.label_ja, zh, ja, weight)
                add(self.label_ja_zh, ja, zh, weight)
                if en:
                    add(self.label_ja_en, ja, en, weight)
                    add(self.label_en_ja, english_key(en), ja, weight)

    # ----- 英文 -----

    def en_count(self, word):
        """英文的次數（大約每百萬字）；幾個字的詞用最少見的一個字，再打個折。"""
        if " " in word or "-" in word:
            parts = [p for p in re.split(r"[ \-]", word) if p]
            return min(self.en_count(p) for p in parts) * 0.3 if parts else 0.0
        n = self.english.get(word)
        if n is None:
            forms = self.english_forms.get(word.replace("'", "").lower(), [])
            n = max((self.english[f] for f in forms), default=0.0) * 0.5
        return n

    def en_factor(self, word):
        """常用程度：每百萬字 0.01 次 → 1，1 次 → 3，100 次 → 5，最少 0.5。"""
        return max(0.5, math.log10(self.en_count(word) + 0.01) + 3)

    def zh_factor(self, word):
        """中文詞的常用程度，同一個刻度（freq.tsv 的下限 0.05 → 1.7）。"""
        return max(0.5, math.log10(self.freq.get(word, 0.0) + 0.01) + 3)

    def ja_factor(self, word):
        """日文詞的常用程度：Mozc 的成本 4000 → 1，每低 4000 乘 e。Mozc 沒有的詞當作 8000。

        斜率是按人手更正量出來的：成本差得太重（每 800 乘 e）會令「計、社、浦」這類成本低的單字壓過正確的詞。"""
        return math.exp(-(self.ja_cost.get(word, 8000) - 4000) / 4000)

    def own_form(self, key, zh):
        """自己的表的英文鍵是小寫：大小寫照 WordNet 裏這個中文詞的 synset，否則照 english.tsv。"""
        for s in sorted(self.wn.zh_syn.get(zh, ())):
            for e in self.wn.en.get(s, {}):
                if e.lower() == key:
                    return e
        forms = self.english_forms.get(key, [])
        if not forms:
            # places.tsv 的鍵是連寫的拼音（tsimshatsui），還原不到正確的寫法，不用
            return None if key in self.places else key
        best = max(self.english[f] for f in forms)
        if key in self.english and self.english[key] >= best * 0.1:
            return key
        return forms[0]

    # ----- 中文 → 英文 -----

    def zh_en_scores(self, w):
        """中文詞 w 由來源得到的英文候選和分數（不含自己的表）。"""
        scores = collections.defaultdict(float)
        for s in sorted(self.wn.zh_syn.get(w, ())):
            for e, (n, count) in sorted(self.wn.en.get(s, {}).items()):
                # 這個 synset 是英文字的第幾個意思：第一個意思最可信
                scores[e] += (0.6 + 1.0 / max(n, 1)) * (1 + 0.15 * math.log1p(count))
        for i, e in enumerate(self.yue_en.get(w, [])):
            scores[e] += 3.0 / (1 + i)
        for e in self.en_yue_index.get(w, ()):
            scores[e] += 1.5
        for e, weight in sorted(self.label_en.get(w, {}).items()):
            scores[e] += weight
        if not scores:
            # 粵語詞經書面語詞（開放粵語詞典、GATITOS）
            for m in self.bridge.get(w, ()):
                for s in sorted(self.wn.zh_syn.get(m, ())):
                    for e, (n, count) in sorted(self.wn.en.get(s, {}).items()):
                        scores[e] += 0.5 * (0.6 + 1.0 / max(n, 1))
                for i, e in enumerate(self.yue_en.get(m, [])):
                    scores[e] += 1.0 / (1 + i)
        chars = set(w)
        for e in list(scores):
            scores[e] *= self.en_factor(e)
            own_zh = self.own_en.get(e.lower())
            if not own_zh:
                scores[e] *= 0.5  # 不在自己的英文字表（約一萬個常用字）的字，多數是冷僻的同義詞
            elif any(chars & set(c) for c in own_zh[:3]):
                scores[e] *= 1.5  # 自己的表譯這個英文字時用了 w 的字
            if " " in e:
                scores[e] *= 0.5
        return scores

    def zh2en(self, w, use_own=True):
        scores = self.zh_en_scores(w)
        ranked = top(scores)
        if use_own and self.own_rev.get(w):
            own_scores = {}
            for key, pos in self.own_rev[w]:
                e = self.own_form(key, w)
                if e is None:
                    continue
                support = scores.get(e, 0.0) + scores.get(e.lower(), 0.0)
                own_scores[e] = max(own_scores.get(e, 0.0), (3.0 / (1 + pos)) * self.en_factor(e) + support)
            first = top(own_scores, floor=0.0)
            seen = {f.lower() for f in first}
            ranked = (first + [e for e in ranked if e.lower() not in seen])[:MAX_TRANSLATIONS]
        if not ranked and len(w) == 1 and w in self.definition:
            ranked = unihan_english(self.definition[w])
        return ranked

    # ----- 中文 → 日文 -----

    def zh2ja(self, w, english):
        """english：w 已排好的英文。英文排得前的意思（synset）權重高，用來在幾個意思之間揀。"""
        en_rank = [e.lower() for e in english[:5]]
        bonus = (3.0, 1.5, 0.7, 0.5, 0.5)
        scores = collections.defaultdict(float)
        homo = self.forms.japanese(w)
        best_weight = 0.0
        for s in sorted(self.wn.zh_syn.get(w, ())):
            names = {e.lower() for e in self.wn.en.get(s, {})}
            weight = 1.0 + max((bonus[i] for i, e in enumerate(en_rank) if e in names), default=0.0)
            best_weight = max(best_weight, weight)
            for j, count in sorted(self.wn.ja.get(s, {}).items()):
                scores[j] += weight * self.ja_factor(j) * (1 + 0.2 * math.log1p(count))
        if homo in scores:
            scores[homo] *= 5.0
        elif homo in self.wn.ja_syn and homo in self.ja_cost:
            # 同形的日文詞不在同一個意思：它的英文和 w 的英文有相同的才收，排在後面
            ja_en = {e.lower() for s in self.wn.ja_syn[homo] for e in self.wn.en.get(s, {})}
            if ja_en & set(en_rank[:3]):
                scores[homo] += 0.5 * self.ja_factor(homo)
        word_pos = {s[-1] for s in self.wn.zh_syn.get(w, ())}
        if not scores and len(w) > 1:
            # 經英文轉一手：w 的頭兩個英文的第一個意思。WordNet 有這個中文詞時詞類要相同，沒有就不限
            # （限了的話「兒子、尤其」都沒有日文；按人手更正量過，不限的準確程度相若）。單字不轉（I 的第一個意思是碘）。
            for i, e in enumerate(en_rank[:2]):
                for s in sorted(self.wn.en_syn.get(e, ())):
                    if word_pos and s[-1] not in word_pos:
                        continue
                    first = any(n == 1 for name, (n, _) in self.wn.en.get(s, {}).items() if name.lower() == e)
                    if first:
                        for j, count in sorted(self.wn.ja.get(s, {}).items()):
                            scores[j] += (0.5 / (1 + i)) * self.ja_factor(j)
        for j, weight in sorted(self.label_ja.get(w, {}).items()):
            scores[j] += weight * max(1.0, self.ja_factor(j)) * max(best_weight, 1.0)
        return scores


    # ----- 日文 → 中文、英文 -----

    def ja_synsets(self, j, homos):
        """日文詞的各個意思和權重：語料次數高的、同一個意思裏有同形中文詞的，權重高。"""
        out = []
        for s in sorted(self.wn.ja_syn.get(j, ())):
            count = self.wn.ja.get(s, {}).get(j, 0)
            zh = self.wn.zh.get(s, {})
            weight = 1.0 + 0.5 * math.log1p(count) + (1.5 if any(h in zh for h in homos) else 0.0)
            out.append((s, weight))
        return out

    def ja2zh(self, j, zh2ja):
        """zh2ja：已排好的中文 → 日文表，用來互相印證。"""
        homos = self.forms.chinese(j, self.freq)
        syns = self.ja_synsets(j, homos)
        scores = collections.defaultdict(float)
        for s, weight in syns:
            for c, tag in sorted(self.wn.zh.get(s, {}).items()):
                if c not in self.freq:
                    continue
                local = 1.3 if (tag == "yue" or c in self.own_rev or c in self.yue_en) else 1.0
                scores[c] += weight * self.zh_factor(c) * local
        english = self.ja_english_scores(j, syns)
        en_top = [e.lower() for e in top(english, limit=3)]
        for h in homos:
            if h in scores:
                scores[h] *= 5.0
            else:
                # 同形的中文詞不在同一個意思：它的英文和 j 的英文有相同的才收
                h_en = {e.lower() for s in self.wn.zh_syn.get(h, ()) for e in self.wn.en.get(s, {})}
                h_en |= {k for k, _ in self.own_rev.get(h, ())}
                if h_en & set(en_top):
                    scores[h] += 1.0 * self.zh_factor(h)
                elif not syns and h in self.place_zh:
                    scores[h] += 1.0 * self.zh_factor(h)  # 地名（places.tsv）：日本的地名寫法相同
        # 經英文查自己的表：得到的是香港的說法
        for i, e in enumerate(en_top[:2]):
            for p, c in enumerate(self.own_en.get(e, [])[:3]):
                if c in self.freq:
                    scores[c] += (2.0 / (1 + i)) / (1 + p) * self.zh_factor(c)
        for c, weight in sorted(self.label_ja_zh.get(j, {}).items()):
            if c in self.freq:
                scores[c] += weight * self.zh_factor(c)
        for c in list(scores):
            back = zh2ja.get(c, [])
            if back[:1] == [j]:
                scores[c] *= 2.0
            elif j in back[:3]:
                scores[c] *= 1.3
        return scores

    def ja_english_scores(self, j, syns):
        scores = collections.defaultdict(float)
        for s, weight in syns:
            for e, (n, count) in sorted(self.wn.en.get(s, {}).items()):
                scores[e] += weight * (0.6 + 1.0 / max(n, 1)) * (1 + 0.15 * math.log1p(count))
        for e in list(scores):
            scores[e] *= self.en_factor(e)
        return scores

    def ja2en(self, j, chinese, zh2en):
        """chinese：j 已排好的中文；zh2en：中文 → 英文表。經中文得到的英文用來互相印證。"""
        homos = self.forms.chinese(j, self.freq)
        scores = self.ja_english_scores(j, self.ja_synsets(j, homos))
        best = max(scores.values(), default=0.0)
        for i, c in enumerate(chinese[:2]):
            for p, e in enumerate(zh2en.get(c, [])[:3]):
                if best:
                    if e in scores:
                        scores[e] += best * (0.5 / (1 + i)) / (1 + p)
                else:
                    # WordNet 沒有英文：用中文的英文
                    scores[e] += (1.0 / (1 + i)) / (1 + p) * self.en_factor(e)
        for e, weight in sorted(self.label_ja_en.get(j, {}).items()):
            scores[e] += weight * self.en_factor(e) * (best / 5 if best else 1.0)
        return scores


    # ----- 英文 → 日文 -----

    def en_keys(self):
        """en2ja 的鍵：english.tsv 每個字的鍵（小寫字母，撇號不算），加 en2zh.tsv 的鍵（連寫的專有名詞）。
        自己的表寫明「-」（不出中文的虛詞：the、of）的不要，單一個字母也不要。"""
        keys = set(self.english_forms) | set(self.en2zh)
        return sorted(k for k in keys if len(k) > 1 and self.own_dash.get(k) is not True)

    def en2ja(self, key, ja2en, zh2ja):
        """英文的鍵 → 日文的分數。ja2en、zh2ja：已排好的表，用來互相印證。

        WordNet 這個英文字的每個意思：第一個意思最可信（0.6 + 1 ÷ 第幾個意思），語料次數高的加分；
        日文按 Mozc 的成本和 Japanese WordNet 的次數。自己的表這個英文字的中文在 zh2ja 的第一個日文乘 3、
        頭三個乘 1.5（得到的是香港人用這個英文字的意思：input 是入力，不是輸入）；ja2en 反過來第一個是它的乘 2，
        頭三個乘 1.3。CLDR 和 Wikidata 的名字另加分。"""
        scores = collections.defaultdict(float)
        forms = self.english_forms.get(key, [])
        usual = forms[0] if forms else key
        lowers = {f.lower() for f in forms} | {key}
        for low in sorted(lowers):
            for s in sorted(self.wn.en_syn.get(low, ())):
                entry = next(((e, n, c) for e, (n, c) in self.wn.en.get(s, {}).items() if e.lower() == low), None)
                if entry is None:
                    continue
                e, n, count = entry
                weight = (0.6 + 1.0 / max(n, 1)) * (1 + 0.15 * math.log1p(count))
                if e[:1].isupper() and not usual[:1].isupper():
                    weight *= 0.2  # 平時小寫的字的大楷意思：He 是氦、May 是五月、Me 是緬因州
                for j, jcount in sorted(self.wn.ja.get(s, {}).items()):
                    if j in self.ja_cost:
                        scores[j] += weight * self.ja_factor(j) * (1 + 0.2 * math.log1p(jcount))
        best = max(scores.values(), default=0.0)
        supported = set()
        for c in self.own_en.get(key, [])[:3]:
            back = zh2ja.get(c, [])
            for p, j in enumerate(back[:3]):
                supported.add(j)
                if j in scores:
                    scores[j] *= 5.0 if p == 0 else 2.0
                elif j in self.ja_cost:
                    # WordNet 沒有：經自己的表的中文取日文（mtr → 港鐵 → MTR）
                    scores[j] += (1.0 / (1 + p)) * self.ja_factor(j) * (best / 3 if best else 1.0)
        for j in list(scores):
            back = [e.lower() for e in ja2en.get(j, [])]
            if back[:1] == [key] or (back[:1] and back[0] in lowers):
                scores[j] *= 2.0
                supported.add(j)
            elif lowers & set(back[:3]):
                scores[j] *= 1.3
                supported.add(j)
        for j, weight in sorted(self.label_en_ja.get(key, {}).items()):
            scores[j] += weight * max(1.0, self.ja_factor(j)) * (best / 5 if best else 1.0)
            supported.add(j)
        if self.en_count(usual) >= 200:
            # 最常用的幾百個字（in、he、can、will）：WordNet 給的多數是冷僻的意思（銦、氦、罐、意志），
            # 只留自己的表、ja2en 或名稱印證過的日文
            scores = {j: v for j, v in scores.items() if j in supported}
        return scores


def unihan_english(text):
    """Unihan 的 kDefinition 只取短的、像一個詞的部份（surname、variant 一類不要）。"""
    out = []
    for part in re.split(r"[;,]", text):
        part = re.sub(r"\(.*?\)", "", part).strip()
        part = re.sub(r"^(?:to|a|an|the) ", "", part)
        if not part or "surname" in part or "variant" in part or "radical" in part or "same as" in part:
            continue
        if en_ok(part) and len(part.split()) <= 2 and part not in out:
            out.append(part)
    return out[:2]


def wikidata_names(script):
    """Wikidata 已揀的項目（和 en2zh.tsv 同一批）的英文名、中文名和日文名：[(英文或 None, 中文, 日文或 None, sitelinks)]。

    中文名的取捨和 wikidata.names() 相同。英文名要有大楷（全小寫的是普通名詞）。
    日文名來自 labels_ja.jsonl；含括號、逗號的不要。
    """
    import wikidata

    chosen = wikidata.selected(wikidata.read_items(), wikidata.read_classes())
    ja_labels = wikidata.read_ja() if os.path.exists(os.path.join(wikidata.DIR, wikidata.JA_FILE)) else {}
    out = []
    for entity in wikidata.read_labels():
        qid = entity["id"]
        if qid not in chosen:
            continue
        labels = entity["labels"]
        zh = None
        for lang in ("zh-hk", "yue", "zh-hant"):
            if lang in labels:
                zh = wikidata.chinese_name(labels[lang], script.norm)
                if zh and not script.has_simplified(zh):
                    break
                zh = None
        if zh is None and "zh" in labels:
            zh = wikidata.chinese_name(labels["zh"], script.to_trad)
            if zh and script.has_simplified(zh):
                zh = None
        if zh is None or "·" in zh:
            continue
        en = labels.get("en") or labels.get("mul")
        if not en or not any(c.isupper() for c in en) or not en_ok(en):
            en = None
        ja = ja_labels.get(qid)
        if ja is not None:
            ja = ja.strip()
            if not JA_NAME.fullmatch(ja) or not (HAS_KANA.search(ja) or any(is_han_char(c) for c in ja)):
                ja = None
        if en or ja:
            out.append((en, zh, ja, chosen[qid][0]))
    out.sort(key=lambda r: (r[1], -r[3], r[0] or "", r[2] or ""))
    return out


# ---------- 產生五張表 ----------


def valid_translation(name, value, script):
    """表的翻譯要是哪一種文字：英文、繁體香港用字的中文、日文。"""
    target = name[3:5]
    if target == "en":
        return en_ok(value)
    if target == "zh":
        return is_han_word(value) and not script.has_simplified(value)
    return JA_NAME.fullmatch(value) is not None and not value.isascii()


def apply_fixes(table, name, fixes, valid_key, script):
    """按 translation-fixes.tsv 改一張表。回傳用了幾條。"""
    used = 0
    for which, key, op, values in fixes:
        if which != name:
            continue
        if not valid_key(key):
            raise SystemExit(f"{FIXES}：{name} 的「{key}」不是打得出的詞（中文要在 freq.tsv，日文要在 ja_words.tsv）")
        bad = [v for v in values if not valid_translation(name, v, script)]
        if bad:
            raise SystemExit(f"{FIXES}：{name} 的「{key}」有不合格的翻譯 {bad}")
        current = table.get(key, [])
        if op == "=":
            new = list(values)
        elif op == "+":
            new = list(values) + [v for v in current if v not in values]
        else:
            new = [v for v in current if v not in values] if values else []
        new = new[:MAX_TRANSLATIONS]
        if new:
            table[key] = new
        else:
            table.pop(key, None)
        used += 1
    return used


def make_tables(b, fixes, use_own=True):
    """回傳五張表（詞 → 翻譯）和統計。"""
    zh_words = sorted(w for w in b.freq if is_han_word(w))
    stats = {}
    zh2en = {}
    for w in zh_words:
        en = b.zh2en(w, use_own=use_own)
        if en:
            zh2en[w] = en
    stats["zh2en 人手更正"] = apply_fixes(zh2en, "zh2en", fixes, lambda k: k in b.freq, b.script)
    zh2ja = {}
    for w in zh_words:
        ja = top(b.zh2ja(w, zh2en.get(w, [])))
        if ja:
            zh2ja[w] = ja
    stats["zh2ja 人手更正"] = apply_fixes(zh2ja, "zh2ja", fixes, lambda k: k in b.freq, b.script)
    ja_words = sorted((set(b.wn.ja_syn) | set(b.label_ja_zh) | set(b.label_ja_en) | b.place_ja) & set(b.ja_cost))
    ja2zh = {}
    for j in ja_words:
        zh = top(b.ja2zh(j, zh2ja))
        if zh:
            ja2zh[j] = zh
    stats["ja2zh 人手更正"] = apply_fixes(ja2zh, "ja2zh", fixes, lambda k: k in b.ja_cost, b.script)
    ja2en = {}
    for j in sorted(set(ja_words) | set(ja2zh)):
        en = top(b.ja2en(j, ja2zh.get(j, []), zh2en))
        if en:
            ja2en[j] = en
    stats["ja2en 人手更正"] = apply_fixes(ja2en, "ja2en", fixes, lambda k: k in b.ja_cost, b.script)
    en_keys = b.en_keys()
    en2ja = {}
    for key in en_keys:
        ja = top(b.en2ja(key, ja2en, zh2ja))
        if ja:
            en2ja[key] = ja
    en_key_set = set(en_keys)
    stats["en2ja 人手更正"] = apply_fixes(en2ja, "en2ja", fixes, lambda k: k in en_key_set, b.script)
    return {"zh2en.tsv": zh2en, "zh2ja.tsv": zh2ja, "ja2zh.tsv": ja2zh, "ja2en.tsv": ja2en, "en2ja.tsv": en2ja}, stats


# All five tables share the English keys, Chinese vocabulary filters and
# Cantonese bridges, directly or through the reverse translation rankings.
TRANSLATION_INPUTS = ("own", "ecdict", "aosp-latinime", "jieba", "gatitos", "kfcd")
SOURCES = {
    "zh2en.tsv": TRANSLATION_INPUTS + ("omw-en", "cow", "cantonese-wordnet", "cldr", "wikidata", "unihan", "opencc"),
    "zh2ja.tsv": TRANSLATION_INPUTS + ("wnja", "omw-en", "cow", "cantonese-wordnet", "cldr", "wikidata", "unihan", "opencc"),
    "ja2zh.tsv": TRANSLATION_INPUTS + ("wnja", "omw-en", "cow", "cantonese-wordnet", "cldr", "wikidata", "unihan", "opencc"),
    "ja2en.tsv": TRANSLATION_INPUTS + ("wnja", "omw-en", "cow", "cantonese-wordnet", "cldr", "wikidata", "unihan", "opencc"),
    "en2ja.tsv": TRANSLATION_INPUTS + ("wnja", "omw-en", "cow", "cantonese-wordnet", "cldr", "wikidata", "unihan", "opencc"),
}
COLUMNS = {
    "zh2en.tsv": "# 中文詞<Tab>英文…（最好的先，最多 5 個）",
    "zh2ja.tsv": "# 中文詞<Tab>日文…（最好的先，最多 5 個）",
    "ja2zh.tsv": "# 日文詞<Tab>中文…（最好的先，最多 5 個）",
    "ja2en.tsv": "# 日文詞<Tab>英文…（最好的先，最多 5 個）",
    "en2ja.tsv": "# 英文字的鍵（小寫字母，撇號不算）<Tab>日文…（最好的先，最多 5 個）",
}


def build_translation(script):
    """build.py 叫這個：產生五張表。回傳 [(表, 行數, 說明)]。"""
    b = Builder(script)
    fixes = read_fixes()
    tables, stats = make_tables(b, fixes)
    report = []
    for name in TABLES:
        rows = ((k, *v) for k, v in sorted(tables[name].items()))
        n = write_tsv(name, source_header(*SOURCES[name]) + [COLUMNS[name]], rows)
        key = name[:-4] + " 人手更正"
        report.append((name, n, f"用了 {stats[key]} 條人手更正"))
    return report


# ---------- 量度：自己那個英文排第一的比率 ----------


def baseline_rank(b, w):
    """研究報告試驗用的排法：只用 WordNet，英文按 sense 次序，再按字頻。"""
    best = {}
    for s in b.wn.zh_syn.get(w, ()):
        for e, (n, _) in b.wn.en.get(s, {}).items():
            best[e] = min(best.get(e, 99), n or 99)
    return [e for e, _ in sorted(best.items(), key=lambda kv: (kv[1], -b.en_count(kv[0]), kv[0]))]


def measure(script):
    """自己的表約五分之一的中文詞留起不用，看其餘來源排出的第一個英文是不是自己的表有的。"""
    own_table, _, _ = read_own()
    own_words = collections.defaultdict(set)
    for key, words in own_table.items():
        for w in words:
            own_words[script.norm(w)].add(key)
    excluded = {w for w in own_words if held_out(w)}
    b = Builder(script, exclude_own=excluded)
    freq_rank = {w: i for i, w in enumerate(sorted(b.freq, key=lambda w: (-b.freq[w], w)))}
    results = collections.defaultdict(lambda: [0, 0, 0, 0])  # 組別 → [詞數, 第一個對, 頭三個有, 基準第一個對]
    for w in sorted(excluded):
        if w not in b.freq:
            continue
        base = baseline_rank(b, w)
        if not base:
            continue
        mine = b.zh2en(w, use_own=False)
        want = own_words[w]
        groups = ["全部"] + (["最常用的 5,000 個字詞之內"] if freq_rank[w] < 5000 else [])
        for g in groups:
            r = results[g]
            r[0] += 1
            r[1] += bool(mine) and mine[0].lower() in want
            r[2] += any(e.lower() in want for e in mine[:3])
            r[3] += base[0].lower() in want
    for g, (n, first, top3, base) in results.items():
        print(f"{g}：{n} 個詞（自己的表和 WordNet 都有英文，自己的表留起不用）")
        print(f"  基準（只用 WordNet，按 sense 次序和字頻）第一個是自己的表有的：{base / n:.1%}")
        print(f"  現在的排法第一個是自己的表有的：{first / n:.1%}；頭三個之內有：{top3 / n:.1%}")


if __name__ == "__main__":
    import lexicon
    import tables as _tables

    if "--measure" in sys.argv:
        measure(lexicon.local_script(_tables.own_chars()))
    else:
        print(__doc__)


# ---------- 檢查（check.py 叫） ----------

ALLOWED_LICENSES = ("MIT", "Apache-2.0", "BSD", "CC0", "CC-BY-3.0", "CC-BY-4.0", "Unicode", "WordNet")
ROWS = {  # 每張表的行數要在這個範圍
    "zh2en.tsv": (40000, 150000),
    "zh2ja.tsv": (20000, 120000),
    "ja2zh.tsv": (20000, 120000),
    "ja2en.tsv": (25000, 150000),
    "en2ja.tsv": (20000, 150000),
}
SPOT = [  # (表, 詞, 第一個翻譯可以是哪些)
    ("zh2en.tsv", "輸入", ("input",)),
    ("zh2ja.tsv", "輸入", ("入力",)),
    ("zh2en.tsv", "圖書館", ("library",)),
    ("zh2ja.tsv", "圖書館", ("図書館",)),
    ("zh2en.tsv", "電腦", ("computer",)),
    ("zh2ja.tsv", "電腦", ("コンピューター", "パソコン")),
    ("zh2en.tsv", "多謝", ("thank you",)),
    ("zh2ja.tsv", "多謝", ("ありがとう",)),
    ("zh2en.tsv", "港鐵", ("MTR",)),
    ("zh2en.tsv", "東京", ("Tokyo",)),
    ("ja2zh.tsv", "日本語", ("日語", "日文")),
    ("ja2zh.tsv", "入力", ("輸入",)),
    ("ja2en.tsv", "入力", ("input",)),
    ("ja2zh.tsv", "ありがとう", ("多謝", "謝謝")),
    ("zh2en.tsv", "的士", ("taxi",)),
    ("zh2en.tsv", "返工", ("go to work",)),
    ("zh2ja.tsv", "手機", ("携帯電話", "スマホ")),
]


def check_translation(check, script, freq, ja_surfaces, english_keys):
    """五張表的格式、行數、用字、來源的授權和抽查。freq：freq.tsv 的詞；ja_surfaces：ja_words.tsv 的表記；
    english_keys：english.tsv 和 en2zh.tsv 的鍵。"""
    import tomllib

    from common import SOURCES as SOURCES_TOML

    with open(SOURCES_TOML, "rb") as f:
        licences = {s["name"]: s["license"] for s in tomllib.load(f)["source"]}
    tables = {}
    for name in TABLES:
        path = os.path.join(TSV, name)
        if not os.path.exists(path):
            check(False, f"缺 {name}")
            continue
        with open(path, "rb") as f:
            data = f.read()
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError:
            check(False, f"{name}：不是 UTF-8")
            continue
        check("\r" not in text and text.endswith("\n"), f"{name}：行尾要是 LF，檔尾要有換行")
        rows = []
        sources = []
        for line in text.split("\n")[:-1]:
            if line.startswith("# 來源："):
                sources.append(line[len("# 來源："):])
            elif not line.startswith("#"):
                rows.append(line.split("\t"))
        # 來源：表頭列出的每一份都要是可收的授權（不可以有 CC BY-SA、NC、GPL 的資料）
        bad_sources = []
        for src in sources:
            if src.startswith("data/own"):
                continue
            hit = [lic for nm, lic in licences.items() if src.startswith(nm + "，")]
            if not hit or not any(a in hit[0] for a in ALLOWED_LICENSES) or any(x in hit[0] for x in ("SA", "NC", "GPL")):
                bad_sources.append(src[:40])
        check(sources and not bad_sources, f"{name}：表頭的來源有授權不合格或不明的：{bad_sources}")
        low, high = ROWS[name]
        check(low <= len(rows) <= high, f"{name}：{len(rows)} 行，不在 {low} 至 {high} 之間")
        bad = [r for r in rows if len(r) < 2 or len(r) > MAX_TRANSLATIONS + 1 or any(c == "" or c != c.strip() for c in r)]
        check(not bad, f"{name}：{len(bad)} 行欄數不對、有空欄或多餘的空白，例如 {bad[:3]}")
        keys = [r[0] for r in rows]
        check(len(set(keys)) == len(keys), f"{name}：有重複的詞")
        dup = [r for r in rows if len(set(r[1:])) != len(r) - 1]
        check(not dup, f"{name}：{len(dup)} 行有重複的翻譯，例如 {dup[:3]}")
        if name.startswith("zh"):
            off = [k for k in keys if k not in freq]
            check(not off, f"{name}：{len(off)} 個詞不在 freq.tsv，例如 {off[:5]}")
        elif name.startswith("en"):
            off = [k for k in keys if k not in english_keys or not LOWER_KEY.fullmatch(k)]
            check(not off, f"{name}：{len(off)} 個鍵不是 english.tsv 或 en2zh.tsv 的鍵，例如 {off[:5]}")
        else:
            off = [k for k in keys if k not in ja_surfaces]
            check(not off, f"{name}：{len(off)} 個詞不在 ja_words.tsv，例如 {off[:5]}")
        wrong = [(r[0], v) for r in rows for v in r[1:] if not valid_translation(name, v, script)]
        target = {"en": "英文", "zh": "繁體香港用字的中文（不可以有簡體字）", "ja": "日文"}[name[3:5]]
        check(not wrong, f"{name}：{len(wrong)} 個翻譯不是{target}，例如 {wrong[:5]}")
        if name.endswith("zh.tsv"):
            hit = [(r[0], v) for r in rows for v in r[1:] if any(c in v for c in "这们说对国时会为")]
            check(not hit, f"{name}：翻譯裏有簡體字，例如 {hit[:5]}")
        tables[name] = {r[0]: r[1:] for r in rows}
    for name, word, want in SPOT:
        got = tables.get(name, {}).get(word, [])
        check(got[:1] and got[0] in want, f"{name}：「{word}」的第一個翻譯應是 {' 或 '.join(want)}，現在是 {got}")
    return tables

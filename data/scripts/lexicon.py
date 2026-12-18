"""要用詞頻的表：freq.tsv、jyutping.tsv、pinyin.tsv、tones.tsv。

做法寫在 data/README.md。這裏的常數改了，README 也要改。
"""

import collections
import glob
import io
import os
import re
import unicodedata
import zipfile

from common import (
    HAN_WORD,
    RAW,
    TSV,
    Script,
    fmt,
    is_han_char,
    is_han_word,
    own,
    raw,
    read_opencc,
    read_rime_dict,
    read_tsv,
    source_header,
    write_tsv,
)

# 詞頻的混合：四份語料各自換算成「每百萬字的次數」，再按比重相加。
WEIGHT_AOSP = 0.29  # 書面語：AOSP PinyinIME 詞表
WEIGHT_JIEBA = 0.21  # 書面語：jieba 大詞典
WEIGHT_HKCANCOR = 0.33  # 粵語口語：HKCanCor（1997–98 年的對話）
WEIGHT_CV = 0.17  # 粵語和香港書面語的句子：Common Voice 的 yue 和 zh-HK
HKCANCOR_DISCOUNT = 0.75  # HKCanCor 只有十幾萬詞，每個詞的次數先減 0.75，免得只出現一次的詞排得太前
CV_DISCOUNT = 0.75  # Common Voice 也只有三十幾萬字，同樣先減
CV_MAX_WORD = 8  # Common Voice 分詞：最長配幾個字的詞
CV_FRAME = 4  # Common Voice：比較句子開頭和結尾的幾個字
CV_SAME_FRAME = 3  # Common Voice：開頭或結尾 CV_FRAME 個字相同的句子，每種只計這麼多句
FLOOR = 0.05  # 只在 rime-cantonese 詞表、四份語料都沒有、也不是有名的專有名詞的詞

JIEBA_MIN = 20  # jieba 獨有的詞要有這個次數才收
JIEBA_MIN_NAME = 100  # jieba 獨有的人名（詞性 nr 開頭）

# data/own/hk-words.tsv 的級別 → 估計每百萬字的次數。語料裏實際的次數較高時用語料的。
HK_WORD_LEVELS = {5: 12.0, 4: 5.0, 3: 2.0, 2: 0.8, 1: 0.3}
HK_WORD_MIN = 2  # hk-words.tsv 的詞最少幾個字；最多是 CV_MAX_WORD

CHAR_PRIOR = 20  # 粵拼單字讀音：rime-cantonese 的比重折算成這麼多次，再加 HKCanCor 實際的次數

JYUTPING = re.compile(r"(?:[bpmfdtnlgkhwzcsj]|ng|gw|kw)?(?:[aeiou]|aa|oe|eo|yu)?(?:[iumnptk]|ng)?[1-6]")
SYLLABLE = re.compile(r"[a-z]+[1-6]")
PINYIN = re.compile(r"[a-z]+")


def toneless(reading):
    return "".join(s.rstrip("123456") for s in reading)


# ---------- 讀各來源 ----------


def read_hkcancor():
    """每個詞一項：(詞, [音節])。個別字按 data/own/hkcancor-rewrite.tsv 改寫或不計。"""
    rewrite = {(c, jp): to for c, jp, to in read_tsv(own("hkcancor-rewrite.tsv"))}
    tokens = []
    for path in sorted(glob.glob(os.path.join(RAW, "hkcancor", "*.cha"))):
        tiers = []
        with open(path, encoding="utf-8") as f:
            for line in f:
                line = line.rstrip("\n")
                if line.startswith("\t") and tiers:
                    tiers[-1][1] += " " + line.strip()
                else:
                    key, _, value = line.partition("\t")
                    tiers.append([key, value])
        for i, (key, value) in enumerate(tiers):
            if not key.startswith("*"):
                continue
            words = value.split()
            mor = tiers[i + 1][1].split() if i + 1 < len(tiers) and tiers[i + 1][0] == "%mor:" else []
            if len(mor) != len(words):
                raise SystemExit(f"HKCanCor 的詞和標註數目不同：{path}")
            for word, tag in zip(words, mor):
                if not is_han_word(word):
                    continue
                syllables = SYLLABLE.findall(tag.partition("|")[2])
                if len(syllables) == len(word):
                    word = "".join(rewrite.get((c, s), c) for c, s in zip(word, syllables))
                    if word == "-":
                        continue
                    word = word.replace("-", "")
                    if len(word) != len(syllables):
                        syllables = []
                else:
                    syllables = []
                tokens.append((word, syllables))
    return tokens


def calendar_words():
    """補齊常用的完整日期詞，按一般詞表規則產生字形碼與讀音。"""
    yield from ("大前天", "大前日", "大後天", "大後日", "今月", "來月", "上上年", "下下年")
    modifiers = ("上上", "上", "本", "今", "這", "下", "下下", "再上", "再下")
    counted = ("上上個", "上個", "今個", "這個", "呢個", "下個", "下下個", "再上個", "再下個")
    for prefix in modifiers + counted:
        yield prefix + "月"
    for unit in ("週", "星期", "禮拜"):
        prefixes = modifiers if unit == "週" else modifiers + counted
        for prefix in ("", *prefixes):
            stem = prefix + unit
            if prefix:
                yield stem
            for day in ("一二三四五六日" if unit == "週" else "一二三四五六日天"):
                yield stem + day


def read_hk_words(script):
    """data/own/hk-words.tsv：詞 → (估計的次數, 寫明的粵拼，可以沒有或有幾個)。用字照 variants.tsv 統一。"""
    words = {}
    for n, cols in enumerate(read_tsv(own("hk-words.tsv")), 1):
        if len(cols) not in (2, 3) or cols[1] not in {str(k) for k in HK_WORD_LEVELS}:
            raise SystemExit(f"hk-words.tsv 第 {n} 項格式不合：{cols}")
        word = script.norm(cols[0])
        if not is_han_word(word) or script.has_simplified(word):
            raise SystemExit(f"hk-words.tsv 第 {n} 項不是全繁體漢字：{cols[0]}")
        if not HK_WORD_MIN <= len(word) <= CV_MAX_WORD:
            raise SystemExit(f"hk-words.tsv 第 {n} 項不是 {HK_WORD_MIN} 至 {CV_MAX_WORD} 個字：{cols[0]}")
        readings = ()
        if len(cols) == 3 and cols[2]:
            readings = tuple(tuple(r.split(" ")) for r in cols[2].split("/"))
            for reading in readings:
                if len(reading) != len(word) or not all(JYUTPING.fullmatch(s) for s in reading):
                    raise SystemExit(f"hk-words.tsv 第 {n} 項的粵拼不合：{cols}")
        prior = HK_WORD_LEVELS[int(cols[1])]
        if word in words:
            prior = max(prior, words[word][0])
            readings = readings or words[word][1]
        words[word] = (prior, readings)
    return words


def read_slang(script):
    """港台用語的本地讀音。數字開頭的寫法（如「0傾」）只按讀音輸入。"""
    words = {}
    for n, row in enumerate(read_tsv(own("zh-slang.tsv")), 1):
        if len(row) != 4 or row[0] not in ("hk", "tw") or row[3] not in {str(k) for k in HK_WORD_LEVELS}:
            raise SystemExit(f"zh-slang.tsv 第 {n} 項格式不合：{row}")
        region, text, sound, level = row
        word = script.norm(text)
        if not is_han_word(word.removeprefix("0")) or script.has_simplified(word) or not 2 <= len(word) <= CV_MAX_WORD:
            raise SystemExit(f"zh-slang.tsv 第 {n} 項的用字不合：{row}")
        reading = tuple(sound.split(" "))
        syllable = JYUTPING if region == "hk" else PINYIN
        if len(reading) != len(word) or not all(syllable.fullmatch(s) for s in reading):
            raise SystemExit(f"zh-slang.tsv 第 {n} 項的讀音不合：{row}")
        if word in words:
            raise SystemExit(f"zh-slang.tsv 第 {n} 項重複：{row}")
        words[word] = (region, reading, HK_WORD_LEVELS[int(level)])
    return words


def add_slang_readings(table, slang, region):
    # 放在 Composer 之後。網絡用語的讀音不應改變其他詞的推算結果。
    for word, (area, reading, _) in slang.items():
        if area != region:
            continue
        old = table.get(word, [])
        if not any(r == reading for r, _ in old):
            share = 0.5 if old else 1.0
            table[word] = [(reading, share)] + [(r, s * (1 - share)) for r, s in old]


def read_common_voice():
    """Common Voice 的句子裏每一段連續的漢字。句子檔每行一句，只當文字讀。

    zh-HK 有成批由同一個句式填出來的句子（「…附近有無小巴站？」一百句），照數會扭曲詞頻：
    漢字完全相同的句子只計一次；開頭或結尾 CV_FRAME 個字相同的句子，每種只計頭 CV_SAME_FRAME 句。
    """
    seen = set()
    heads = collections.Counter()
    tails = collections.Counter()
    for name in ("yue-sentence-collector.txt", "zh-HK-sentence-collector.txt"):
        with open(raw("common-voice", name), encoding="utf-8") as f:
            for line in f:
                runs = HAN_WORD.findall(line)
                han = "".join(runs)
                if not han or han in seen:
                    continue
                seen.add(han)
                if len(han) > CV_FRAME:
                    head, tail = han[:CV_FRAME], han[-CV_FRAME:]
                    heads[head] += 1
                    tails[tail] += 1
                    if heads[head] > CV_SAME_FRAME or tails[tail] > CV_SAME_FRAME:
                        continue
                yield from runs


def segment(run, vocab, max_len):
    """由左至右配詞表裏最長的詞；配不到的字自成一段。"""
    i = 0
    n = len(run)
    while i < n:
        for size in range(min(max_len, n - i), 1, -1):
            if run[i : i + size] in vocab:
                break
        else:
            size = 1
        yield run[i : i + size]
        i += size


def read_aosp():
    """AOSP PinyinIME 詞表：詞 次數 是否 GBK 拼音…（UTF-16）。"""
    with open(raw("aosp-pinyinime", "rawdict_utf16_65105_freq.txt"), "rb") as f:
        text = f.read().decode("utf-16")
    for line in text.splitlines():
        cols = line.split(" ")
        if len(cols) >= 4:
            yield cols[0], float(cols[1]), tuple(cols[3:])


def read_jieba():
    with open(raw("jieba", "dict.txt.big"), encoding="utf-8") as f:
        for line in f:
            cols = line.rstrip("\n").split(" ")
            if len(cols) == 3:
                yield cols[0], int(cols[1]), cols[2]


def pinyin_plain(s):
    """帶聲調的拼音轉成不帶聲調的小寫字母，ü 寫成 v（nv、lv）。

    lüe、nüe 寫成 lue、nue：AOSP 詞表這樣寫（省略 sheng lue），打字的人也這樣打；
    寫成 lve 的話，單字和由單字砌出來的詞就和詞表的詞不同鍵。
    """
    s = unicodedata.normalize("NFD", s.lower()).replace("ü", "v")
    s = "".join(c for c in s if not unicodedata.combining(c))
    if s in ("lve", "nve"):
        s = s[0] + "ue"
    return s if PINYIN.fullmatch(s) else None


def pinyin_toned(s):
    """沿用輸入碼的拼音寫法，以 1 至 4 表示四聲，5 表示輕聲。"""
    plain = pinyin_plain(s)
    if not plain:
        return None
    tones = {"\u0304": "1", "\u0301": "2", "\u030c": "3", "\u0300": "4"}
    tone = next((tones[c] for c in unicodedata.normalize("NFD", s) if c in tones), "5")
    return plain + tone


def read_unihan(with_tones=False):
    """每個字的普通話讀音。回傳 (讀音表, 頻率表)。

    讀音表：字 → 讀音的次序表。取 kMandarin、kHanyuPinlu、kXHC1983、kTGHZ2013（現代的讀音）；
    四欄都沒有的字才取 kHanyuPinyin 的第一個讀音。
    頻率表：字 → {讀音: kHanyuPinlu 的次數}。with_tones 保留聲調，只用詞典所載的字音。
    """
    normalize = pinyin_toned if with_tones else pinyin_plain
    fields = collections.defaultdict(dict)
    with zipfile.ZipFile(raw("unihan", "Unihan.zip")) as z:
        with z.open("Unihan_Readings.txt") as f:
            for line in io.TextIOWrapper(f, encoding="utf-8"):
                if line.startswith("U+"):
                    cp, key, value = line.rstrip("\n").split("\t", 2)
                    if key in ("kMandarin", "kHanyuPinlu", "kXHC1983", "kTGHZ2013", "kHanyuPinyin"):
                        fields[chr(int(cp[2:], 16))][key] = value
    readings = {}
    pinlu = {}
    for char, f in fields.items():
        found = []
        counts = collections.Counter()
        for item in f.get("kMandarin", "").split():
            found.append(item)
        for item in f.get("kHanyuPinlu", "").split():
            m = re.fullmatch(r"(.+)\((\d+)\)", item)
            if m:
                # 語料可能有變調或輕讀。查同音字時只用其頻率，字典沒有讀音才補入。
                if not with_tones:
                    found.append(m.group(1))
                p = normalize(m.group(1))
                if p:
                    counts[p] += int(m.group(2))
        for key in ("kXHC1983", "kTGHZ2013"):
            for item in f.get(key, "").split():
                found.append(item.rpartition(":")[2])
        if with_tones and not found and counts:
            readings[char] = list(counts)
            pinlu[char] = counts
            continue
        if not found and "kHanyuPinyin" in f:
            found.append(f["kHanyuPinyin"].split()[0].rpartition(":")[2].split(",")[0])
        unique = []
        for item in found:
            p = normalize(item)
            if p and p not in unique:
                unique.append(p)
        if unique:
            readings[char] = unique
            if counts:
                pinlu[char] = counts
    return readings, pinlu


def pinyin_shares(allowed, counts):
    """按讀音頻率平滑分配。沒有觀察次數時優先採用字典首音。"""
    observed = sum(counts.get(r, 0) for r in allowed)
    if observed:
        score = {r: counts.get(r, 0) + 0.01 * observed for r in allowed}
    else:
        score = {r: 1.0 if i == 0 else 0.1 for i, r in enumerate(allowed)}
    total = sum(score.values())
    return {r: value / total for r, value in score.items()}


def cantonese_variants(grouped, excluded):
    """從實際詞例取高升和高平變調，與字表本調分開。"""
    primary = {c: max(sounds, key=sounds.get) for c, sounds in grouped.items()}

    def changed(c, sound):
        base = primary.get(c)
        return (base and base[-1] in "3456" and sound in (base[:-1] + "2", base[:-1] + "1")
                and (c, sound) not in excluded)

    # 同一詞的多個拼法只算一次。跳過推算出來的讀音，直接讀有標音的來源。
    words = collections.defaultdict(set)
    for word, spelling, *_ in read_rime_dict("jyut6ping3.words.dict.yaml"):
        syllables = spelling.split()
        if len(word) < 2 or len(word) != len(syllables) or not is_han_word(word):
            continue
        for c, sound in zip(word, syllables):
            if changed(c, sound):
                words[c, sound].add(word)
    evidence = collections.Counter({key: len(values) for key, values in words.items()})
    for word, syllables in read_hkcancor():
        for c, sound in zip(word, syllables):
            if changed(c, sound):
                evidence[c, sound] += 1

    # 某些姓氏在稱呼中用次音，例如「鄭」。只容許字表有記錄的聲韻。
    for char, base, sound in read_tsv(own("hk-title-tones.tsv")):
        if (base not in grouped.get(char, {}) or base[-1] not in "3456"
                or sound != base[:-1] + "2" or (char, sound) in excluded):
            raise ValueError(f"hk-title-tones.tsv：無效的稱呼變調 {char} {base} {sound}")
        evidence[char, sound] = max(2, evidence[char, sound])

    variants = collections.defaultdict(dict)
    for (char, sound), count in evidence.items():
        if count >= 2:
            variants[char][sound] = count
    return variants


def tone_rows():
    """沿用現有單字表的字形與份額。普通話同一拼音再按聲調拆分。"""
    readings, counts = read_unihan(with_tones=True)
    for lang, name in (("j", "jyutping.tsv"), ("p", "pinyin.tsv")):
        grouped = collections.defaultdict(dict)
        excluded = set()
        for char, key, *share in read_tsv(os.path.join(TSV, name)):
            weight = float(share[0]) if share else 1.0
            if not is_han_char(char):
                continue
            if weight <= 0:
                excluded.add((char, key))
                continue
            if lang == "j":
                grouped[char][key] = weight
                continue
            matches = [r for r in readings.get(char, ()) if r[:-1] == key]
            if not matches:
                continue
            for sound, portion in pinyin_shares(matches, counts.get(char, {})).items():
                grouped[char][sound] = weight * portion
        yield from ordered_tones(grouped, lang)
        if lang == "j":
            yield from ordered_tones(cantonese_variants(grouped, excluded), "v")


def ordered_tones(grouped, lang):
    for char, sounds in sorted(grouped.items()):
        total = sum(sounds.values())
        for sound, value in sorted(sounds.items(), key=lambda pair: (-pair[1], pair[0])):
            yield char, lang, sound, fmt(value / total)


def build_tones():
    return write_tsv(
        "tones.tsv",
        source_header("rime-cantonese", "hkcancor", "hk-title-tones", "aosp-pinyinime", "unihan", "opencc")
        + ["# 單字<Tab>類別（j 粵語、v 粵語變調、p 普通話）<Tab>帶調讀音<Tab>份額"],
        tone_rows(),
    )


# ---------- 砌讀音 ----------


class Composer:
    """由已知的詞和單字的讀音，砌出其他詞的讀音。

    words：詞 → 最常用的讀音（tuple）。chars：字 → {讀音: 份額}。
    other：詞 → 另一種語言的真實讀音（砌拼音時是粵拼，砌粵拼時是拼音），用來認多音字：
    「行」粵拼讀 hong4 的詞，拼音多數是 hang；讀 hang4 的多數是 xing。

    先由左至右配最長的已知詞，剩下的字逐個揀讀音。一個字的讀音由粗到細用三層證據，
    每一層的次數加上一層的結果（當作 weight 次）再算份額，所以沒有細的證據時自動用粗的：
    1. 單字的份額；已知詞裏這個字各讀音的詞數。
    2. 這個字在同一位置（詞首、詞中、詞尾）各讀音的詞數。
    3. 這個字和同一個鄰字相連時各讀音的詞數。
    這個詞有另一種語言的真實讀音時，再乘上一個比率：兩種讀音都已知的詞裏，
    這個字在另一種語言讀這個音時讀 r 的比例，除以不論另一種語言讀甚麼時讀 r 的比例。
    另一種語言分不出的多音字（「都」粵拼只有 dou1）比率是 1，不影響結果。
    """

    OVERALL = 2.0  # 第 1 層：單字的份額當作幾個詞
    POSITION = 1.0  # 第 2 層：上一層當作幾個詞
    NEIGHBOUR = 1.0  # 第 3 層
    CROSS = 1.0  # 另一種語言的比率：平滑用，當作幾個詞

    def __init__(self, words, chars, key=lambda r: r, other=None):
        self.words = words
        self.chars = chars
        self.max_len = max((len(w) for w in words), default=1)
        self.key = key
        self.overall = collections.defaultdict(collections.Counter)
        self.position = collections.defaultdict(collections.Counter)
        self.after = collections.defaultdict(collections.Counter)  # (字, 下一個字) → 讀音
        self.before = collections.defaultdict(collections.Counter)  # (字, 上一個字) → 讀音
        self.cross = collections.defaultdict(collections.Counter)  # (字, 另一種語言的讀音) → 讀音
        self.cross_all = collections.defaultdict(collections.Counter)  # 字 → 讀音（兩種讀音都已知的詞）
        other = other or {}
        for word, reading in words.items():
            if len(reading) != len(word):
                continue
            last = len(word) - 1
            hint = other.get(word)
            if hint and len(hint) != len(word):
                hint = None
            for i, (c, r) in enumerate(zip(word, reading)):
                pos = 0 if i == 0 else 2 if i == last else 1
                self.overall[c][r] += 1
                self.position[(c, pos)][r] += 1
                if i < last:
                    self.after[(c, word[i + 1])][r] += 1
                if i > 0:
                    self.before[(c, word[i - 1])][r] += 1
                if hint:
                    self.cross[(c, hint[i])][r] += 1
                    self.cross_all[c][r] += 1

    @staticmethod
    def blend(counts, prior, weight):
        total = sum(counts.values()) + weight
        return {r: (counts.get(r, 0) + weight * p) / total for r, p in prior.items()}

    def options(self, word, i, hint):
        """word 第 i 個字的讀音：[(讀音, 份額)]，最多三個；沒有讀音回傳 None。"""
        c = word[i]
        shares = self.chars.get(c)
        if not shares:
            return None
        n = len(word)
        pos = 0 if i == 0 else 2 if i == n - 1 else 1
        p = self.blend(self.overall.get(c, {}), shares, self.OVERALL)
        p = self.blend(self.position.get((c, pos), {}), p, self.POSITION)
        near = collections.Counter()
        if i + 1 < n:
            near.update(self.after.get((c, word[i + 1]), {}))
        if i > 0:
            near.update(self.before.get((c, word[i - 1]), {}))
        if near:
            p = self.blend(near, p, self.NEIGHBOUR)
        if hint:
            seen = self.cross.get((c, hint[i]))
            usual = self.cross_all.get(c)
            if seen and sum(seen.values()) < sum(usual.values()):  # 另一種語言有兩個以上的讀音才有用
                usual = self.blend(usual, shares, 1.0)
                given = self.blend(seen, usual, self.CROSS)
                p = {r: p[r] * given[r] / usual[r] for r in p if usual[r] > 0}
        # 鍵（不帶聲調的讀音）相同的只留最高的一個
        best = {}
        for r, s in sorted(p.items(), key=lambda kv: (-kv[1], kv[0])):
            best.setdefault(self.key(r), (r, s))
        ranked = sorted(best.values(), key=lambda rs: (-rs[1], rs[0]))
        top = ranked[0][1]
        total = sum(s for _, s in ranked)
        return [(r, s / total) for r, s in ranked[:3] if s >= 0.2 * top]

    def compose(self, word, limit, hint=None):
        """回傳 [(讀音 tuple, 份額)]，最多 limit 個；有字沒有讀音就回傳空表。

        hint 是這個詞另一種語言的真實讀音（每字一個音節），沒有就不給。
        """
        if hint and len(hint) != len(word):
            hint = None
        pieces = []
        i = 0
        n = len(word)
        while i < n:
            for size in range(min(self.max_len, n - i, n - 1), 1, -1):
                hit = self.words.get(word[i : i + size])
                if hit and len(hit) == size:
                    pieces.append([(hit, 1.0)])
                    i += size
                    break
            else:
                options = self.options(word, i, hint)
                if not options:
                    return []
                pieces.append([((r,), p) for r, p in options])
                i += 1
        beam = [((), 1.0)]
        for options in pieces:
            beam = [(done + r, p * q) for done, p in beam for r, q in options]
            beam.sort(key=lambda rp: (-rp[1], rp[0]))
            beam = beam[: limit * 4]
        best = beam[0][1]
        kept = [(r, p) for r, p in beam[:limit] if p >= 0.2 * best]
        total = sum(p for _, p in kept)
        return [(r, p / total) for r, p in kept]


def reading_rows(table):
    """table：字詞 → [(讀音 tuple, 份額)]。只有一個讀音時不寫份額。"""
    for word in sorted(table):
        readings = sorted(table[word], key=lambda rp: (-rp[1], rp[0]))
        for reading, share in readings:
            text = " ".join(reading)
            if len(readings) == 1:
                yield (word, text)
            else:
                yield (word, text, fmt(round(share, 4)))


# ---------- 主程序 ----------


def local_script(own_chars, rime_words=None, hk_tokens=None):
    """字形轉換，連同「香港的來源自己常用、不當簡體」的字。check.py 也用這個。"""
    script = Script()
    rime_words = rime_words or read_rime_dict("jyut6ping3.words.dict.yaml")
    hk_tokens = hk_tokens or read_hkcancor()
    local_counts = collections.Counter()
    for row in rime_words:
        local_counts.update(row[0])
    for word, _ in hk_tokens:
        local_counts.update(word)
    script.keep_local_chars(local_counts, own_chars)
    return script


def build_lexicon(own_chars, name_prior=None):
    """name_prior：專有名詞（Wikidata 的中文名）→ 按知名度估計的次數，由 tables.build_en2zh 給。"""
    stats = collections.OrderedDict()
    name_prior = name_prior or {}

    # 1. 粵語的來源：rime-cantonese 的字表、詞表，HKCanCor
    rime_chars = read_rime_dict("jyut6ping3.chars.dict.yaml")
    rime_words = read_rime_dict("jyut6ping3.words.dict.yaml")
    hk_tokens = read_hkcancor()
    script = local_script(own_chars, rime_words, hk_tokens)
    stats["當作香港用字保留的字"] = "".join(sorted(script.kept))

    # 單字的粵拼：字 → {讀音: rime 的比重}。variants.tsv 的用字合併各異體的讀音，取較大的比重。
    char_weight = collections.defaultdict(dict)
    skipped_chars = 0
    for row in rime_chars:
        char, jp = row[0], row[1]
        weight = float(row[2].rstrip("%")) / 100 if len(row) > 2 else 1.0
        if not is_han_char(char) or char in script.simplified or not JYUTPING.fullmatch(jp):
            skipped_chars += 1
            continue
        for c in {char, script.norm(char)}:
            char_weight[c][jp] = max(char_weight[c].get(jp, 0), weight)
    stats["rime-cantonese 字表棄掉的行（簡體字或格式不合）"] = skipped_chars

    # 詞的粵拼
    jp_words = collections.defaultdict(collections.Counter)
    skipped = collections.Counter()
    for row in rime_words:
        word = script.norm(row[0])
        reading = tuple(row[1].split(" "))
        if not is_han_word(word):
            skipped["有標點或英文數字"] += 1
        elif script.has_simplified(word):
            skipped["有簡體字"] += 1
        elif len(word) < 2 or not all(JYUTPING.fullmatch(s) for s in reading):
            skipped["單字或讀音格式不合"] += 1
        else:
            jp_words[word][reading] += 1
    stats["rime-cantonese 詞表棄掉的行"] = dict(skipped)

    hk_words = read_hk_words(script)

    # HKCanCor：詞的次數、詞的讀音、單字讀音的次數
    hk_count = collections.Counter()
    hk_reading = collections.defaultdict(collections.Counter)
    hk_char_reading = collections.Counter()
    hk_skipped = 0
    for word, syllables in hk_tokens:
        word = script.norm(word)
        if script.has_simplified(word):
            hk_skipped += 1
            continue
        hk_count[word] += 1
        if syllables:
            hk_reading[word][tuple(syllables)] += 1
            for c, s in zip(word, syllables):
                hk_char_reading[(c, s)] += 1
    stats["HKCanCor 的詞（次數）"] = sum(hk_count.values())
    stats["HKCanCor 有簡體字而棄掉的詞（次數）"] = hk_skipped

    # 2. 書面語的來源
    aosp_count = collections.Counter()
    aosp_py = collections.defaultdict(collections.Counter)
    aosp_char_py = collections.defaultdict(collections.Counter)  # 按原來的（簡體）字
    aosp_skipped = 0
    for word, count, reading in read_aosp():
        if len(word) == 1:
            aosp_char_py[word][reading[0]] += count
        trad = script.to_trad(word)
        if not is_han_word(trad) or script.has_simplified(trad) or len(trad) != len(reading):
            aosp_skipped += 1
            continue
        aosp_count[trad] += count
        aosp_py[trad][reading] += count
    stats["AOSP 詞表棄掉的行"] = aosp_skipped

    # jieba 的大詞典把簡體詞機械轉成繁體再收一次，次數相同。先棄掉這些重複，
    # 再用現在的 OpenCC 詞表由簡體轉一次；轉出來相同的詞取最大的次數。
    ts = read_opencc("TSCharacters.txt")
    jieba_raw = {}
    jieba_tag = {}
    for word, count, tag in read_jieba():
        jieba_raw[word] = count
        jieba_tag[word] = tag
    jieba_count = {}
    jieba_name = {}
    dup = 0
    jieba_skipped = 0
    for word, count in jieba_raw.items():
        simp = "".join(ts.get(c, [c])[0] for c in word)
        if simp != word and jieba_raw.get(simp) == count:
            dup += 1
            continue
        trad = script.to_trad(word)
        if not is_han_word(trad) or script.has_simplified(trad):
            jieba_skipped += 1
            continue
        if count > jieba_count.get(trad, 0):
            jieba_count[trad] = count
            jieba_name[trad] = jieba_tag[word].startswith("nr")
    stats["jieba 的行"] = len(jieba_raw)
    stats["jieba 棄掉的繁體重複"] = dup
    stats["jieba 棄掉的行（有英文數字或轉不成繁體）"] = jieba_skipped

    # 3. 詞表：哪些詞進 freq.tsv
    vocab = {w for w in jp_words}
    vocab.update(w for w in aosp_count if len(w) > 1)
    for word, count in hk_count.items():
        if len(word) > 1 and (count >= 2 or len(word) <= 4 or word in jieba_count):
            vocab.add(word)
    known = set(vocab)
    jieba_added = 0
    for word, count in jieba_count.items():
        if len(word) > 1 and word not in known:
            if count >= (JIEBA_MIN_NAME if jieba_name[word] else JIEBA_MIN):
                vocab.add(word)
                jieba_added += 1
    names_added = 0
    for word in name_prior:
        if len(word) > 1 and is_han_word(word) and not script.has_simplified(word) and word not in vocab:
            vocab.add(word)
            names_added += 1
    # Common Voice 的分詞只用到這裏為止的詞：自己的香港用語不參與，否則「半山區」
    # 會把原有的「半山」的次數搶走。
    cv_vocab = set(vocab)
    rime_count = len(jp_words)
    hk_added = 0
    for word in hk_words:
        if word not in vocab:
            vocab.add(word)
            hk_added += 1
    slang = read_slang(script)
    vocab.update(w for w in slang if is_han_word(w))
    stats["詞表：港台網絡用語"] = len(slang)
    # 在分詞用的 cv_vocab 之外增補，不改現有詞頻。缺乏語料的組合沿用 FLOOR。
    calendar = {script.norm(word) for word in calendar_words()} - vocab
    stats["詞表：增補的日期詞"] = len(calendar)
    vocab.update(calendar)
    # 寫明的粵拼當作真實讀音，rime-cantonese 已有這個詞時加在它的讀音旁邊
    hk_readings = 0
    for word, (_, readings) in hk_words.items():
        for reading in readings:
            if reading not in jp_words[word]:
                jp_words[word][reading] += 1
                hk_readings += 1
        if not jp_words[word]:
            del jp_words[word]
    stats["詞表：rime-cantonese 的詞"] = rime_count
    stats["詞表：AOSP 的詞"] = sum(1 for w in aosp_count if len(w) > 1)
    stats["詞表：只有 jieba 有而收入的詞"] = jieba_added
    stats["詞表：只有 Wikidata 有而收入的專有名詞"] = names_added
    stats["詞表：只有 hk-words.tsv 有而收入的詞"] = hk_added
    stats["粵拼：hk-words.tsv 寫明的讀音"] = hk_readings
    stats["詞表：總數"] = len(vocab)

    # Common Voice 的句子沒有分詞：用上面的詞表由左至右配最長的詞。先統一異體字。
    cv_count = collections.Counter()
    cv_chars = collections.Counter()
    cv_total = 0
    for run in read_common_voice():
        run = script.norm(run)
        for piece in segment(run, cv_vocab, CV_MAX_WORD):
            if script.has_simplified(piece):
                continue
            cv_total += len(piece)
            cv_chars.update(piece)
            if len(piece) > 1:
                cv_count[piece] += 1

    # 4. 詞頻
    def per_million(counts):
        total = sum(c * len(w) for w, c in counts.items())
        chars = collections.Counter()
        for w, c in counts.items():
            for ch in w:
                chars[ch] += c
        return total, chars

    aosp_total, aosp_chars = per_million(aosp_count)
    jieba_total, jieba_chars = per_million(jieba_count)
    hk_total, hk_chars = per_million(hk_count)
    stats["語料的字數：AOSP、jieba、HKCanCor、Common Voice"] = [round(aosp_total), jieba_total, hk_total, cv_total]

    freq = {}
    floor_words = 0
    no_evidence = 0
    prior_used = 0
    hk_used = 0
    for word in vocab:
        f = (
            WEIGHT_AOSP * aosp_count.get(word, 0) / aosp_total
            + WEIGHT_JIEBA * jieba_count.get(word, 0) / jieba_total
            + WEIGHT_HKCANCOR * max(hk_count.get(word, 0) - HKCANCOR_DISCOUNT, 0) / hk_total
            + WEIGHT_CV * max(cv_count.get(word, 0) - CV_DISCOUNT, 0) / cv_total
        ) * 1e6
        if f <= 0:
            no_evidence += 1
        # 有名的專有名詞：語料裏的次數不及按知名度估計的次數時，用估計的
        prior = name_prior.get(word, 0)
        if prior > f:
            f = prior
            prior_used += 1
        # 自己的香港用語：同樣，語料不及估計的次數時用估計的
        if word in hk_words and hk_words[word][0] > f:
            f = hk_words[word][0]
            hk_used += 1
        if word in slang:
            f = max(f, slang[word][2])
        if f < FLOOR:
            f = FLOOR
            floor_words += 1
        freq[word] = f
    stats["四份語料都沒有的詞"] = no_evidence
    stats["詞頻用專有名詞估計次數的詞"] = prior_used
    stats["詞頻用 hk-words.tsv 估計次數的詞"] = hk_used
    stats["詞頻用下限的詞"] = floor_words
    for ch in set(aosp_chars) | set(jieba_chars) | set(hk_chars) | set(cv_chars):
        freq[ch] = (
            WEIGHT_AOSP * aosp_chars[ch] / aosp_total
            + WEIGHT_JIEBA * jieba_chars[ch] / jieba_total
            + WEIGHT_HKCANCOR * hk_chars[ch] / hk_total
            + WEIGHT_CV * cv_chars[ch] / cv_total
        ) * 1e6
    rows = sorted(freq.items(), key=lambda kv: (-kv[1], kv[0]))
    n_freq = write_tsv(
        "freq.tsv",
        source_header("aosp-pinyinime", "jieba", "aosp-latinime", "ecdict", "hkcancor", "common-voice", "rime-cantonese", "wikidata", "opencc", "own", "zh-slang")
        + ["# 字詞<Tab>每百萬字的次數"],
        ((w, fmt(max(f, 0.000001))) for w, f in rows),
    )
    stats["freq.tsv 的單字"] = sum(1 for w in freq if len(w) == 1)

    # 5. jyutping.tsv
    jp_table = {}
    char_share = {}
    for char, weights in char_weight.items():
        base = script.norm(char)
        score = {r: CHAR_PRIOR * w + hk_char_reading[(base, r)] for r, w in weights.items()}
        total = sum(score.values())
        if total <= 0:
            score = {r: 1 for r in weights}
            total = len(score)
        char_share[char] = {r: s / total for r, s in score.items()}
        jp_table[char] = [((r,), s) for r, s in char_share[char].items()]

    # HKCanCor 的讀音：每個字的讀音都在 rime-cantonese 字表裏才用
    for word, readings in hk_reading.items():
        if len(word) < 2 or word in jp_words or word not in vocab:
            continue
        for reading, count in readings.items():
            if all(s in char_weight.get(c, ()) for c, s in zip(word, reading)):
                jp_words[word][reading] += count
        if not jp_words[word]:
            del jp_words[word]

    attested = 0
    best_jp = {}
    for word, readings in jp_words.items():
        if word not in vocab:
            continue
        # 同一個詞有幾個讀音：按 HKCanCor 的次數分，沒有次數的各佔一份
        score = {r: 1 + hk_reading[word][r] for r in readings} if word in hk_reading else dict(readings)
        top = max(score.values())
        kept = {r: s for r, s in score.items() if s >= 0.1 * top}
        total = sum(kept.values())
        jp_table[word] = [(r, s / total) for r, s in kept.items()]
        best_jp[word] = max(kept, key=lambda r: (kept[r], r))
        attested += 1
    # 另一種語言的真實讀音：砌粵拼時用 AOSP 的拼音，砌拼音時用上面的粵拼
    best_py = {}
    for word in vocab:
        readings = aosp_py.get(word)
        if readings:
            best_py[word] = max(readings, key=lambda r: (readings[r], r))
    composer = Composer(best_jp, char_share, key=lambda r: r.rstrip("123456"), other=best_py)
    composed = 0
    hinted_jp = 0
    missing_jp = 0
    for word in vocab:
        if word in jp_table:
            continue
        hinted_jp += word in best_py
        readings = composer.compose(word, 3, best_py.get(word))
        if readings:
            # 鍵相同（只差聲調）的合併
            merged = {}
            for reading, share in readings:
                k = toneless(reading)
                if k in merged:
                    merged[k] = (merged[k][0], merged[k][1] + share)
                else:
                    merged[k] = (reading, share)
            jp_table[word] = list(merged.values())
            composed += 1
        else:
            missing_jp += 1
    stats["粵拼：詞表或語料有讀音的詞"] = attested
    stats["粵拼：由單字讀音砌出來的詞"] = composed
    stats["粵拼：砌的時候有拼音可以參考的詞"] = hinted_jp
    stats["粵拼：砌不出讀音的詞"] = missing_jp
    # 「下下」單獨成詞時指每次。日期中的「下下星期」則沿用「下星期」的下字讀音。
    for word in calendar:
        if word.startswith("下下") and word[1:] in jp_table:
            jp_table[word] = [((reading[0], *reading), share) for reading, share in jp_table[word[1:]]]
    add_slang_readings(jp_table, slang, "hk")
    # Alternative input keys are not pronunciations. Do not change tone
    # lookup or redistribute the frequency of the attested readings.
    alias_rows = list(read_tsv(own("jyutping-aliases.tsv")))
    seen_aliases = set()
    for key, word in alias_rows:
        if (not re.fullmatch("[a-z]+", key) or key in seen_aliases or word not in jp_table
                or any(toneless(r) == key for r, _ in jp_table[word])):
            raise SystemExit(f"jyutping-aliases.tsv：無效或重複的別碼 {key} → {word}")
        seen_aliases.add(key)
    n_aliases = write_tsv("jyutping-aliases.tsv", source_header("own"), alias_rows)
    n_jp = write_tsv(
        "jyutping.tsv",
        source_header("rime-cantonese", "hkcancor", "zh-slang", "jieba", "aosp-latinime", "ecdict") + ["# 字詞<Tab>粵拼<Tab>份額（只有一個讀音時不寫）"],
        reading_rows(jp_table),
    )

    # 6. pinyin.tsv
    unihan, pinlu = read_unihan()
    back = collections.defaultdict(set)  # 用字 → 它的異體
    for variant, preferred in script.variants.items():
        back[preferred].add(variant)
    py_table = {}
    py_share = {}
    for char, allowed in unihan.items():
        if not is_han_char(char) or char in script.simplified:
            continue
        forms = {char} | back.get(char, set())
        forms |= {ts[c][0] for c in forms if c in ts}
        counts = collections.Counter()
        for form in forms:
            for r, c in aosp_char_py.get(form, {}).items():
                if r in allowed:
                    counts[r] += c
        if not counts:
            counts = collections.Counter({r: c for r, c in pinlu.get(char, {}).items() if r in allowed})
        py_share[char] = pinyin_shares(allowed, counts)
        py_table[char] = [((r,), s) for r, s in py_share[char].items()]

    for word in best_py:
        readings = aosp_py[word]
        total = sum(readings.values())
        py_table[word] = [(r, c / total) for r, c in readings.items()]
    stats["拼音：AOSP 有讀音的詞"] = len(best_py)
    composer = Composer(best_py, py_share, other=best_jp)
    composed = 0
    hinted_py = 0
    missing_py = 0
    for word in vocab:
        if word in py_table:
            continue
        hinted_py += word in best_jp
        readings = composer.compose(word, 2, best_jp.get(word))
        if readings:
            py_table[word] = readings
            composed += 1
        else:
            missing_py += 1
    stats["拼音：由單字讀音砌出來的詞"] = composed
    stats["拼音：砌的時候有粵拼可以參考的詞"] = hinted_py
    stats["拼音：砌不出讀音的詞"] = missing_py
    add_slang_readings(py_table, slang, "tw")
    n_py = write_tsv(
        "pinyin.tsv",
        source_header("aosp-pinyinime", "unihan", "zh-slang", "jieba", "aosp-latinime", "ecdict") + ["# 字詞<Tab>拼音<Tab>份額（只有一個讀音時不寫）"],
        reading_rows(py_table),
    )
    return {"freq.tsv": n_freq, "jyutping.tsv": n_jp, "jyutping-aliases.tsv": n_aliases,
            "pinyin.tsv": n_py}, stats

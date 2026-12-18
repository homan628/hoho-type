#!/usr/bin/env python3
"""檢查 data/tsv 各表的格式，並做抽查。全部通過才算完成。

用法（先跑 build.py）：
    python3 -I data/scripts/check.py

有一項不過就以非零結束。最後印出最常用 5,000 字的覆蓋率。
"""

import collections
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import japanese  # noqa: E402
import languages  # noqa: E402
import lexicon  # noqa: E402
import tables  # noqa: E402
import translation  # noqa: E402
from common import TSV, is_han_char, is_han_word, own, read_tsv  # noqa: E402

CODE = re.compile(r"[a-z]{1,5}")
LOWER = re.compile(r"[a-z]+")
ENGLISH_WORD = re.compile(r"'?[A-Za-z]+(?:'[A-Za-z]+)*'?")  # 第一欄保留大小寫和撇號（don't、I'm）
NUMBER = re.compile(r"\d+(\.\d+)?")
TABLES = [
    "cangjie.tsv", "jyutping.tsv", "jyutping-aliases.tsv", "pinyin.tsv", "tones.tsv", "freq.tsv", "english.tsv",
    "languages.tsv", "postal.tsv", "en2zh.tsv", "emoji.tsv", "t2s.tsv", "t2hk.tsv", "s2t.tsv",
]

failures = []
passed = 0


def check(ok, message):
    global passed
    if ok:
        passed += 1
    else:
        failures.append(message)


def load(name):
    """整個檔要是 UTF-8、tab 分隔、沒有空欄、行尾沒有空白。"""
    rows = []
    path = os.path.join(TSV, name)
    with open(path, "rb") as f:
        data = f.read()
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        check(False, f"{name}：不是 UTF-8")
        return rows
    check("\r" not in text and text.endswith("\n"), f"{name}：行尾要是 LF，檔尾要有換行")
    bad = 0
    for line in text.split("\n")[:-1]:
        if line.startswith("#"):
            continue
        cols = line.split("\t")
        if not line or any(c == "" or c != c.strip() for c in cols):
            bad += 1
        rows.append(cols)
    check(bad == 0, f"{name}：{bad} 行有空欄或多餘的空白")
    check(len(rows) > 0, f"{name}：沒有內容")
    return rows


def count_bad(name, rows, test, what):
    bad = [r for r in rows if not test(r)]
    check(not bad, f"{name}：{len(bad)} 行{what}，例如 {bad[:3]}")


def reading_table(name, rows, syllable, aliases):
    count_bad(name, rows, lambda r: len(r) in (2, 3), "欄數不是 2 或 3")
    rows = [r for r in rows if len(r) in (2, 3)]
    count_bad(name, rows, lambda r: is_han_word(r[0]) or (r[0], r[1]) in aliases, "字詞不是漢字或指定的網絡用語")
    count_bad(
        name, rows, lambda r: all(syllable.fullmatch(s) for s in r[1].split(" ")), "讀音格式不對"
    )
    count_bad(
        name,
        rows,
        lambda r: len(r) == 2 or (NUMBER.fullmatch(r[2]) and 0 <= float(r[2]) <= 1),
        "比重不是 0 至 1",
    )
    check(len(set(map(tuple, (r[:2] for r in rows)))) == len(rows), f"{name}：有重複的字詞和讀音")
    # 單字的音節數要是 1；詞的音節數和字數不同的只容許極少數（例如「卅」讀兩個音節）
    count_bad(name, rows, lambda r: len(r[0]) > 1 or " " not in r[1], "單字有多於一個音節")
    uneven = sum(1 for r in rows if len(r[0]) != len(r[1].split(" ")))
    check(uneven <= 10, f"{name}：{uneven} 行的音節數和字數不同")
    share = collections.defaultdict(float)
    for r in rows:
        if len(r) == 3:
            share[r[0]] += float(r[2])
    off = [w for w, s in share.items() if abs(s - 1) > 0.01]
    check(not off, f"{name}：{len(off)} 個字詞的比重加起來不是 1，例如 {off[:3]}")
    table = collections.defaultdict(list)
    for r in rows:
        table[r[0]].append(r[1])
    return table


def check_tones(jyutping, pinyin):
    rows = load("tones.tsv")
    by_char = collections.defaultdict(dict)
    invalid = []
    for row in rows:
        if len(row) != 4:
            invalid.append(row)
            continue
        char, lang, sound, weight = row
        if not (
            is_han_char(char) and NUMBER.fullmatch(weight) and 0 < float(weight) <= 1
            and ((lang == "j" and lexicon.JYUTPING.fullmatch(sound) and sound in jyutping.get(char, ()))
                 or (lang == "v" and re.fullmatch(r"[a-z]+[12]", sound)
                     and any(sound[:-1] + tone in by_char[char, "j"] for tone in "3456"))
                 or (lang == "p" and re.fullmatch(r"[a-z]+[1-5]", sound) and sound[:-1] in pinyin.get(char, ())))
        ):
            invalid.append(row)
            continue
        by_char[char, lang][sound] = float(weight)
    check(not invalid, f"tones.tsv：{len(invalid)} 行格式或讀音錯誤，例如 {invalid[:3]}")
    check(sum(map(len, by_char.values())) == len(rows), "tones.tsv：讀音重複或無效")
    for lang, table in (("j", jyutping), ("p", pinyin)):
        off = [char for (char, key), sounds in by_char.items() if key == lang and abs(sum(sounds.values()) - 1) > 0.001]
        check(not off, f"tones.tsv：{lang} 份額總和不等於 1，例如 {off[:3]}")
        missing = [c for c in table if is_han_char(c) and (c, lang) not in by_char]
        check(not missing, f"tones.tsv：{lang} 缺少 {len(missing)} 個單字，例如 {missing[:3]}")
    variants = {c: sounds for (c, key), sounds in by_char.items() if key == "v"}
    check(all(abs(sum(values.values()) - 1) <= 0.001 for values in variants.values()),
          "tones.tsv：粵語變調的份額應獨立合計為 1")
    for char, sound in (("陳", "can2"), ("林", "lam2"), ("黃", "wong2"), ("鄧", "dang2"),
                        ("趙", "ziu2"), ("鄭", "zing2"), ("頭", "tau2"), ("尾", "mei1")):
        check(sound in variants.get(char, {}), f"tones.tsv：缺少「{char}」的變調 {sound}")
    check(set(variants.get("陳", {})) == {"can2"} and "can2" not in by_char["陳", "j"],
          "tones.tsv：陳只補 can2，與本調分開")
    check("can2" not in variants.get("塵", {}), "tones.tsv：不可由陳推算塵的變調")
    for char in "陳塵":
        for lang, sound in (("j", "can4"), ("p", "chen2")):
            entries = by_char[char, lang]
            check(entries and max(entries, key=entries.get) == sound, f"tones.tsv：「{char}」主音應為 {sound}")
    check("can4" not in by_char["親", "j"] and "can1" in by_char["親", "j"], "tones.tsv：親、陳的粵語聲調應有別")
    check("chen2" not in by_char["嗔", "p"] and "chen1" in by_char["嗔", "p"], "tones.tsv：嗔、陳的普通話聲調應有別")
    check("can2" not in by_char["塵", "j"], "tones.tsv：忽略粵拼份額為零的變讀")
    check("nv3" in by_char["女", "p"] and "lv4" in by_char["綠", "p"], "tones.tsv：ü 的聲調或寫法有誤")
    check({"xing2", "hang2"} <= by_char["行", "p"].keys(), "tones.tsv：「行」應保留不同讀音")


def check_postal():
    rows = load("postal.tsv")
    count_bad("postal.tsv", rows, lambda r: len(r) >= 2 and re.fullmatch(r"[0-9]{7}", r[0]),
              "應以七位數字開頭，後接至少一個地址")
    count_bad("postal.tsv", rows, lambda r: len(set(r[1:])) == len(r) - 1, "同碼地址重複")
    count_bad("postal.tsv", rows, lambda r: not any(
        re.search("場合|以下に掲載|階層不明|その他|〜|、", name) for name in r[1:]
    ), "含郵遞區號說明或範圍")
    addresses = {r[0]: r[1:] for r in rows}
    check(list(addresses) == sorted(r[0] for r in rows), "postal.tsv：郵遞區號重複或次序有誤")
    check(len(addresses) >= 120000, "postal.tsv：缺少全國資料")
    for code, expected in {
        "1000005": ["東京都千代田区丸の内"],
        "0600001": ["北海道札幌市中央区北一条西"],
        "0680546": ["北海道夕張市南部青葉町", "北海道夕張市南部菊水町"],
        "0040000": ["北海道札幌市厚別区", "北海道札幌市清田区"],
        "0295501": ["岩手県和賀郡西和賀町左草", "岩手県和賀郡西和賀町下左草"],
        "1000301": ["東京都利島村"],
        "3060433": ["茨城県猿島郡境町"],
        "8572427": ["長崎県西海市大島町"],
        "4090142": ["山梨県北都留郡小菅村"],
        "1006490": ["東京都千代田区丸の内東京ビルディング"],
        "1006401": ["東京都千代田区丸の内東京ビルディング（１階）"],
        "4411324": ["愛知県新城市井道", "愛知県新城市奥井道", "愛知県新城市内井道"],
    }.items():
        check(addresses.get(code) == expected, f"postal.tsv：{code} 的地址或次序有誤")


def main():
    for name in TABLES:
        check(os.path.exists(os.path.join(TSV, name)), f"缺 {name}")
    if failures:
        finish()

    # ---- 格式 ----
    check_postal()
    languages.check_languages(check)
    cangjie_rows = load("cangjie.tsv")
    count_bad("cangjie.tsv", cangjie_rows, lambda r: len(r) == 2, "欄數不是 2")
    count_bad("cangjie.tsv", cangjie_rows, lambda r: is_han_char(r[0]), "不是單個漢字")
    count_bad("cangjie.tsv", cangjie_rows, lambda r: CODE.fullmatch(r[-1]), "碼不是一至五個小寫字母")
    check(len(set(map(tuple, cangjie_rows))) == len(cangjie_rows), "cangjie.tsv：有重複的行")
    cangjie = collections.defaultdict(list)
    for r in cangjie_rows:
        cangjie[r[0]].append(r[-1])

    script = lexicon.local_script(tables.own_chars())
    slang = lexicon.read_slang(script)
    aliases = {"hk": set(), "tw": set()}
    for word, (region, reading, _) in slang.items():
        if not is_han_word(word):
            aliases[region].add((word, " ".join(reading)))
    jyutping = reading_table("jyutping.tsv", load("jyutping.tsv"), lexicon.JYUTPING, aliases["hk"])
    pinyin = reading_table("pinyin.tsv", load("pinyin.tsv"), lexicon.PINYIN, aliases["tw"])

    check_tones(jyutping, pinyin)
    check(load("jyutping-aliases.tsv") == list(read_tsv(own("jyutping-aliases.tsv"))),
          "粵語輸入別碼與原表不符")

    freq_rows = load("freq.tsv")
    count_bad("freq.tsv", freq_rows, lambda r: len(r) == 2, "欄數不是 2")
    count_bad("freq.tsv", freq_rows, lambda r: is_han_word(r[0]), "字詞不是漢字")
    count_bad("freq.tsv", freq_rows, lambda r: NUMBER.fullmatch(r[-1]) and float(r[-1]) > 0, "次數不是正數")
    freq = {r[0]: float(r[-1]) for r in freq_rows}
    check(len(freq) == len(freq_rows), "freq.tsv：有重複的字詞")
    values = [float(r[-1]) for r in freq_rows]
    check(values == sorted(values, reverse=True), "freq.tsv：沒有按次數由大到小排")
    words = sum(1 for w in freq if len(w) > 1)
    check(30000 <= words <= 250000, f"freq.tsv：詞的數目 {words} 不在三萬至二十五萬之間")

    english_rows = load("english.tsv")
    count_bad("english.tsv", english_rows, lambda r: len(r) == 2, "欄數不是 2")
    # 第一欄保留來源的大小寫（Monday、iPhone）；鍵由 hoho-dictc 轉成小寫。
    count_bad("english.tsv", english_rows, lambda r: ENGLISH_WORD.fullmatch(r[0]), "不是英文字母（可以有撇號）的字")
    count_bad("english.tsv", english_rows, lambda r: NUMBER.fullmatch(r[-1]) and float(r[-1]) > 0, "次數不是正數")
    english = {r[0]: float(r[-1]) for r in english_rows}
    check(len(english) == len(english_rows), "english.tsv：有重複的字")
    check(len(english) >= 30000, f"english.tsv：只有 {len(english)} 個字，不足三萬")
    values = [float(r[-1]) for r in english_rows]
    check(values == sorted(values, reverse=True), "english.tsv：沒有按次數由大到小排")
    english_forms = collections.defaultdict(list)  # 小寫的鍵 → 各寫法，常用的先
    for r in english_rows:
        english_forms[r[0].replace("'", "").lower()].append(r[0])

    for name in ("en2zh.tsv", "emoji.tsv"):
        rows = load(name)
        count_bad(name, rows, lambda r: len(r) >= 2, "少於兩欄")
        count_bad(name, rows, lambda r: LOWER.fullmatch(r[0]), "鍵不是小寫英文字母")
        check(len({r[0] for r in rows}) == len(rows), f"{name}：有重複的鍵")
        if name == "en2zh.tsv":
            en2zh = {r[0]: r[1:] for r in rows}
            count_bad(name, rows, lambda r: all(" " not in c for c in r[1:]), "中文裏有空格")
            count_bad(name, rows, lambda r: not any(re.search(r"[A-Za-z0-9]", c) for c in r[1:]), "中文裏有英文字母或數字")
            count_bad(name, rows, lambda r: len(set(r[1:])) == len(r) - 1, "同一行有重複的中文")
            count_bad(name, rows, lambda r: len(r) <= 5, "多於四個中文")
            check(len(rows) >= 30000, f"{name}：只有 {len(rows)} 行，專有名詞沒有併入")
        else:
            # 打 emoji 的選單：常用的先，所有 emoji 各一次。
            menu = {r[0]: r[1:] for r in rows}.get(tables.EMOJI_MENU_KEY, [])
            common = [c[0] for c in read_tsv(own("emoji-common.tsv"))]
            others = {e for r in rows if r[0] != tables.EMOJI_MENU_KEY for e in r[1:]}
            check(menu[: len(common)] == common, "emoji.tsv：emoji 一行沒有以 emoji-common.tsv 開頭")
            check(len(set(menu)) == len(menu), "emoji.tsv：emoji 一行有重複的 emoji")
            check(others <= set(menu), "emoji.tsv：emoji 一行缺了表裏的 emoji")

    for name in ("t2s.tsv", "t2hk.tsv"):
        rows = load(name)
        count_bad(name, rows, lambda r: len(r) == 2 and len(r[0]) == 1 and len(r[1]) == 1, "不是一字對一字")
        count_bad(name, rows, lambda r: r[0] != r[-1], "原字和轉換後相同")
        check(len({r[0] for r in rows}) == len(rows), f"{name}：有重複的原字")

    rows = load("s2t.tsv")
    count_bad("s2t.tsv", rows, lambda r: len(r) == 2 and len(r[0].encode()) <= 255, "簡繁對照格式錯誤")
    forms = dict(rows)
    check(len(forms) == len(rows) and set(forms) == script.st_chars.keys() | script.st_phrases.keys(),
          "s2t.tsv 應收錄完整的簡體字詞且無重複")
    for word, expected in [("头发", "頭髮"), ("发展", "發展"), ("皇后", "皇后"), ("面条", "麵條")]:
        check(forms.get(word) == expected, f"s2t.tsv 缺少 {word} → {expected}")

    # ---- 沒有簡體字 ----
    for name, items in (("freq.tsv", freq), ("jyutping.tsv", jyutping), ("pinyin.tsv", pinyin)):
        bad = [w for w in items if script.has_simplified(w)]
        check(not bad, f"{name}：{len(bad)} 個字詞有簡體字，例如 {bad[:5]}")
        for c in "这们说对":
            hit = [w for w in items if c in w]
            check(not hit, f"{name}：有簡體字「{c}」，例如 {hit[:3]}")

    # ---- 抽查：倉頡 ----
    # 交代的說明寫「港」是 ehjr，那是「活」的碼（水竹十口）。「港」是水廿金山，etcu；
    # Cangjie5 和 Unihan 的 kCangjie 都是 ETCU。
    for char, code in (("我", "hqi"), ("的", "hapi"), ("香", "hda"), ("港", "etcu"), ("你", "onf"), ("活", "ehjr")):
        check(code in cangjie[char], f"cangjie.tsv：「{char}」應該有 {code}，現在是 {cangjie[char]}")
    # 上游揀同碼字用的 x 碼不收（見 tables.build_cangjie）
    for char, code in (("說", "xyrcr"), ("曰", "xa"), ("𭥗", "xxaa")):
        check(code not in cangjie[char], f"cangjie.tsv：「{char}」不應該有揀字用的 {code}")

    # ---- 抽查：粵拼 ----
    for word, reading in (
        ("你好", "nei5 hou2"), ("我", "ngo5"), ("香港", "hoeng1 gong2"),
        ("唔該", "m4 goi1"), ("係", "hai6"), ("嘅", "ge3"),
    ):
        check(reading in jyutping[word], f"jyutping.tsv：「{word}」應該有 {reading}，現在是 {jyutping[word]}")
    check("佢哋" in jyutping, "jyutping.tsv：沒有「佢哋」")

    # ---- 抽查：拼音 ----
    for word, reading in (("你好", "ni hao"), ("我", "wo"), ("香港", "xiang gang"), ("女", "nv")):
        check(reading in pinyin[word], f"pinyin.tsv：「{word}」應該有 {reading}，現在是 {pinyin[word]}")

    # ---- 抽查：詞頻 ----
    chars = [r[0] for r in freq_rows if len(r[0]) == 1]
    rank = {c: i + 1 for i, c in enumerate(chars)}
    for c in "的是不我一":
        check(rank.get(c, 10**9) <= 30, f"freq.tsv：「{c}」排第 {rank.get(c)}，不在最常用的 30 個字之內")
    for c in "係嘅唔佢咗":
        check(rank.get(c, 10**9) <= 300, f"freq.tsv：「{c}」排第 {rank.get(c)}，不在最常用的 300 個字之內")
    for w in ("香港", "我哋", "可以", "因為", "但係"):
        check(w in freq, f"freq.tsv：沒有「{w}」")

    # ---- 香港用語（data/own/hk-words.tsv） ----
    hk_words = lexicon.read_hk_words(script)
    check(len(hk_words) >= 3, f"hk-words.tsv：只有 {len(hk_words)} 個詞")
    low = [w for w, (prior, _) in hk_words.items() if len(w) > 1 and freq.get(w, 0) < prior]
    check(not low, f"hk-words.tsv：{len(low)} 個詞在 freq.tsv 的次數不及估計的，例如 {low[:5]}")
    for table, items in (("cangjie.tsv", cangjie), ("jyutping.tsv", jyutping), ("pinyin.tsv", pinyin)):
        bad = [w for w in hk_words if any(c not in items for c in w)]
        check(not bad, f"hk-words.tsv：{len(bad)} 個詞有 {table} 沒有的字，例如 {bad[:5]}")
    for table, items in (("jyutping.tsv", jyutping), ("pinyin.tsv", pinyin)):
        bad = [w for w in hk_words if w not in items]
        check(not bad, f"hk-words.tsv：{len(bad)} 個詞在 {table} 沒有讀音，例如 {bad[:5]}")
    lost = [w for w, (_, readings) in hk_words.items() for r in readings if " ".join(r) not in jyutping[w]]
    check(not lost, f"hk-words.tsv：{len(lost)} 個寫明的粵拼不在 jyutping.tsv，例如 {lost[:5]}")
    for word, reading in (("配貨", "pui3 fo3"), ("劏房", "tong1 fong2"), ("八達通", "baat3 daat6 tung1")):
        check(word in freq, f"freq.tsv：沒有「{word}」")
        check(reading in jyutping[word], f"jyutping.tsv：「{word}」應該有 {reading}，現在是 {jyutping[word]}")

    for word, (region, reading, prior) in slang.items():
        pronunciations = jyutping if region == "hk" else pinyin
        check(" ".join(reading) in pronunciations[word], f"zh-slang.tsv：「{word}」缺少指定讀音")
        if is_han_word(word):
            check(freq.get(word, 0) >= prior, f"zh-slang.tsv：「{word}」的次數不及估計")
            check(all(c in cangjie for c in word), f"zh-slang.tsv：「{word}」有字沒有倉頡碼")
            check(word in jyutping and word in pinyin, f"zh-slang.tsv：「{word}」缺少粵拼或拼音")

    # ---- 抽查：英文 ----
    for w in ("the", "extraordinary", "input", "running", "went"):
        check(w in english, f"english.tsv：沒有 {w}")
    check(english.get("the", 0) > english.get("extraordinary", 0), "english.tsv：the 的次數沒有大過 extraordinary")
    check("the" not in en2zh and en2zh.get("taxi", [""])[0] == "的士", "en2zh.tsv：the 不應有中文，taxi 的第一個應是「的士」")

    # ---- 抽查：英文的大小寫 ----
    for key, form in (("monday", "Monday"), ("iphone", "iPhone"), ("i", "I"), ("the", "the"), ("london", "London")):
        got = english_forms.get(key, [])
        check(got[:1] == [form], f"english.tsv：{key} 的第一個寫法應是 {form}，現在是 {got}")
    check(english_forms.get("apple") == ["Apple", "apple"] or english_forms.get("apple") == ["apple", "Apple"],
          f"english.tsv：apple 應有大小寫兩個寫法，現在是 {english_forms.get('apple')}")

    # ---- 抽查：帶撇號的字（鍵不算撇號：打 dont 出 don't） ----
    for key, form in (
        ("dont", "don't"), ("im", "I'm"), ("cant", "can't"), ("wont", "won't"), ("oclock", "o'clock"),
        ("well", "well"), ("were", "were"), ("hell", "hell"), ("shell", "shell"),
        ("bands", "bands"), ("games", "games"), ("womens", "women's"),
    ):
        got = english_forms.get(key, [])
        check(got[:1] == [form], f"english.tsv：{key} 的第一個寫法應是 {form}，現在是 {got}")
    for key, forms in (("its", ("its", "it's")), ("were", ("were", "we're")), ("well", ("well", "we'll")),
                       ("ill", ("ill", "I'll")), ("id", ("id", "I'd")), ("bands", ("bands", "band's"))):
        got = english_forms.get(key, [])
        check(all(f in got for f in forms), f"english.tsv：{key} 之下應該有 {forms}，現在是 {got}")
    check(not any("'" in k for k in en2zh), "en2zh.tsv：鍵裏有撇號")

    # ---- 抽查：專有名詞（Wikidata） ----
    for key, word in (
        ("mtr", "港鐵"), ("rolex", "勞力士"), ("toyota", "豐田"), ("samsung", "三星"),
        ("mcdonalds", "麥當勞"), ("tokyo", "東京"), ("london", "倫敦"),
        ("disneyland", "迪士尼樂園"), ("hsbc", "滙豐"), ("usa", "美國"), ("china", "中國"),
    ):
        got = en2zh.get(key, [])
        check(got[:1] == [word], f"en2zh.tsv：{key} 的第一個應是「{word}」，現在是 {got}")
    for key, word in (("apple", "蘋果"), ("octopus", "八達通"), ("hongkong", "香港"), ("newyork", "紐約")):
        check(word in en2zh.get(key, []), f"en2zh.tsv：{key} 應該有「{word}」，現在是 {en2zh.get(key)}")
    check(bool(en2zh.get("google")), "en2zh.tsv：沒有 google")
    for key in ("it", "us", "her", "up", "in"):
        check(key not in en2zh or not any(len(w) > 3 for w in en2zh[key]),
              f"en2zh.tsv：普通英文字 {key} 之下有專有名詞 {en2zh.get(key)}")
    # 專有名詞的中文要打得出：有詞頻、粵拼和拼音，而且詞頻不是下限
    for word in ("港鐵", "勞力士", "八達通", "迪士尼樂園", "麥當勞"):
        check(word in freq and word in jyutping and word in pinyin, f"「{word}」要同時在 freq、jyutping、pinyin")
    for word in ("港鐵", "八達通", "地鐵", "巴士", "小巴", "的士"):
        check(freq.get(word, 0) > lexicon.FLOOR, f"freq.tsv：「{word}」的次數是下限（{freq.get(word)}）")
    check("gong2 tit3" in jyutping["港鐵"], f"jyutping.tsv：「港鐵」應該有 gong2 tit3，現在是 {jyutping['港鐵']}")

    # ---- 抽查：多音字（讀音的第一個） ----
    for word, reading in (
        ("了解", "liao jie"), ("銀行", "yin hang"), ("長大", "zhang da"), ("重要", "zhong yao"),
        ("音樂", "yin yue"), ("快樂", "kuai le"), ("行為", "xing wei"), ("省略", "sheng lue"), ("略", "lue"),
    ):
        check(pinyin[word][:1] == [reading], f"pinyin.tsv：「{word}」的第一個讀音應是 {reading}，現在是 {pinyin[word]}")
    for word, reading in (
        ("銀行", "ngan4 hong4"), ("行為", "hang4 wai4"), ("長大", "zoeng2 daai6"), ("重要", "zung6 jiu3"),
    ):
        check(jyutping[word][:1] == [reading], f"jyutping.tsv：「{word}」的第一個讀音應是 {reading}，現在是 {jyutping[word]}")

    # ---- 日文 ----
    japanese.check_japanese(check)

    # ---- 翻譯 ----
    ja_surfaces = {r[4] for r in load_rows("ja_words.tsv")}
    translated = translation.check_translation(check, script, freq, ja_surfaces, set(english_forms) | set(en2zh))

    # ---- 覆蓋率 ----
    top = chars[:5000]
    check(len(top) == 5000, f"freq.tsv：單字不足 5,000 個（{len(chars)}）")
    print("最常用的 5,000 個字（按 freq.tsv）：")
    for label, table in (("倉頡碼", cangjie), ("粵拼", jyutping), ("拼音", pinyin)):
        have = sum(1 for c in top if c in table)
        missing = [c for c in top if c not in table]
        print(f"  有{label}：{have}（{have / len(top):.2%}）" + (f"，沒有的：{''.join(missing[:40])}" if missing else ""))
    words = [w for w in sorted(freq, key=lambda w: (-freq[w], w)) if is_han_word(w)][:5000]
    zh2en, zh2ja = translated.get("zh2en.tsv", {}), translated.get("zh2ja.tsv", {})
    print("最常用的 5,000 個字詞（按 freq.tsv）：")
    print(f"  有英文：{sum(1 for w in words if w in zh2en) / len(words):.2%}，有日文：{sum(1 for w in words if w in zh2ja) / len(words):.2%}")
    finish()


def load_rows(name):
    """不做格式檢查，只讀出各行（大的表用）。"""
    with open(os.path.join(TSV, name), encoding="utf-8") as f:
        return [line.rstrip("\n").split("\t") for line in f if not line.startswith("#")]


def finish():
    print(f"通過 {passed} 項，不通過 {len(failures)} 項")
    for message in failures:
        print("不通過：" + message)
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()

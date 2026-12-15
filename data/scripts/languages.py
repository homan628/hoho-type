"""Generate optional Latin word lists and proper names. The output preserves
the original text. Only lookup keys are folded to unaccented ASCII letters.
"""
import collections
import gzip
import json
import re
import unicodedata

import wikidata
from common import own, raw, read_tsv, source_header, write_tsv

WORDS = ("de", "fr", "es", "it")
NAMES = {"brand": "brands", "business": "brands", "human": "people",
         "admin": "places", "place": "places"}
SPECIAL = str.maketrans({"ß": "ss", "æ": "ae", "œ": "oe", "ø": "o", "đ": "d",
                         "ł": "l", "ð": "d", "þ": "th", "ı": "i"})
UMLAUTS = str.maketrans({"ä": "ae", "ö": "oe", "ü": "ue"})
ENTRY = re.compile(r"\s*word=([^,]*),f=(\d+),flags=([^,]*)")


def keys(text):
    # Never silently drop non-Latin words or numbers from an otherwise valid key.
    base = text.casefold().translate(SPECIAL)
    variants = {base, base.translate(UMLAUTS)}
    if "&" in base:
        variants.update(form.replace("&", "and") for form in list(variants))
    for variant in sorted(variants):
        folded = unicodedata.normalize("NFKD", variant)
        folded = "".join(c for c in folded if not unicodedata.combining(c))
        if any(c.isalnum() and not ("a" <= c <= "z") for c in folded):
            continue
        key = re.sub("[^a-z]", "", folded)
        if 2 <= len(key) <= 64:
            yield key


def words(language):
    path = raw("aosp-latinime", language + "_wordlist.combined.gz")
    with gzip.open(path, "rt", encoding="utf-8") as stream:
        for line in stream:
            if entry := ENTRY.match(line):
                word, freq, flags = entry.groups()
                if int(freq) and "offensive" not in flags and "nonword" not in flags:
                    if all(c.isalpha() or c in "'’-" for c in word):
                        yield language, word, int(freq)


def japanese_aliases(group, label):
    # 和文姓名可按姓氏在前或在後輸入。標示長音的羅馬字亦可按假名拼寫。
    forms = [label]
    parts = label.split()
    if group == "people" and len(parts) == 2 and all(p.replace("-", "").isalpha() for p in parts):
        forms.append(" ".join(reversed(parts)))
    for form in forms:
        if form != label:
            yield from keys(form)
        long_vowels = form.casefold().replace("ō", "ou").replace("ū", "uu")
        if long_vowels != form.casefold():
            yield from keys(long_vowels)


def proper_names():
    items = wikidata.selected(wikidata.read_items(), wikidata.read_classes())
    for row in wikidata.read_labels():
        if row["id"] not in items:
            continue
        count, category, tags = items[row["id"]]
        group = NAMES.get(category)
        labels = row["labels"]
        label = labels.get("en") or labels.get("mul")
        if not group or not label or wikidata.NAMESPACE.match(label):
            continue
        if label[0].isupper() or group == "brands":
            aliases = japanese_aliases(group, label) if "jp" in tags else ()
            yield group, label, min(count, 300), aliases


def catalog_names():
    """Bulk additions backfill missing keys. Keep short codes for curated entries."""
    with open(raw("simple-icons", "simple-icons.json"), encoding="utf-8") as stream:
        for entry in json.load(stream):
            yield "brands", entry["title"], 40

    with open(raw("cldr", "en-territories.json"), encoding="utf-8") as stream:
        territories = json.load(stream)["main"]["en"]["localeDisplayNames"]["territories"]
        for code, name in territories.items():
            # Skip alternate spellings, test locales and placeholder regions.
            if re.fullmatch("[A-Z]{2}", code) and code not in {"XA", "XB", "ZZ"}:
                yield "places", name, 65

    with open(raw("natural-earth", "ne_10m_populated_places.geojson"), encoding="utf-8") as stream:
        for feature in json.load(stream)["features"]:
            city = feature["properties"]
            name = city["NAME_EN"]
            # Some labels contain map symbols or descriptive text.
            if name and name[0].isupper() and all(c.isalpha() or c in " .-'’‘–/" for c in name):
                yield "places", name, 30 - city["SCALERANK"]


LOCALES = ("zh", "en", "ja", "ko", "de", "fr", "es", "it")
ORIGINAL = frozenset(("zh", "en", "ja"))


def concepts():
    """Join translations by the same concept, never via another word's loose synonyms."""
    from translation import CLDR_LOCALES, cldr_names

    # A curated sense takes precedence over generic CLDR labels such as "input".
    for fields in read_tsv(own("multilingual.tsv")):
        if len(fields) != len(LOCALES) or any(not part.strip() for field in fields for part in field.split("|")):
            raise ValueError("multilingual.tsv requires eight nonempty language columns")
        yield fields, True

    def aligned(row):
        return [row.get("zh-Hant-HK") or row.get("zh-Hant")] + [row.get(key) for key in LOCALES[1:]]

    names = cldr_names(CLDR_LOCALES + ("ko",) + WORDS)
    for key, values in sorted(names.items()):
        if key[0] != "territory" or key[1] != "ZZ":
            yield aligned(values), False

    # Only the official short text name. Search keywords are not synonyms.
    annotations = collections.defaultdict(dict)
    for language in ("zh-Hant",) + LOCALES[1:]:
        with open(raw("cldr", f"{language}-annotations.json"), encoding="utf-8") as f:
            rows = json.load(f)["annotations"]["annotations"]
        for emoji, row in rows.items():
            if (names := row.get("tts")) and len(emoji) == 1 and ord(emoji) >= 0x2600:
                annotations[emoji][language] = names[0]
    for _, values in sorted(annotations.items()):
        yield aligned(values), False


def add_translations(rows):
    # Index a single target per language and sense. Do not replace the original
    # zh/en/ja WordNet tables or present translations for partial input codes.
    indexed = set()
    for fields, curated in concepts():
        if not all(fields):
            continue
        spellings = [" ".join(word.split()).split("|") for word in fields]
        if any(not name.isprintable() or len(name) > 96 or len(name.encode("utf-8")) > 240
               for words in spellings for name in words):
            if curated:
                raise ValueError(f"invalid multilingual term: {fields[1]}")
            continue
        for source, aliases in zip(LOCALES, spellings):
            if curated and source == "ko":
                # Derive spacing from a complete, attested phrase. Hangul is
                # assembled at runtime from either supported keyboard method.
                compact = re.sub(r"[ .!?]", "", aliases[0])
                if compact != aliases[0] and re.fullmatch("[가-힣]{2,64}", compact):
                    rows.setdefault(("ko", compact, aliases[0]), 1)
            if curated and source in WORDS:
                # Retain a word's original dictionary weight if it already exists.
                for code in keys(aliases[0]):
                    rows.setdefault((source, code, aliases[0]), 1)
            for spelling in aliases:
                if not curated and (len(spelling) <= 1 or not any(ch.isalpha() for ch in spelling)):
                    continue
                source_key = source + ":" + spelling.lower()
                if source_key in indexed:
                    continue
                indexed.add(source_key)
                for priority, (to, words) in enumerate(zip(LOCALES, spellings)):
                    if source == to or spelling == words[0]:
                        continue
                    # Missing translations of complete authored terms can be
                    # supplied without training or revising single characters.
                    if source in ORIGINAL and to in ORIGINAL and (not curated or len(spelling) < 2):
                        continue
                    rows["tr", source_key, to + ":" + words[0]] = len(LOCALES) - priority


def add_shortforms(rows):
    """Exact keys only. Keep original casing, expansion and translations in author order."""
    seen = set()
    # Reverse lookup may collect two senses. Reuse each target once.
    index = collections.defaultdict(dict)
    for row in read_tsv(own("shortforms.tsv")):
        if len(row) not in (4, 9):
            raise ValueError(f"shortforms.tsv: expected four or nine fields: {row}")
        codes = row[0].split("|")
        translations = []
        for lang, field in zip(("zh", "ja", "ko", *WORDS), row[2:]):
            translations.extend((lang, text) for text in field.split("|"))
        for text in [row[1], *(v for _, v in translations)]:
            if not text.isprintable() or text.strip() != text or not 1 <= len(text) <= 125 or len(text.encode()) > 240:
                raise ValueError(f"shortforms.tsv: invalid text for {row[0]!r}: {text!r}")
        for code in codes:
            key = code.lower()
            if not re.fullmatch("[a-zA-Z]{3,64}", code) or key in seen:
                raise ValueError(f"shortforms.tsv: invalid or repeated abbreviation: {code!r}")
            seen.add(key)
            targets = [("en", code), ("en", row[1]), *translations]
            index["en:" + key].update(dict.fromkeys(targets))
        # Only Chinese and Japanese words need a reverse lookup. Do not
        # introduce abbreviations for ordinary English keys such as "today".
        for lang, text in translations:
            if lang in ("zh", "ja") and len(text) >= 2:
                reverse = index[lang + ":" + text.lower()]
                reverse.setdefault(("en", codes[0]))
                reverse.setdefault(("en", row[1]))
                for to, value in translations:
                    if to in ("zh", "ja") and to != lang and value != text:
                        reverse.setdefault((to, value))
    for key, targets in index.items():
        if len(targets) > 100:
            raise ValueError(f"shortforms.tsv: too many alternatives for {key!r}")
        for rank, (lang, text) in enumerate(targets):
            rows["short", key, lang + ":" + text] = 100 - rank


def build_languages():
    rows = {}

    own_names = list(read_tsv(own("proper-names.tsv")))
    # Prefer the curated brand casing without collapsing common words or
    # punctuation-distinct products like Apple TV and Apple TV+.
    brand_case = {name.casefold(): name for group, name, *_ in own_names if group == "brands"}

    def add(group, text, weight, aliases=(), *, skip_known=None):
        if text != text.strip() or len(text) > 128 or not text.isprintable():
            return
        for key in [*keys(text), *aliases]:
            if not re.fullmatch("[a-z]{2,64}", key):
                raise ValueError(f"invalid input code {key!r}")
            if skip_known is not None and (len(key) < 4 or (group, key) in skip_known):
                continue
            entry = (group, key, text)
            rows[entry] = max(weight, rows.get(entry, 0))

    for language in WORDS:
        for row in words(language):
            add(*row)
    for group, text, weight, aliases in proper_names():
        if group == "brands":
            text = brand_case.get(text.casefold(), text)
        add(group, text, weight, aliases)
    for group, text, *aliases in own_names:
        add(group, text, 500, aliases[0].split() if aliases else ())
    # Keep the established spelling and aliases (e.g. Hermès, BlackBerry).
    # Only the supplementary catalogues use the four-letter minimum.
    known = {(group, key) for group, key, _ in rows if group in ("brands", "places")}
    for group, text, weight in catalog_names():
        add(group, text, weight, skip_known=known)
    add_translations(rows)
    add_shortforms(rows)
    header = source_header("shortforms", "multilingual", "aosp-latinime", "wikidata", "proper-names",
                           "simple-icons", "cldr", "natural-earth")
    header.append("# language/name group, letters, text, relative weight")
    header.append("# ko, unspaced Hangul, phrase with spaces and punctuation, priority")
    header.append("# tr, source-language:lowercase spelling, target-language:display spelling, priority")
    header.append("# short, source-language:exact spelling, target-language:abbreviation/expansion/translation, priority")
    return write_tsv("languages.tsv", header,
                     ((*row, str(weight)) for row, weight in sorted(rows.items())))


def check_languages(check):
    from common import TSV
    import os
    counts = collections.Counter()
    # Exercise the three catalogues separately from hand-picked names.
    samples = {("brands", "simpleicons", "Simple Icons"),
               ("places", "cotedivoire", "Côte d’Ivoire"),
               ("places", "siemreap", "Siem Reap")}
    probes = {("en:cliche", "ko:클리셰"), ("ko:안녕하세요", "zh:你好"),
              ("de:straße", "fr:rue"), ("fr:français", "it:francese"),
              ("es:mañana", "zh:明天"), ("it:città", "zh:城市"),
              ("zh:新資料", "ja:新しいデータ"), ("zh:今日食咗飯", "en:ate today")}
    samples.update({("ko", "안녕히가세요", "안녕히 가세요"), ("fr", "abientot", "À bientôt !"),
                    ("de", "schoenentag", "Schönen Tag!"), ("es", "comoestas", "¿Cómo estás?"),
                    ("it", "dovelastazione", "Dov’è la stazione?")})
    short = {("en:tmr", "en:tmr", "100"), ("en:tmrw", "en:tomorrow", "99"),
             ("en:tmr", "zh:明天", "98"), ("en:tmr", "zh:聽日", "97"),
             ("en:asap", "ja:なるはや", "96"), ("ja:なるはや", "en:ASAP", "100"),
             ("zh:盡快", "en:ASAP", "100")}
    previous = None
    valid = True
    for row in read_tsv(os.path.join(TSV, "languages.tsv")):
        if len(row) != 4:
            valid = False
            continue
        group, key, text, score = row
        if group in ("tr", "short"):
            source, _, base = key.partition(":")
            to, _, value = text.partition(":")
            valid &= bool(source in LOCALES and to in LOCALES and base and value and key.isprintable()
                          and len(f"{group}:{key}".encode()) <= 255)
            if group == "tr":
                valid &= source != to
                probes.discard((key, text))
            else:
                valid &= source in ORIGINAL and (source == "en" or source != to)
                short.discard((key, text, score))
        elif group == "ko":
            valid &= bool(re.fullmatch("[가-힣]{2,64}", key)) and re.sub(r"[ .!?]", "", text) == key
        else:
            valid &= bool(re.fullmatch("[a-z]{2,64}", key))
        valid &= bool(text and text.isprintable() and len(text) <= 128 and score.isdigit() and int(score) > 0)
        valid &= previous is None or previous < row[:3]
        previous = row[:3]
        counts[group] += 1
        samples.discard((group, key, text))
    check(not samples, f"languages.tsv 缺少專名：{sorted(samples)}")
    check(valid, "languages.tsv 含無效、重複或未排序的詞條")
    check(not probes, f"languages.tsv 缺少翻譯：{sorted(probes)}")
    check(not short, f"languages.tsv 缺少縮寫、展開或反查：{sorted(short)}")
    check(counts.keys() == set(WORDS) | set(NAMES.values()) | {"tr", "ko", "short"}, "languages.tsv 的類別不完整")
    for group in WORDS:
        check(counts[group] >= 10000, f"languages.tsv {group} 的詞條不足一萬個")
    for group in set(NAMES.values()):
        check(counts[group] >= 100, f"languages.tsv {group} 的詞條不足一百個")

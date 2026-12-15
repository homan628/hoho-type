#!/usr/bin/env python3
"""由 data/raw 和 data/own 產生 data/tsv 的全部表。

用法（先跑 fetch.py）：
    python3 -I data/scripts/build.py

同樣的 data/raw 和 data/own，每次產生的檔逐個位元組相同。只用標準庫（Python 3.11 以上）。
"""

import os
import sys

# -I 之下 Python 不會把腳本的資料夾加入搜尋路徑，這裏只加自己的 data/scripts。
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import japanese  # noqa: E402
import languages  # noqa: E402
import lexicon  # noqa: E402
import postal  # noqa: E402
import tables  # noqa: E402
import translation  # noqa: E402


def main():
    report = []
    n, skipped = tables.build_cangjie()
    report.append(("cangjie.tsv", n, f"不收的行：{skipped}"))
    n1, n2, n3 = tables.build_opencc_tables()
    report.append(("t2s.tsv", n1, ""))
    report.append(("t2hk.tsv", n2, ""))
    report.append(("s2t.tsv", n3, ""))
    report.append(("languages.tsv", languages.build_languages(), ""))
    report.append(("postal.tsv", postal.build_postal(), ""))
    n, skipped, added = tables.build_english()
    report.append(("english.tsv", n, f"不收的字：{skipped}；按 data/own 補上或調高 {added} 個"))
    own_chars = tables.own_chars()
    script = lexicon.local_script(own_chars)
    n, name_prior, en2zh_stats = tables.build_en2zh(script)
    report.append(("en2zh.tsv", n, ""))
    report.append(("emoji.tsv", tables.build_emoji(), ""))
    counts, stats = lexicon.build_lexicon(own_chars, name_prior)
    stats.update(en2zh_stats)
    for name, n in counts.items():
        report.append((name, n, ""))
    report.append(("tones.tsv", lexicon.build_tones(), ""))
    report.extend(japanese.build_japanese())
    # 翻譯的表要讀 freq.tsv、english.tsv 和 ja_words.tsv，所以最後才做
    report.extend(translation.build_translation(script))
    for name, n, note in report:
        print(f"{name}\t{n} 行" + (f"\t{note}" if note else ""))
    print()
    for key, value in stats.items():
        print(f"{key}：{value}")
    off = tables.own_variant_report()
    print(f"data/own 裏不是 variants.tsv 用字的詞：{len(off)} 個 {off[:20]}")


if __name__ == "__main__":
    main()

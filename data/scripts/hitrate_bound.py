"""首選命中率的上限：速成打字員逐詞打 HKCanCor，不看上文、沒有學習記錄時，最多可以中幾多。

`hoho hitrate` 量的是引擎實際的命中率。這個腳本不經引擎，只回答三個問題：

1. 每個碼只可以有一個第一位。如果次序完全按這份語料自己的次數排（即是拿答案來排），
   命中率是多少？這是任何「同一串字母次序永遠一樣」的排法在這份語料的上限。
2. 如果次序只按另一半語料的次數排（一半用來統計、另一半用來量，兩邊對調再平均），
   命中率是多少？這是一份同樣大小的粵語口語詞頻在沒見過的對話上做得到的。
3. 照現在 `data/tsv/freq.tsv` 的次數排，命中率是多少？應該和 `hoho hitrate` 的數字相近。

用法：python3 -I data/scripts/hitrate_bound.py
"""

import collections
import glob
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from common import OWN, RAW, TSV, read_tsv  # noqa: E402

SYLLABLE = re.compile(r"[a-z]+[1-6]")


def is_han(word):
    return bool(word) and all("㐀" <= c <= "鿿" or "豈" <= c <= "﫿" or ord(c) >= 0x20000 for c in word)


def quick(code):
    return code if len(code) < 2 else code[0] + code[-1]


def read_files():
    """每個檔一個清單，裏面是 (碼, 詞)。寫法照字典：先按 hkcancor-rewrite.tsv 和 variants.tsv 改寫。"""
    rewrite = {(c, jp): to for c, jp, to in read_tsv(os.path.join(OWN, "hkcancor-rewrite.tsv"))}
    variants = {row[0][0]: row[1][0] for row in read_tsv(os.path.join(OWN, "variants.tsv"))}
    code = {}
    for row in read_tsv(os.path.join(TSV, "cangjie.tsv")):
        code.setdefault(row[0], row[1])
    files = []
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
        tokens = []
        for i, (key, value) in enumerate(tiers):
            if not key.startswith("*"):
                continue
            words = value.split()
            mor = tiers[i + 1][1].split() if i + 1 < len(tiers) and tiers[i + 1][0] == "%mor:" else []
            for n, word in enumerate(words):
                if not is_han(word):
                    continue
                syllables = SYLLABLE.findall(mor[n].partition("|")[2]) if n < len(mor) else []
                if len(syllables) == len(word):
                    out = ""
                    for c, s in zip(word, syllables):
                        to = rewrite.get((c, s))
                        if to == "-":
                            continue
                        out += to if to else variants.get(c, c)
                    word = out
                else:
                    word = "".join(variants.get(c, c) for c in word)
                if word and all(c in code for c in word):
                    tokens.append(("".join(quick(code[c]) for c in word), word))
        files.append(tokens)
    return files


def hits(rank, tokens):
    """rank：碼 → 第一位的詞。"""
    return sum(1 for key, word in tokens if rank.get(key) == word)


def first_by_count(tokens):
    by_code = collections.defaultdict(collections.Counter)
    for key, word in tokens:
        by_code[key][word] += 1
    return {key: counts.most_common(1)[0][0] for key, counts in by_code.items()}


def main():
    files = read_files()
    everything = [t for tokens in files for t in tokens]
    total = len(everything)
    print(f"HKCanCor：{len(files)} 個檔，{total} 個打得出速成碼的詞")

    own = hits(first_by_count(everything), everything)
    print(f"1. 次序按這份語料自己的次數排（上限）：{own / total:.2%}")

    halves = [[t for i, tokens in enumerate(files) if i % 2 == h for t in tokens] for h in (0, 1)]
    held = hits(first_by_count(halves[0]), halves[1]) + hits(first_by_count(halves[1]), halves[0])
    print(f"2. 次序只按另一半語料的次數排：{held / total:.2%}")

    freq = {}
    for row in read_tsv(os.path.join(TSV, "freq.tsv")):
        freq[row[0]] = float(row[1])
    by_code = collections.defaultdict(set)
    for key, word in everything:
        by_code[key].add(word)
    # 字典裏同碼而語料沒有出現過的詞也會搶第一位，所以由整張詞頻表找每個碼最常用的詞
    code = {}
    for row in read_tsv(os.path.join(TSV, "cangjie.tsv")):
        code.setdefault(row[0], row[1])
    best = {}
    for word, count in freq.items():
        if not all(c in code for c in word):
            continue
        key = "".join(quick(code[c]) for c in word)
        if key in by_code and (key not in best or count > best[key][0]):
            best[key] = (count, word)
    now = hits({key: word for key, (_, word) in best.items()}, everything)
    print(f"3. 次序按現在 freq.tsv 的次數排：{now / total:.2%}")

    single = sum(1 for _, word in everything if len(word) == 1)
    print(f"單字佔這些詞的 {single / total:.2%}")


if __name__ == "__main__":
    main()

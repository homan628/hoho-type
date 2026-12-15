"""日文的表：ja_words.tsv、ja_matrix.tsv、ja_pos.tsv、ja_segment.tsv。

全部來自 data/raw/mozc（Mozc 的開源字典、接續成本和文節規則）。build.py 叫 build_japanese()，
check.py 叫 check_japanese()。下載回來的檔只當文字讀。

segmenter.def 和 boundary.def 的規則照 Mozc 產生資料的兩個腳本的讀法重寫：
converter/gen_segmenter_code.py 和 converter/gen_boundary_data.py。那兩個檔的聲明在下面。
"""

# Copyright 2010-2021, Google Inc.
# All rights reserved.
#
# Redistribution and use in source and binary forms, with or without
# modification, are permitted provided that the following conditions are
# met:
#
#     * Redistributions of source code must retain the above copyright
# notice, this list of conditions and the following disclaimer.
#     * Redistributions in binary form must reproduce the above
# copyright notice, this list of conditions and the following disclaimer
# in the documentation and/or other materials provided with the
# distribution.
#     * Neither the name of Google Inc. nor the names of its
# contributors may be used to endorse or promote products derived from
# this software without specific prior written permission.
#
# THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
# "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
# LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
# A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
# OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
# SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
# LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
# DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
# THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
# (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
# OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

import os
import re

from common import TSV, own, raw, read_tsv, source_header, write_tsv

WORD_FILES = [f"dictionary{i:02d}.txt" for i in range(10)]

# 成本是 -500 × ln(機率)，Mozc 的字典檔用 15 位元存。
MAX_COST = 32767
# 未知的字和阿拉伯數字用哪個品詞：Mozc 的 src/data/rules/pos_matcher_rule.def 的
# Unknown 和 Number 兩條，取符合的第一個 id。
UNKNOWN_POS = "名詞,サ変接続"
NUMBER_POS = "名詞,数,アラビア数字"


def read_pos():
    """id.def：每行「id 品詞」，id 由 0 起連續。"""
    features = []
    with open(raw("mozc", "id.def"), encoding="utf-8") as f:
        for line in f:
            fields = line.split()
            if len(fields) != 2 or int(fields[0]) != len(features):
                raise SystemExit(f"id.def 的格式和預期不同：{line!r}")
            features.append(fields[1])
    return features


def read_slang():
    """用完整讀音編入詞典，沒有由單字、動詞詞幹等觸發的捷徑。"""
    seen = set()
    for n, row in enumerate(read_tsv(own("ja-slang.tsv")), 1):
        if not (
            len(row) == 4
            and re.fullmatch(r"[ぁ-ゖー]{3,}", row[0])
            and row[1].strip() == row[1] and row[1]
            and row[2] in ("名詞", "感動詞")
            and is_int(row[3], 1, MAX_COST)
        ):
            raise SystemExit(f"ja-slang.tsv 第 {n} 項格式不合：{row}")
        reading, text, kind, cost = row
        if (reading, text) in seen:
            raise SystemExit(f"ja-slang.tsv 第 {n} 項重複：{row}")
        seen.add((reading, text))
        yield reading, text, kind, int(cost)


def read_words(features):
    """十個字典檔合成一份：讀音、左 id、右 id、成本、表記。

    不收讀音訂正的條目（多一欄 SPELLING_CORRECTION：讀音是常見的錯打法，例如
    「しゅみれーしょん」出「シミュレーション」）。Mozc 會在這種候選旁邊標「もしかして」，
    hoho type 沒有這個標示，出一個讀音和打的不同的詞只會像錯字。
    """
    pos_count = len(features)
    best = {}
    stats = {"讀到": 0, "讀音訂正": 0, "讀音前後有空白": 0, "表記前後有空白": 0, "重複": 0}
    for name in WORD_FILES:
        with open(raw("mozc", name), encoding="utf-8", newline="\n") as f:
            for line in f:
                cols = line.rstrip("\n").split("\t")
                stats["讀到"] += 1
                if len(cols) == 6 and cols[5] == "SPELLING_CORRECTION":
                    stats["讀音訂正"] += 1
                    continue
                if len(cols) != 5:
                    raise SystemExit(f"{name}：欄數不是 5：{line!r}")
                reading, lid, rid, cost, text = cols
                lid, rid, cost = int(lid), int(rid), int(cost)
                if not (0 < lid < pos_count and 0 < rid < pos_count and 0 <= cost <= MAX_COST):
                    raise SystemExit(f"{name}：id 或成本超出範圍：{line!r}")
                if reading != reading.strip() or not reading or reading.startswith("#"):
                    # 表的格式不容許欄的前後有空白，# 開頭的行是註解。
                    stats["讀音前後有空白"] += 1
                    continue
                if text != text.strip():
                    stats["表記前後有空白"] += 1
                    text = text.strip()
                if not text:
                    raise SystemExit(f"{name}：沒有表記：{line!r}")
                key = (reading, lid, rid, text)
                old = best.get(key)
                if old is not None:
                    stats["重複"] += 1
                if old is None or cost < old:
                    best[key] = cost
    pos = {"名詞": first_pos(features, "名詞,一般,"), "感動詞": first_pos(features, "感動詞,")}
    stats["網絡用語"] = 0
    for reading, text, kind, cost in read_slang():
        key = (reading, pos[kind], pos[kind], text)
        best[key] = min(best.get(key, MAX_COST), cost)
        stats["網絡用語"] += 1
    rows = sorted((r, cost, text, lid, rid) for (r, lid, rid, text), cost in best.items())
    return rows, stats


def read_matrix(pos_count):
    """connection_single_column.txt：第一行是 id 的數目 N，之後 N × N 行。

    第 n 行（由 0 起）是「前一詞的右 id = n ÷ N、後一詞的左 id = n mod N」的成本
    （Mozc 的 data_manager/gen_connection_data.py）。句首接句尾的一格照 Mozc 當作 0。
    """
    with open(raw("mozc", "connection_single_column.txt"), encoding="ascii") as f:
        size = int(f.readline())
        if size != pos_count:
            raise SystemExit(f"接續成本是 {size} 個 id，id.def 有 {pos_count} 個")
        costs = [int(line) for line in f]
    if len(costs) != size * size:
        raise SystemExit(f"接續成本有 {len(costs)} 行，應該是 {size * size}")
    if min(costs) < 0 or max(costs) > 0xFFFF:
        raise SystemExit("接續成本超出 16 位元")
    costs[0] = 0
    return costs


def rule_lines(name):
    with open(raw("mozc", name), encoding="utf-8") as f:
        for line in f:
            if len(line) > 1 and not line.startswith("#"):
                yield line.split()


def segment_bits(features):
    """segmenter.def：每個「前一詞的右 id」對所有「後一詞的左 id」是不是文節邊界。

    回傳一串整數，第 rid 個的第 lid 個位元是 1 就是邊界。規則由上而下，先符合的算；
    都不符合就是邊界；句首和句尾（id 0）一定是邊界。
    """
    order = sorted(range(len(features)), key=lambda i: features[i])

    def mask_of(pattern):
        if pattern == "*":
            return (1 << len(features)) - 1
        rx = re.compile(pattern.replace("*", "[^,]+"))
        # 上游把符合的 id 寫成一段段範圍：品詞排序後連續符合的一段，取頭尾兩個 id。
        mask = 0
        run = []
        for i in order + [None]:
            if i is not None and rx.match(features[i]):
                run.append(i)
                continue
            if run:
                low, high = run[0], run[-1]
                if low > high:
                    raise SystemExit(f"segmenter.def：{pattern} 的 id 範圍反了")
                mask |= ((1 << (high - low + 1)) - 1) << low
                run = []
        if mask == 0:
            raise SystemExit(f"segmenter.def：沒有品詞符合 {pattern}")
        return mask

    count = len(features)
    everything = (1 << count) - 1
    boundary = [0] * count
    undecided = [everything] * count
    rules = 0
    for fields in rule_lines("segmenter.def"):
        if len(fields) != 3 or fields[2].lower() not in ("true", "false"):
            raise SystemExit(f"segmenter.def 的格式和預期不同：{fields}")
        rules += 1
        left, right = mask_of(fields[0]), mask_of(fields[1])
        is_boundary = fields[2].lower() == "true"
        for rid in range(count):
            if left >> rid & 1:
                hit = undecided[rid] & right
                if is_boundary:
                    boundary[rid] |= hit
                undecided[rid] &= ~hit
    for rid in range(count):
        boundary[rid] |= undecided[rid]
        boundary[rid] |= 1
    boundary[0] = everything
    return boundary, rules


def penalties(features):
    """boundary.def：一句開頭的詞（按左 id）和結尾的詞（按右 id）的懲罰。先符合的算，沒有就是 0。"""
    prefix, suffix = [], []
    rules = 0
    for fields in rule_lines("boundary.def"):
        if len(fields) != 3 or fields[0] not in ("PREFIX", "SUFFIX"):
            raise SystemExit(f"boundary.def 的格式和預期不同：{fields}")
        rules += 1
        cost = int(fields[2])
        if not 0 <= cost <= 0xFFFF:
            raise SystemExit(f"boundary.def：懲罰超出 16 位元：{fields}")
        pattern = "^" + fields[1].replace("*", "[^,]+")
        if not pattern.endswith(","):
            pattern += "(?:,|$)"
        (prefix if fields[0] == "PREFIX" else suffix).append((re.compile(pattern), cost))

    def cost_of(patterns, feature):
        for rx, cost in patterns:
            if rx.match(feature):
                return cost
        return 0

    return (
        [cost_of(prefix, f) for f in features],
        [cost_of(suffix, f) for f in features],
        rules,
    )


def first_pos(features, prefix):
    for i, feature in enumerate(features):
        if feature.startswith(prefix):
            return i
    raise SystemExit(f"id.def 沒有 {prefix}")


def build_japanese():
    """產生四張表，回傳（表名、行數、備註）的清單。"""
    header = source_header("mozc")
    features = read_pos()
    count = len(features)

    rows, stats = read_words(features)
    n_words = write_tsv(
        "ja_words.tsv",
        source_header("mozc", "ja-slang") + ["# 讀音、左 id、右 id、成本、表記"],
        ((reading, str(lid), str(rid), str(cost), text) for reading, cost, text, lid, rid in rows),
    )

    costs = read_matrix(count)
    n_matrix = write_tsv(
        "ja_matrix.tsv",
        header + ["# 第 r 行第 l 欄（都由 0 起）：前一詞的右 id 是 r、後一詞的左 id 是 l 的接續成本"],
        (map(str, costs[r * count : (r + 1) * count]) for r in range(count)),
    )

    boundary, segment_rules = segment_bits(features)
    # 文節規則只分得出少數幾類品詞：邊界完全相同的 id 歸成一類。
    left_rows = sorted(set(boundary))
    left_class = [left_rows.index(bits) for bits in boundary]
    columns = [
        tuple(boundary[rid] >> lid & 1 for rid in range(count)) for lid in range(count)
    ]
    right_columns = sorted(set(columns))
    right_class = [right_columns.index(column) for column in columns]
    right_member = [right_class.index(c) for c in range(len(right_columns))]
    n_segment = write_tsv(
        "ja_segment.tsv",
        header + ["# 第 a 行第 b 欄（都由 0 起）：前一詞是前類 a、後一詞是後類 b 時，1 是文節邊界"],
        (
            (str(bits >> lid & 1) for lid in right_member)
            for bits in left_rows
        ),
    )

    prefix, suffix, boundary_rules = penalties(features)
    unknown = first_pos(features, UNKNOWN_POS)
    number = first_pos(features, NUMBER_POS)
    role = {unknown: "unknown", number: "number"}
    n_pos = write_tsv(
        "ja_pos.tsv",
        header + ["# id、品詞、前類、後類、句首懲罰、句尾懲罰、用途"],
        (
            (
                str(i),
                features[i],
                str(left_class[i]),
                str(right_class[i]),
                str(prefix[i]),
                str(suffix[i]),
                role.get(i, "-"),
            )
            for i in range(count)
        ),
    )

    dropped = "；".join(f"{k} {v}" for k, v in stats.items())
    return [
        ("ja_words.tsv", n_words, dropped),
        ("ja_matrix.tsv", n_matrix, f"{count} × {count}"),
        ("ja_pos.tsv", n_pos, f"未知的字用 id {unknown}，阿拉伯數字用 id {number}"),
        (
            "ja_segment.tsv",
            n_segment,
            f"前類 {len(left_rows)} 個、後類 {len(right_columns)} 個；"
            f"segmenter.def {segment_rules} 條，boundary.def {boundary_rules} 條",
        ),
    ]


def read_rows(name, check):
    """逐行讀一張表：UTF-8、LF、沒有空欄、欄的前後沒有空白。大的表不一次過放進記憶體。"""
    path = os.path.join(TSV, name)
    if not os.path.exists(path):
        check(False, f"缺 {name}")
        return
    bad = 0
    rows = 0
    last = "\n"
    with open(path, encoding="utf-8", newline="") as f:
        for line in f:
            last = line
            if line.startswith("#"):
                continue
            cols = line.rstrip("\n").split("\t")
            if "\r" in line or any(c == "" or c != c.strip() for c in cols):
                bad += 1
            rows += 1
            yield cols
    check(last.endswith("\n"), f"{name}：檔尾要有換行")
    check(bad == 0, f"{name}：{bad} 行有空欄、多餘的空白或 CR")
    check(rows > 0, f"{name}：沒有內容")


def is_int(text, low, high):
    return text.isascii() and text.isdigit() and low <= int(text) <= high


def check_japanese(check):
    """檢查四張表的格式、大小和幾個抽查。check(ok, message) 由 check.py 提供。"""
    pos = list(read_rows("ja_pos.tsv", check))
    count = len(pos)
    check(count == 2672, f"ja_pos.tsv：{count} 個 id，Mozc 這一版是 2,672 個")
    ok = all(
        len(r) == 7
        and r[0] == str(i)
        and all(is_int(x, 0, 0xFFFF) for x in r[2:6])
        and r[6] in ("-", "unknown", "number")
        for i, r in enumerate(pos)
    )
    check(ok, "ja_pos.tsv：有行的欄數、id 的次序或數字不對")
    if not ok or not pos:
        return
    check(pos[0][1].startswith("BOS/EOS"), "ja_pos.tsv：id 0 不是句首句尾")
    for role, feature in (("unknown", UNKNOWN_POS), ("number", NUMBER_POS)):
        hit = [r for r in pos if r[6] == role]
        check(
            len(hit) == 1 and hit[0][1].startswith(feature),
            f"ja_pos.tsv：用途 {role} 應該剛好一個，品詞是 {feature}",
        )
    by_feature = {r[1]: r for r in pos}
    check(
        by_feature["助詞,格助詞,一般,*,*,*,を"][4] == "3000",
        "ja_pos.tsv：格助詞「を」的句首懲罰應該是 3000",
    )
    check(
        by_feature["動詞,自立,*,*,一段,基本形,*"][5] == "0",
        "ja_pos.tsv：一段動詞基本形的句尾懲罰應該是 0",
    )

    segment = list(read_rows("ja_segment.tsv", check))
    left_classes = max(int(r[2]) for r in pos) + 1
    right_classes = max(int(r[3]) for r in pos) + 1
    check(
        len(segment) == left_classes and all(len(r) == right_classes for r in segment),
        f"ja_segment.tsv：應該是 {left_classes} 行 × {right_classes} 欄",
    )
    check(all(c in ("0", "1") for r in segment for c in r), "ja_segment.tsv：只可以是 0 或 1")
    check(len(set(map(tuple, segment))) == len(segment), "ja_segment.tsv：有相同的行，類沒有合併")

    def is_boundary(left, right):
        return segment[int(by_feature[left][2])][int(by_feature[right][3])] == "1"

    noun = "名詞,一般,*,*,*,*,*"
    wo = "助詞,格助詞,一般,*,*,*,を"
    verb = "動詞,自立,*,*,一段,基本形,*"
    check(not is_boundary(noun, wo), "ja_segment.tsv：名詞和「を」之間不應該是文節邊界")
    check(is_boundary(wo, verb), "ja_segment.tsv：「を」和動詞之間應該是文節邊界")
    check(is_boundary(pos[0][1], noun), "ja_segment.tsv：句首之後應該是文節邊界")
    check(is_boundary(noun, pos[0][1]), "ja_segment.tsv：句尾之前應該是文節邊界")

    n, w = int(by_feature[noun][0]), int(by_feature[wo][0])
    lines = 0
    bad = 0
    cells = {}
    for r, row in enumerate(read_rows("ja_matrix.tsv", check)):
        lines += 1
        if len(row) != count or not all(is_int(c, 0, 0xFFFF) for c in row):
            bad += 1
            continue
        if r in (0, n, w):
            cells[r] = (int(row[0]), int(row[w]))
    check(lines == count and bad == 0, f"ja_matrix.tsv：應該是 {count} 行 × {count} 欄，成本是 0 至 65535 的整數")
    if lines == count and bad == 0:
        check(cells[0][0] == 0, "ja_matrix.tsv：句首接句尾的成本應該是 0")
        # 名詞接格助詞「を」，應該比「を」接「を」便宜得多。
        check(
            cells[n][1] + 2000 < cells[w][1],
            f"ja_matrix.tsv：名詞接「を」是 {cells[n][1]}，「を」接「を」是 {cells[w][1]}，方向可能反了",
        )

    total = 0
    bad = 0
    unsorted = 0
    previous = None
    best = {}
    for row in read_rows("ja_words.tsv", check):
        total += 1
        if not (
            len(row) == 5
            and is_int(row[1], 1, count - 1)
            and is_int(row[2], 1, count - 1)
            and is_int(row[3], 0, MAX_COST)
            and len(row[0].encode("utf-8")) <= 255
        ):
            bad += 1
            continue
        reading, lid, rid, cost, text = row
        # 排序的鍵每條都不同，所以排好了就沒有重複的條目。
        key = (reading, int(cost), text, int(lid), int(rid))
        if previous is not None and not previous < key:
            unsorted += 1
        previous = key
        entry = best.setdefault(reading, {})
        entry[text] = min(entry.get(text, MAX_COST), int(cost))
    check(1_200_000 <= total <= 1_300_000, f"ja_words.tsv：{total} 條，不在 120 萬至 130 萬之間")
    check(bad == 0, f"ja_words.tsv：{bad} 行的欄數、id、成本不對，或者讀音太長")
    check(unsorted == 0, f"ja_words.tsv：{unsorted} 處沒有按讀音、成本、表記排，或者有重複的條目")

    for reading, text, _, cost in read_slang():
        check(best.get(reading, {}).get(text, MAX_COST + 1) <= cost, f"ja_words.tsv：缺少「{reading}」的「{text}」或成本有誤")

    def first(reading):
        entry = best.get(reading, {})
        return min(entry, key=lambda t: (entry[t], t)) if entry else None

    for reading, text in (
        ("にほんご", "日本語"), ("にゅうりょく", "入力"), ("とうきょう", "東京"),
        ("こーひー", "コーヒー"), ("こんにちは", "こんにちは"),
    ):
        check(first(reading) == text, f"ja_words.tsv：「{reading}」成本最低的應該是「{text}」，現在是 {first(reading)}")
    for reading, text in (("を", "を"), ("は", "は"), ("わたし", "私"), ("いま", "今"), ("がっこう", "学校")):
        check(text in best.get(reading, {}), f"ja_words.tsv：「{reading}」沒有「{text}」")
    check(
        "シミュレーション" not in best.get("しゅみれーしょん", {}),
        "ja_words.tsv：讀音訂正的條目沒有拿走",
    )
    print(f"日文：{total} 條，{len(best)} 個讀音，{count} 個品詞 id")

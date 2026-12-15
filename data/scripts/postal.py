"""日本郵便 UTF-8 全國表，離線產生郵遞區號候選。"""

import csv
import io
import re
import zipfile

from common import raw, source_header, write_tsv


def localities(city, town):
    """只保留能由這個郵遞區號確定的地址，範圍不展開成門牌。"""
    if town == "以下に掲載がない場合":
        return [""]
    if town.endswith("一円") and city.endswith(town[:-2]):
        return [""]
    if "の次に" in town and "がくる場合" in town:
        # 市町村合併後，這一欄可能仍有必要的町名。
        prefix = town.partition("の次に")[0]
        return ["" if city.endswith(prefix) else prefix]

    # 獨立樓層有專屬郵遞區號。其餘括號用來標示範圍或例外。
    town = town.removesuffix("（地階・階層不明）")
    if re.search(r"（[０-９]+階）$", town) or town.endswith("（高層棟）"):
        return [town]
    town = town.partition("（")[0]
    # 岩手縣部分「地割」以「〜」或「、」列出整段範圍。
    area = re.match(r"(.+?)第?[０-９]+地割[〜、]", town)
    if area:
        return [area[1]]
    return town.split("、")


def build_postal():
    by_code = {}
    with zipfile.ZipFile(raw("japan-post", "utf_ken_all.zip")) as archive:
        with archive.open("utf_ken_all.csv") as data:
            rows = csv.reader(io.TextIOWrapper(data, encoding="utf-8", newline=""), strict=True)
            for row in rows:
                if (len(row) != 15 or not re.fullmatch(r"[0-9]{7}", row[2])
                        or not all(row[6:9]) or row[13] == "2"):
                    raise ValueError(f"日本郵便第 {rows.line_num} 行格式有誤或屬廢止資料")
                prefecture, city, town = row[6:9]
                addresses = by_code.setdefault(row[2], {})
                for locality in localities(city, town):
                    addresses[prefecture + city + locality] = None

    header = source_header("japan-post")
    header.append("# 郵便番号（七位數字）<Tab>地址一<Tab>地址二…")
    return write_tsv("postal.tsv", header, ((k, *by_code[k]) for k in sorted(by_code)))

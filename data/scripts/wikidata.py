"""Wikidata 的專有名詞：英文名 → 中文名。

取資料（只有 `fetch.py --wikidata` 才上網）：
    1. 按 sources.toml 的查詢向 Wikidata Query Service 取項目的編號、sitelink 數目和類別（P31），
       以及各類別的子類，存成 data/raw/wikidata/items.tsv 和 classes.tsv。
    2. 按這裏的門檻揀出有名的項目，向 wbgetentities 取標籤和英文別名，存成 labels.jsonl。

整理（build.py 用，只讀 data/raw/wikidata，不上網）：names() 回傳可以用的英文鍵和中文名。

查詢和門檻改了就要重取；Wikidata 是活的資料，每次重取的內容都不同，
所以 sources.toml 記的是取資料那天的 sha256。只用標準庫。
"""

import collections
import http.client
import json
import os
import re
import time
import tomllib
import unicodedata
import urllib.error
import urllib.parse
import urllib.request

from common import RAW, SOURCES, is_han_char

USER_AGENT = "hoho-type-data/0.1"
WDQS = "https://query.wikidata.org/sparql"
API = "https://www.wikidata.org/w/api.php"
DIR = os.path.join(RAW, "wikidata")
# mul 是 Wikidata 的「各語言通用」標籤：人名一類各語言寫法相同的名字只存在 mul，en 是空的。
LANGUAGES = ("en", "mul", "zh-hk", "yue", "zh-hant", "zh", "zh-tw")
ENTITY = "http://www.wikidata.org/entity/"

# ---------- 揀哪些項目 ----------

# 這些類別的項目不要：消歧義、維基的內部頁、生物分類、小行星、年份和日期、姓和名、化學和基因。
BLOCKED = {
    "Q4167410", "Q4167836", "Q11266439", "Q13406463", "Q17633526", "Q15184295", "Q22808320",
    "Q16521", "Q3863", "Q577", "Q3186692", "Q39911", "Q578", "Q36507", "Q29964144",
    "Q47150325", "Q14795564", "Q2334719", "Q101352", "Q202444", "Q12308941", "Q11879590",
    "Q3409032", "Q11173", "Q8054", "Q7187", "Q21199", "Q49008", "Q11344", "Q4164871",
    "Q14204246", "Q4663903", "Q11753321", "Q19842659", "Q15647814", "Q20010800", "Q24046192",
    "Q21528878", "Q17362920", "Q33120876", "Q35252665", "Q56428020", "Q15138389", "Q10876391",
}
# 維基內部頁面的名字（Wikipedia:Village pump）
NAMESPACE = re.compile(r"(?:Wikipedia|Wikidata|Template|Category|Portal|Help|Module|MediaWiki|User|File|Draft):")

# 類別的先後：一個項目屬於幾個類別時取最前的一個。
CATEGORIES = ("brand", "business", "character", "work", "product", "admin", "org", "place")

# 每個類別最少要有幾個 sitelink。地區的標籤（hk、jp…）另有較低的門檻。
# 門檻定在這裏，是因為取標籤的 API 每分鐘只取得到四百多個項目；放寬門檻之後要跑 fetch.py --wikidata-labels。
MIN_SITELINKS = {
    "human": 120,
    "brand": 12,
    "business": 35,
    "character": 40,
    "work": 60,
    "product": 50,
    "admin": 100,
    "org": 50,
    "place": 80,
    "other": 120,
}
TAG_MIN = {
    "hk": {"": 3, "place": 1, "admin": 1, "org": 1, "business": 1, "brand": 1},
    "mo": {"": 2},
    "jp": {"": 30, "admin": 8, "place": 8, "human": 50, "brand": 6, "business": 15},
    "tw": {"": 25},
    "cn": {"": 40},
    "kr": {"": 50},
}


def category(classes, class_category):
    """classes 是項目的 P31；回傳類別的名字，不要的回傳 None。"""
    if any(c in BLOCKED for c in classes):
        return None
    if "Q5" in classes:
        return "human"
    found = set()
    for c in classes:
        found.update(class_category.get(c, ()))
    for name in CATEGORIES:
        if name in found:
            return name
    return "other"


def wanted(sitelinks, cat, tags):
    if cat is None:
        return False
    need = MIN_SITELINKS[cat]
    for tag in tags:
        low = TAG_MIN[tag]
        need = min(need, low.get(cat, low[""]))
    return sitelinks >= need


# ---------- 讀 data/raw/wikidata ----------


def qnum(qid):
    return int(qid[1:])


def read_items():
    """items.tsv：編號<Tab>sitelink 數目<Tab>P31（空格分隔）<Tab>地區標籤（空格分隔）。"""
    items = {}
    with open(os.path.join(DIR, "items.tsv"), encoding="utf-8") as f:
        for line in f:
            qid, sitelinks, classes, tags = line.rstrip("\n").split("\t")
            items[qid] = (int(sitelinks), classes.split(), tags.split())
    return items


def read_classes():
    """classes.tsv：類別的編號<Tab>它屬於的類別名（空格分隔）。"""
    table = {}
    with open(os.path.join(DIR, "classes.tsv"), encoding="utf-8") as f:
        for line in f:
            qid, names = line.rstrip("\n").split("\t")
            table[qid] = names.split()
    return table


def read_labels():
    with open(os.path.join(DIR, "labels.jsonl"), encoding="utf-8") as f:
        for line in f:
            yield json.loads(line)


def selected(items, class_category):
    """要取標籤的項目：編號 → (sitelink 數目, 類別, 標籤)。"""
    out = {}
    for qid, (sitelinks, classes, tags) in items.items():
        cat = category(classes, class_category)
        if wanted(sitelinks, cat, tags):
            out[qid] = (sitelinks, cat, tags)
    return out


# ---------- 整理成英文鍵和中文名 ----------

EN_ALLOWED = re.compile(r"[A-Za-z][A-Za-z .,'’&!:·\-]*")
ACRONYM = re.compile(r"[A-Z]{2,6}")
COUNTRY = {"Q6256", "Q3624078"}  # 國家、主權國家
COUNTRY_ALIAS = re.compile(r"[A-Z][a-z]{3,}")
DOTS = str.maketrans({"‧": "·", "・": "·", "•": "·", "．": "·", "˙": "·"})
MAX_KEY = 30
MAX_HAN = 10


def english_key(label):
    """英文名去掉空格和符號的小寫字母；有數字、括號或其他文字的回傳 None。"""
    if NAMESPACE.match(label):
        return None
    folded = unicodedata.normalize("NFKD", label)
    folded = "".join(c for c in folded if not unicodedata.combining(c))
    folded = folded.replace("ß", "ss").replace("æ", "ae").replace("ø", "o").replace("đ", "d").replace("ł", "l")
    folded = folded.replace("Æ", "AE").replace("Ø", "O").replace("Đ", "D").replace("Ł", "L")
    if not EN_ALLOWED.fullmatch(folded):
        return None
    key = re.sub(r"[^a-z]", "", folded.lower())
    return key if 2 <= len(key) <= MAX_KEY else None


def chinese_name(text, convert):
    """整理一個中文標籤：只收漢字和間隔號，最少兩個字。convert 是字形的轉換。不合用的回傳 None。"""
    text = convert(text.strip().translate(DOTS))
    han = sum(1 for c in text if is_han_char(c))
    if han < 2 or han > MAX_HAN:
        return None
    if any(not (is_han_char(c) or c == "·") for c in text):
        return None
    if text.startswith("·") or text.endswith("·") or "··" in text:
        return None
    return text


# 公司的名字：英文名尾的 Inc.、Group 和中文名尾的「公司、集團」不是名字的一部份。
# samsung 要出「三星」（標籤是 Samsung Group／三星集團），toyota 要出「豐田」（Toyota／豐田汽車）。
EN_COMPANY = re.compile(
    r"(?:,? (?:Inc\.?|Incorporated|Corp\.?|Corporation|Company|Co\.?|Ltd\.?|Limited|Group|Holdings?"
    r"|plc|PLC|AG|S\.A\.|SA|SE|N\.V\.|NV|LLC|GmbH|& Co\.?))+$"
)
ZH_COMPANY = re.compile(r"(?:股份有限公司|有限公司|公司|集團|控股|株式會社)+$")
ZH_COMPANY_ONE_WORD = re.compile(r"(?:股份有限公司|有限公司|公司|集團|控股|株式會社|汽車)+$")
COMPANY_CATEGORIES = ("brand", "business", "org")

Name = collections.namedtuple("Name", "key zh sitelinks category tags tier alias rank qid")


def short_chinese(zh, pattern):
    short = pattern.sub("", zh)
    if short != zh and sum(1 for c in short if is_han_char(c)) >= 2 and not short.endswith("·"):
        return short
    return None


def names(script):
    """所有可以用的名字，一個項目的每個英文鍵一項。

    中文名的取捨：zh-hk，然後 yue，然後 zh-hant（tier 0）；都沒有或都不合用，才用 zh 經 OpenCC 轉繁體（tier 1）。
    zh-tw 不用。英文鍵是英文標籤；英文別名之中只收全大寫的縮寫（alias=1）。
    公司、品牌和機構另加去掉「公司、集團」一類字尾的簡稱（rank 0，排在全名 rank 1 之前）。
    """
    items = read_items()
    chosen = selected(items, read_classes())
    out = []
    for entity in read_labels():
        qid = entity["id"]
        if qid not in chosen:
            continue
        sitelinks, cat, tags = chosen[qid]
        labels = entity["labels"]
        en = labels.get("en") or labels.get("mul")
        if not en:
            continue
        if not any(c.isupper() for c in en) or (cat == "other" and not en[:1].isupper()):
            continue  # 全小寫的是普通名詞（open science），不是專有名詞
        zh, tier = None, 0
        for lang in ("zh-hk", "yue", "zh-hant"):
            if lang in labels:
                zh = chinese_name(labels[lang], script.norm)
                if zh and not script.has_simplified(zh):
                    break
                zh = None
        if zh is None and "zh" in labels:
            zh = chinese_name(labels["zh"], script.to_trad)
            tier = 1
            if zh and script.has_simplified(zh):
                zh = None
        if zh is None:
            continue
        tags = tuple(tags)
        pairs = []  # (英文鍵, 中文, 是不是別名, rank)
        key = english_key(en)
        if key:
            pairs.append((key, zh, 0, 1))
        if cat in COMPANY_CATEGORIES:
            en_short = EN_COMPANY.sub("", en)
            if en_short != en:
                # Samsung Group／三星集團 → samsung 三星；Apple Inc.／蘋果公司 → apple 蘋果
                short_key = english_key(en_short)
                if short_key:
                    pairs.append((short_key, short_chinese(zh, ZH_COMPANY) or zh, 0, 0))
            elif key:
                # Toyota／豐田汽車 → toyota 豐田（全名排在後面）；英文名只有一個字才去掉「汽車」
                short = short_chinese(zh, ZH_COMPANY if " " in en.strip() else ZH_COMPANY_ONE_WORD)
                if short:
                    pairs.append((key, short, 0, 0))
        if cat in ("admin", "place") and en.endswith(" City") and zh[-1] not in "市城":
            # New York City／紐約 → newyork 紐約；Mexico City／墨西哥城 不算
            short_key = english_key(en[: -len(" City")])
            if short_key:
                pairs.append((short_key, zh, 0, 0))
        # 別名：全大寫的縮寫（HKSAR、the USA 的 USA）；國家另收單一個字的別稱（China、America、Britain）。
        # 英文名開頭的 The 去掉之後也當作別名（The Beatles → beatles）。
        seen = {p[0] for p in pairs}
        country = not COUNTRY.isdisjoint(items[qid][1])
        extra = [en[4:]] if en.startswith("The ") else []
        for alias in entity.get("aliases", ()):
            alias = alias.removeprefix("the ").removeprefix("The ")
            if ACRONYM.fullmatch(alias) or (country and COUNTRY_ALIAS.fullmatch(alias)):
                extra.append(alias)
        for alias in extra:
            alias_key = english_key(alias)
            if alias_key and alias_key not in seen:
                seen.add(alias_key)
                pairs.append((alias_key, zh, 1, 1))
        for pair_key, pair_zh, alias, rank in pairs:
            out.append(Name(pair_key, pair_zh, sitelinks, cat, tags, tier, alias, rank, qid))
    out.sort(key=lambda n: (n.key, n.tier, n.alias, -n.sitelinks, n.rank, n.zh, qnum(n.qid)))
    return out


# ---------- 取資料 ----------


def load_source():
    with open(SOURCES, "rb") as f:
        for source in tomllib.load(f)["source"]:
            if source["id"] == "wikidata":
                return source
    raise SystemExit("sources.toml 沒有 wikidata")


def wait_until(deadline):
    """等到某個時刻（time.time() 的秒數）。分段睡，電腦中途休眠也不會睡過頭太多。"""
    while True:
        left = deadline - time.time()
        if left <= 0:
            return
        time.sleep(min(left, 5.0))


class Incomplete(Exception):
    """查詢的結果不完整（多數是逾時，結果在中途斷了）。"""


throttled = [0]  # 伺服器叫等了幾次


def http_get(url, accept, tls, attempts=5, longest_wait=1800):
    """取一個網址。伺服器叫等（429、503）就照 Retry-After 等（最長 longest_wait 秒），最多試 attempts 次。"""
    broken = 0
    for attempt in range(attempts):
        req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Accept": accept})
        try:
            with urllib.request.urlopen(req, timeout=90, context=tls) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code not in (429, 500, 502, 503, 504) or attempt == attempts - 1:
                raise
            wait = e.headers.get("Retry-After", "")
            wait = min(int(wait) if wait.isdigit() else 65, longest_wait)
            throttled[0] += 1
            print(f"  伺服器回 {e.code}，等 {wait} 秒", flush=True)
            wait_until(time.time() + wait)
        except (urllib.error.URLError, http.client.HTTPException, OSError) as e:
            # 連線斷了或回應只來了一半：等一等再試；試了三次都不成就當作這個查詢取不到
            broken += 1
            if broken == 3 or attempt == attempts - 1:
                raise Incomplete(f"{type(e).__name__}: {e}") from e
            print(f"  連線問題（{type(e).__name__}: {e}），等 65 秒", flush=True)
            wait_until(time.time() + 65)
    raise SystemExit("取不到 " + url)


API_INTERVAL = 2.0  # wbgetentities 每次請求最少相隔幾秒（被叫等就自動再放慢）
# Query Service：Wikimedia 現在的限制是每分鐘一個查詢（429 的錯誤頁寫明 "rate-limiting to 1 req / min"）。
# 兩個查詢最少相隔 65 秒。被拒絕時錯誤頁的 Retry-After 一律是 1000 秒，和這條限制對不上；
# 這裏照限制本身，等 65 秒再試，最多試 QUERY_ATTEMPTS 次。
QUERY_INTERVAL = 65
QUERY_ATTEMPTS = 40
_last_query = [0.0]


def sparql(query, tls, cache):
    """跑一個查詢，回傳每行的欄（去掉實體網址的前綴）。

    原始的回應存在 cache；cache 已經有（上次中途停了）就不再查。
    """
    if os.path.exists(cache):
        with open(cache, encoding="utf-8", newline="") as f:
            text = f.read()
    else:
        wait_until(_last_query[0] + QUERY_INTERVAL)
        try:
            body = http_get(
                WDQS + "?" + urllib.parse.urlencode({"query": query}),
                "text/csv",
                tls,
                attempts=QUERY_ATTEMPTS,
                longest_wait=QUERY_INTERVAL,
            )
        finally:
            _last_query[0] = time.time()
        text = body.decode("utf-8")
    lines = text.split("\r\n")
    if lines[-1] != "":
        raise Incomplete(query)
    rows = []
    for line in lines[1:-1]:
        cols = line.split(",")
        if not cols[0].startswith(ENTITY + "Q"):
            raise Incomplete(query)
        rows.append([c.removeprefix(ENTITY) for c in cols])
    if not os.path.exists(cache):
        with open(cache + ".part", "w", encoding="utf-8", newline="") as f:
            f.write(text)
        os.replace(cache + ".part", cache)
    return rows


def write_lines(name, lines):
    os.makedirs(DIR, exist_ok=True)
    path = os.path.join(DIR, name)
    with open(path + ".part", "w", encoding="utf-8", newline="\n") as f:
        for line in lines:
            f.write(line + "\n")
    os.replace(path + ".part", path)


def fetch_items(source, tls):
    """逐個查詢取回，合併成 items.tsv 和 classes.tsv。

    每個查詢的原始回應先存在 data/raw/wikidata/queries/；中途停了（逾時、伺服器叫停），
    再跑會由停的地方接着取。全部取完、兩個檔寫好之後才刪掉這個資料夾。
    """
    cache_dir = os.path.join(DIR, "queries")
    os.makedirs(cache_dir, exist_ok=True)
    sitelinks = {}
    classes = collections.defaultdict(set)
    tags = collections.defaultdict(set)
    class_category = collections.defaultdict(set)
    failed = []
    for q in source["query"]:
        if not re.fullmatch(r"[a-z0-9-]+", q["name"]):
            raise SystemExit(f"查詢的名字只可以用小寫字母、數字和連字號：{q['name']}")
        if q["kind"] == "classes":
            print(f"查詢 {q['name']}", flush=True)
            try:
                rows = sparql(q["sparql"], tls, os.path.join(cache_dir, q["name"] + ".csv"))
            except Incomplete:
                failed.append(q["name"])
                continue
            for row in rows:
                class_category[row[0]].add(q["roots"][row[1]])
            continue
        if "batches" in q:
            # sitelink 數目分批查：數目越小項目越多，一批的範圍越窄
            queries = [
                q["sparql"].replace("%VALUES%", " ".join(map(str, range(low, high + 1))))
                for low, high in q["batches"]
            ]
        else:
            queries = [q["sparql"]]
        for i, query in enumerate(queries):
            print(f"查詢 {q['name']} {i + 1}/{len(queries)}", flush=True)
            try:
                rows = sparql(query, tls, os.path.join(cache_dir, f"{q['name']}-{i + 1}.csv"))
            except Incomplete:
                failed.append(f"{q['name']} {i + 1}")
                continue
            for row in rows:
                qid, n = row[0], int(row[1])
                if not re.fullmatch(r"Q\d+", qid):
                    continue
                sitelinks[qid] = max(sitelinks.get(qid, 0), n)
                if len(row) > 2 and re.fullmatch(r"Q\d+", row[2]):
                    classes[qid].add(row[2])
                if "tag" in q:
                    tags[qid].add(q["tag"])
    if failed:
        raise SystemExit(
            "這些查詢的結果不完整（多數是逾時）：" + "、".join(failed)
            + "。在 sources.toml 把它們縮小或拆開再跑；其他查詢的結果已經存好，不會重取。"
        )
    write_lines(
        "items.tsv",
        (
            f"{qid}\t{sitelinks[qid]}\t{' '.join(sorted(classes[qid], key=qnum))}\t{' '.join(sorted(tags[qid]))}"
            for qid in sorted(sitelinks, key=qnum)
        ),
    )
    write_lines(
        "classes.tsv",
        (f"{qid}\t{' '.join(sorted(class_category[qid]))}" for qid in sorted(class_category, key=qnum)),
    )
    for name in os.listdir(cache_dir):
        if name.endswith(".csv"):
            os.remove(os.path.join(cache_dir, name))
    os.rmdir(cache_dir)
    print(f"items.tsv：{len(sitelinks)} 個項目；classes.tsv：{len(class_category)} 個類別")


def fetch_labels(tls):
    """揀出的項目逐批（每次 50 個）取標籤和英文別名。中途停了，再跑會接着取。"""
    picked = selected(read_items(), read_classes())
    chosen = sorted(picked, key=qnum)
    part = os.path.join(DIR, "labels.jsonl.fetching")
    done = {}
    if os.path.exists(part):
        with open(part, encoding="utf-8") as f:
            for line in f:
                try:
                    entity = json.loads(line)
                except ValueError:
                    continue  # 上次寫到一半的行
                done[entity["id"]] = entity
    # 有名的先取：中途停了，已經取到的是最有用的一批
    todo = sorted((qid for qid in chosen if qid not in done), key=lambda q: (-picked[q][0], qnum(q)))
    print(f"要取標籤的項目：{len(chosen)} 個，已有 {len(chosen) - len(todo)} 個", flush=True)
    # 伺服器對沒有登入的程式限得很緊：每次請求之間停 interval 秒，被叫等一次就再放慢一秒（最慢十秒一次）。
    interval = API_INTERVAL
    seen_throttled = throttled[0]
    last = 0.0
    with open(part, "a", encoding="utf-8", newline="\n") as f:
        for start in range(0, len(todo), 50):
            batch = todo[start : start + 50]
            params = {
                "action": "wbgetentities",
                "ids": "|".join(batch),
                "props": "labels|aliases",
                "languages": "|".join(LANGUAGES),
                "format": "json",
            }
            wait_until(last + interval)
            for again in range(5):
                try:
                    body = http_get(API + "?" + urllib.parse.urlencode(params), "application/json", tls)
                    break
                except Incomplete as e:
                    if again == 4:
                        raise SystemExit(f"取標籤時連線一直有問題（{e}）。已取到的存在 {part}，再跑會接着取。")
                    wait_until(time.time() + 120)
            data = json.loads(body)
            last = time.time()
            if throttled[0] > seen_throttled:
                seen_throttled = throttled[0]
                interval = min(interval + 1.0, 10.0)
                print(f"  放慢到每 {interval:.0f} 秒一次（{start}/{len(todo)}）", flush=True)
            if "entities" not in data:
                raise SystemExit(f"wbgetentities 沒有回傳項目：{str(data)[:300]}")
            for qid in batch:
                e = data["entities"].get(qid, {})
                entity = {
                    "id": qid,
                    "labels": {k: v["value"] for k, v in sorted(e.get("labels", {}).items())},
                    "aliases": [a["value"] for a in e.get("aliases", {}).get("en", [])],
                }
                done[qid] = entity
                f.write(json.dumps(entity, ensure_ascii=False, sort_keys=True) + "\n")
            f.flush()
            if start % 2500 == 0:
                print(f"  {start + len(batch)}/{len(todo)} {time.strftime('%H:%M:%S')}", flush=True)
    write_lines(
        "labels.jsonl",
        (json.dumps(done[qid], ensure_ascii=False, sort_keys=True) for qid in chosen),
    )
    os.remove(part)
    print(f"labels.jsonl：{len(chosen)} 個項目")


# ---------- 日文標籤（翻譯用） ----------

# 日文標籤另存一個檔，不放入 labels.jsonl：重取 labels.jsonl 會連中文標籤一起更新，en2zh.tsv 和 freq.tsv 就會變。
JA_FILE = "labels_ja.jsonl"
JA_LANGUAGES = ("ja",)
JA_INTERVAL = 2.0  # 每次請求最少相隔幾秒（Wikimedia 要求最少 1 秒；被叫等就再放慢）
MAXLAG = 5


def api_json(params, tls, attempts=40):
    """向 wbgetentities 取一次。帶 maxlag；429、503 或 maxlag 錯誤照 Retry-After 等再試。

    maxlag 錯誤（伺服器的延遲高過 MAXLAG 秒）可以持續幾個鐘頭：一直等，連續被拒就逐步等久一點（最長 5 分鐘），
    不計入 attempts。其他錯誤試 attempts 次。
    """
    params = dict(params, format="json", maxlag=str(MAXLAG))
    url = API + "?" + urllib.parse.urlencode(params)
    failures = 0
    lagged = 0
    while failures < attempts:
        req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Accept": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=90, context=tls) as r:
                headers = r.headers
                data = json.loads(r.read())
            error = data.get("error", {}).get("code") if isinstance(data, dict) else None
            if error is None:
                return data
            if error != "maxlag":
                raise SystemExit(f"wbgetentities 回傳錯誤：{str(data)[:300]}")
            wait = headers.get("Retry-After", "")
            lagged += 1
            seconds = max(int(wait) if wait.isdigit() else 5, min(5 * lagged, 300))
            if lagged == 1 or lagged % 10 == 0:
                print(f"  伺服器延遲（{data['error'].get('info', '')}），第 {lagged} 次，等 {seconds} 秒", flush=True)
        except urllib.error.HTTPError as e:
            if e.code not in (429, 500, 502, 503, 504):
                raise
            wait = e.headers.get("Retry-After", "")
            failures += 1
            seconds = min(int(wait) if wait.isdigit() else 65, 1800)
            throttled[0] += 1
            print(f"  伺服器回 {e.code}，等 {seconds} 秒", flush=True)
        except (urllib.error.URLError, http.client.HTTPException, OSError) as e:
            failures += 1
            seconds = 65
            print(f"  連線問題（{type(e).__name__}: {e}），等 65 秒", flush=True)
        wait_until(time.time() + seconds)
    raise SystemExit("試了多次都取不到，已取到的已存好，再跑會接着取。")


def fetch_ja(tls):
    """labels.jsonl 的每個項目取日文標籤（每次 50 個，逐個請求），存成 labels_ja.jsonl。中途停了，再跑會接着取。"""
    chosen = [entity["id"] for entity in read_labels()]
    part = os.path.join(DIR, JA_FILE + ".fetching")
    done = {}
    if os.path.exists(part):
        with open(part, encoding="utf-8") as f:
            for line in f:
                try:
                    entity = json.loads(line)
                except ValueError:
                    continue
                done[entity["id"]] = entity
    todo = [qid for qid in chosen if qid not in done]
    print(f"要取日文標籤的項目：{len(chosen)} 個，已有 {len(chosen) - len(todo)} 個", flush=True)
    interval = JA_INTERVAL
    seen_throttled = throttled[0]
    last = 0.0
    with open(part, "a", encoding="utf-8", newline="\n") as f:
        for start in range(0, len(todo), 50):
            batch = todo[start : start + 50]
            wait_until(last + interval)
            data = api_json(
                {"action": "wbgetentities", "ids": "|".join(batch), "props": "labels", "languages": "|".join(JA_LANGUAGES)},
                tls,
            )
            last = time.time()
            if throttled[0] > seen_throttled:
                seen_throttled = throttled[0]
                interval = min(interval + 1.0, 10.0)
                print(f"  放慢到每 {interval:.0f} 秒一次（{start}/{len(todo)}）", flush=True)
            if "entities" not in data:
                raise SystemExit(f"wbgetentities 沒有回傳項目：{str(data)[:300]}")
            for qid in batch:
                e = data["entities"].get(qid, {})
                entity = {"id": qid, "labels": {k: v["value"] for k, v in sorted(e.get("labels", {}).items())}}
                done[qid] = entity
                f.write(json.dumps(entity, ensure_ascii=False, sort_keys=True) + "\n")
            f.flush()
            if start % 2500 == 0:
                print(f"  {start + len(batch)}/{len(todo)} {time.strftime('%H:%M:%S')}", flush=True)
    write_lines(JA_FILE, (json.dumps(done[qid], ensure_ascii=False, sort_keys=True) for qid in chosen))
    os.remove(part)
    print(f"{JA_FILE}：{len(chosen)} 個項目")


def read_ja():
    """labels_ja.jsonl：編號 → 日文標籤（沒有的不在內）。"""
    out = {}
    with open(os.path.join(DIR, JA_FILE), encoding="utf-8") as f:
        for line in f:
            entity = json.loads(line)
            ja = entity["labels"].get("ja")
            if ja:
                out[entity["id"]] = ja
    return out


def fetch(tls, labels_only=False, ja_only=False):
    if not ja_only:
        if not labels_only:
            fetch_items(load_source(), tls)
        fetch_labels(tls)
    fetch_ja(tls)

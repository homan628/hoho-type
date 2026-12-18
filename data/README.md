# 字典資料

`data/tsv` 的表全部由腳本產生，`hoho-dictc` 只讀這些表。表的格式見 [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md)。每份外來資料的網址、版本、授權、sha256 和署名文字在 [sources.toml](sources.toml)。

Mac、Windows 及 Linux 安裝包只會收錄[詞庫檔案清單](dictionary-files.txt)列出的檔案。移除詞表後若輸出目錄仍有舊字典，請先以 `hoho-dictc --out` 指定新的空目錄重建，核對後再替換。

## 詞庫署名

[第三方專案清單](../THIRD_PARTY.md)列出用途及授權。[詞庫來源核對](PROVENANCE.md)說明原始資料和專案增補的分界。更新資料時，一併核對 `sources.toml`、產生的表頭及各平台的署名。

- [資料清單](sources.toml) 記錄來源、版本、雜湊、用途和授權。`used_for` 為空的資料只用於評測。Mac「設定 → 關於」及 Windows、Linux 的 `notices.json` 會列出隨產品使用的外來資料。
- `own/variants.tsv` 部分字對取自 OpenCC，已調整用字方向並補充對照。[Apache 2.0 授權](own/OPENCC-LICENSE.txt)隨表附上。`own/hkcancor-rewrite.tsv` 註明 HKCanCor 及粵拼表的改寫。
- `own/translations.tsv` 部分英文詞頭參照 ECDICT，保留 [MIT 授權](own/ECDICT-LICENSE.txt)。原匯入版本未記錄，清單列出核對版本。詞形檔 `inflections.tsv` 為存檔，現行建置不讀取。
- 新增的翻譯以 [常用詞對照](own/multilingual.tsv) 和 Unicode CLDR 的相同識別碼配對。CLDR 項目包含地名、語言、貨幣、日期、單位和 Emoji 的文字名稱。查詞不會傳送使用者的輸入。

## 重跑

需要 Python 3.11 或以上及 Rust 1.91 或以上。Python 腳本只用標準庫。在專案根目錄執行以下指令。

```sh
python3 -I data/scripts/fetch.py   # 下載到 data/raw，核對 sha256
python3 -I data/scripts/build.py   # 產生 data/tsv
python3 -I data/scripts/check.py   # 檢查格式和抽查，最後一行要是「不通過 0 項」
python3 -I data/scripts/verify_attribution.py   # 核對來源及署名
cargo run --locked --release -p hoho-dictc    # 將詞表編譯到 data/dict
```

同樣的 `data/raw` 和 `data/own`，每次產生的檔逐個位元組相同。下載回來的檔只當文字讀；腳本不在 `data/raw` 裏面執行任何東西。`build.py` 不上網。

首次建置時，`fetch.py` 從 [Wikidata 快照](snapshots/wikidata/) 還原缺少的三個檔案，核對 SHA-256 後寫入 `data/raw/wikidata/`。2026-12-14 的快照取自 2026-11-13 的 Wikidata 查詢（CC0-1.0），移除了含 `@` 的英文別名。原始檔及解壓後的雜湊列於 [sources.toml](sources.toml)。

更新專有名詞時才需要重新查詢 Wikidata。

```sh
python3 -I data/scripts/fetch.py --wikidata          # 照 sources.toml 的查詢重取，要兩三個鐘頭
python3 -I data/scripts/fetch.py --wikidata-labels   # 只改了 scripts/wikidata.py 的門檻時：不重跑查詢，只重取標籤
```

翻譯用的日文名另存在 `labels_ja.jsonl`，不放進 `labels.jsonl`（重取 `labels.jsonl` 會連中文標籤一起更新，`en2zh.tsv` 和 `freq.tsv` 就會變）。`--wikidata` 和 `--wikidata-labels` 之後會接着重取它；只要重取日文名：

```sh
python3 -I data/scripts/fetch.py --wikidata-ja      # labels.jsonl 已有的項目逐批取 ja 標籤
```

`labels_ja.jsonl` 還未取得：API 的 maxlag 一直超過 5 秒，取不到。沒有這個檔時翻譯表照樣建，只是少了 Wikidata 的日文名（CLDR 的國名、語言名等照有）。取到之後把它加入 `sources.toml` 的 wikidata 來源（`[[source.file]]`、`path = "labels_ja.jsonl"` 和 sha256），否則 `fetch.py` 不會核對它。

Wikidata 是活的資料，重取的內容每次不同：把印出的 sha256 和日期填回 `sources.toml`。User-Agent 是 `hoho-type-data/0.1`，請求逐個發出。Query Service 現在限每分鐘一個查詢：兩個查詢最少相隔 65 秒，被拒絕（429）就等 65 秒再試。取標籤的 API 被叫等時照它說的時間等，並自動放慢。中途停了再跑，會由停的地方接着取。

新增或更新來源：先打開上游現在的 LICENSE 核對，只收 MIT、Apache-2.0、BSD、CC0、公有領域、CC BY、Unicode License 或日本郵便明確允許自由分發的郵遞區號資料；在 `sources.toml` 釘住 commit 或版本，跑 `fetch.py --show-sha` 取得 sha256 填入。

## 資料夾

- `snapshots/japan-post/` 保存日本郵便每月更新的全國 ZIP，建置採用清單指定版本。
- `snapshots/wikidata/`：隨附的 CC0 查詢結果，以 gzip 壓縮（檔名留空，`mtime=0`）。
- `own/` 的各張表由專案維護，包含自行整理的資料和有註明上游的衍生表。對照見 [sources.toml 的 local_tables](sources.toml)。`translations.tsv`（英文字的中文）、`places.tsv`（地名）、`hk-words.tsv`（香港現在網上常用的詞，見「香港用語」）、`emoji.tsv`、`emoji-common.tsv`（打 emoji 時選單最前的常用 emoji，一行一個，最常用的先）、`GUIDE.md`（翻譯和字形的標準）、`variants.tsv`（異體字統一成哪個字）、`hkcancor-rewrite.tsv`（HKCanCor 幾個字的改寫）、`translation-fixes.tsv`（翻譯的人手更正，見「翻譯」）。`inflections.tsv` 現在沒有用到。`*-LICENSE.txt` 是要求整份附上的授權全文（Mozc、ECDICT、OpenCC、三份 WordNet）。
- `raw/`：下載回來的原始檔，不入 git。
- `tsv/`：產生的表，不入 git。
- `scripts/`：`fetch.py`、`build.py`（叫 `tables.py`、`lexicon.py`、`japanese.py` 和 `translation.py`）、`check.py`、`common.py`、`wikidata.py`（取和整理專有名詞）。

## 用字

各表的字形按 `own/GUIDE.md` 第 3 條和 `own/translations.tsv` 實際的用字：為、眾、才、吃、床、麵、線、著、裏、說、衛、溫、群、台。

- 簡體的來源（AOSP 詞表、jieba）用 OpenCC 的 `STPhrases` 和 `STCharacters` 轉成繁體，一對多的取第一個。「了」不轉成「瞭」。
- 之後所有來源都按 `own/variants.tsv` 逐字統一異體字（牀→床、説→說、爲→為、裡→裏）。
- OpenCC 當作簡體的字不進 `freq.tsv`、`jyutping.tsv`、`pinyin.tsv`。例外是香港的來源自己常用的字（晒、吓、恒、响）：在 rime-cantonese 詞表和 HKCanCor 合共出現三次以上，或者 `data/own` 用到的，照收。
- `cangjie.tsv`、`jyutping.tsv`、`pinyin.tsv` 的單字保留異體字（牀、説），所以打得出；`freq.tsv` 只有統一後的寫法。
- `t2hk.tsv` 是 OpenCC 的香港字形（說→説、衛→衞、溫→温），和上面的用字不同，各表沒有照它轉換。

## 每張表

| 表 | 來源 | 怎樣產生 |
| --- | --- | --- |
| `cangjie.tsv` | Cangjie5 的 `Cangjie5_HK.txt` | 照上游的次序：按碼排，同碼的字按香港用字的先後。不收符號、`z` 開頭的碼、`x` 加原碼的重碼。簡體字照收 |
| `jyutping.tsv` | rime-cantonese 的字表和詞表，HKCanCor | 見「讀音」 |
| `pinyin.tsv` | AOSP PinyinIME 詞表，Unihan | 見「讀音」 |
| `tones.tsv` | 粵拼及拼音單字表、Unihan、rime-cantonese 詞表、HKCanCor、`own/hk-title-tones.tsv` | 單字、類別、帶調讀音、份額。供同音搜尋使用 |
| `freq.tsv` | AOSP PinyinIME 詞表、jieba 大詞典、HKCanCor、Common Voice 的句子、rime-cantonese 詞表、Wikidata、`own/hk-words.tsv` | 見「詞頻」 |
| `english.tsv` | AOSP LatinIME 的 en_US 詞表 | 只收英文字母的字，字裏可以有撇號；保留上游的大小寫和撇號（Monday、iPhone、I、don't、I'm、women's）。有連字號（e-mail）、重音字母或數字的不收。鍵由 `hoho-dictc` 產生：小寫字母，撇號不算，所以打 dont 出 don't、打 im 出 I'm。同一個鍵有幾個寫法（apple 和 Apple、its 和 it's、well 和 we'll）各佔一行，各有自己的次數，常用的先。例外：普通名詞和縮寫的所有格（band's、TV's）和沒有撇號的寫法（bands、TVs）同鍵時，次數壓到那個寫法之下，因為上游給所有格的 `f` 往往高過複數；it's、let's 這類縮寫和大楷開頭的名字（McDonald's）照上游的 `f`。不收上游標為 `f=0`、offensive、nonword 的字。上游的 `f` 是對數刻度，換算成大約每百萬字的次數（the 當作 60000，每級相差 e^0.075 倍），只保證次序。`translations.tsv` 的字最少當作 `f=80`：詞表已有這個字就調高它最常用的寫法，沒有才補上小寫的 |
| `languages.tsv` | AOSP LatinIME、Wikidata、Simple Icons、Natural Earth、Unicode CLDR、`own/proper-names.tsv`、`own/multilingual.tsv`、`own/shortforms.tsv` | 英文縮寫及展開、德、法、西、意詞表、韓文短句的分詞、品牌、人名、地名和八種語言的補充譯詞。每行是一組類別、輸入碼、原文及權重。同一名稱可有多個輸入碼 |
| `postal.tsv` | [日本郵便全國表](https://www.post.japanpost.jp/service/search/zipcode/download/utf-zip.html) | 七位郵遞區號後每欄一個日文地址，按原次序去重 |
| `en2zh.tsv` | `own/translations.tsv`、`own/places.tsv`、Wikidata | 見「專有名詞」。「-」的不寫；同一個鍵：譯詞先、地名後，然後是 Wikidata 的名字，合共最多三個 |
| `emoji.tsv` | `own/emoji.tsv`、`own/emoji-common.tsv` | 每個 emoji 一欄；另加 `emoji` 一行，是打 emoji 時的選單：`emoji-common.tsv` 的次序，再接 `emoji.tsv` 其他的 emoji（照表的次序），每個只出一次 |
| `zh2en.tsv`、`zh2ja.tsv`、`ja2zh.tsv`、`ja2en.tsv`、`en2ja.tsv` | WordNet 一系、GATITOS、開放粵語詞典、CLDR、Wikidata、Unihan、`own/` | 見「翻譯」 |
| `t2s.tsv` | OpenCC 的 `TSCharacters` | 一對多取第一個；補上 `variants.tsv` 的用字（麵→面） |
| `s2t.tsv` | OpenCC 的 `STCharacters` 和 `STPhrases` | 已輸入文字轉為繁體，長詞優先，按 `variants.tsv` 統一用字。保留「皇后」等同形詞 |
| `t2hk.tsv` | OpenCC 的 `HKVariants` | 一對多取第一個 |

## 日本郵遞區號

[日本郵便的使用說明](https://www.post.japanpost.jp/service/search/zipcode/download/utf-readme.html)列明，日本郵便對郵遞區號資料不主張著作權，允許自由分發。此表採用 UTF-8 全國住所資料，不含事業所個別郵遞區號。

`scripts/postal.py` 保留七位數字及前導零，合併都道府縣、市區町村和町域。沒有指定町域時只列行政區。省略番地範圍及例外說明，保留大樓專用的指定樓層，不推算門牌。

更新時從日本郵便下載全國 ZIP，替換 [原始快照](snapshots/japan-post/utf_ken_all.zip) 及 `data/raw/japan-post/` 的工作副本，更新 `sources.toml` 的日期和 SHA-256，再按「重跑」步驟驗證。

## 日期詞

`scripts/lexicon.py` 組合常用的週次、星期幾與月份詞，例如「下週日」「下個星期二」和「再下個月」。只有原詞庫缺少的組合才使用一般詞頻下限，再按現有字形及讀音生成輸入碼。「下下星期」的第一個「下」沿用「下星期」的讀音。

## 香港簡碼和台灣用詞

- `own/jyutping-aliases.tsv` 收錄整詞的粵語輸入別碼，如 `yamsai` 對應「芫茜」。別碼只供輸入，沿用原詞的詞頻，不改變正式讀音的比重或同音搜尋。

- `own/hk-daily.tsv` 為「類別、輸入碼、香港用語、英文原名」四欄。額外別碼以空格分隔。類別 `station` 另補站名，`place` 和 `station` 跟隨地名開關，`brand` 跟隨品牌開關，`term` 為常用英譯中或縮寫。香港用語欄的 `-` 代表只收錄英文原名。
- `own/zh-tw.tsv` 為「香港用語、台灣用語」兩欄，按最長的詞先轉換。每個輸入碼和來源詞只寫一次。
- 兩表由 `hoho-core` 在編譯時讀入。編輯後執行 `cargo test -p hoho-core regional` 和 `cargo build --release -p hoho-ffi`，不需要重跑 Wikidata 或重編其他字典。

## 專有名詞

`own/zh-slang.tsv` 記錄香港詞的粵拼、台灣詞的拼音和常用級別。純漢字詞另加入詞頻表以供速成及倉頡使用。`0傾`、`0尊` 只收指定的粵拼。

`scripts/languages.py` 保留原文的大小寫、空格、重音及標點，只將輸入碼化為小寫英文字母。德文變音符號另接受 ae、oe、ue，& 也可輸入 and。日本專名的 ō、ū 可輸入 ou、uu，兩部分的日本人名可用兩種姓名次序。韓文由引擎按音節組字，無需額外下載字典。

品牌、人名與地名先取 Wikidata 和 `own/proper-names.tsv`。品牌只有大小寫之別時沿用手動表的寫法。手動表第三欄可寫多個小寫別碼，用空格分開，例如 PlanetScale 的 `plannetscale`、Neon 的 `neondb`。含數字的名稱須提供字母別碼。

[Simple Icons](https://github.com/simple-icons/simple-icons/tree/15.0.0) 補充品牌和開發工具名稱，[Natural Earth](https://www.naturalearthdata.com/downloads/10m-cultural-vectors/10m-populated-places/) 補充城市及城鎮英文名，Unicode CLDR 補充國家和地區。這三份資料只填補同類別未有的四字母以上輸入碼，保留短碼和精選名稱的補完次序。

英文名出中文（mtr → 港鐵、rolex → 勞力士）來自 Wikidata 的標籤。做法在 `scripts/wikidata.py` 和 `scripts/tables.py`，門檻在兩個檔的開頭。

取哪些項目：

1. 用 Wikidata Query Service 取 sitelink 有 25 個以上的全部項目，連同它們的類別（P31）。另外取門檻較低的幾批：品牌（6 個以上）；香港的地方、機構、人物和作品（1 個以上）；澳門；日本、台灣、中國內地、南韓的地方、人物和作品。再取幾個大類（機構、公司、品牌、作品、產品、行政區、地方和建築、虛構角色）的全部子類，用來把項目分類。每個查詢寫在 `sources.toml`。
2. 按類別定最少要有幾個 sitelink：人物 120、品牌 12、公司 35、虛構角色 40、作品 60、產品 50、行政區和聚落 100、機構 50、其他地方和建築 80、其他 120。香港的地方、機構、公司和品牌 1 個就收，香港的人物和作品 3 個；日本的地方 8 個、公司 15 個、品牌 6 個、人物 50 個、其他 30 個；台灣 25 個、中國內地 40 個、南韓 50 個、澳門 2 個。消歧義頁、維基的內部頁、生物分類、年份、姓名、化合物一類不要。
3. 揀出的項目用 `wbgetentities` 取 en、mul、zh-hk、yue、zh-hant、zh、zh-tw 的標籤和英文別名。`mul` 是各語言通用的標籤，人名一類常常只有它，沒有 en。

門檻定得這樣高，是因為取標籤的 API 每分鐘只取得到四百多個項目。`items.tsv` 已經有 47 萬個項目的 sitelink 數目和類別，放寬門檻只要改 `scripts/wikidata.py` 開頭的數字，再跑 `fetch.py --wikidata-labels`。

怎樣變成一行：

- 鍵是英文標籤去掉空格和符號的小寫字母，重音符號去掉（Nestlé → nestle）。有數字、括號或其他文字的不要；鍵要有 2 至 30 個字母。
- 英文標籤全小寫的是普通名詞，不收。英文別名只收全大寫的縮寫（HKSAR、USA）、國家單一個字的別稱（China、America），以及標籤去掉開頭的 The（The Beatles → beatles）；這些鍵的知名度要有 100，兩個字母的縮寫要有 150 個 sitelink，而且不可以是普通英文字。
- 中文名的次序：zh-hk，然後 yue，然後 zh-hant；都沒有才用 zh 經 OpenCC 轉繁體，排在後面。zh-tw 不用。用字照 `own/variants.tsv` 統一。
- 中文名只收漢字和間隔號（·），2 至 10 個漢字。含英文字母、數字、括號和其他標點的不要。
- 公司、品牌和機構另加簡稱，排在全名之前：英文名尾的 Inc.、Group、Holdings 和中文名尾的「公司、集團、控股」一起去掉（Samsung Group／三星集團 → samsung 三星）；英文名只有一個字時，中文名尾的「汽車」也去掉（Toyota／豐田汽車 → toyota 豐田）。
- 鍵本身是普通英文字（在 `translations.tsv`，或者 AOSP 詞表有小寫而 `f` 不低於 90）時只收很有名的：機構、品牌、地方要 40 個 sitelink；作品、人物、角色要 60 個，而且鍵不短過 6 個字母（frozen 收，it、her、up 不收）。`translations.tsv` 寫明「-」的普通字（the）不收；寫了「-」的品牌（sony）照收。
- 同一個鍵有幾個名字時，知名度高的先。知名度是 sitelink 數目，香港和澳門的項目乘 3，日本和台灣的乘 1.5。

這些中文名同時進 `freq.tsv`（有間隔號的除外），所以用速成、倉頡、粵拼、拼音都打得出。次數按知名度估計：`0.06 + (知名度 ÷ 100)²`，上限 4；語料裏實際的次數較高時用語料的。讀音照下面「讀音」的做法砌出來。

## 詞頻

`freq.tsv` 的數字是每百萬字出現的次數，由四份語料混合：

| 語料 | 性質 | 比重 |
| --- | --- | --- |
| AOSP PinyinIME 詞表 | 書面語 | 0.29 |
| jieba 大詞典 | 書面語 | 0.21 |
| HKCanCor | 粵語口語（1997–98 年的對話） | 0.33 |
| Common Voice 的 yue 和 zh-HK 句子 | 粵語和香港書面語的句子 | 0.17 |

1. 每份語料先各自換算：詞的次數 ÷ 語料的總字數 × 一百萬。
2. 四個數按比重相加。HKCanCor 和 Common Voice 都只有十幾至二十幾萬字，每個詞的次數先減 0.75，免得只出現一次的詞排得太前。
3. 單字的次數是它在語料裏出現的總次數，包括在詞裏面出現的。
4. jieba 的大詞典把簡體詞轉成繁體再收一次，次數相同；先棄掉這些重複，再由簡體轉一次。
5. HKCanCor 有幾個字的寫法和現在打字的習慣不同（𡃉、囖、來 lai4），按 `own/hkcancor-rewrite.tsv` 改成 㗎、囉、嚟 才統計。
6. Common Voice 的句子沒有分詞：統一異體字之後，用下面的詞表由左至右配最長的詞（最長 8 個字）。zh-HK 有成批由同一個句式填出來的句子（「…附近有無小巴站？」），所以漢字完全相同的句子只計一次，開頭四個字或結尾四個字相同的句子每種只計頭三句。
7. 專有名詞（見上）的次數不及按知名度估計的次數時，用估計的。

收哪些詞：rime-cantonese 詞表的詞、AOSP 詞表的詞、`own/hk-words.tsv` 的詞全部收；HKCanCor 的詞要出現兩次以上、或者不多於四個字、或者 jieba 也有；只有 jieba 有的詞要有 20 次，人名要 100 次；Wikidata 的專有名詞（沒有間隔號的）全部收。Common Voice 只用來數次數，不加新詞。四份語料都沒有、也沒有估計次數的詞，次數一律是 0.05。

比重和門檻在 `scripts/lexicon.py` 開頭。

## 香港用語

四份語料最新的也是幾年前的，粵語口語的一份是 1997–98 年的對話，所以香港人現在常打的詞有些沒有（配貨、轉數快、小紅書），有些只有 rime-cantonese 收了、次數是下限（劏房、居屋、回本、轉工）。`own/hk-words.tsv` 補這些詞。

- 每行：詞、級別（1 至 5）、粵拼（選填）。級別是估計這個詞在香港人現在的網上文字裏有多常見，換算成每百萬字的次數：5 → 12、4 → 5、3 → 2、2 → 0.8、1 → 0.3（`lexicon.py` 的 `HK_WORD_LEVELS`）。語料的次數較高時用語料的；這些詞不參與 Common Voice 的分詞，所以原有的詞的次數不變。這份表只會把表裏的詞推前，不會把其他詞推後。
- 讀音照「讀音」一節砌出來。砌出來的聲母或韻母不對、或者另有通行的讀法時才寫第三欄，幾個讀音用 `/` 分開；rime-cantonese 詞表有這個詞時加在它的讀音旁邊，兩個都打得出。
- 只收全漢字、二至八個字的詞，用字照 `own/variants.tsv`；有 OpenCC 當作簡體的字的詞，`build.py` 會停下報錯。夾英文字母或數字的詞（CP值、on9）現在收不到。
- 怎樣編：分三十二個範疇（討論區和社交平台用語、潮語、購物、飲食、樓市、投資、職場、交通、北上、旅行、娛樂、動漫遊戲、育兒、學校、醫療、科技、民生、粵語口語、體育、興趣、地方、品牌、法律等）由 AI 按對香港網上用語的認識列出候選，沒有抄任何詞表、字典或網站的列表；只留字典沒有或次數不及估計的。每個候選再經兩輪核實：先逐個定去留、通行寫法、級別和粵拼，再由另一輪專門找不應該收的、寫錯的、級別過高的。25,267 個候選留下 15,490 個；之後另抽 400 個獨立審核，12 個不合格（準確率 97%），刪去後是 15,478 個。表裏估計仍有三四百個可收可不收的詞，見到就刪。
- 不收：臨時組合（排隊買）、整句、內地或台灣專用而香港人不這樣寫的（視頻、重灌）、罕見或杜撰的、錯字和少見的異寫、政治口號、仇恨用語、普通人的名字、長的全名。
- 要加詞：在表尾加一行，跑 `build.py` 和 `check.py`。`check.py` 核對每個詞都打得出（倉頡、粵拼、拼音都有）、次數不低於估計的。

## 讀音

第三欄是這個讀音佔該字詞的份額，只有一個讀音時不寫。

粵拼：

- 單字的讀音來自 rime-cantonese 字表。字表的比重（沒有標的當 1，5%、3%、0% 照數）折成 20 次，加上這個讀音在 HKCanCor 實際出現的次數，再算份額。
- 詞的讀音先用 rime-cantonese 詞表，其次用 HKCanCor 的標音（每個字的讀音都在字表裏才用）。
- 其餘的詞砌出來（見下）。拿不準時最多給三個讀音，只差聲調的合併。

拼音：

- 單字的讀音取 Unihan 的 kMandarin、kHanyuPinlu、kXHC1983、kTGHZ2013，四欄都沒有的才取 kHanyuPinyin 的第一個；去掉聲調，ü 寫成 v（nv、lv），但 lüe、nüe 照 AOSP 詞表寫成 lue、nue。份額按 AOSP 詞表裏各讀音的次數，沒有的按 kHanyuPinlu，再沒有就以第一個讀音為主。
- 詞的讀音先用 AOSP 詞表，其餘同樣砌出來，最多給兩個讀音。

砌讀音（`lexicon.py` 的 `Composer`）：

1. 由左至右配最長的、有真實讀音的詞，照用它的讀音。
2. 剩下的字逐個揀讀音，由粗到細用三層證據，細的證據不足時自動用粗的：單字的份額和它在有真實讀音的詞裏各讀音的詞數；它在同一位置（詞首、詞中、詞尾）各讀音的詞數；它和同一個鄰字相連時各讀音的詞數。
3. 這個詞在另一種語言有真實讀音時（砌拼音時有粵拼，砌粵拼時有拼音），用來認多音字：「行」粵拼讀 hong4 的詞，拼音多數是 hang。另一種語言分不出的多音字（「都」粵拼只有 dou1）不受影響。

## 同音搜尋

`tones.tsv` 只收字表內的單字。粵語（`j`）沿用粵拼一至六聲，略過份額為零的讀音。普通話（`p`）用 Unihan 字典讀音的一至四聲，輕聲記作 5，ü 寫成 v。同一拼音的不同聲調按 kHanyuPinlu 次數分配份額，無次數時優先採用字典首音。語料中的變調或輕讀只在字典沒有讀音時補入。

粵語變調（`v`）另計份額。原音為三至六聲時，從 rime-cantonese 有標音的原詞和 HKCanCor 對話找同聲韻的一聲或二聲。至少要有兩例，同一詞表詞條只計一次。排除字表中份額為零的讀音。`own/hk-title-tones.tsv` 補充香港稱謂，逐一核對字表的聲韻。

「陳」本調為 `can4`，可選「塵」。HKCanCor 的 `FC-108a_v2.cha` 另有「阿陳 Sir」讀 `can2`，可選「診、疹」。同音搜尋只允許一端採用變調，因此從「疹」可找到「陳」，不會經「陳」再找到「塵」。普通話仍按 `chen2` 查找。

## 日文

日文的四張表（`ja_words.tsv`、`ja_matrix.tsv`、`ja_pos.tsv`、`ja_segment.tsv`）由 `scripts/japanese.py` 產生，以 Mozc 的開源資料為基礎（`sources.toml` 的 `mozc` 一項）。`own/ja-slang.tsv` 補充日語網絡用語，按讀音、表記及品詞去重。Mozc 的程式和規則檔是 BSD-3-Clause；字典另含 IPAdic 的條款（NAIST、ICOT）和沖縄辞書（Public Domain）。三個來源要求的版權聲明和免責條款全文在 `own/MOZC-LICENSE.txt`（Mozc 的 `LICENSE` 原樣存一份），app 的資料來源一頁要整份列出。

| 表 | 來源 | 怎樣產生 |
| --- | --- | --- |
| `ja_words.tsv` | `dictionary00.txt` 至 `dictionary09.txt`、`own/ja-slang.tsv` | 十個檔合成一份，按讀音、成本、表記排。不收標了 `SPELLING_CORRECTION` 的行（讀音是常見的錯打法；Mozc 會在候選旁標「もしかして」，hoho type 沒有這個標示）。讀音前後有空白的行不收，表記前後的空白拿走。讀音、表記和左右 id 都相同的行只留成本最低的一行 |
| `ja_matrix.tsv` | `connection_single_column.txt` | 上游每行一個成本，第 n 行是「右 id = n ÷ N、左 id = n mod N」；改成 N 行、每行 N 欄。句首接句尾的一格照 Mozc 當作 0 |
| `ja_pos.tsv` | `id.def`、`segmenter.def`、`boundary.def` | 品詞照 `id.def`。前類、後類：按 `segmenter.def` 算出每一對 id 之間是不是文節邊界，邊界完全相同的 id 歸成一類。句首、句尾懲罰：`boundary.def` 裏先符合的一條，沒有就是 0。未知的字用第一個「名詞,サ変接続」的 id，阿拉伯數字用第一個「名詞,数,アラビア数字」的 id，和 Mozc 相同 |
| `ja_segment.tsv` | `segmenter.def` | 每個前類對每個後類是不是文節邊界。規則由上而下先符合的算，都不符合就是邊界，句首和句尾一定是邊界 |

量度用的資料只下載到 `raw/`，不產生任何表、不入 git、不進產品：Mozc 的 `oss.tsv` 和 `regression.tsv`（`mozc-eval`，BSD-3-Clause）、AJIMEE-Bench 的 `evaluation_items.json`（`ajimee-bench`，CC BY-SA 3.0）。`hoho ja-eval` 讀這三個檔，量第一個整句和答案全等的比率。

## 翻譯

`scripts/languages.py` 以相同的 CLDR 識別碼和 [常用詞對照](own/multilingual.tsv) 產生八種語言之間的譯詞。每行依次為 `tr`、來源語言及詞形、目標語言及譯詞、優先次序，存入 `languages.tsv`。同一個詞未必有七種譯文。

[日常縮寫表](own/shortforms.tsv)每行記錄一個意思。前四欄依次為英文縮寫、英文全寫、中文及日文，可再附韓、德、法、西班牙、意大利文五欄。縮寫可用 `|` 列出別碼，例如 `tmr|tmrw|tmw`。譯詞可用 `|` 分隔不同寫法。只收 3 至 64 個英文字母組成的完整縮寫。

`scripts/languages.py` 把這些對照存入 `languages.tsv` 的 `short` 組。每個縮寫先列本身及英文全寫，再按欄位次序排列譯詞。兩字或以上的中文及日文可反查首個英文縮寫、英文全寫和另一語言的譯詞。一般英文字如 `tomorrow` 不會反過來加入縮寫。日文口語的讀音另見 [日語補充詞表](own/ja-slang.tsv)，例如 `なるはや`。

中、英、日文的五張基本翻譯表由 `scripts/translation.py` 產生，格式和 `en2zh.tsv` 一樣：第一欄是詞，第二欄起是翻譯，最好的先，最多 5 個。中文的詞要在 `freq.tsv`（打得出），日文的詞要是 `ja_words.tsv` 的表記，英文的鍵要是 `english.tsv` 或 `en2zh.tsv` 的鍵（小寫字母，撇號不算）。中文一律是繁體香港用字，日文是日本的字形，英文保留大小寫（Tokyo、MTR）。

| 表 | 來源 |
| --- | --- |
| `zh2en.tsv` | `own/translations.tsv` 反過來讀、WordNet（Chinese Open Wordnet、Cantonese Wordnet 連到 Princeton WordNet）、GATITOS、開放粵語詞典、CLDR、Wikidata；單字都沒有的才用 Unihan 的 kDefinition |
| `zh2ja.tsv` | WordNet（連到 Japanese WordNet）、同形詞、CLDR、Wikidata 的日文名 |
| `ja2zh.tsv` | WordNet、同形詞、經英文查 `own/translations.tsv`、`own/places.tsv`、CLDR、Wikidata |
| `ja2en.tsv` | WordNet、經 `ja2zh` 的中文查 `zh2en`、CLDR、Wikidata |
| `en2ja.tsv` | WordNet（連到 Japanese WordNet）、經 `own/translations.tsv` 的中文查 `zh2ja`、`ja2en` 反過來印證、CLDR、Wikidata |

每張表最後按 `own/translation-fixes.tsv` 改。五張表依次產生，後面的表用前面已改好的表互相印證。

整理來源：

- 四份 WordNet 用 WordNet 3.0 的 synset 編號連起來；`omw-en` 把 satellite adjective 寫成 `s`，當作 `a`。Japanese WordNet 採用可信度至少 0.8 的詞義，沒有分數的視作 1.0，排除 0.5、0.71 和 0.72。
- Chinese Open Wordnet 是簡體，照「用字」一節轉繁；Cantonese Wordnet 和 GATITOS 統一異體字。形容詞的解釋式寫法去掉字尾（「不乾淨的」→「不乾淨」，「有能力嘅」→「有能力」）。只收純漢字、沒有簡體字的詞。
- 開放粵語詞典和 GATITOS 的 `yue_zh-Hant` 給粵語詞的書面語寫法（食飯→吃飯）。粵語詞在其他來源都沒有英文時，經這些書面語詞取英文，分數打折。
- 同形詞：中文詞先按 OpenCC 的 `JPShinjitaiPhrases`（預定→予定），再逐字按 Unihan 的 kJapaneseNewVariant、OpenCC 的 `JPShinjitaiCharacters` 轉成日本字形（圖書館→図書館）。日文轉回中文時反過來，試每個可能的舊字，要是 `freq.tsv` 的詞。
- CLDR 取 en、ja、zh-Hant-HK（沒有的用 zh-Hant）的國家地區、語言、貨幣、單位、星期、日期欄位和「昨天、今天、明天」一類。單字和單位名稱（米、克）只當普通候選。
- Wikidata 用 `en2zh.tsv` 同一批項目，中文名的取捨也相同；英文名要有大楷，日文名來自 `labels_ja.jsonl`，含括號和逗號的不要。

排次序（中→英）：

1. 自己的表有的排最前：該中文在那一行越前越好，再按英文的常用程度。英文的大小寫照 WordNet 裏這個詞的意思，沒有就照 `english.tsv`。`places.tsv` 的鍵是連寫的拼音（tsimshatsui），`english.tsv` 沒有的不用。
2. 其餘的英文按分數。每個中文和英文共同的 synset 加（0.6 + 1 ÷ 這個 synset 是該英文字的第幾個意思）×（1 + 0.15 × ln(1 + 語料次數)）；GATITOS 的譯法第 n 個加 3 ÷ n，反方向有的加 1.5；CLDR 和 Wikidata 的名字另加分。
3. 分數乘英文的常用程度（`english.tsv` 每百萬字的次數取 log10 再加 3）。不在自己英文字表裏的字減半（多數是冷僻的同義詞：cellular telephone、athenaeum），自己的表譯這個英文字時用了相同的漢字的乘 1.5，幾個字的英文減半。
4. 低過第一個分數 4% 的不要。

揀意思（中→日）：中文詞有幾個 synset 時，按排好的英文決定哪個意思重要：包含第一個英文的 synset 權重加 3，第二個加 1.5，第三至五個加 0.7、0.5、0.5。日文按 Mozc 的成本（4000 當作 1，每低 4000 乘 e，Mozc 沒有的當作 8000），同一個 synset 裏的同形詞乘 5。這兩個數按人手更正量過：成本差得太重，「計、社、浦」這類成本低的單字會壓過正確的詞。同形詞不在任何共同的 synset 時，要它在 Japanese WordNet 的英文和這個中文詞的頭三個英文有相同的，才當低一級的候選（「手紙、勉強、汽車」因此不會出現）。WordNet 沒有日文時，經頭兩個英文的第一個意思取日文（son → 息子，Vermont → バーモント）。WordNet 有這個中文詞時詞類要相同（跌倒的 fall 不可以變成秋天）；沒有就不限，所以 WordNet 沒有的詞仍然會有這類錯，靠人手更正。單字不這樣做（I 的第一個意思是碘）。

英→日：英文字每個意思（synset）的權重照中→英第 2 點（第一個意思最可信，語料次數高的加分），日文按 Mozc 的成本和 Japanese WordNet 的次數；自己的表這個英文字的中文在 `zh2ja` 的第一個日文乘 3、頭三個乘 1.5（得到的是香港人用這個英文字的意思：input 是入力，不是輸入）；`ja2en` 反過來第一個是它的乘 2，頭三個乘 1.3；CLDR 和 Wikidata 的名字另加分。鍵是 `english.tsv` 和 `en2zh.tsv` 的鍵，自己的表寫明「-」的虛詞（the）和單一個字母不做。

日→中：日文詞每個 synset 的權重按它在 Japanese WordNet 的語料次數，synset 裏有同形中文詞的加 1.5，同形的中文詞本身乘 5。中文按 `freq.tsv` 的次數，自己的表、Cantonese Wordnet 或 GATITOS 有的乘 1.3；`zh2ja` 裏這個中文的第一個日文就是它的乘 2，在頭三個的乘 1.3；經頭兩個英文查 `own/translations.tsv` 得到的中文另加分（得到的是香港的說法）。日→英：synset 的英文照中→英的算法，再用 `ja2zh` 頭兩個中文在 `zh2en` 的英文互相印證。

量度：`python3 -I data/scripts/translation.py --measure` 把自己的表約五分之一的中文詞（按詞的 sha256 分）留起不用，比較其餘來源排出的第一個英文是不是自己的表有的。

### 人手更正

`own/translation-fixes.tsv` 由 hoho type 團隊翻譯。每行：

```
表<Tab>詞<Tab>做法<Tab>翻譯<Tab>翻譯…
```

- 表：`zh2en`、`zh2ja`、`ja2zh`、`ja2en`、`en2ja`。
- 做法：`+` 這些翻譯排最前，來源的其餘照排在後面；`=` 只用這些；`-` 刪去這些對應，不寫翻譯就是刪去整行。
- 翻譯之間用 tab，英文可以有空格（thank you）。中文要是繁體香港用字，日文要是日本字形，英文只可以有字母、空格、撇號、連字號和句點，最多四個字。
- 詞要打得出（中文在 `freq.tsv`、日文在 `ja_words.tsv`、英文是 `english.tsv` 或 `en2zh.tsv` 的鍵），翻譯要合格，否則 `build.py` 停下並印出是哪一行。
- WordNet 連不到的常用日文詞（さすが、やばい、ちょっと 這類口語、副詞、寒暄語：在 Japanese WordNet 只屬日文自家的 synset，或者連詞條都不是）靠這裏補譯；2026-12 補了約 230 個。
- 同一個詞可以有幾行，按檔的次序逐行做。

譯法照 `own/GUIDE.md`：香港書面語的常用說法先（的士、巴士、軟件、網絡、質素），粵語口語和虛詞也譯（點解→why、なぜ）。只寫有把握的常用對應；不成詞的組合（的人、我就）不譯，錯的整行刪去。

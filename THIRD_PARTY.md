# 第三方資料、程式庫與字型

[MIT 授權](LICENSE)適用於 HoHo Type 自有程式碼。下列第三方項目各自適用原有條款，包括已修改、轉換或編入詞庫的資料。

[詞庫來源核對](data/PROVENANCE.md)說明資料沿革和授權範圍。[資料清單](data/sources.toml)記錄原檔、版本、雜湊、改動及署名。Mac「設定 → 關於」和 Windows 套件的 `notices.json` 列出各版本採用的第三方資料及條款。

## 詞庫與語言資料

| 專案或來源 | 採用部分及用途 | 授權或使用條款 |
| --- | --- | --- |
| [Cangjie5](https://github.com/Jackchows/Cangjie5) | 倉頡五代香港字形碼表，產生倉頡、速成及碼提示 | [MIT](https://github.com/Jackchows/Cangjie5/blob/c9b64e77951cba48bdfa5de8eaedd1a908666b9b/LICENSE) |
| [rime-cantonese](https://github.com/rime/rime-cantonese) | CanCLID 粵拼字表及詞表，用於讀音、詞頻及同音字 | [CC BY 4.0](https://github.com/rime/rime-cantonese/blob/259f0e48bba840c3a2e0d117539e96937f3d89bc/LICENSE-CC-BY) |
| [Unicode Unihan](https://www.unicode.org/Public/18.0.0/ucd/) | 漢字讀音、聲調及英語釋義 | [Unicode-3.0](https://www.unicode.org/license.txt) |
| [AOSP PinyinIME](https://android.googlesource.com/platform/packages/inputmethods/PinyinIME) | 普通話拼音、聲調及詞頻 | [Apache-2.0](https://android.googlesource.com/platform/packages/inputmethods/PinyinIME/+/49aebad1c1cfbbcaa9288ffed5161e79e57c3679/NOTICE) |
| [jieba](https://github.com/fxsjy/jieba) | 只讀取大詞典 `extra_dict/dict.txt.big` 的詞頻 | [MIT](https://github.com/fxsjy/jieba/blob/67fa2e36e72f69d9134b8a1037b83fbb070b9775/LICENSE) |
| [HKCanCor](https://github.com/fcbond/hkcancor)／[PyCantonese](https://github.com/jacksonllee/pycantonese) | K. K. Luke 編的香港粵語語料，統計口語詞頻及讀音 | [語料 CC BY 4.0](https://github.com/fcbond/hkcancor/blob/master/data/LICENSE) · [PyCantonese MIT](https://github.com/jacksonllee/pycantonese/blob/3d729c01e53f6056cb1c6c527953837e9a106147/LICENSE.txt) |
| [OpenCC](https://github.com/BYVoid/OpenCC) | 繁簡轉換、香港字形及異體字對照 | [Apache-2.0](data/own/OPENCC-LICENSE.txt) |
| [Mozilla Common Voice](https://github.com/common-voice/common-voice) | `yue` 和 `zh-HK` 的文字句子，用於粵語詞頻統計 | [句子 CC0 1.0](https://github.com/common-voice/common-voice/blob/b62aa0f89a59bbaa839d591e3a307e15282fb3ff/server/data/LICENSE) |
| [AOSP LatinIME](https://android.googlesource.com/platform/packages/inputmethods/LatinIME) | 英、德、法、西班牙、意大利文詞形及詞頻，亦用於英文專名過濾 | [Apache-2.0](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/+/127336e9f29d69607eab55982324b210279ae8c5/Android.bp#16) · [保留含 Lexiteria LLC 署名的 NOTICE](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/+/127336e9f29d69607eab55982324b210279ae8c5/NOTICE) |
| [ECDICT](https://github.com/skywind3000/ECDICT) | 部分英文字頭。[`39cfb96`](https://github.com/skywind3000/ECDICT/tree/39cfb9672c0906b63569e0453c2e6abfb9ab182a) 用作核對，原匯入版本未記錄 | [MIT](data/own/ECDICT-LICENSE.txt) |
| [Mozc](https://github.com/google/mozc) | 日文詞彙、詞性、分節及接續成本 | [BSD-3-Clause、IPAdic 條款及公有領域的沖縄辞書](data/own/MOZC-LICENSE.txt) |
| [Princeton WordNet 3.0／Open Multilingual Wordnet](https://github.com/omwn/omw-data) | `omw-en` 英文詞義與跨語言詞義對照 | [WordNet 3.0](data/own/WORDNET-LICENSE.txt) |
| [Chinese Open Wordnet](https://github.com/bond-lab/cow) | 中文詞義對照 | [COW 授權](data/own/COW-LICENSE.txt) |
| [Japanese WordNet](https://github.com/bond-lab/wnja) | 日文詞義對照 | [Japanese WordNet 授權](data/own/JAPANESE-WORDNET-LICENSE.txt) |
| [Cantonese Wordnet](https://github.com/lmorgadodacosta/CantoneseWN) | Joanna Ut-Seong Sio、Luís Morgado da Costa 編的粵語詞義對照 | [CC BY 4.0](https://github.com/lmorgadodacosta/CantoneseWN/blob/6434cbc1d692d3061266352aa223a8df4a9c883e/README.md#license) |
| [Google SMOL／GATITOS](https://huggingface.co/datasets/google/smol) | 粵語詞的英文及書面語對照 | [CC BY 4.0](https://huggingface.co/datasets/google/smol/blob/fdaff3a1a019f89fa30a562a85d7c1d3e9150444/README.md) |
| [開放粵語詞典](https://www.kaifangcidian.com/xiazai/) | kaifangcidian.com 繁體粵拼版的國語解釋，輔助詞義配對 | [CC BY 3.0](https://www.kaifangcidian.com/banquan.html) |
| [Unicode CLDR JSON](https://github.com/unicode-org/cldr-json) | 地區、語言、貨幣、日期、單位及 Emoji 名稱對照 | [Unicode-3.0](https://github.com/unicode-org/cldr-json/blob/a4b67247b446fd51b475991017a2481911210c60/LICENSE) |
| [Wikidata](https://www.wikidata.org/) | 結構化資料中的名稱、別名和類別，用於專名候選及翻譯 | [CC0 1.0](https://www.wikidata.org/wiki/Wikidata:Licensing) |
| [Simple Icons](https://github.com/simple-icons/simple-icons/tree/15.0.0) | 只取品牌名稱 | [CC0 1.0](https://github.com/simple-icons/simple-icons/blob/15.0.0/LICENSE.md) |
| [Natural Earth](https://github.com/nvkelso/natural-earth-vector/tree/v5.1.2) | [世界城市及聚居地名稱](https://www.naturalearthdata.com/downloads/10m-cultural-vectors/10m-populated-places/) | [公有領域](https://www.naturalearthdata.com/about/terms-of-use/) |
| [日本郵便](https://www.post.japanpost.jp/service/search/zipcode/download/utf-zip.html) | 全國住所郵遞區號，合併都道府縣、市區町村和町域欄位 | [日本郵便不主張這項資料的著作權，允許自由分發](https://www.post.japanpost.jp/service/search/zipcode/download/utf-readme.html) |

## 僅供測試

以下兩組資料用於評測日文轉換，不會編入輸入法字典。

| 專案 | 測試資料 | 授權 |
| --- | --- | --- |
| [Mozc](https://github.com/google/mozc/tree/a4541df29db443b49f81cf54665873b68fde9efa/src/data/test/quality_regression_test) | 日文轉換回歸測試 | [BSD-3-Clause](https://github.com/google/mozc/blob/a4541df29db443b49f81cf54665873b68fde9efa/LICENSE) |
| [AJIMEE-Bench](https://github.com/azooKey/AJIMEE-Bench/tree/401666cd56d1a570c2021798b64b6da4396bfd45/JWTD_v2/v1) | 只用 `JWTD_v2/v1` 子集 | [CC BY-SA 3.0](https://github.com/azooKey/AJIMEE-Bench/blob/401666cd56d1a570c2021798b64b6da4396bfd45/README.md) |

## 程式庫

版本見 [Cargo.lock](Cargo.lock)。[Mac](mac/scripts/notices.py)、[Windows](windows/scripts/package.py) 和 [Linux](linux/notices.py) 的建置腳本按目標平台收集執行期依賴。雙授權的執行期 Rust 程式庫隨附 MIT 條款。

| 專案及版本 | 平台與用途 | 上游授權 |
| --- | --- | --- |
| [Fcitx 5](https://github.com/fcitx/fcitx5) | Linux 輸入法框架，使用系統提供的動態程式庫 | LGPL-2.1-or-later |
| [JSON for Modern C++](https://github.com/nlohmann/json) | Linux 模組解析引擎回覆和設定 | MIT |
| [fst](https://github.com/BurntSushi/fst) 0.4.7 | 共用，詞典索引及前綴搜尋 | Unlicense 或 MIT |
| [memmap2](https://github.com/RazrFalcon/memmap2-rs) 0.9.12 | 共用，以記憶體映射讀取字典 | MIT 或 Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) 1.0.157 | 共用，讀寫設定及 JSON 資料 | MIT 或 Apache-2.0 |
| [serde_core](https://github.com/serde-rs/serde) 1.0.229 · [itoa](https://github.com/dtolnay/itoa) 1.0.19 | 共用，serde_json 的間接依賴，序列化介面及整數格式化 | MIT 或 Apache-2.0 |
| [memchr](https://github.com/BurntSushi/memchr) 2.8.3 | 共用，serde_json 的間接依賴，搜尋位元組 | Unlicense 或 MIT |
| [zmij](https://github.com/dtolnay/zmij) 1.0.23 | 共用，serde_json 的間接依賴，浮點數格式化 | MIT |
| [libc](https://github.com/rust-lang/libc) 0.2.191 | macOS，memmap2 間接引入的系統呼叫介面 | MIT 或 Apache-2.0 |
| [windows-rs](https://github.com/microsoft/windows-rs) 的 `windows`、`windows-core` 0.62.2 | Windows，TSF、COM、鍵盤及候選窗 | MIT 或 Apache-2.0 |
| [windows-rs](https://github.com/microsoft/windows-rs) 的 `windows-collections` 0.3.2、`windows-future` 0.3.2、`windows-link` 0.2.1、`windows-numerics` 0.3.1、`windows-result` 0.4.1、`windows-strings` 0.5.1、`windows-threading` 0.2.1 | Windows 的間接依賴，提供型別、連結、錯誤及執行緒支援 | MIT 或 Apache-2.0 |
| [LLVM libunwind](https://github.com/llvm/llvm-project/tree/main/libunwind) | 僅 Windows `gnullvm` 版本靜態連結，負責堆疊回溯 | [Apache-2.0 WITH LLVM-exception](https://github.com/llvm/llvm-project/blob/main/libunwind/LICENSE.TXT) |

### 建置時依賴

Windows 編譯期間使用下列巨集和輔助工具，沒有將這些工具連結到輸入法。

| 專案及版本 | 用途 | 授權 |
| --- | --- | --- |
| [windows-rs](https://github.com/microsoft/windows-rs) 的 `windows-implement` 0.60.2、`windows-interface` 0.59.3 | 產生 Windows 介面實作 | MIT 或 Apache-2.0 |
| [proc-macro2](https://github.com/dtolnay/proc-macro2) 1.0.107、[quote](https://github.com/dtolnay/quote) 1.0.47、[syn](https://github.com/dtolnay/syn) 2.0.119 | 巨集的間接依賴，解析及產生 Rust 程式碼 | MIT 或 Apache-2.0 |
| [unicode-ident](https://github.com/dtolnay/unicode-ident) 1.0.27 | 巨集的間接依賴，辨識 Unicode 識別字 | （MIT 或 Apache-2.0）及 Unicode-3.0 |

鎖定檔另列 [serde、serde_derive](https://github.com/serde-rs/serde) 1.0.229 和 [syn](https://github.com/dtolnay/syn) 3.0.10，均為 MIT 或 Apache-2.0。這三項未在上述目標的實際依賴樹啟用。

## 字型

macOS 的候選窗及設定介面使用 [Barlow](https://github.com/jpt/barlow) 顯示拉丁字母及數字。Copyright 2017 The Barlow Project Authors，採用 [SIL Open Font License 1.1](mac/Resources/Fonts/Barlow-OFL.txt)。

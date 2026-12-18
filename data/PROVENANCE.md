# 詞庫來源核對

2026-12-15　[第三方專案](../THIRD_PARTY.md) · [版本、檔名及 SHA-256](sources.toml) · [建置方法](README.md)

### Android LatinIME

英、德、法、西班牙和意大利文採用 [version 54 詞表](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/+/127336e9f29d69607eab55982324b210279ae8c5/dictionaries/)。hoho type 篩選詞形，為重音字建立輸入碼，並以英文詞頻篩選同碼專名。

[Android.bp](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/+/127336e9f29d69607eab55982324b210279ae8c5/Android.bp#16) 列明 Apache-2.0。套件保留完整 [NOTICE](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/+/127336e9f29d69607eab55982324b210279ae8c5/NOTICE)，包括 Lexiteria LLC 的聲明。這五種語言在 [2012 年 5 月](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/+/8fec80780083179a91bdae39485fa52b4c4cd05e)已收錄。[同年 9 月的提交](https://android.googlesource.com/platform/packages/inputmethods/LatinIME/+/d0cf96493c0e35401fba6dbe7973b61348f21c6d)新增另外十二種語言，也修改了英文及法文。上游沒有逐檔說明 Lexiteria 的許可範圍。

### jieba

使用 [大詞典](https://github.com/fxsjy/jieba/blob/67fa2e36e72f69d9134b8a1037b83fbb070b9775/extra_dict/dict.txt.big) 篩選詞條及計算書面語詞頻，保留 Sun Junyi 的 [MIT 版權及授權全文](https://github.com/fxsjy/jieba/blob/67fa2e36e72f69d9134b8a1037b83fbb070b9775/LICENSE)。[上游說明](https://github.com/fxsjy/jieba/blob/67fa2e36e72f69d9134b8a1037b83fbb070b9775/README.md#其他词典)明列這份詞典。hoho type 不載入分詞模型或訓練語料。

### 開放粵語詞典

[繁體粵拼版](https://www.kaifangcidian.com/xiazai/)（2021-07-14）檔頭及[粵語版權頁](https://www.kaifangcidian.com/yue/cc/)均標示 [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)。© 2013 kaifangcidian.com。hoho type 把國語解釋拆成一至四字的短詞，連結粵語和書面語，供英日譯詞篩選及反向排序。套件保留原檔頭、作者、連結及改動說明。

### ECDICT

[英譯中底表](own/translations.tsv)沿用速成 Pro 2.1 的香港用詞。部分英文字頭參照 ECDICT，另有增補。保留 [Linwei 的 MIT 授權](own/ECDICT-LICENSE.txt)。

對照 [ECDICT 39cfb96](https://github.com/skywind3000/ECDICT/tree/39cfb9672c0906b63569e0453c2e6abfb9ab182a) 的 `word` 及 `exchange` 欄，10,309 個詞頭有 10,298 個直接吻合，存檔的 13,157 組詞形全部吻合。其餘 11 個拼寫（如 `chatbot`、`onboarding`）獨立列於 [`supplemental_keys`](sources.toml)。核對版本不代表原始匯入版本。建置不讀取 ECDICT 的釋義，也不需要下載整份 CSV。

### 地名及 Emoji

[地名](own/places.tsv)和 [Emoji](own/emoji.tsv) 與速成 Pro 2.2 原表逐位元組相同。兩表均由專案自行整理或委託 AI 編寫，沒有匯入其他詞表。Emoji 表儲存 Unicode 文字及關鍵字，圖形由系統字型顯示。

### 重驗

在專案根目錄下載及建表後執行下列指令。

```sh
python3 -I data/scripts/verify_attribution.py
```

可加上 `--ecdict-csv` 和[指定版本 CSV](https://raw.githubusercontent.com/skywind3000/ECDICT/39cfb9672c0906b63569e0453c2e6abfb9ab182a/ecdict.csv) 的檔案路徑。每個待查的 Mac `notices.json` 或 Windows ZIP 各加一次 `--bundle` 和檔案路徑。檢查涵蓋已核對的檔案雜湊、來源標示、詞形對照和署名一致性。

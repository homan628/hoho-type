# HoHo Type

HoHo Type 是 macOS、Windows 和 [Linux（Fcitx 5）](linux/README.md) 的輸入法。選好輸入方式和語言後，輸入一串字母，候選窗就會列出符合的字詞。可以只用一種輸入方式，也可以在同一句話裏混用多種語言。

| 系統 | Beta 2.4 下載 | 校驗檔 |
| --- | --- | --- |
| macOS 13 或以上 · Apple 晶片 | [下載 .pkg](https://github.com/homan628/hoho-type/releases/download/v0.1.0-beta.2.4/hoho-type-0.1.0-beta.2.4-macos-arm64.pkg) | [SHA-256](https://github.com/homan628/hoho-type/releases/download/v0.1.0-beta.2.4/hoho-type-0.1.0-beta.2.4-macos-arm64.pkg.sha256) |
| Windows 11 · x64 | [下載 .zip](https://github.com/homan628/hoho-type/releases/download/v0.1.0-beta.2.4/hoho-type-0.1.0-beta.2.4-windows-x64.zip) | [SHA-256](https://github.com/homan628/hoho-type/releases/download/v0.1.0-beta.2.4/hoho-type-0.1.0-beta.2.4-windows-x64.zip.sha256) |
| Debian 12 · Intel / AMD 64 位元 | [下載 .deb](https://github.com/homan628/hoho-type/releases/download/v0.1.0-beta.2.4/fcitx5-hoho-type_0.1.0.beta.2.4%2Blinux1_amd64.deb) | [SHA-256](https://github.com/homan628/hoho-type/releases/download/v0.1.0-beta.2.4/fcitx5-hoho-type_0.1.0.beta.2.4%2Blinux1_amd64.deb.sha256) |
| Debian 12 · ARM64 | [下載 .deb](https://github.com/homan628/hoho-type/releases/download/v0.1.0-beta.2.4/fcitx5-hoho-type_0.1.0.beta.2.4%2Blinux1_arm64.deb) | [SHA-256](https://github.com/homan628/hoho-type/releases/download/v0.1.0-beta.2.4/fcitx5-hoho-type_0.1.0.beta.2.4%2Blinux1_arm64.deb.sha256) |

- **Mac**　Build 8 使用 Developer ID 簽署。安裝前可用 `spctl --assess --type install --verbose` 核對下載的安裝包。
- **Windows**　安裝包未簽署，尚未在 Windows 實機驗證安裝、輸入及移除。請保留原有鍵盤，在可還原的環境試用。
- **Linux**　[安裝及設定 Fcitx 5](linux/README.md)。已在 Debian 12 的 X11 環境測試 GTK 3 和 Qt 5，Wayland 尚未實測。

[原始碼與建置](#原始碼與建置) · [授權](#授權) · [安裝與首次設定](#安裝與首次設定) · [快捷鍵總表](#快捷鍵總表) · [中文日期](#中文日期) · [常用縮寫](#常用縮寫) · [繁簡轉換](#繁簡轉換) · [查同音字](#查同音字) · [查翻譯](#查翻譯) · [Emoji](#emoji) · [個人字典](#個人字典) · [快捷短語](#快捷短語) · [設定](#設定)

[中文](#中文輸入) · [英文](#英文輸入) · [日文](#日文輸入) · [韓文](#韓文輸入) · [德文](#德文輸入) · [法文](#法文輸入) · [西班牙文](#西班牙文輸入) · [意大利文](#意大利文輸入)

## 輸入一個詞

以「氣氛」為例，可以按字形輸入速成或倉頡碼，也可以按讀音輸入粵拼或普通話拼音。選用其中一種方式，連續輸入最後一欄的字母。

| 輸入方式 | 氣 | 氛 | 連續輸入 |
| --- | --- | --- | --- |
| 速成 | `od` | `oh` | `odoh` |
| 倉頡 | `onfd` | `oncsh` | `onfdoncsh` |
| 粵拼 | `hei` | `fan` | `heifan` |
| 普通話拼音 | `qi` | `fen` | `qifen` |

同一組碼可以對應多個字。例如速成碼 `od` 可以是「他」「休」「仔」或「氣」。接着輸入 `oh`，HoHo Type 會把 `odoh` 當作整個詞來查找。選中「氣氛」後按 **Space** 確認，也可以按候選旁的數字直接選取。

要輸入日文「雰囲気」，可以輸入日文羅馬字 `funniki`，也可以在「氣氛」仍在候選窗時按 **Ctrl + T** [查翻譯](#查翻譯)。

## 安裝與首次設定

### macOS

1. 開啟下載的 `.pkg`，按安裝程式的指示完成安裝。
2. 在「系統設定 → 鍵盤 → 文字輸入」按「編輯」，再按「＋」，在「繁體中文」下加入 **HoHo Type**。
3. 從選單列選用 HoHo Type。首次設定時，勾選要使用的輸入方式、語言和候選來源。「主要輸入法」可選「自動」，或指定優先顯示哪一種輸入方式的候選。
4. 按「下一步」選擇字形、標點和左右 Shift 的用途，再按「開始打字」。略過會保留原設定。

| 輸入方式與語言 | 字形、標點與 Shift |
| --- | --- |
| <img src="docs/images/welcome.png" width="380" alt="首次設定第一步，可複選輸入方式、語言和候選來源"> | <img src="docs/images/welcome-style.png" width="380" alt="首次設定第二步，選擇字形、標點及左右 Shift 的用途"> |

要重新設定，可從 HoHo Type 選單開啟「設定 → 語言 → 打字方式設定」。

### Windows

1. 完整解壓 ZIP。在解壓資料夾以系統管理員身分開啟 64 位元 Windows PowerShell 5.1 或以上，執行 `.\install.ps1`。若系統封鎖未簽署腳本，請停止安裝。
2. 在「設定 → 時間與語言 → 語言與地區」加入繁體中文（香港特別行政區），在該語言的鍵盤選項加入 **HoHo Type**。按 **Win + Space** 選用。
3. 在一般權限的 PowerShell 執行以下指令，開啟設定視窗。儲存後重新開啟需要輸入文字的程式。

```powershell
& "$env:ProgramFiles\hoho type\settings.ps1"
```

<details>
<summary>移除或更新 Windows 版</summary>

切換至其他鍵盤，關閉正在使用 HoHo Type 的程式。在管理員 PowerShell 執行以下指令。個人設定會保留。更新時先移除舊版，再安裝新版。

```powershell
& "$env:ProgramFiles\hoho type\uninstall.ps1"
```

</details>

### Linux（Fcitx 5）

安裝 [Fcitx 5 模組](linux/README.md) 並重新啟動 Fcitx 5。在設定中取消勾選「只顯示目前語言」，搜尋 **HoHo Type**，把它加入目前的輸入法群組。選取 HoHo Type 旁的齒輪，可設定輸入語言、標點、同音搜尋和左右 Shift。

### 桌面版本的差異

| 功能 | macOS | Windows Beta 2.4 | Linux（Fcitx 5） |
| --- | --- | --- | --- |
| 選字 | 鍵盤或滑鼠 | 鍵盤 | 鍵盤或滑鼠 |
| 設定 | 選單列的 HoHo Type → 設定 | 執行 `settings.ps1` | Fcitx 5 設定 → HoHo Type |
| 個人字典與自訂短語 | 可新增及管理 | 只提供內置短語 | 只提供內置短語 |
| 選字記錄 | 可保留在本機 | 各程式獨立使用，關閉程式後清除 | 可保留在本機 |

下方截圖均來自 macOS。輸入方式、語言及候選來源可在各版本獨立選擇。

## 快捷鍵總表

「中」是混合輸入，會列出已啟用的各種候選。「英」直接輸入英文。以下選字操作適用於「中」模式。Mac 的 **Ctrl** 是 Control（⌃），**Backspace** 是 ⌫，**Enter** 是 Return。

### 基本操作

| 按鍵 | 操作 |
| --- | --- |
| Space | 確認目前候選。只選了部分字詞時，剩下的輸入碼可繼續選字 |
| `1` 至 `9` | 按本頁編號選字。若數字會接在英文字母後組成型號，可停頓約一秒再按 |
| ↑ ↓、← → | 直排時用 ↑ ↓ 選字、← → 翻頁。Mac 橫排時用 ← → 選字、↑ ↓ 翻頁 |
| Page Up、Page Down 或 `[`、`]` | 上一頁、下一頁。Mac 可把方括號改為 `-`、`=` |
| Enter | 有底線時確認輸入，保留原來的字母。句點已輸入、沒有底線時，由應用程式處理 Enter |
| Backspace | 刪去最後一個字母。剛選了部分字詞時，退回該段重選 |
| Esc | 取消輸入。在子選單內先退回上一層 |
| Ctrl + Backspace | 剛確認字詞後收回重選。輸入框須能核對游標位置及原文 |

### 查詞與繁簡轉換

| 按鍵 | 操作 |
| --- | --- |
| Shift + Space | 確認前，選中單個漢字[查同音字](#查同音字)。再按一次、Esc 或 Backspace 返回 |
| Ctrl + T | 確認前，選中完整字詞[查翻譯](#查翻譯)。再按一次、Esc 或 Backspace 返回 |
| Ctrl + Shift + F（Mac、Windows） | 確認輸入後，將選取的文字[繁簡互轉](#繁簡轉換)。未選取時轉換本行開頭至游標前的文字。Mac 保持游標及原文不變，30 秒內再按一次可還原 |
| Ctrl + 點按（Mac） | 在完整候選上開啟右鍵選單，調整排名或查看輸入碼 |

### 逐段選字

| 按鍵 | 操作 |
| --- | --- |
| Tab、Shift + Tab | 拼句時按 Tab 進入[逐段改字](#逐段改字)。再按 Tab 前進，Shift + Tab 返回上一段 |
| Shift + ←、Shift + → | 將目前一段縮短或加長一個字母 |
| Space 或 `1` 至 `9` | 確認目前一段並移至下一段。選完最後一段即輸入整句 |
| Enter | 一次確認整句 |
| Esc 或 Backspace | 退出逐段選字，返回輸入碼 |

### 切換模式與標點

| 按鍵 | 操作 |
| --- | --- |
| Ctrl + Space（Linux） | 使用 Fcitx 5 的切換鍵。若 Shift 已指派給全域快捷鍵，請參閱 [Linux 設定](linux/README.md#設定) |
| Win + Space（Windows） | 在已安裝的輸入法之間切換，選用 HoHo Type |
| 左 Shift、右 Shift | 可分別設定單按切換中英文、連按同一側兩下切換、單按輪換模式或不切換 |
| Shift + 字母 | 按住 Shift 打首個字母，優先輸入英文。按住 Shift 配合其他鍵不會切換模式 |
| Caps Lock | 開啟時直接輸入英文，隱藏候選窗 |
| Ctrl + . | 依次切換自動、半形、全形標點 |
| 標點鍵 | 確認目前的完整候選並加上標點。選字時，翻頁鍵仍用於翻頁 |
| `\` | 自動或全形模式下，在漢字後輸入日文頓號「、」 |
| `[`、`{`、`(`、`<`（Mac） | 啟用自動配對及全形標點後，在沒有候選時分別輸入「」、『』、（）、《》 |
| Tab、→ 或右側符號（Mac） | 確認文字後跳出配對。按 Esc 取消右側符號，配對內沒有文字時按 Backspace 可刪除整對符號 |

### 日期、縮寫、地址、短語與 Emoji

| 輸入 | 操作 |
| --- | --- |
| 今日、今天、下個月、来月等日期詞 | 用已啟用的輸入方式打完整個詞，再選原詞或[對應日期](#中文日期) |
| `tmr`、`asap` 等[常用縮寫](#常用縮寫) | 選原文、全寫或譯詞。按 Ctrl + T 查譯詞 |
| `today`、`date`、`time`、`now` | 從候選中選取[日期或時間](#日期與時間)。按 Enter 可保留原文 |
| `;date`、`;time` 或自訂簡碼 | 看到[快捷短語](#快捷短語)後，按 Space、Enter 或 `1` 展開，按 Esc 取消。自訂簡碼限 Mac |
| `1000005` 或 `100-0005` | 啟用日文後查[日本地址](#郵便番号)。按 Space 選第一個地址，↑ ↓ 改選，Page Up、Page Down 翻頁。按 Esc 保留號碼，數字鍵可繼續輸入 |
| `;1000005` | 輸入框無法讀取前文時，用分號查址。按 Space 或 Enter 插入地址，按 Esc 取消 |
| `emoji` | 開啟 [Emoji](#emoji) 選單，按 `]` 翻頁，用數字鍵選取 |

以下示例需啟用相應的輸入方式或語言，候選次序會隨設定及上下文而變。

## 中文輸入

輸入 `yamsai` 可選「芫茜」。啟用日文後，輸入 `pakuchi-` 或 `pakuchii` 可選「パクチー」。選中「パクチー」時按 **Ctrl + T** 可查「芫茜」、「香菜」和「芫荽」。

同一個字可以有不同輸入碼。例如「我」可以用 `hi`（速成）、`hqi`（倉頡）、`ngo`（粵拼）或 `wo`（拼音）輸入。啟用多種方式後，可以直接改用另一組碼。

| 用法 | 輸入 | 候選 |
| --- | --- | --- |
| 速成連打 | `ylicfj` | 新資料 |
| 粵拼連打 | `ngohaiukkei`、`ngohaihoksaang` | 我喺屋企、我係學生 |
| 拼音分音 | `xi'an` | 西安 |
| 粵拼日期 | `camjat`、`gamjat`、`tingjat` | 昨日、今日、明天的日期及星期 |
| 拼音日期 | `zuotian`、`jintian`、`mingtian` | 昨日、今日、明天的日期及星期 |
| 香港縮寫 | `tst`、`cwb`、`fps`、`mpf` | 尖沙咀、銅鑼灣、轉數快、強積金 |
| 香港地名 | `kwuntong` | 觀塘、Kwun Tong、觀塘站 |

輸入碼有遺漏或次序顛倒時，「中文錯碼建議」會列出可能的字詞，例如 `zhognwen` → 中文。Mac 可另行開啟「寬鬆粵拼」或「模糊拼音」，用 `leihou` 找「你好」、`zongguo` 找「中國」。

### 中文日期

用速成、倉頡、粵拼或拼音輸入完整日期詞，候選窗會同時列出原詞和對應日期。要保留「今日」，選原詞。要寫出年月日，選標示「日期」的候選。

以下示例以 **2026 年 12 月 15 日（星期二）** 為準。實際結果按電腦的本地日期計算。

| 詞語 | 輸入示例 | 日期候選 |
| --- | --- | --- |
| 今日 | 速成 `ona`、倉頡 `oina`、粵拼 `gamjat` | 2026年12月15日（星期二） |
| 今天 | 速成 `onmk`、倉頡 `oinmk`、拼音 `jintian` | 2026年12月15日（星期二） |
| 聽日、明天 | `tingjat`、`mingtian` | 2026年12月16日（星期三） |
| 下週 | 速成 `myyr` | 2026年12月21日～2026年12月27日 |
| 下星期一 | 速成 `myamtbm` | 2026年12月21日（星期一） |
| 下個月 | 速成 `myorb`、拼音 `xiageyue` | 2027年1月 |
| 明年 | 速成 `aboq` | 2027年 |

<img src="docs/images/date-quick.png" width="334" alt="輸入速成碼 ona，選擇今日或完整日期">

每週由星期一開始。單打「星期五」指本週的星期五。若多個日期詞重碼，例如 `myamtbmm` 可對應「下星期二」「下星期三」「下星期五」，各自會列出相應日期。

### 速成拼句

要連打一句話，可以把每個字的碼按順序接起來。輸入 `hionaovkmoe`，選「我今日食左飯」。只輸入後半句時，用 `onaovkmoe` 選「今日食左飯」。要輸入「咗」，把 `km` 換成 `rm`。

| `hionaovkmoe` → 我今日食左飯 | `onaovkmoe` → 今日食左飯 |
| --- | --- |
| <img src="docs/images/sentence.png" width="320" alt="速成拼句首選我今日食左飯"> | <img src="docs/images/recall.png" width="320" alt="今日食左飯排在首位，來源為學習"> |

### 逐段改字

拼句結果有一段需要修改時，按 **Tab** 進入逐段選字。用方向鍵選字，再按 Tab 前進，Shift + Tab 返回上一段。按 Shift + ← 或 → 調整分段，按 Return / Enter 確認整句。按 Esc 返回原來的輸入碼。

### 繁簡轉換

先確認正在輸入的字詞，再按 **Ctrl + Shift + F**，即可在繁體和簡體之間轉換。下次打字仍使用原來的字形。

| 轉換前 | 按 Ctrl + Shift + F 後 |
| --- | --- |
| <img src="docs/images/traditional.png" width="334" alt="收到資料，謝謝你！"> | <img src="docs/images/simplified.png" width="334" alt="收到资料，谢谢你！"> |

- **有選取文字**　只轉換選取的部分，可以跨行。
- **沒有選取文字**　轉換當前行由行首至游標前的文字，保留其他行。
- **Mac 還原**　保持游標位置，30 秒內再按一次即可還原原文。繼續打字或離開輸入框後，還原記錄會清除。

Mac 也可從輸入法選單選擇「繁簡轉換」。輸入框須允許讀取及替換文字。簡轉繁會按詞語選字，例如「头发」轉為「頭髮」，「发展」轉為「發展」。

### 查同音字

把候選移到要查的單字，先不要確認。按 **Shift + Space** 查同音字，再按一次或按 Esc 返回。

例如用速成輸入 `nw`，把選取位置移到「陳」，按 Shift + Space，再選「塵」。

<img src="docs/images/homophones.png" width="334" alt="按 Shift + Space 查找「陳」的同音字">

Mac 可在「設定 → 語言 → 同音搜尋」選粵語、普通話或關閉。Linux 可在 Fcitx 5 的 HoHo Type 設定選擇。Windows Beta 2.4 使用粵語。

### 碼提示與候選來源

碼提示會列出候選的輸入碼。例如查同音字找到「塵」，旁邊可看到速成碼 `ig`。Mac 可在「設定 → 語言」改為顯示倉頡碼（「塵」是 `ipg`）、同時顯示兩種碼，或關閉提示。

候選右側會標示「速成」「日文」「品牌」「自訂」等來源。Mac 的「設定 → 外觀」可選完整、精簡或關閉。

### 標點與字形

在 Mac 的「設定 → 打字 → 字形」或 Windows 設定視窗的「字形」選擇香港繁體、台灣繁體或簡體。例如用拼音輸入 `ruanjian`，分別可選「軟件」「軟體」「软件」。

<img src="docs/images/typing.png" width="640" alt="打字設定中的字形、標點符號、自動配對和左右 Shift">

- 按 **Ctrl + .** 切換自動、半形及全形。自動模式會按上文選擇中文「，。」、日文「、。」或半形標點。
- Mac 在「設定 → 打字」開啟自動配對後，在全形模式按 `[`、`{`、`(`、`<` 可輸入「」、『』、（）、《》。按 Tab 跳出配對符號。

## 英文輸入

`dont` 可選 **don't**。輸入 `ext` 會列出 extended、extensive 等補完詞。英文短字與中文重碼時，按住 Shift 打第一個字母可優先選英文。

<img src="docs/images/english.png" width="334" alt="輸入 dont，自動補回 don't 的撇號">

開啟英文連續輸入優先排序後，連續輸入兩個英文單字，接下來的英文候選會排前。例如輸入 It is 後再打 `a`，首選是 a。

### 常用縮寫

輸入完整縮寫後，可選縮寫本身、英文全寫或已啟用語言的譯詞。按 **Enter** 保留輸入時的大小寫。只在按鍵時顯示翻譯的話，選中縮寫後按 **Ctrl + T** 查譯詞。

| 輸入 | 英文全寫 | 中文示例 | 日文示例 |
| --- | --- | --- | --- |
| `tmr`、`tmrw`、`tmw` | tomorrow | 明天、聽日 | 明日、あした |
| `asap` | as soon as possible | 盡快、儘快 | なるはや、なるべく早く |
| `fyi` | for your information | 供參考 | ご参考までに |
| `btw` | by the way | 順帶一提 | ところで |
| `brb` | be right back | 馬上回來、陣間返 | すぐ戻ります |
| `eta` | estimated time of arrival | 預計到達時間 | 到着予定時刻 |
| `wfh` | work from home | 在家工作 | 在宅勤務 |

| `tmr` 同時列出明天的日期 | `asap` 的全寫和譯詞 |
| --- | --- |
| <img src="docs/images/short-tmr.png" width="334" alt="tmr、明天的日期、tomorrow、明天、聽日及明日"> | <img src="docs/images/short-asap.png" width="334" alt="ASAP、as soon as possible、盡快及なるはや"> |

[查看全部 163 個縮寫及對照詞](data/own/shortforms.tsv)

### 英數混打與網址

連續輸入 `iphone16`、`mp4`、`A21`、`3pm`、`hkd1280`，可選 iPhone 16、MP4、A21、3pm、HKD 1280。要用數字選字，可停頓約一秒再按編號。

自動標點會根據句點前的文字選擇符號。在「今天」後按 `.` 會輸入「今天。」。中文後接英文，例如 `我開完meeting.`，句點會保留半形。兩種句點都會直接輸入，沒有底線，按 **Enter** 可照常送出訊息。

開啟「保留英數組合」可直接打 `x.com` 或 `加入到google.com`。如果 `com` 仍有底線，按一次 **Enter** 確認，再按一次才會送出。

### 日期與時間

輸入 `nextweek`、`nextmonday`、`nextmonth` 或 `nextyear` 可分別選取下週的日期範圍、下週一的日期、下個月的年月或明年的年份。

輸入 `today` 或 `date`，從候選中選擇當天日期。`yesterday`、`today`、`tomorrow` 亦有英文月份的日期，例如 15 December 2026。輸入 `time` 可選目前時間，`now` 可選日期連時間。

<img src="docs/images/today.png" width="334" alt="today 提供中文日期、年-月-日及日/月/年格式">

## 日文輸入

[語尾變化](#語尾變化) · [口語及縮寫](#日文口語及縮寫) · [連續輸入與標點](#連續輸入與標點) · [日期與數字](#日期與數字) · [郵便番号](#郵便番号)

用羅馬字輸入漢字、平假名和片假名。`nihongo` 可選「日本語」「にほんご」「ニホンゴ」，`toukyou` 可選「東京」。

促音可重複子音，例如 `kitte` → 切手。小字可用 `x` 開頭，例如 `xtu` → っ。整句也可連打，例如 `kyouhaiitenkidesune` → 今日はいい天気ですね。

### 語尾變化

輸入 `wakaranai`，可從同一頁選擇「わからない」「分からない」「わかりません」「わからぬ」。

<img src="docs/images/japanese.png" width="334" alt="輸入 wakaranai 的日文候選和語尾變化">

`taberu` 可選「食べる」「食べます」「食べた」「食べて」「食べない」。`tabetai` 可選「食べたいです」「食べたかった」「食べたくない」。

### 日文口語及縮寫

輸入 `naruhaya` 可選「なるはや」，是「なるべく早く」的口語簡稱。候選停在「なるはや」時按 **Ctrl + T**，可選「ASAP」「as soon as possible」或「盡快」。輸入 `narubekuhayaku` 也可以從完整說法查譯詞。

### 連續輸入與標點

開啟日文連續輸入優先排序後，剛選過日文詞或游標前是假名時，下一個輸入碼會優先顯示日文。例如 `nihongo` 選「日本語」後，再打 `ha`，首選是「は」。關閉優先排序仍可輸入日文。

自動標點會跟隨日文使用「、。」。單獨輸入「愛」時，Mac 可在「打字 → 無法判斷語言時」選「愛、」。在自動或全形模式下，漢字後按 `\` 可直接輸入「、」。

### 日期與數字

`kinou`、`kyou`、`ashita` 可選昨天、今天和明天的日期，附日文星期。`yonjuugo` 可選「四十五」或「45」，Mac 可在「設定 → 打字」調整次序。

<img src="docs/images/japanese-date.png" width="337" alt="輸入 kyou，可選今日或 2026年12月15日（火）">

輸入 `raigetsu`，可以選「来月」或下個月的年月。例如在 2026 年 12 月輸入，日期候選是「2027年1月」。`raishuu`（来週）會列出下週的起訖日期，`raishuugetsuyoubi`（来週月曜日）會列出下週一的日期。`rainen`（来年）可選下一年。

<img src="docs/images/date-nextmonth.png" width="334" alt="輸入 raigetsu，選取来月或下個月的年月">

### 郵便番号

啟用日文後，輸入日本郵遞區號即可查找地址。以下兩種方法都能輸入「東京都千代田区丸の内」。

| 直接輸入郵遞區號 | 用分號查址 |
| --- | --- |
| 輸入 `1000005` 或 `100-0005`，按 **Space** 選取第一個地址。 | 輸入 `;1000005`，按 Space。適合無法讀取前文的輸入框。 |
| <img src="docs/images/postal.png" width="334" alt="輸入七位數字即選中第一個地址，按 Space 確認"> | <img src="docs/images/postal-shortcut.png" width="334" alt="以分號加郵遞區號直接查找地址"> |

有多個地址時，用 ↑ ↓ 選擇，再按 Space 確認。直接輸入郵遞區號後，按 Esc 保留號碼，或繼續輸入下一位數字。Mac 使用分號查址時需開啟「使用快捷短語」。資料來自[日本郵便](https://www.post.japanpost.jp/service/search/zipcode/download/utf-zip.html)，不含事業所專用號碼。

## 韓文輸入

可用兩套式鍵盤或羅馬字。輸入已收錄的短句時，候選窗會提供分詞後的寫法。

| 兩套式鍵盤 | 羅馬字 | 候選 |
| --- | --- | --- |
| `gksrmf` | `hangeul` | 한글 |
| `dkssudgktpdy` | `annyeonghaseyo` | 안녕하세요 |
| `dkssudglrktpdy` | `annyeonghigaseyo` | 안녕히 가세요、안녕히가세요 |

<img src="docs/images/korean.png" width="334" alt="輸入 annyeonghigaseyo，同時提供分詞和連寫的韓文候選">

- **聊天**　`zz` → ㅋㅋ、`gg` → ㅎㅎ、`bb` → ㅠㅠ、`nn` → ㅜㅜ。多按幾次可延長，例如 `zzz` → ㅋㅋㅋ。
- **日期**　`eoje`、`oneul`、`naeil` 可選昨天、今天和明天的日期。兩套式鍵盤亦可用 `djwp`、`dhsmf`、`sodlf`，格式如 2026년 12월 15일。

## 德文輸入

`strasse` → Straße。變音字母 ä、ö、ü 可用 a、o、u 或 ae、oe、ue 輸入，例如 `schon` 和 `schoen` 都可找到 schön。

`schoenentag` → Schönen Tag!　`vielendank` → Vielen Dank!

<img src="docs/images/german.png" width="334" alt="輸入 schoenentag，選取 Schönen Tag!">

`gestern`、`heute`、`morgen` 可選昨天、今天和明天的日期，例如 15. Dezember 2026。

## 法文輸入

可省略重音、撇號及空格。`francais` → français，`silvousplait` → s’il vous plaît。

`mercibeaucoup` → Merci beaucoup !　`abientot` → À bientôt !

<img src="docs/images/french.png" width="334" alt="輸入 mercibeaucoup，保留法文感嘆號前的空格">

`hier`、`aujourdhui`、`demain` 可選昨天、今天和明天的日期，例如 15 décembre 2026。每月首日寫作 1er。

## 西班牙文輸入

`manana` → mañana。整句輸入會保留重音及前後標點。

`comoestas` → ¿Cómo estás?　`muchasgracias` → ¡Muchas gracias!

<img src="docs/images/spanish.png" width="334" alt="輸入 comoestas，自動補回 ¿Cómo estás? 的重音和問號">

`ayer`、`hoy`、`manana` 可選昨天、今天和明天的日期，例如 15 de diciembre de 2026。

## 意大利文輸入

`citta` → città，`caffe` → caffè。整句輸入可省略撇號和空格。

`dovelastazione` → Dov’è la stazione?　`cheorae` → Che ora è?　`graziemille` → Grazie mille!

<img src="docs/images/italian.png" width="334" alt="輸入 dovelastazione，選取 Dov’è la stazione?">

`ieri`、`oggi`、`domani` 可選昨天、今天和明天的日期，例如 15 dicembre 2026。

## 品牌、人名和地名

用小寫字母輸入，可省略空格和標點。三類候選可獨立開關。

- `googlemaps`、`nodejs`、`digitalocean` → Google Maps、Node.js、DigitalOcean
- `supabase`、`neondb`、`planetscale` → Supabase、Neon、PlanetScale
- `yohjiyamamoto`、`tromso`、`nrt` → Yohji Yamamoto、Tromsø、Narita International Airport

## 查翻譯

先把候選移到要翻譯的完整字詞，按 **Ctrl + T** 查看譯詞。選取譯詞即可輸入，按 Esc 或再按 Ctrl + T 返回。

例如輸入 `heifan`，在「氣氛」上按 Ctrl + T，可選日文「雰囲気」。如果開啟了自動翻譯候選，輸入 `cliche` 時，原文和「老套」、決まり文句、클리셰 等譯詞可以出現在同一個選單。

<img src="docs/images/cliche.png" width="334" alt="八種語言全開時，cliche 的原文和各語言譯詞">

Mac 在「設定 → 語言 → 翻譯候選」可選「跟隨輸入語言」或「只在按鍵時顯示」。翻譯來自本機詞庫，涵蓋已收錄的單字、詞語和短句，無需連網或下載 AI 模型。

## Emoji

在「其他候選」勾選 Emoji。輸入 `heart` 可選 ❤️，輸入 `emoji` 可打開表情選單。用數字鍵選取，按 `]` 翻頁。常用的表情會逐漸排前。

<img src="docs/images/emoji.png" width="334" alt="輸入 emoji 後顯示的表情選單">

## 個人字典

**Mac**　在「設定 → 個人字典 → 自訂字詞」輸入簡碼和字詞，選擇排名後按「新增」。例如將 `hi` 的「我」設為「中文優先置頂」。也可在完整候選上按右鍵，調整排名或查看其他輸入碼。

同一個輸入碼只能置頂一個字詞。在個人字典可搜尋、修改、移除或匯出自訂字詞。

<img src="docs/images/dictionary.png" width="640" alt="個人字典的自訂字詞頁，可新增簡碼、搜尋、調整排名或匯出">

## 快捷短語

在混合輸入模式打 `;date` 或 `;time`，看到候選後按 **Space**，即可插入當天日期或目前時間。各版本都內置這兩個快捷碼。

**Mac**　可在「設定 → 個人字典 → 快捷短語」開啟「使用快捷短語」，並建立自己的簡碼。

<img src="docs/images/snippets.png" width="640" alt="快捷短語設定，已儲存一個含日期和時間的多行短語 sig">

**自訂 `;sig`**

1. 在快捷碼欄填入 `sig`，欄位左側已有分號。
2. 在短語內容輸入「謝謝！」，另起一行填入 `{date} · {time}`，按「新增」。
3. 回到輸入框，輸入 `;sig`，按 Space 或 Return 展開。日期和時間會按當刻填入。

<img src="docs/images/snippet-result.png" width="334" alt="輸入 ;sig 時，候選窗預覽已填入日期和時間的短語">

## 設定

**Linux**　在 [Fcitx 5 設定](linux/README.md#設定)選取 HoHo Type 旁的齒輪，可更改字形、標點、語言、候選數量、同音搜尋、碼提示、Shift 動作和選字學習。

**Windows**　用 [PowerShell 指令](#windows)開啟設定視窗。可以選擇輸入方式、主要輸入法、語言、其他候選、英文和日文的連續輸入排序、字形、標點和左右 Shift 的操作。

**Mac**　從選單列開啟 HoHo Type，選「設定…」。在「語言」選擇輸入方式及候選來源，在「外觀」調整候選窗方向、顏色及標籤。

| 語言 | 外觀 |
| --- | --- |
| <img src="docs/images/settings.png" width="380" alt="語言、同音搜尋、碼提示和翻譯設定"> | <img src="docs/images/appearance.png" width="380" alt="介面語言、候選窗樣式和模式標示"> |

- **語言**　英文和日文的連續輸入優先排序可分別開關，兩者預設開啟。「精簡首頁候選」會將較少用的外語變體移至後頁。
- **打字**　可調整句首大寫、英文空格、錯碼建議、翻頁鍵，以及左右 Shift 的單按、雙按和輪換模式。
- **關於**　查看版本、詞庫來源及授權。

## 設計由來

我來自香港，習慣用速成。最初設計 HoHo Type，是想把一個詞的速成碼一次打完，省去逐字翻頁選字的步驟。寫中文時我也常用到英文和日文，所以把幾種語言的候選放在同一個選單裏。

## 開源專案與資料來源

中文輸入使用 [Cangjie5](https://github.com/Jackchows/Cangjie5)、[rime-cantonese](https://github.com/rime/rime-cantonese)、[jieba](https://github.com/fxsjy/jieba) 和 [OpenCC](https://github.com/BYVoid/OpenCC) 等資料。日文使用 [Mozc](https://github.com/google/mozc) 詞庫。其餘詞庫、程式庫、字型及授權見[完整清單](THIRD_PARTY.md)。

## 原始碼與建置

- [共用輸入引擎](crates/hoho-core) 處理按鍵、拼句和候選排序。[C 介面](include/hoho.h) 供 Mac 和 Linux 版呼叫引擎。
- [macOS](mac/README.md) 使用 Swift 和 InputMethodKit。[Windows](windows/README.md) 使用 Rust 和 Text Services Framework。[Linux](linux/README.md) 使用 C++17 和 Fcitx 5。
- [詞庫建置](data/README.md) 說明如何下載、核對及編譯資料。[輸入規則](docs/TYPING.md) 和[程式架構](docs/ARCHITECTURE.md) 說明輸入碼如何變成候選。

從原始碼試用引擎，需要 Rust 1.91 或以上及 Python 3.11 或以上。下載或複製這個專案後，在根目錄執行以下指令。Windows 如使用 Python Launcher，可把 `python3` 換成 `py -3`。

```sh
python3 -I data/scripts/fetch.py
python3 -I data/scripts/build.py
python3 -I data/scripts/check.py
python3 -I data/scripts/verify_attribution.py
cargo run --locked --release -p hoho-dictc
cargo run --locked --release -p hoho-cli -- lookup heifan --limit 5
```

最後一行會查詢粵拼 `heifan` 的候選，包括「氣氛」。要執行測試，可用 `cargo test --workspace --locked`。

## 授權

HoHo Type 的自有程式碼採用 [MIT 授權](LICENSE)。可以使用、研究、修改、商用及再發佈，包括發佈自己的版本。複製或散佈程式的全部或實質部分時，請保留版權及授權聲明。

第三方詞庫、資料、程式庫和字型各自沿用原有授權。詳見[第三方清單](THIRD_PARTY.md)和[詞庫來源核對](data/PROVENANCE.md)。

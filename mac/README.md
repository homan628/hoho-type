# HoHo Type：Mac 輸入法的外殼

一個 InputMethodKit 的 app。它收按鍵，交給引擎（`include/hoho.h`），照引擎的回答上屏、顯示輸入碼和候選窗。打字的規則全部在引擎，這裏不寫打字邏輯。

## 結構

| 位置 | 內容 |
| --- | --- |
| `Package.swift` | SwiftPM 的設定；用環境變數 `HOHO_ENGINE` 揀引擎 |
| `Sources/CHoho` | 把 `include/hoho.h` 交給 Swift 的 module map |
| `Sources/HohoStub` | 引擎的替身（C），實作同一份標頭，測試用 |
| `Sources/HohoTypeKit` | 外殼的全部程式 |
| `Sources/HohoType` | 輸入法的 `main` |
| `Sources/HohoTool` | 開發工具：產生圖示、畫候選窗預覽 |
| `Resources` | `Info.plist`、三種語言的文字、Barlow 字型（`Fonts`，SIL OFL 1.1，授權在 `Fonts/Barlow-OFL.txt`） |
| `Tests` | 測試 |
| `scripts` | build、安裝、移除、測試 |
| `build` | 編譯產物，不入 git |

`HohoTypeKit` 裏面：

- `InputController.swift`：系統為每個 app 的輸入建立一個，只做轉接。
- `ClientSession.swift`：一個 client 一個；把按鍵交給引擎，照回答的次序做事（`delete_before`、`commit`、`preedit`、候選窗、模式圖示）。
- `KeyTranslator.swift`：`NSEvent` 譯成 `HohoKeyEvent`。
- `EngineReply.swift`、`Engine.swift`：解讀 JSON 回答、包裝 C 介面。
- `TextClient.swift`：讀游標前的字、上屏、顯示輸入碼。帶指標或回傳物件的 client 呼叫經 `HohoObjCSupport/HohoClientCalls.m`。
- `DeleteBefore.swift`：收回已上屏的字。
- `CandidateLayout.swift`、`CandidateView.swift`、`CandidatePanel.swift`：候選窗的版面（直排、橫排）、畫法、視窗及右鍵選單。選單可調整候選排名及反查其他輸入碼。
- `DictionarySettingsView.swift` 管理個人字典的搜尋、編輯及 JSON 匯出。
- `TypingState.swift`、`StatusPanel.swift`：游標旁的狀態標示：內容、位置、兩種樣子和視窗。
- `Appearance.swift`、`ThemeColors.swift`、`Fonts.swift`：外觀設定和它的儲存、由一隻顏色計出各種顏色、字型和介面文字。
- `SettingsWindow.swift`、`SettingsView.swift`、`DesignSystem.swift`、`PreviewCanvas.swift`、`TypingSettings.swift`：設定視窗、控制項、即時預覽和引擎設定。
- `AppContext.swift`：整個程序共用的引擎和候選窗，以及 `main`。
- `InputSources.swift`：向系統註冊和查看輸入來源。
- `SelfTest.swift`：不用選用輸入法的自我檢查和按鍵計時。

若目前帳戶或系統的 `HohoType.app` 屬於另一個輸入來源，安裝前會停止，保留原有程式和資料。獨立發行版不搬移開發版的舊資料。

## Build

在 Apple 晶片的 Mac 上使用 macOS 13 或以上、Swift 6 工具鏈、Rust 1.91 或以上及 Python 3.11 或以上。首次建置需要連線下載詞庫和套件。在 repo 根目錄執行以下指令。

```sh
python3 -I data/scripts/fetch.py
python3 -I data/scripts/build.py
cargo run --locked --release -p hoho-dictc
mac/scripts/build.sh --no-source-root
mac/build/HohoType.app/Contents/MacOS/HohoType --selftest
```

自測顯示 `self-test passed` 後，執行 `mac/scripts/install.sh --enable`。如已裝有 HoHo Type，安裝腳本會結束舊程序並取代應用程式。詳見[安裝和移除](#安裝和移除)。

`build.sh` 會編譯 Rust 引擎，把 `data/dict` 複製到 `mac/build/HohoType.app`，預設使用 ad hoc 簽章。省略 `--no-source-root` 時，開發版本的選單會提供「重新部署」。

## 真庫和替身

```
mac/scripts/build.sh                 # 真庫 target/release/libhoho.a（預設）
mac/scripts/build.sh --engine stub   # 替身
```

`HOHO_ENGINE=stub` 和 `--engine stub` 作用相同；真庫在別的位置時設 `HOHO_ENGINE_LIB`。兩種引擎各用自己的編譯資料夾（`build/spm-real`、`build/spm-stub`），切換不用改 Swift 程式。連結真庫時加 `-liconv -lSystem -lc -lm`（寫在 `Package.swift`）。

替身只給測試用，行為寫在 `Sources/HohoStub/hoho_stub.c` 開頭：字母加入輸入碼，出 12 個固定的假候選，不是真正的打法。用替身 build 的輸入法，輸入法選單多一行「引擎：替身」，啟動時 log 寫明是替身。

## 安裝和移除

```
mac/scripts/install.sh     # 複製到 ~/Library/Input Methods/HohoType.app，簽名並向系統註冊
mac/scripts/uninstall.sh   # 結束程序並移除
```

兩個腳本均可重複執行。安裝前會核對現有輸入法的 Bundle ID，並驗證新版本的簽章及自我測試結果。移除時也會檢查 Bundle ID。遇到同名但識別碼不同的 App 便會停止。安裝和移除都會保留用家資料。

鑰匙圈有 Developer ID Application 時，`install.sh` 會透過 `mac/scripts/sign.sh` 簽署，啟用 Hardened Runtime 和 App Sandbox，沒有網絡權限。沙盒資料存放在 `~/Library/Containers/<Bundle ID>/Data/Library/Application Support/hoho type/`。只有沿用舊版識別碼的開發版本會在首次啟動時遷移 `~/Library/Application Support/hoho type/`。獨立發行版不會匯入該資料夾。請勿以正式 Bundle ID 啟動 ad hoc 簽署的沙盒版本。

安裝後要自己在系統加入：系統設定 → 鍵盤 → 文字輸入的「編輯…」→ 左下「+」→ 在「繁體中文」加入「HoHo Type」。之後在選單列的輸入法選單選用。出問題時在同一個選單切回原來的輸入法。

輸入法選單（選單列右上）最後幾行：「版本」（build 時間和 commit，`build.sh` 寫入 Info.plist 的 `HohoBuildTime`、`HohoBuildCommit`）；「重新部署…」只在這部機 build 的版本有（`HohoSourceRoot` 記着主 checkout），開 Terminal 執行 `mac/scripts/redeploy.sh`：主 checkout fast-forward 到 origin/main、build、安裝；「重新啟動 HoHo Type」結束程序，系統會再啟動它。`release.sh` 用 `build.sh --no-source-root`，發佈的版本沒有「重新部署」。

`mac/scripts/install.sh --enable` 會代為要求系統加入。macOS 26 的做法是把系統設定開到最前面，由用家在那裏加入，所以預設不做。

移除後，系統的輸入來源清單會留着 HoHo Type 的記錄，到登出為止；它已經不能選用。

## 首次設定

第一次在文字欄選用 HoHo Type 時，先選中文輸入法、主要輸入法和混打語言，再選字形、標點及左右 Shift。按「開始打字」才會儲存。略過或關閉會保留原設定，日後可在「設定 → 語言 → 打字方式設定」再次開啟。

輸入法在開啟引擎前辨認舊有設定、個人字典及學習檔案，避免啟動時自動寫入的時區影響判斷。註冊、檢查狀態和自測不會觸發首次設定。

## 發佈

```
mac/scripts/release.sh     # 測試、build、簽名、做 pkg、公證，產生 mac/build/release/hoho-type.pkg 和 SHA-256
```

要鑰匙圈有 Developer ID Application 和 Developer ID Installer，和存成 `hoho-notary` 的 notarytool 憑證（`xcrun notarytool store-credentials hoho-notary --team-id YOUR_TEAM_ID`）。缺哪樣就停在那一步並說明。pkg 可以裝給所有用家（`/Library/Input Methods`，要管理員密碼）或只給自己；macOS 26 在其他 app 用着安全輸入時，可能把裝在自己資料夾的輸入法變灰，所以預設是所有用家。安裝前會檢查系統和登入用家的安裝位置。安裝後的 `postinstall` 只會結束該用家的舊程序，並在安裝給所有用家時將該用家目錄中相同 Bundle ID 的舊版移至垃圾桶，再執行 `HohoType --install`：註冊，第一次安裝時請系統加入輸入法。只有 Apple 晶片的 Mac 用得到。

「關於」頁的資料來源由 `mac/scripts/notices.py` 在 build 時產生：`data/sources.toml` 裏放進 app 的資料、引擎連結的 Rust 程式庫和字型，連各自的授權全文。

查看系統怎樣看待 HoHo Type：

```
~/Library/Input\ Methods/HohoType.app/Contents/MacOS/HohoType --status
```

## 測試和預覽

```
mac/scripts/test.sh
```

跑齊測試（永遠用替身），再用 `hoho-tool preview` 把輸入法同一套 view 畫成 2x 的 PNG，放在 `mac/build/preview/`：

- `light.png`、`dark.png`：預設外觀的候選窗、兩種狀態標示，和一個游標旁同時有候選窗和標示的例子（位置用輸入法同一套計法）。
- `candidates-<顏色>-<A|B|C>-<light|dark>.png`：設計板的 A（直排淡色底）、B（直排實心）、C（橫排淡色底），顏色是 `blue`（藍色）、`green`、`pink`。
- `badges-*.png`（各種標示）、`colors-*.png`（每種顏色的淡色底和實心）。
- `settings-<appearance|languages|typing|learning|dictionary|about>-<light|dark>.png`，和淺色的 `-ja`、`-en`：設定視窗，離屏畫出。

預覽裏候選窗的陰影是設計板的陰影；真正的視窗用系統的視窗陰影。

測試不經系統的輸入法環境：按鍵的翻譯、JSON 回答的解讀、候選窗和狀態標示的版面和位置、游標前文字的讀法、收回上屏的做法、選單、對選單列圖示的請求，以及由按鍵到文字欄的整條路（用記憶體裏的文字欄代替 app）。對 app 的呼叫另用假的 `IMKTextInput` 試：回傳 nil、range 是 NSNotFound、矩形無限或零、物件類別不對、每個呼叫都丟例外。

### README 示範圖

在專案根目錄執行 `mac/scripts/build.sh --no-source-root`，再執行 `mac/scripts/demo.sh`。腳本用獨立的空白設定，逐鍵輸入、驗證選字和學習結果，將原生候選窗和文字欄擷取到 `docs/images/`。過程不會切換系統輸入法。

執行 `mac/scripts/welcome-demo.sh` 以獨立的暫存建置及記憶體設定重建首次設定、語言、外觀、打字、個人字典及快捷短語的示範圖。拼句圖採用手動查譯詞，翻譯圖則啟用八種語言和「跟隨輸入語言」。日期及快捷短語圖使用固定的示範時間。

## 不選用輸入法的檢查

```
~/Library/Input\ Methods/HohoType.app/Contents/MacOS/HohoType --selftest
~/Library/Input\ Methods/HohoType.app/Contents/MacOS/HohoType --benchmark
```

兩個都用 bundle 裏的引擎和字典、記憶體裏的文字欄和一個臨時的用家資料夾，不啟動輸入法的服務，不學習，也不碰真正的用家資料夾。打的都是固定的測試輸入。

- `--selftest` 把外殼的整條路走一遍，逐步印出文字欄、選單、模式和狀態標示：打 `nei`、空格上屏、⌫ 交給 app 刪字（打開「剛上屏後按 ⌫ 收回再選」時收回）、Esc、滑鼠揀候選、預設單按 Shift 不轉、打開設定後單按左 Shift 轉英文再轉回、按住 Shift 按 F5 不算單按、按着 Shift 打 `?` 和 `T` 不轉、app 遲了交來的 `?` 和 `T` 也不轉、英文字之後自動加的空格（`hello`、空格、Shift 加 `?`，再按空格不會多一格；`hello`、空格之後打 `ngo`，空格搬到輸入碼的開頭，上屏中文時不要空格）、Control+. 循環三種狀態、`nihongo` 在中文打出日文、失焦、在 HoHo Type 自己的選單轉英文再轉回、Tab 交給 app。真引擎另會測試 `hi` 置頂「我」、反查、移除自訂、新增五種語言及三類專名的候選，不同語言的逗號、左右單按 Shift、英數組合、配對標點、快捷短語、翻譯、重選及按碼重設學習。全部通過時結束碼是 0。用替身時，遲了交來的鍵和英文字的空格兩步跳過（替身沒有這些規則）。
- `--benchmark` 量每下按鍵由收到事件到做完回答的時間（譯鍵、讀游標前的字、引擎、解讀 JSON、改文字欄、排候選窗的版面），印出 p50、p90、p99 和最大值，另有開啟引擎的時間和這個程序的記憶體。不包括對真 app 的呼叫和畫視窗。

輸入法啟動時在 log 寫開啟引擎用了多久，以及由程序啟動到引擎開好用了多久（見「記錄」）。

## 輸入模式

`Info.plist` 有兩個輸入模式：

- HoHo Type（`….HohoType.Mixed`，`HOHO_MODE_MIXED`）在輸入法選單出現；別的值當作中文。
- 英文（`….HohoType.English`）不在系統的輸入法選單出現（HoHo Type 自己的選單有「英文」一行）。系統只會顯示輸入模式的圖示，所以引擎回報 `"mode":"english"` 時，外殼請系統選用這個模式，選單列就顯示「英」。系統說選了它而不是外殼請求的回音時，外殼不當作用家的選擇，只把圖示改回來。

打法（中、英）屬於整個引擎，不屬於個別文字欄：在一個欄單按 Shift，所有欄都跟着。所以外殼對系統輸入法選單的認識（系統現在選了哪一項、請求過未有回音的項目、上次告訴引擎的項目）也是整個程序一份（`InputMenuState`，跟着 `Engine`）。

- 新開打字狀態時，`hoho_session_new` 傳上次告訴引擎的項目，所以新欄不會改變打法；系統顯示的項目可能只是外殼為圖示選的（英文），不拿來用。引擎的第一個 session 一律由中文開始。
- 取得焦點、系統說選了哪一項時，外殼先用 NULL 事件取引擎現狀（其他欄可能轉了打法；這個欄若還有輸入碼，會以 `commit` 回來，照樣上屏），再和系統的項目比較。

圖示由 `hoho-tool icons` 在 build 時產生（「HK」「英」的單色樣板 PDF）。

引擎回報的模式和系統選用的模式不同時，外殼請系統選用引擎回報的那一個，每次改變只請求一次。系統每次選好都會回頭告訴外殼現在是哪一項；外殼記着自己請求過、未有回音的項目（最多等 2 秒），回音一律不當作用家的選擇，即使它遲到、引擎已經轉回去（例如快速按兩下右 Shift）。這時外殼再請求一次正確的項目，那一次的回音就停，不會來回拉扯。不在記錄裏的才是用家在輸入法選單揀的：外殼呼叫 `hoho_session_set_mode`，即使引擎已經是那種打法（例如用家在另一個欄轉了日文，離開 HoHo Type，回來在這個欄揀混打）。失焦時不請求，以免在用家轉去其他輸入法時把他拉回來。

## 狀態標示

macOS 14 起，系統會在游標旁提示中英文切換。HoHo Type 仍會同步選單列圖示，收起上一個標示，並避免在文字欄重新取得焦點時重複顯示「英」。macOS 13 繼續使用 HoHo Type 的中英文標示。

- 在中文模式切換速成、倉頡、粵拼、拼音或標點寬度時，HoHo Type 會短暫顯示目前的輸入法和標點設定，例如「速 半」或「中 自」。切換文字欄後仍保留單一讀法的提示。失焦時收起標示。
- 樣子：設定揀（見「外觀」）。深色小標籤（預設）沒有陰影；白卡和候選窗同一張卡，模式字在淡色方塊裏。約 1.2 秒後淡出；不搶焦點，滑鼠點擊穿過它，全螢幕和所有 Space 都見到。揀了「不顯示」就不出。
- 對齊：候選窗和標示都以輸入碼裏焦點段落（沒有就是開頭）的第一個非空格字元為準。引擎在英文字上屏後會回一個只有空格的輸入碼（" "，之後是 " hel"），不會因開頭的空格偏移；只有空格時對準空格之後。
- 位置：在游標那一行上面，左邊和游標對齊；候選窗在上面（游標近螢幕底）時改放下面；兩邊都會遮住候選窗時放在候選窗旁邊。候選窗出現或移動時重新擺位。app 不給游標位置時放在滑鼠所在螢幕的左下角附近。

## HoHo Type 的選單

選單列輸入法選單裏 HoHo Type 自己的幾行：

- 「中文」「英文」：現在的打勾，揀了就用 `hoho_session_set_mode`（`HOHO_MODE_MIXED`、`HOHO_MODE_ENGLISH`）轉，選單列圖示和狀態標示跟着轉。只用一種讀法時揀「中文」回到全部讀法。
- 「全形標點」：打勾表示現在打全形。揀了就用 `hoho_engine_set_settings` 改設定 `punctuation`，之後顯示狀態標示。英文永遠半形，這一行變灰。
- 用替身時多一行「引擎：替身」；引擎開不到時只有原因。
- 最後一行「設定…」打開設定視窗（引擎開不到時也有）。

文字有英文、繁體中文和日文（`Resources/*.lproj/Localizable.strings`）。

## 外觀

「候選來源」使用 `appearance.sourceLabels`。預設 `full` 顯示每列來源，`compact` 隱藏連續重複的標籤並保留原寬度，`off` 移除標籤及圖釘。三種模式均保留右鍵選單的來源資料。預覽圖為 `sources-{full,compact,off}-{light,dark}.png`。

候選窗採用白卡（深色 #1B1E23）、圓角 12、內邊 6，行高 32、圓角 6；數字 Barlow，中文 PingFang HK，有假名的字 Hiragino Sans 先，拉丁字母 Barlow（字型串接）；讀法的小字在右邊對齊。頁數和「あ」在底部一條線下面。Barlow 由 bundle 的 `Resources/Fonts` 在啟動時註冊；沒有就用系統字型。

外觀設定屬於外殼，存在輸入法自己的 user defaults（鍵名 `appearance.*`），不寫入引擎的 settings.json。改了即時套用到候選窗和標示。測試和 `hoho-tool` 用記憶體裏的存放處。

- 顏色模式：跟隨系統（預設）、淺色、深色。
- 排法：直排（預設）、橫排（一行，讀法跟在字後，頁數在線後）。
- 選中的樣式：淡色底（預設）、實心。和排法任意配搭。
- 顏色：藍色（預設，用設計系統的原值）、青、綠、紫、粉、橙、紅、墨、系統強調色（跟着系統改）、自訂。藍色以外的顏色由一隻顏色計出：淡色底（淺色約 10%、深色約 20% 疊在卡上）、底上的字（淺色向黑約 25%、深色向白約 60%）、數字和實心；字在淡色底上的對比最少 4.5:1，實心上的字揀白或墨之中對比高的。
- 模式標示：深色小標籤（預設）、白卡、不顯示。

## 同音搜尋及碼提示

「設定 → 語言」的 `homophones` 和 `code_hint` 儲存於引擎設定。預設為粵語和速成碼。按 `Shift + Space` 展開高亮單字的同音字，按 Esc 返回。碼提示與來源標籤分開顯示。兩者均使用 `input-assist.dict`，舊字典缺少此檔時保留原有按鍵行為。

## 設定視窗

輸入法選單的「設定…」或 `HohoType --settings` 打開。一個程序只有一個視窗；打開時把輸入法帶到前面，關了把鍵盤交回之前的 app。`--settings` 先問正在運行的輸入法（distributed notification），它打開自己的視窗並回覆；沒有在運行的就自己開引擎、開視窗，關了就結束。運行中但不回覆（舊版）時說明原因，結束碼 1。

- 「外觀」提供即時預覽，可調整候選窗和模式標示。
- 「語言」設定中文輸入法、輸入語言、按上文排序、其他候選和翻譯。預設翻譯跟隨輸入語言，也可選用 ⌃T 按需查詢。
- 「打字」設定字形、標點、左右 Shift、空格、選單及日文數字。可選香港繁體、台灣繁體或簡體。自動標點可指定無法判斷語言時使用的逗號。可選的配對功能以輸入中的文字顯示右符號，游標在右符號之前。
- 「學習」提供置頂和鎖定門檻（`pin_after`、`lock_after`）、不學習的應用程式清單，以及匯出、合併和清除記錄的操作。匯出的 TSV 包含明文輸入碼、字詞及組詞記錄。未知字串首次按 Return 確認後便會記錄，到第三次才會用作候選。
- 「關於」列出版本、資料來源、用途、程式庫及字型。點選名稱開啟來源連結，展開「授權」查看署名及條款。

## 按鍵

- 收 `keyDown` 和 `flagsChanged`。
- 空格、Return、⌫、Esc、Tab、方向鍵、Page Up、Page Down、Delete、Home、End 按鍵碼辨認；其他鍵取它打出的字（已套用 Shift 和 Caps Lock）。
- 按住 Control、Option 或 Command 時，`character` 是該鍵本身的字（只套用 Shift），其餘看 `flags`。
- 帶 Command 的按鍵照樣交給引擎，但一律不攔。修飾鍵的按下和放開也一律不攔。
- 帶 Control 的按鍵交給引擎，照回答的 `handled` 決定攔不攔（⌃. 輪換自動、半形、全形，⌃T 查翻譯，⌃⌫ 收回剛選的字）。
- 左右 Shift 均可用 `english` 單按切換中英文。按住不超過 300 ms 且沒有使用其他鍵才算單按。
- 「雙按切換中英文」使用 `double_english`。單次按住最多 300 ms，放開後 500 ms 內再按同側才切換。有時間戳時採用事件時間。15 ms 內重送的同一個 Shift 動作只計一次。組合鍵、長按和左右重疊仍會取消辨識。
- 缺少鍵碼時先用左右旗標判斷，放開時才收到的鍵碼也可辨認左右。兩者都缺少時傳 `HOHO_KEY_UNSPECIFIED_SHIFT`。兩邊都設定為單按切換中英文時，無側別單按同樣有效。只有左右都設定為雙按中英文時，兩次無側別的 Shift 才能配對，不能與已知左鍵或右鍵配對。顯示候選且同音搜尋開啟時，單按或雙按後保留 300 ms 接收遲到的 Shift + Space。空白欄仍為 150 ms。
- 功能鍵、JIS 鍵盤的英数和かな等沒有名字的鍵傳 `HOHO_KEY_OTHER`，讓引擎知道按住 Shift 期間有其他鍵。
- `before_caret` 取游標前最多 64 個字，不包括正在打的輸入碼；游標在文字開頭傳空字串；app 不提供時傳 NULL。app 剛收了外殼上屏的字卻說游標在 0，就當它不提供，到下次取得焦點為止。
- 回答有 `wake_ms` 時（單按 Shift 放手，設定叫它轉），過那麼多毫秒、中間這個欄沒有其他事，就呼叫 `hoho_session_wake`（帶游標前的文字），照回答做：通常是轉模式、顯示狀態標示。任何按鍵、點選、失焦、取得焦點和轉模式都取消它。
- 回答有 `commit` 而 `handled` 是 false 時，先上屏，再把按鍵交給 app。`delete_before` 和 `handled` false 一起來時（英文字後面自動加的空格之後按 Return），先用 replacement range 刪，再把按鍵交給 app；要送退格鍵才刪得到就不刪，因為 app 會先收到按鍵。`handled` 是 false 而輸入碼由有變無時（例如只有空格的輸入碼之後按 Return 或方向鍵），先清掉 marked text，再把按鍵交給 app。
- `highlighted` 是 -1（沒有高亮：沒有選單，或日文按空格之前）時候選窗不畫高亮。

## 收回已上屏的字（`delete_before`）

Ctrl + Shift + F 或輸入法選單的「繁簡轉換」只處理已輸入的文字。選取範圍優先，否則由行首至游標。`ChineseConversion` 在寫入前重查選取範圍和原文，不讀剪貼簿、不模擬退格。原文只在目前工作階段暫存，下一次普通按鍵、失焦或 30 秒後清除。`english_context_order` 和 `japanese_context_order` 分別控制連續輸入排序，舊 `context_order` 會同時套用至兩者。

日本郵遞區號候選會額外核對原來的數字、絕對游標位置和選取長度。只可用精確範圍取代原文，無法核對時取消選址，不會送出退格鍵。下列步驟適用於一般收回及英文空格。

引擎只會刪自己上屏的字：上一個鍵上屏的（打開了「剛上屏後按 ⌫ 收回再選」時按 ⌫），或者英文字後面自動加的空格（接着打標點或按 Return；接着打字母時，同一個回答有以空格開頭的 `preedit`）。`before_caret` 是 NULL 的那一下不會要求刪（⌫ 交回 app 自己刪一個字）。所以要處理的是 app 報了游標的情況：

1. app 說得出游標位置和游標前的字：用 replacement range 取代那幾個字。同一個回答有 `commit` 就一次過換成新字；沒有 `commit` 而有 `preedit`，就一次過換成輸入碼。游標位置在動手時、清掉 marked text 之後才讀，不用按鍵之前讀到的：Chrome、Electron 的 app 在呼叫返回之後才真正清走 marked text，顯示着 marked text 時讀到或用上的 range 可能不對。引擎只在沒有 marked text 時要求刪字（英文字後面的空格在開始輸入碼的同一個回答刪去），唯一例外是設定「先顯示」又打開「剛上屏後按 ⌫ 收回再選」、只有空格的輸入碼時按 ⌫：這時 app 未清好的話，讀到的文字對不上第 2 步，改走第 3 步。
2. 動手之前核對：外殼記得自己剛上屏的字（只在記憶體），app 說的游標前文字要以它結尾。對不上代表 app 的游標未更新或文字被改過，不用這個方法。
3. 第 2 步對不上：送退格鍵，等 app 收完才做回答餘下的部份；0.3 秒收不齊就照做，不會卡住。送鍵要「輔助使用」權限（系統設定 → 私隱與保安 → 輔助使用，加入 HohoType）。
4. 對不上又沒有權限：不刪，照做餘下的部份；已上屏的字會留着。

個別 app 雖然報告游標位置但不理會 replacement range 的，把它的 bundle id 加到 `DeleteBefore.appsNeedingBackspace`，改走第 3 步。

## 穩定

- 引擎開不到（例如字典資料夾不在）：所有按鍵不攔，照常打英文；輸入法選單顯示原因。之後每次取得焦點再試開一次，相隔最少 10 秒。
- 引擎的回答讀不到：當作沒有處理，按鍵交給 app。
- client 的呼叫全部攔截 Objective-C 例外。會寫入指標的呼叫（`stringFromRange:actualRange:`、`attributesForCharacterIndex:lineHeightRectangle:`、`firstRectForCharacterRange:actualRange:`）一定傳真的指標：InputMethodKit 不檢查就寫入，傳 nil 會當機，而這種當機攔不到。回傳的物件先核對類別；不可能的 range 當作 NSNotFound；無限、過大或在螢幕原點的矩形當作 app 沒有說。
- 沒有按鍵 15 秒後、失焦時和程序收到結束訊號時呼叫 `hoho_engine_flush`。
- 引擎不讀時鐘和時區：外殼每個鍵傳時間，並在開啟引擎後、系統時區改變時和取得焦點時核對時區，和引擎記着的不同才用 `utc_offset_minutes` 告訴它。

## 記錄

只經 `Log.swift` 寫入系統 log，內容限於事件種類、錯誤和啟動用的時間。按鍵、輸入碼、候選、上屏的文字和游標前的文字一律不記。`--selftest` 和 `--benchmark` 把固定的測試輸入印到終端機，不寫入 log。

```
bundle=$(plutil -extract CFBundleIdentifier raw "$HOME/Library/Input Methods/HohoType.app/Contents/Info.plist")
log show --last 5m --info --predicate "subsystem == '$bundle'"
```

## 系統和 app 的行為

- macOS 26 啟動輸入法時會在 log 寫一行 `Refusing connection name for bundle: unrecognized 'InputMethodConnectionName' value`。系統對所有第三方輸入法都這樣寫（鼠鬚管也是），然後改用 `<bundle id>.Connection`，不影響運作。
- `TISEnableInputSource` 在 macOS 26 不會直接加入輸入方式，只會打開系統設定。
- 別的程式用 `TISSelectInputSource` 切走輸入法時（macOS 26 按視窗自動轉輸入法也是），系統不呼叫 `deactivateServer`，輸入碼和候選窗會留着。`InputSourceWatcher` 收到切換的通知、而選了的不是 HoHo Type 時，照失焦處理。
- 鎖屏和密碼框會轉去 ABC，解鎖後系統不會轉回來。`InputSourceWatcher` 記住用家自己最後揀的輸入法（鎖屏期間、以及 Secure Event Input 剛開啟後第一次轉去鍵盤配置的轉換不算；Secure Event Input 一直開着時用家的切換照算），解鎖 1 秒後仍停在鍵盤配置（ABC）而之前是 HoHo Type，就再選用 HoHo Type；那一刻焦點在密碼框（Secure Event Input 開着）就不選，1 秒後再看一次，仍在密碼框就放棄。已知限制：解鎖後 1 秒內用家刻意切到 ABC 會被切回，鎖屏通知到之前系統先切到 ABC 會令記住的輸入法變成 ABC（解鎖後不會切回）；兩者都分不出是系統還是用家切的。裝在 `~/Library/Input Methods` 時通知中心這類系統介面也會轉去 ABC，這一條不處理，所以 pkg 預設裝給所有用家。
- 程序是背景程式，distributed notification 要用 `deliverImmediately` 才收得到。
- 個別 app 的表現（輸入碼底線、候選窗位置、收回上屏）未逐個試；試過有怪行為的寫在這裏。

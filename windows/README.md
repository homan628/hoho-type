# HoHo Type · Windows x64 測試版

適用於 Windows 11 x64 的桌面程式。這是未簽署的測試包，尚待 Windows 實機驗證。請先在可還原的測試環境使用，保留原有鍵盤。

啟用日文後，混合輸入模式可用七位日本郵遞區號查找地址。輸入 `1000005`，按 Space 即可選取「東京都千代田区丸の内」。繼續打數字或按 Esc 可保留號碼。已啟用快捷短語時，亦可輸入 `;1000005` 再按 Space 插入地址。

## 安裝

1. 解壓縮整個 ZIP，在解壓目錄以系統管理員身分開啟 64 位元 Windows PowerShell 5.1 或以上，執行 `.\install.ps1`。若系統阻止未簽署腳本，請停止安裝。安裝程式不會變更系統執行原則。
2. 在 Windows「設定 → 時間與語言 → 語言與地區」加入繁體中文（香港特別行政區），在該語言的鍵盤選項加入 HoHo Type。按 Win + 空格選擇。
3. 在一般權限的 PowerShell 執行下列指令，選擇輸入法、混打語言、字形、標點及 Shift。儲存後重新開啟輸入文字的程式。略過設定時，左右 Shift 均為單按切換純英文。

```powershell
& "$env:ProgramFiles\hoho type\settings.ps1"
```

設定中的「連續輸入時優先顯示」可分開選擇日文和英文。原有的共用設定會套用至兩者。

輸入完成後按 **Ctrl + Shift + F** 可在繁體和簡體之間轉換。選取的文字優先，未選取時只轉換本行至游標前的文字。需要支援讀取及替換範圍的 TSF 文字欄。

## 試打

在一般權限的 PowerShell 執行下列指令。省略 `-TypingTest` 時只檢查已安裝檔案、COM 和輸入法註冊。

```powershell
& "$env:ProgramFiles\hoho type\smoke.ps1" -TypingTest
```

- 在空白欄輸入 `ylicfj`，按一次空格應顯示「新資料」。輸入 `x.com` 應保留半形句點。
- 在記事本、瀏覽器和 Office 測試空格、數字、方向鍵、Esc、Shift + Space、左右 Shift 及中英標點。換欄位時應收起未選的候選。
- 在不同縮放比例的顯示器間移動文字欄，檢查候選窗能否跟隨游標及避開螢幕邊界。

## 限制

- 候選窗顯示組字，按鍵確認後才寫入應用程式。選字使用鍵盤，暫無滑鼠選字。
- 設定存於 `%LOCALAPPDATA%\hoho type\settings.json`。每個程式的輸入服務各自在記憶體學習，重開後清除。暫無跨程式共用排名、個人字典管理或 Mac 資料匯入。
- 目前只提供 x64 DLL。未驗證 32 位元、ARM64、商店應用程式及遊戲。要求由應用程式自行繪製候選的環境暫不啟用。

## 移除或更新

先切換至其他鍵盤並關閉正在使用 HoHo Type 的程式，在管理員 PowerShell 執行下列指令。移除保留個人設定。若 Windows 仍佔用 DLL，登出再登入後重試。安裝新版前先移除舊版。

```powershell
& "$env:ProgramFiles\hoho type\uninstall.ps1"
```

## 從原始碼建置

需要 Rust 1.91 或以上、Python 3.11 或以上、Visual Studio C++ Build Tools 和 Windows SDK。在 x64 Developer PowerShell 從 repo 根目錄執行以下指令。產物存於 `windows/build`，詞庫和套件署名見包內 `notices.json`。

```powershell
python -I data/scripts/fetch.py
python -I data/scripts/build.py
python -I data/scripts/check.py
cargo run --locked --release -p hoho-dictc
cargo test --locked -p hoho-windows
cargo test --locked -p hoho-windows native_popup -- --ignored
.\windows\tests\settings.tests.ps1
python -I windows/scripts/package.py
```

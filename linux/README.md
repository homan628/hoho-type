# HoHo Type for Fcitx 5

同一個候選窗可輸入速成、倉頡、粵拼、拼音、英文和日文。也可在 Fcitx 5 設定啟用韓文、德文、法文、西班牙文、意大利文、品牌、人名和地名。

## 安裝

Debian 12 使用 `amd64`（一般 Intel 或 AMD 電腦）或 `arm64` 版本。安裝包已包含詞庫。把相應的 `.deb` 和同名 `.sha256` 放在同一個資料夾，在該資料夾執行以下指令。

```sh
pkg="fcitx5-hoho-type_0.1.0.beta.2.1+linux1_$(dpkg --print-architecture).deb"
sha256sum -c "$pkg.sha256" && sudo apt install "./$pkg" fcitx5-config-qt
```

1. 在桌面環境選用 Fcitx 5，登出再登入。已使用 Fcitx 5 的用戶也可以從系統匣重新啟動 Fcitx 5。
2. 開啟 **Fcitx 5 設定**（`fcitx5-configtool`）。取消勾選「只顯示目前語言」，搜尋 **HoHo Type**，加入目前的輸入法群組，然後按「套用」。
3. 在文字欄切換至 HoHo Type。輸入 `hi`，按 **Space** 選「我」。如已經學習其他排序，可用數字鍵選字。

若只有個別程式無法輸入，請用 `fcitx5-diagnose` 檢查對應的 GTK 或 Qt 前端，參閱 [Fcitx 5 設定指南](https://fcitx-im.org/wiki/Setup_Fcitx_5)。本版在 Debian 12 的 X11 測試環境驗證了 GTK 3 及 Qt 5。Wayland 尚未實測。

## 打字

| 按鍵 | 用法 |
| --- | --- |
| Space、數字鍵、點選候選 | 確認候選，按 `[`、`]` 或 Page Up、Page Down 翻頁 |
| Enter | 確認仍有底線的輸入。句點已輸入且沒有底線時，Enter 交給應用程式 |
| Esc | 取消正在輸入的內容 |
| Shift + Space | 查所選漢字的同音字。例如輸入 `nw` 選中「陳」後，可查「塵」 |
| Ctrl + T | 查候選的譯詞 |
| Ctrl + . | 循環切換自動、半形及全形標點 |
| 單按左或右 Shift | 在混合輸入與純英文之間切換。按住 Shift 輸入大寫字母不會切換 |

- 自動標點會保留 `我meeting.` 和 `加入到google.com` 的半形句點，中文句尾用「。」。
- `today` 可選日期，`tmr` 可選明天、聽日及日期。`emoji` 顯示表情符號，`;date` 和 `;time` 可用 Space 展開。
- 啟用日文後，輸入 `2110006` 再按 Space 可得到「神奈川県川崎市中原区丸子通」。若輸入框沒有提供游標前的文字，改用 `;2110006`。
- Linux 版目前沒有選取文字後按 Ctrl + Shift + F 轉換繁簡的功能，也沒有個人字典管理視窗。

## 設定

在 Fcitx 5 設定選取 **HoHo Type**，按齒輪可更改主要輸入方式、候選語言、字形、自動標點、同音搜尋、字碼提示、每頁候選數、Shift 動作及選字學習。

Fcitx 的全域快捷鍵會優先處理。若左 Shift 直接切回系統鍵盤，而你希望兩邊 Shift 都由 HoHo Type 處理，請在「全域選項 → 快捷鍵 → 臨時在第一個與當前輸入法中切換」（`AltTriggerKeys`）移除左 Shift。安裝程式會保留原有的全域快捷鍵。

個人設定及選字記錄存於 `$XDG_DATA_HOME/hoho-type/`，通常是 `~/.local/share/hoho-type/`。備份時先退出 Fcitx 5。應用程式標記為密碼、敏感或停用輸入法的欄位會直接使用原有鍵盤。

## 更新與移除

安裝較新版本的 `.deb` 後重新啟動 Fcitx 5。移除時先切換至其他輸入法，從群組移除 HoHo Type，再執行 `sudo apt remove fcitx5-hoho-type`。個人資料會保留。

## 從源碼建置

需要 Fcitx 5.0.20 或以上的開發檔、C++17、CMake 3.18 或以上、Rust 1.91 或以上、Python 3.11 或以上及 nlohmann/json。以下指令由專案根目錄執行。Debian 12 內置的 Rust 版本較舊，請先確認 `rustc --version`。

```sh
sudo apt install build-essential cmake ninja-build pkg-config python3 dpkg-dev \
  libfcitx5core-dev libfcitx5config-dev libfcitx5utils-dev nlohmann-json3-dev
python3 -I data/scripts/fetch.py
python3 -I data/scripts/build.py
python3 -I data/scripts/check.py
cargo run --locked --release -p hoho-dictc
cmake -S linux -B linux/build -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
cmake --build linux/build
ctest --test-dir linux/build --output-on-failure
python3 -I data/scripts/verify_attribution.py --bundle linux/build/notices.json
linux/package-deb.sh linux/build linux/build/packages
```

最後一行只適用於 Debian 系列。其他發行版可用 `DESTDIR="$PWD/linux/build/stage" cmake --install linux/build` 建立安裝樹，按發行版規則打包。請核對 Fcitx 5 模組目錄，必要時在 CMake 指定 `CMAKE_INSTALL_LIBDIR`。建置需要[詞庫來源](../data/README.md)的授權原件，請保留 `data/raw`。

## 驗證輸入框

安裝模組後可在獨立的 D-Bus、Xvfb 和臨時使用者目錄測試。測試只在自己的設定內停用左 Shift 的全域切換。

```sh
sudo apt install dbus-x11 xvfb xauth xdotool libgtk-3-dev fcitx5-frontend-gtk3 \
  qtbase5-dev fcitx5-frontend-qt5
linux/tests/ui-smoke.sh gtk
linux/tests/ui-smoke.sh qt
```

每次測試分開核對已輸入的文字、仍在組字的內容和 Enter 觸發次數。詞庫和程式庫署名安裝在 `/usr/share/doc/fcitx5-hoho-type/notices.json`。

// swift-tools-version: 6.0
import Foundation
import PackageDescription

// 輸入法連結哪個引擎由環境變數揀：HOHO_ENGINE=real 是 crates/hoho-ffi 編出的
// libhoho.a（mac/scripts/build.sh 的預設）；沒有設定或 stub 是 mac/Sources/HohoStub
// 的替身（測試和直接跑 swift build 時用）。Swift 程式不用改，兩者實作同一份 include/hoho.h。
let environment = ProcessInfo.processInfo.environment
let useRealEngine = environment["HOHO_ENGINE"] == "real"
let realEngineLibrary = environment["HOHO_ENGINE_LIB"]
    ?? Context.packageDirectory + "/../target/release/libhoho.a"

let engineDependencies: [Target.Dependency] = useRealEngine ? [] : ["HohoStub"]
// 真庫要的系統程式庫照 cargo 列出的（docs/ARCHITECTURE.md「C 介面」）。
let engineLinkerSettings: [LinkerSetting] = useRealEngine
    ? [.unsafeFlags(["-Xlinker", realEngineLibrary, "-liconv", "-lSystem", "-lc", "-lm"])]
    : []

let package = Package(
    name: "HohoTypeMac",
    defaultLocalization: "en",
    platforms: [.macOS(.v13)],
    products: [
        .executable(name: "HohoType", targets: ["HohoType"]),
        .executable(name: "hoho-tool", targets: ["HohoTool"]),
    ],
    targets: [
        // include/hoho.h，引擎和外殼之間的合約。
        .systemLibrary(name: "CHoho", path: "Sources/CHoho"),
        // 引擎的替身：實作同一份標頭，讓外殼的每條路徑都試得到。
        .target(name: "HohoStub", path: "Sources/HohoStub"),
        // Objective-C 例外的攔截（client 的遠端呼叫偶然會拋例外）。
        .target(name: "HohoObjCSupport", path: "Sources/HohoObjCSupport"),
        // 外殼的全部邏輯和介面，不連結任何引擎。
        .target(
            name: "HohoTypeKit",
            dependencies: ["CHoho", "HohoObjCSupport"],
            path: "Sources/HohoTypeKit",
            linkerSettings: [
                .linkedFramework("InputMethodKit"),
                .linkedFramework("Carbon"),
            ]
        ),
        // 輸入法本身。
        .executableTarget(
            name: "HohoType",
            dependencies: ["HohoTypeKit"] + engineDependencies,
            path: "Sources/HohoType",
            linkerSettings: engineLinkerSettings
        ),
        // 開發用的小工具：產生圖示、畫候選窗預覽、註冊和查看輸入來源。
        .executableTarget(
            name: "HohoTool",
            dependencies: ["HohoTypeKit", "HohoStub"],
            path: "Sources/HohoTool"
        ),
        .testTarget(
            name: "HohoTypeKitTests",
            dependencies: ["HohoTypeKit", "HohoStub"],
            path: "Tests/HohoTypeKitTests"
        ),
    ],
    swiftLanguageModes: [.v5]
)

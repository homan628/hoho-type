import AppKit
import SwiftUI

private func S(_ key: String, _ fallback: String) -> String { Strings.text(key, fallback) }

/// A data source, code library or font the app uses, with its licence; the
/// build writes them to `notices.json` (mac/scripts/notices.py).
public struct Notice: Decodable, Identifiable, Equatable {
    public let kind: String
    public let sourceID: String?
    public let name: String
    public let url: String
    public let version: String
    public let license: String
    public let attribution: String
    public let text: String
    public var id: String { kind + name }

    // Keep the full upstream metadata in notices.json. The link only needs
    // the project name, with a short, localised description next to it.
    private static let titles = [
        "cangjie5": "Cangjie5", "rime-cantonese": "rime-cantonese", "unihan": "Unicode Unihan",
        "aosp-pinyinime": "Android PinyinIME", "jieba": "jieba", "hkcancor": "HKCanCor",
        "opencc": "OpenCC", "aosp-latinime": "Android LatinIME", "ecdict": "ECDICT",
        "common-voice": "Mozilla Common Voice", "wikidata": "Wikidata", "mozc": "Mozc",
        "omw-en": "Princeton WordNet", "cow": "Chinese Open Wordnet", "wnja": "Japanese WordNet",
        "cantonese-wordnet": "Cantonese Wordnet", "gatitos": "Google GATITOS",
        "kfcd": "開放粵語詞典", "cldr": "Unicode CLDR",
    ]

    var title: String { sourceID.flatMap { Self.titles[$0] } ?? name }
    var detail: String {
        guard let sourceID else { return license }
        return S("settings.notices.use." + sourceID, license)
    }
    var sourceURL: URL? {
        guard let link = URL(string: url), link.scheme == "https", link.host != nil else { return nil }
        return link
    }
    var credits: String {
        [license, attribution].filter { !$0.isEmpty }.joined(separator: "\n")
    }
}

/// What the 關於 section shows.
public struct AboutInfo: Equatable {
    public var version: String
    public var notices: [Notice]

    public init(version: String, notices: [Notice]) {
        self.version = version
        self.notices = notices
    }

    /// Reads a `notices.json`; an empty list when it is missing or unreadable.
    public static func notices(at url: URL?) -> [Notice] {
        guard let url, let data = try? Data(contentsOf: url) else { return [] }
        return (try? JSONDecoder().decode([Notice].self, from: data)) ?? []
    }

    /// This app's version and the notices in its bundle.
    public static var bundled: AboutInfo {
        let info = Bundle.main.infoDictionary ?? [:]
        let short = BuildInfo.version
        let build = info["CFBundleVersion"] as? String ?? "?"
        return AboutInfo(
            version: "\(short) (\(build))",
            notices: notices(at: Bundle.main.url(forResource: "notices", withExtension: "json")))
    }
}

struct AboutSettingsView: View {
    let info: AboutInfo

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text("HoHo Type").displayStyle(20)
                Spacer()
                Text(String(format: S("settings.about.version", "版本 %@"), info.version))
                    .bodyStyle(14, color: Role.fgSecondary)
                    .textSelection(.enabled)
            }
            .padding(.top, 16)
            section(S("settings.group.notices", "資料來源"),
                    info.notices.filter { $0.kind != "code" && $0.kind != "font" })
            section(S("settings.notices.code", "程式庫"), info.notices.filter { $0.kind == "code" })
            section(S("settings.notices.font", "字型"), info.notices.filter { $0.kind == "font" })
        }
    }

    @ViewBuilder
    private func section(_ heading: String, _ notices: [Notice]) -> some View {
        if !notices.isEmpty {
            GroupLabel(title: heading)
            ForEach(notices) { notice in
                NoticeRow(notice: notice)
                if notice.id != notices.last?.id { Hairline() }
            }
        }
    }
}

private struct NoticeRow: View {
    let notice: Notice
    @State private var open = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Group {
                    if let url = notice.sourceURL {
                        Link(destination: url) {
                            HStack(alignment: .firstTextBaseline, spacing: 4) {
                                Text(notice.title)
                                Image(systemName: "arrow.up.right").font(.system(size: 10))
                            }
                        }
                        .buttonStyle(.plain)
                        .foregroundStyle(Role.link)
                        .help(notice.url)
                    } else {
                        Text(notice.title).foregroundStyle(Role.fg)
                    }
                }
                .font(.text(14))
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: 186, alignment: .leading)
                Text(notice.detail).bodyStyle(13, color: Role.fgSecondary)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                if !notice.credits.isEmpty || !notice.text.isEmpty {
                    Button {
                        open.toggle()
                    } label: {
                        HStack(spacing: 6) {
                            Text(open ? S("settings.notices.hide", "收起") : S("settings.notices.show", "授權"))
                            Image(systemName: open ? "chevron.up" : "chevron.down")
                                .font(.system(size: 10, weight: .medium))
                        }
                    }
                    .buttonStyle(.plain)
                    .font(.text(13))
                    .foregroundStyle(Role.fgSecondary)
                    .fixedSize()
                    .accessibilityHint(notice.title)
                }
            }
            if open {
                if !notice.credits.isEmpty {
                    Text(notice.credits).bodyStyle(13, color: Role.fgSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                }
                if !notice.text.isEmpty {
                    ScrollView {
                        Text(notice.text)
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundStyle(Role.fgSecondary)
                            .textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(10)
                    }
                    .frame(height: 220)
                    .background(RoundedRectangle(cornerRadius: Radius.control).fill(Role.raised))
                }
            }
        }
        .padding(.vertical, 10)
    }
}

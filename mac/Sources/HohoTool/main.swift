import AppKit
import HohoTypeKit

// Development helper for the Mac input method.
//
//   hoho-tool guide <folder>      renders the setup and settings screenshots for the README
//   hoho-tool icons <folder>      writes the menu bar icons (PDF templates)
//   hoho-tool preview <folder>    draws the candidate window, the badge and the settings
//                                 window to PNGs (2x) with the input method's own views

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

// MARK: Icons

/// A label knocked out of a filled rounded square, as vector outlines: the
/// shape macOS draws its own input sources in. Black on clear; the system
/// tints it (TISIconIsTemplate in Info.plist). The first font that has the
/// whole label is used.
func writeIcon(label: String, fonts: [CTFont], tracking: CGFloat = 0, to url: URL) {
    let canvas = CGRect(x: 0, y: 0, width: 16, height: 16)
    let plate = CGRect(x: 0, y: 1, width: 16, height: 14)
    var mediaBox = canvas
    guard let context = CGContext(url as CFURL, mediaBox: &mediaBox, nil) else {
        fail("cannot write \(url.path)")
    }
    let characters = Array(label.utf16)
    let font = fonts.first { font in
        var glyphs = [CGGlyph](repeating: 0, count: characters.count)
        return CTFontGetGlyphsForCharacters(font, characters, &glyphs, characters.count)
    }
    guard let font else { fail("no font has \(label)") }

    let line = CTLineCreateWithAttributedString(
        NSAttributedString(string: label, attributes: [.font: font, .kern: tracking]))
    let outlines = CGMutablePath()
    for run in CTLineGetGlyphRuns(line) as? [CTRun] ?? [] {
        let count = CTRunGetGlyphCount(run)
        var glyphs = [CGGlyph](repeating: 0, count: count)
        var positions = [CGPoint](repeating: .zero, count: count)
        CTRunGetGlyphs(run, CFRange(location: 0, length: count), &glyphs)
        CTRunGetPositions(run, CFRange(location: 0, length: count), &positions)
        for index in 0..<count {
            guard let glyph = CTFontCreatePathForGlyph(font, glyphs[index], nil) else { continue }
            outlines.addPath(
                glyph, transform: CGAffineTransform(translationX: positions[index].x, y: positions[index].y))
        }
    }
    guard !outlines.isEmpty else { fail("no outlines for \(label)") }
    let box = outlines.boundingBoxOfPath
    var centre = CGAffineTransform(translationX: plate.midX - box.midX, y: plate.midY - box.midY)
    guard let placed = outlines.copy(using: &centre) else { fail("cannot place \(label)") }

    // Subtracting, not an even-odd fill: system font glyphs have overlapping contours.
    let shape = CGPath(roundedRect: plate, cornerWidth: 3.5, cornerHeight: 3.5, transform: nil)
        .subtracting(placed, using: .winding)
    context.beginPDFPage(nil)
    context.addPath(shape)
    context.setFillColor(CGColor(gray: 0, alpha: 1))
    context.fillPath()
    context.endPDFPage()
    context.closePDF()
}

func writeIcons(to folder: URL) {
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    func named(_ names: [String], _ size: CGFloat) -> [CTFont] {
        names.map { CTFontCreateWithName($0 as CFString, size, nil) }
            + [NSFont.systemFont(ofSize: size, weight: .semibold) as CTFont]
    }
    let latin = [NSFont.systemFont(ofSize: 10.5, weight: .bold, width: .condensed) as CTFont]
    let chinese = named(["PingFangHK-Semibold", "PingFangTC-Semibold"], 11.5)
    writeIcon(label: "HK", fonts: latin, tracking: 0.2, to: folder.appendingPathComponent("mode-mixed.pdf"))
    writeIcon(label: "英", fonts: chinese, to: folder.appendingPathComponent("mode-english.pdf"))
    print("icons written to \(folder.path)")
}

// MARK: Previews

/// mac/, found from this file's place in the source tree.
let macFolder = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

let previewLists: [CandidateList] = [
    CandidateList(items: PreviewCanvas.mixedItems, highlighted: 0, page: 0, pageCount: 3),
    CandidateList(
        items: [
            .init(label: "1", text: "今日はいい天気ですね", note: "日文"),
            .init(label: "2", text: "今日は良い天気ですね", note: "日文"),
            .init(label: "3", text: "きょうはいいてんきですね", note: "日文"),
            .init(label: "4", text: "キョウハイイテンキデスネ", note: "日文"),
        ],
        highlighted: 1, page: 0, pageCount: 1),
    CandidateList(
        items: [
            .init(label: "1", text: "入力", note: "日文"),
            .init(label: "2", text: "にゅうりょく", note: "日文"),
            .init(label: "3", text: "ニュウリョク", note: "日文"),
        ],
        highlighted: 0, page: 1, pageCount: 2),
]

let previewStates: [TypingState] = [
    .init(mode: .mixed, punctuation: .half), .init(mode: .mixed, punctuation: .full),
    .init(mode: .mixed, punctuation: .half, only: .quick),
    .init(mode: .english, punctuation: .half),
]

/// A blank sheet at 2x the given size in points, drawn with a flipped
/// context (origin at the top left), written as PNG.
func writePNG(size: CGSize, to url: URL, appearance: NSAppearance, draw: (CGContext) -> Void) {
    let scale = 2
    let width = Int(ceil(size.width)), height = Int(ceil(size.height))
    guard let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: width * scale, pixelsHigh: height * scale,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
        let bitmapContext = NSGraphicsContext(bitmapImageRep: bitmap)
    else { fail("cannot make a bitmap") }
    bitmap.size = NSSize(width: width, height: height)
    appearance.performAsCurrentDrawingAppearance {
        let cgContext = bitmapContext.cgContext
        cgContext.scaleBy(x: CGFloat(scale), y: CGFloat(scale))
        cgContext.translateBy(x: 0, y: CGFloat(height))
        cgContext.scaleBy(x: 1, y: -1)
        NSGraphicsContext.current = NSGraphicsContext(cgContext: cgContext, flipped: true)
        draw(cgContext)
        NSGraphicsContext.current = nil
    }
    save(bitmap, to: url)
}

func save(_ bitmap: NSBitmapImageRep, to url: URL) {
    guard let png = bitmap.representation(using: .png, properties: [:]) else { fail("cannot encode PNG") }
    do {
        try png.write(to: url)
    } catch {
        fail("cannot write \(url.path): \(error.localizedDescription)")
    }
    print("preview written to \(url.path)")
}

/// Draws a view (and its subviews) into a 2x PNG, as the screen would.
func writePNG(of view: NSView, to url: URL) {
    let bounds = view.bounds
    guard let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(ceil(bounds.width)) * 2,
        pixelsHigh: Int(ceil(bounds.height)) * 2, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
        isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
    else { fail("cannot make a bitmap") }
    bitmap.size = bounds.size
    view.cacheDisplay(in: bounds, to: bitmap)
    save(bitmap, to: url)
}

/// Draws `view` at the current context's origin.
func draw(_ view: NSView, at point: CGPoint, in context: CGContext) {
    context.saveGState()
    context.translateBy(x: point.x, y: point.y)
    view.draw(view.bounds)
    for subview in view.subviews where !subview.isHidden {
        draw(subview, at: subview.frame.origin, in: context)
    }
    context.restoreGState()
}

func settings(_ dark: Bool, _ change: (inout AppearanceSettings) -> Void = { _ in }) -> AppearanceSettings {
    var settings = AppearanceSettings(colorMode: dark ? .dark : .light)
    change(&settings)
    return settings
}

func appearance(dark: Bool) -> NSAppearance {
    NSAppearance(named: dark ? .darkAqua : .aqua)!
}

/// The old overview, kept for test.sh: the candidate windows, both badge
/// styles and a scene with a caret, with the default settings.
func writeOverview(dark: Bool, to url: URL) {
    let margin: CGFloat = 24
    let look = settings(dark)
    let views: [CandidateView] = previewLists.map { list in
        let view = CandidateView()
        view.settings = look
        view.update(list)
        return view
    }
    let badgeRows: [[StatusView]] = [BadgeStyle.tag, .card].map { style in
        previewStates.map { state in
            let view = StatusView()
            view.settings = settings(dark) { $0.badge = style }
            view.update(state)
            return view
        }
    }
    let scene = PreviewCanvas(frame: .zero)
    scene.settings = look
    let candidatesHeight = views.map(\.frame.height).max() ?? 0
    let badgeHeight = badgeRows.flatMap { $0 }.map(\.frame.height).max() ?? 0
    let width = max(
        views.map(\.frame.width).reduce(0, +) + margin * CGFloat(views.count + 1),
        scene.contentSize.width + 2 * margin, 520)
    let height = candidatesHeight + 2 * (badgeHeight + margin) + scene.contentSize.height + margin * 4
    let surfaces = SurfaceColors.of(dark: dark)
    writePNG(size: CGSize(width: width, height: height), to: url, appearance: appearance(dark: dark)) { context in
        surfaces.page.color().setFill()
        CGRect(x: 0, y: 0, width: width, height: height).fill()
        var x = margin
        for view in views {
            CardShadow.draw(view.frame.offsetBy(dx: x, dy: margin), radius: 12, dark: dark)
            draw(view, at: CGPoint(x: x, y: margin), in: context)
            x += view.frame.width + margin
        }
        var y = margin * 2 + candidatesHeight
        for row in badgeRows {
            x = margin
            for view in row {
                if view.settings.badge == .card {
                    CardShadow.draw(view.frame.offsetBy(dx: x, dy: y), radius: 8, dark: dark)
                }
                draw(view, at: CGPoint(x: x, y: y), in: context)
                x += view.frame.width + 14
            }
            y += badgeHeight + margin
        }
        draw(scene, at: CGPoint(x: margin, y: y), in: context)
    }
}

/// The text field with the window under it, as on the design board.
func writeScene(_ look: AppearanceSettings, to url: URL) {
    let canvas = PreviewCanvas(frame: .zero)
    canvas.mixedCount = look.arrangement == .vertical ? 9 : 6
    canvas.settings = look
    canvas.minimumWidth = look.arrangement == .vertical ? 420 : 640
    writePNG(of: canvas, to: url)
}

/// Keyboard expansion of 陳 with both shape codes enabled.
func writeInputAssist(dark: Bool, arrangement: CandidateArrangement, to url: URL) {
    let view = CandidateView()
    view.settings = settings(dark) { $0.arrangement = arrangement }
    let list = CandidateList(items: [
        .init(label: "1", text: "塵", note: "粵同音", codeHint: "速 ig · 倉 ipg"),
        .init(label: "2", text: "哂", note: "變調 can2", codeHint: "速 rw · 倉 rmcw"),
        .init(label: "3", text: "診", note: "變調 can2", codeHint: "速 yh · 倉 yrohh"),
        .init(label: "4", text: "疹", note: "變調 can2", codeHint: "速 kh · 倉 kohh"),
    ], highlighted: 3, input: "陳 · can2")
    view.update(list)
    writePNG(of: view, to: url)
}

func writeBadges(dark: Bool, to url: URL) {
    let margin: CGFloat = 24
    let rows: [[StatusView]] = [BadgeStyle.tag, .card].map { style in
        previewStates.map { state in
            let view = StatusView()
            view.settings = settings(dark) { $0.badge = style }
            view.update(state)
            return view
        }
    }
    let rowHeight = rows.flatMap { $0 }.map(\.frame.height).max() ?? 0
    let width = (rows.map { $0.map(\.frame.width).reduce(0, +) }.max() ?? 0)
        + 14 * CGFloat(previewStates.count - 1) + 2 * margin
    let height = 2 * rowHeight + 3 * margin + 10
    let surfaces = SurfaceColors.of(dark: dark)
    writePNG(size: CGSize(width: width, height: height), to: url, appearance: appearance(dark: dark)) { context in
        surfaces.page.color().setFill()
        CGRect(x: 0, y: 0, width: width, height: height).fill()
        var y = margin
        for row in rows {
            var x = margin
            for view in row {
                let top = y + (rowHeight - view.frame.height) / 2
                if view.settings.badge == .card {
                    CardShadow.draw(view.frame.offsetBy(dx: x, dy: top), radius: 8, dark: dark)
                }
                draw(view, at: CGPoint(x: x, y: top), in: context)
                x += view.frame.width + 14
            }
            y += rowHeight + margin + 10
        }
    }
}

/// Every preset in both highlight styles, to judge the colours side by side.
func writeColors(dark: Bool, to url: URL) {
    let margin: CGFloat = 20
    let list = CandidateList(
        items: Array(PreviewCanvas.mixedItems.prefix(3)), highlighted: 0, page: 0, pageCount: 5,
        input: "hi")
    let choices: [ColorChoice] = ColorPreset.allCases.map(ColorChoice.preset) + [.system]
    var cells: [[CandidateView]] = []
    for choice in choices {
        cells.append([HighlightStyle.wash, .solid].map { highlight in
            let view = CandidateView()
            view.settings = settings(dark) {
                $0.arrangement = .horizontal
                $0.highlight = highlight
                $0.color = choice
            }
            view.update(list)
            return view
        })
    }
    let cellWidth = cells.flatMap { $0 }.map(\.frame.width).max() ?? 0
    let cellHeight = cells.flatMap { $0 }.map(\.frame.height).max() ?? 0
    let width = 2 * cellWidth + 3 * margin
    let height = CGFloat(cells.count) * (cellHeight + margin) + margin
    let surfaces = SurfaceColors.of(dark: dark)
    writePNG(size: CGSize(width: width, height: height), to: url, appearance: appearance(dark: dark)) { context in
        surfaces.page.color().setFill()
        CGRect(x: 0, y: 0, width: width, height: height).fill()
        for (row, pair) in cells.enumerated() {
            for (column, view) in pair.enumerated() {
                let point = CGPoint(
                    x: margin + CGFloat(column) * (cellWidth + margin),
                    y: margin + CGFloat(row) * (cellHeight + margin))
                CardShadow.draw(CGRect(origin: point, size: view.frame.size), radius: 12, dark: dark)
                draw(view, at: point, in: context)
            }
        }
    }
}

/// Typical engine settings for the settings window's picture.
func sampleEngineSettings() -> MemoryEngineSettings {
    MemoryEngineSettings([
        "script": "traditional", "punctuation": "half", "auto_punctuation": true,
        "extra_languages": TypingSettings.extraLanguageNames,
        "english_space": "auto", "english_auto_capital": true, "capital_at_line_start": true,
        "backspace_takes_back": false, "left_shift": "next", "right_shift": "none",
        "shift_cycle": ["mixed", "quick", "cangjie", "direct"],
        "translation": "follow", "primary": "auto", "primary_detected": "quick",
        "readings": TypingSettings().readings,
        "page_keys": "brackets", "japanese_numbers": "kanji",
        "learning": true, "no_learning_apps": TypingSettings.defaultNoLearningApps + ["com.apple.Terminal"],
    ])
}

/// The settings window, drawn offscreen in a window of its usual size.
func writeSettings(
    section: SettingsSection, dark: Bool, language: String?, to url: URL,
    height: CGFloat? = nil, overrides: [String: Any] = [:], showShortcuts: Bool = false
) {
    let resources = macFolder.appendingPathComponent("Resources")
    Strings.table = Strings.load(resources: resources, language: language ?? "zh-Hant")
    defer { Strings.table = nil }
    let model = AppearanceModel(store: MemoryAppearanceStore())
    let engine = sampleEngineSettings()
    if !overrides.isEmpty { precondition(engine.setSettings(overrides)) }
    if showShortcuts {
        precondition(engine.setSnippet(key: "sig", text: "謝謝！\n{date} · {time}"))
    } else if section == .dictionary {
        engine.setPreference(key: "hi", text: "我", action: .chinese)
        engine.setPreference(key: "hoho", text: "HoHo Type", action: .always)
        engine.setPreference(key: "ko-hi-", text: "コーヒー", action: .boost)
        engine.setPreference(key: "is", text: "成", action: .lower)
    }
    let typing = TypingSettingsModel { engine }
    let notices = AboutInfo.notices(at: macFolder.appendingPathComponent("build/notices.json"))
    let content = SettingsWindowController.makeContentView(
        appearance: model, typing: typing, about: AboutInfo(version: "0.1.0 (1)", notices: notices),
        section: section, showShortcuts: showShortcuts)
    // Tall enough for the whole section, so the picture needs no scrolling.
    var size = SettingsWindowController.defaultSize
    if section == .typing { size.height = 1780 }
    if section == .languages { size.height = 1060 }
    if section == .learning { size.height = 1300 }
    if section == .about { size.height = 300 + CGFloat(notices.count) * 44 }
    if let height { size.height = height }
    let window = SettingsWindowController.makeWindow(content: content, size: size)
    window.appearance = appearance(dark: dark)
    window.layoutIfNeeded()
    content.layoutSubtreeIfNeeded()
    // SwiftUI finishes its first layout on the run loop.
    RunLoop.main.run(until: Date().addingTimeInterval(0.3))
    content.layoutSubtreeIfNeeded()
    let frameView = window.contentView?.superview ?? content
    writePNG(of: frameView, to: url)
}

func writeWelcomePreviews(to folder: URL) {
    _ = NSApplication.shared
    NSApp.setActivationPolicy(.prohibited)
    HohoFonts.register(folder: macFolder.appendingPathComponent("Resources/Fonts"))
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { Strings.table = nil }
    for language in ["zh-Hant", "en", "ja"] {
        Strings.table = Strings.load(resources: macFolder.appendingPathComponent("Resources"), language: language)
        for second in [false, true] {
            let view = WelcomeWindow.preview(secondPage: second)
            let window = NSWindow(contentRect: NSRect(origin: .zero, size: WelcomeWindow.size),
                                  styleMask: [.borderless], backing: .buffered, defer: true)
            window.appearance = appearance(dark: second)
            window.contentView = view
            window.layoutIfNeeded()
            RunLoop.main.run(until: Date().addingTimeInterval(0.25))
            view.layoutSubtreeIfNeeded()
            writePNG(of: view, to: folder.appendingPathComponent("welcome-\(language)-\(second ? 2 : 1).png"))
        }
    }
}

/// Guide screenshots use the live views with an isolated, in-memory dictionary.
func writeGuide(to folder: URL) {
    writeWelcomePreviews(to: folder)
    func file(_ name: String) -> URL { folder.appendingPathComponent(name + ".png") }
    writeSettings(section: .languages, dark: false, language: nil, to: file("settings"))
    writeSettings(section: .typing, dark: false, language: nil, to: file("typing"), height: 535,
                  overrides: ["left_shift": "english", "right_shift": "english", "paired_punctuation": true])
    writeSettings(section: .dictionary, dark: false, language: nil, to: file("dictionary"), height: 620)
    writeSettings(section: .dictionary, dark: false, language: nil, to: file("snippets"),
                  height: 560, overrides: ["quick_phrases": true], showShortcuts: true)
    writeSettings(section: .appearance, dark: false, language: nil, to: file("appearance"), height: 920)
}

func writePreviews(to folder: URL) {
    _ = NSApplication.shared
    NSApp.setActivationPolicy(.prohibited)
    HohoFonts.register(folder: macFolder.appendingPathComponent("Resources/Fonts"))
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    func file(_ name: String) -> URL { folder.appendingPathComponent(name) }

    writeOverview(dark: false, to: file("light.png"))
    writeOverview(dark: true, to: file("dark.png"))

    let options: [(name: String, arrangement: CandidateArrangement, highlight: HighlightStyle)] = [
        ("A", .vertical, .wash), ("B", .vertical, .solid), ("C", .horizontal, .wash),
    ]
    let colors: [(name: String, preset: ColorPreset)] = [("blue", .blue), ("green", .green), ("pink", .pink)]
    for color in colors {
        for option in options {
            for dark in [false, true] {
                let look = settings(dark) {
                    $0.arrangement = option.arrangement
                    $0.highlight = option.highlight
                    $0.color = .preset(color.preset)
                    $0.badge = .hidden
                }
                writeScene(
                    look,
                    to: file("candidates-\(color.name)-\(option.name)-\(dark ? "dark" : "light").png"))
            }
        }
    }
    for dark in [false, true] {
        let mode = dark ? "dark" : "light"
        for style in CandidateSourceLabels.allCases {
            let look = settings(dark) {
                $0.sourceLabels = style
                $0.badge = .hidden
            }
            writeScene(look, to: file("sources-\(style.rawValue)-\(mode).png"))
        }
        for layout in CandidateArrangement.allCases {
            writeInputAssist(dark: dark, arrangement: layout, to: file("assist-\(layout.rawValue)-\(mode).png"))
        }
        writeBadges(dark: dark, to: file("badges-\(mode).png"))
        writeColors(dark: dark, to: file("colors-\(mode).png"))
        for section in SettingsSection.allCases {
            writeSettings(
                section: section, dark: dark, language: nil,
                to: file("settings-\(section.rawValue)-\(mode).png"))
        }
    }
    for language in ["ja", "en"] {
        for section in SettingsSection.allCases {
            writeSettings(
                section: section, dark: false, language: language,
                to: file("settings-\(section.rawValue)-light-\(language).png"))
        }
    }
}

// MARK: Main

let arguments = Array(CommandLine.arguments.dropFirst())
switch (arguments.first, arguments.count) {
case ("icons", 2):
    writeIcons(to: URL(fileURLWithPath: arguments[1]))
case ("preview", 2):
    let folder = URL(fileURLWithPath: arguments[1])
    writePreviews(to: folder)
    writeWelcomePreviews(to: folder)
case ("guide", 2):
    writeGuide(to: URL(fileURLWithPath: arguments[1]))
case ("welcome", 2):
    writeWelcomePreviews(to: URL(fileURLWithPath: arguments[1]))
default:
    fail("usage: hoho-tool icons <folder> | preview <folder> | welcome <folder> | guide <folder>")
}

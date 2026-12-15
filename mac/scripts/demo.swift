import AppKit
import HohoTypeKit

private final class Surface: NSView {
    override var isFlipped: Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        NSColor(srgbRed: 0.952, green: 0.960, blue: 0.974, alpha: 1).setFill()
        NSBezierPath(roundedRect: bounds, xRadius: 16, yRadius: 16).fill()
        if let menu = subviews.compactMap({ $0 as? CandidateView }).first, !menu.isHidden {
            CardShadow.draw(menu.frame, radius: menu.metrics.cornerRadius, dark: false)
        }
    }
}

/// A native text client and the same candidate view used by the input method.
/// The only input is the key stream below; the panel never receives fixture rows.
final class Capture: TextClient, KeyPoster, CandidateDisplay {
    let view = NSTextView(frame: NSRect(x: 0, y: 0, width: 330, height: 34))
    let menu = CandidateView(frame: .zero)
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 330, height: 410),
                          styleMask: [.borderless], backing: .buffered, defer: true)
    init() {
        view.isAutomaticTextReplacementEnabled = false
        view.isAutomaticSpellingCorrectionEnabled = false
        view.isContinuousSpellCheckingEnabled = false
        view.drawsBackground = false
        view.font = NSFont.systemFont(ofSize: 19)
        view.textColor = .labelColor
        menu.settings = AppearanceSettings(colorMode: .dark)
        menu.appearance = NSAppearance(named: .darkAqua)
        menu.metrics.minimumWidth = 294
        window.appearance = NSAppearance(named: .aqua)
        window.contentView = Surface(frame: window.contentView!.bounds)
        window.contentView?.addSubview(view)
        window.contentView?.addSubview(menu)
    }
    func selectedRange() -> NSRange { view.selectedRange() }
    func markedRange() -> NSRange { view.markedRange() }
    func string(in range: NSRange) -> String? {
        let text = view.string as NSString
        guard NSMaxRange(range) <= text.length else { return nil }
        return text.substring(with: range)
    }
    func setMarkedText(_ text: NSAttributedString, selectionRange: NSRange, replacementRange: NSRange) {
        view.setMarkedText(text, selectedRange: selectionRange, replacementRange: replacementRange)
    }
    func insertText(_ text: String, replacementRange: NSRange) {
        view.insertText(text, replacementRange: replacementRange)
    }
    func caretRect(markedIndex index: Int) -> NSRect? { nil }
    func selectInputMode(_ identifier: String) {}
    var canPost: Bool { false }
    func postBackspaces(_ count: Int) { preconditionFailure("unexpected event injection") }
    func show(_ list: CandidateList, near caret: NSRect?) {
        menu.update(list)
        menu.isHidden = false
    }
    func hide() { menu.isHidden = true }

    func save(_ name: String, expected: String, marked: Bool = true) throws {
        precondition(view.hasMarkedText() == marked && !menu.isHidden)
        precondition(menu.list.items.first?.text == expected, "unexpected first candidate for \(name)")
        let panel = menu.frame.size
        let size = NSSize(width: ceil(panel.width) + 40, height: ceil(panel.height) + 78)
        window.setContentSize(size)
        menu.setFrameOrigin(NSPoint(x: 20, y: 50))
        view.setFrameOrigin(NSPoint(x: 16, y: 15))
        try writePNG(name, size: size)
        print(name, view.string, menu.list.items.map { $0.text }.joined(separator: " · "))
    }

    func saveText(_ name: String, expected: String) throws {
        precondition(view.string == expected && !view.hasMarkedText() && menu.isHidden)
        let size = NSSize(width: 334, height: 58)
        window.setContentSize(size)
        view.setFrameOrigin(NSPoint(x: 16, y: 15))
        try writePNG(name, size: size)
        print(name, view.string)
    }

    private func writePNG(_ name: String, size: NSSize) throws {
        let content = window.contentView!
        content.layoutSubtreeIfNeeded()
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width) * 2,
            pixelsHigh: Int(size.height) * 2, bitsPerSample: 8, samplesPerPixel: 4,
            hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { fatalError("missing bitmap") }
        rep.size = size
        content.cacheDisplay(in: content.bounds, to: rep)
        try rep.representation(using: .png, properties: [:])!.write(to: output.appendingPathComponent(name + ".png"))
    }
}

_ = NSApplication.shared
NSApp.setActivationPolicy(.prohibited)
let resources = URL(fileURLWithPath: CommandLine.arguments[1])
let output = URL(fileURLWithPath: CommandLine.arguments[2])
HohoFonts.register(folder: resources.appendingPathComponent("Fonts"))
Strings.use(.traditionalChinese, resources: resources)
let user = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
defer { try? FileManager.default.removeItem(at: user) }
let engine = try Engine(dictionaryFolder: resources.appendingPathComponent("dict").path, userFolder: user.path)
precondition(!engine.isStub)
let keys: [Character: UInt16] = ["h":4,"i":34,"o":31,"n":45,"a":0,"v":9,"k":40,"m":46,"e":14,
    "c":8,"l":37,"w":13," ":49,"r":15,"t":17,"d":2,"y":16,"j":38,"1":18,"5":23,"0":29,";":41,"s":1,"g":5,
    "b":11,"f":3,"p":35,"q":12,"u":32,"x":7,"z":6]
func type(_ text: String, in field: Capture, homophones: Bool = false) -> ClientSession {
    let session = ClientSession(engine: engine, systemModeIdentifier: InputModes.mixed,
                                display: field, keyPoster: field,
                                // Fixed local example so the screenshot is repeatable.
                                clock: { 1_797_309_000_000 })
    session.activate(client: field, systemModeIdentifier: InputModes.mixed)
    for c in text {
        let k = RawKeyEvent(kind: .keyDown, keyCode: keys[c]!, characters: String(c),
                            charactersIgnoringModifiers: String(c))
        if !session.handle(k, client: field) {
            precondition(c.isNumber)
            field.view.insertText(String(c), replacementRange: NSRange(location: NSNotFound, length: 0))
        }
    }
    if homophones {
        let flags = NSEvent.ModifierFlags.shift.rawValue | 2
        _ = session.handle(RawKeyEvent(kind: .flagsChanged, keyCode: 56, modifierFlags: flags), client: field)
        _ = session.handle(RawKeyEvent(kind: .keyDown, keyCode: 49, characters: " ",
            charactersIgnoringModifiers: " ", modifierFlags: flags), client: field)
        _ = session.handle(RawKeyEvent(kind: .flagsChanged, keyCode: 56), client: field)
    }
    return session
}

precondition(engine.setSettings(["primary":"quick", "page_size": 4, "translation":"manual", "english_auto_capital":false]))
let full = Capture()
let sentence = type("hionaovkmoe", in: full)
try full.save("sentence", expected: "我今日食左飯")
precondition(sentence.handle(RawKeyEvent(kind: .keyDown, keyCode: 49, characters: " ",
                                        charactersIgnoringModifiers: " "), client: full))
precondition(full.view.string == "我今日食左飯" && !full.view.hasMarkedText())
let shorter = Capture()
let tail = type("onaovkmoe", in: shorter)
precondition(shorter.menu.list.items.first?.note == "學習")
try shorter.save("recall", expected: "今日食左飯")
let japanese = Capture()
let jp = type("wakaranai", in: japanese)
precondition(japanese.menu.list.items.contains { $0.text == "わかりません" })
try japanese.save("japanese", expected: "わからない")
let date = Capture()
let today = type("today", in: date)
precondition(date.menu.list.items.contains { $0.text == "2026-12-15" })
try date.save("today", expected: "today")
let emoji = Capture()
let symbols = type("emoji", in: emoji)
precondition(emoji.menu.list.items.contains { $0.text == "❤️" })
try emoji.save("emoji", expected: "😂")
let postal = Capture()
let address = type("1000005", in: postal)
precondition(postal.view.string == "1000005")
precondition(postal.menu.list.highlighted == 0)
try postal.save("postal", expected: "東京都千代田区丸の内", marked: false)
precondition(address.handle(RawKeyEvent(kind: .keyDown, keyCode: 49, characters: " ",
                                         charactersIgnoringModifiers: " "), client: postal))
precondition(postal.view.string == "東京都千代田区丸の内" && postal.menu.isHidden)
precondition(engine.setSettings(["quick_phrases":true]))
let explicitPost = Capture()
let lookup = type(";1000005", in: explicitPost)
try explicitPost.save("postal-shortcut", expected: "東京都千代田区丸の内")
precondition(lookup.handle(RawKeyEvent(kind: .keyDown, keyCode: 49, characters: " ",
                                      charactersIgnoringModifiers: " "), client: explicitPost))
precondition(explicitPost.view.string == "東京都千代田区丸の内")
precondition(engine.setSnippet(key: "sig", text: "謝謝！\n{date} · {time}"))
let sign = Capture()
let shortcut = type(";sig", in: sign)
let expanded = sign.menu.list.items.first?.text ?? ""
precondition(expanded.hasPrefix("謝謝！ 2026-12-15 · "))
try sign.save("snippet-result", expected: expanded)
precondition(shortcut.handle(RawKeyEvent(kind: .keyDown, keyCode: 49, characters: " ",
                                         charactersIgnoringModifiers: " "), client: sign))
precondition(sign.view.string == expanded.replacingOccurrences(of: "謝謝！ ", with: "謝謝！\n"))
precondition(engine.setSettings(["translation":"follow", "page_size":8, "extra_languages":["ko","de","fr","es","it"]]))
let multi = Capture()
let translations = type("cliche", in: multi)
precondition(["老套", "決まり文句", "클리셰"].allSatisfy { word in multi.menu.list.items.contains { $0.text == word } })
try multi.save("cliche", expected: "cliche")
let sound = Capture()
let same = type("nw", in: sound, homophones: true)
try sound.save("homophones", expected: "塵")

// The clock above fixes the baseline for relative dates to 15 December 2026.
for (name, keys, first, expected, size) in [
    ("date-quick", "ona", "今日", ["2026年12月15日（星期二）"], 2),
    ("date-nextmonth", "raigetsu", "来月", ["2027年1月"], 2),
    ("short-tmr", "tmr", "tmr", ["明天", "聽日", "tomorrow"], 6),
    ("short-asap", "asap", "ASAP", ["as soon as possible", "盡快", "なるはや"], 6),
] {
    precondition(engine.setSettings(["translation":"follow", "page_size":size]))
    let field = Capture()
    let session = type(keys, in: field)
    precondition(expected.allSatisfy { text in field.menu.list.items.contains { $0.text == text } })
    try field.save(name, expected: first)
    withExtendedLifetime(session) {}
}

// Isolated native examples of the same letter sequence and keyboard shortcuts
// used in the language guide. Capture the menu before making a choice.
precondition(engine.setSettings(["translation":"follow"]))
for (name, keys, first) in [
    ("english", "dont", "don't"),
    ("korean", "annyeonghigaseyo", "안녕히 가세요"),
    ("german", "schoenentag", "Schönen Tag!"),
    ("french", "mercibeaucoup", "Merci beaucoup !"),
    ("spanish", "comoestas", "¿Cómo estás?"),
    ("italian", "dovelastazione", "Dov’è la stazione?"),
    ("japanese-date", "kyou", "今日"),
] {
    let size = name == "english" || name == "japanese-date" ? 2 : 4
    precondition(engine.setSettings(["page_size": size]))
    let field = Capture()
    let typing = type(keys, in: field)
    if name == "japanese-date" {
        precondition(field.menu.list.items.contains { $0.text == "2026年12月15日（火）" })
    }
    try field.save(name, expected: first)
    precondition(typing.handle(RawKeyEvent(kind: .keyDown, keyCode: 49, characters: " ",
                                         charactersIgnoringModifiers: " "), client: field))
    precondition(field.view.string.trimmingCharacters(in: .whitespaces) == first)
}

let draft = Capture()
let editing = type("", in: draft)
let original = "收到資料，謝謝你！"
draft.view.insertText(original, replacementRange: NSRange(location: NSNotFound, length: 0))
try draft.saveText("traditional", expected: original)
let conversion = RawKeyEvent(kind: .keyDown, keyCode: 3, characters: "\u{6}",
    charactersIgnoringModifiers: "F", modifierFlags: NSEvent.ModifierFlags([.control, .shift]).rawValue)
precondition(editing.handle(conversion, client: draft))
try draft.saveText("simplified", expected: "收到资料，谢谢你！")
precondition(editing.handle(conversion, client: draft) && draft.view.string == original)

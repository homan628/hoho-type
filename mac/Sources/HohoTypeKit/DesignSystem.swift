import AppKit
import SwiftUI

// Shared colours, typography and controls for settings and first use.
// Titles use Barlow Condensed and labels use Barlow Semi Condensed.

enum Role {
    static let frame = Color(light: 0xF2F3F5, dark: 0x08090B)
    static let bg = Color(light: 0xFFFFFF, dark: 0x121418)
    static let raised = Color(light: 0xF2F3F5, dark: 0x1A1D22)
    static let fill2 = Color(light: 0xE6E8EB, dark: 0x262A31)
    static let fg = Color(light: 0x0E0F11, dark: 0xF1F3F5)
    static let fgSecondary = Color(light: 0x4A4F57, dark: 0xB4BAC2)
    static let fgTertiary = Color(light: 0x676C75, dark: 0x8B929C)
    static let rule = Color(light: 0xE3E5E8, dark: 0x23272D)
    static let ruleStrong = Color(light: 0xC9CDD2, dark: 0x363C44)
    static let hover = Color(
        light: Color(hex: 0x0E0F11, opacity: 0.04), dark: Color(hex: 0xFFFFFF, opacity: 0.05))
    static let blue = Color(light: 0x196DB6, dark: 0x1D6FB8)
    static let blueHover = Color(light: 0x12548D, dark: 0x2A80CC)
    static let accentText = Color(light: 0x12548D, dark: 0xA3CFF5)
    static let link = Color(light: 0x196DB6, dark: 0x5AA7EA)
    static let wash = Color(light: 0xE8F1FA, dark: 0x0F2234)
    static let thumb = Color(light: 0xFFFFFF, dark: 0x2C3038)
    static let thumbRing = Color(
        light: Color(hex: 0x0E0F11, opacity: 0.09), dark: Color(hex: 0xFFFFFF, opacity: 0.07))
    static let switchThumb = Color(light: 0xFFFFFF, dark: 0xF1F3F5)
    static let cardRing = Color(
        light: Color(hex: 0x0E0F11, opacity: 0.05), dark: Color(hex: 0xFFFFFF, opacity: 0.05))
    static let focus = Color(light: 0x196DB6, dark: 0x5AA7EA)
    static let off = Color(light: 0xF2F3F5, dark: 0x1A1D22)
    static let offInk = Color(light: 0x8B929C, dark: 0x5D636C)
    static let danger = Color(light: 0xB42318, dark: 0xFF7B6D)
}

enum Radius {
    static let control: CGFloat = 6
    static let large: CGFloat = 8
    static let panel: CGFloat = 12
}

enum Motion {
    static let fast = Animation.timingCurve(0.2, 0.8, 0.2, 1, duration: 0.15)
    /// Moving washes and thumbs.
    static let slide = Animation.timingCurve(0.2, 0.8, 0.2, 1, duration: 0.2)

    /// Honour "Reduce motion".
    static func animation(_ base: Animation) -> Animation? {
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion ? nil : base
    }
}

extension Font {
    static func display(_ size: CGFloat) -> Font { .custom(HohoFonts.condensedSemiBold, size: size) }
    static func text(_ size: CGFloat = 14) -> Font { .custom(HohoFonts.barlow, size: size) }
    static func textMedium(_ size: CGFloat = 14) -> Font { .custom(HohoFonts.barlowMedium, size: size) }
    static func label(_ size: CGFloat = 11) -> Font { .custom(HohoFonts.semiCondensedMedium, size: size) }
}

extension View {
    /// Title: Barlow Condensed 600, −0.01em.
    func displayStyle(_ size: CGFloat = 28) -> some View {
        font(.display(size)).foregroundStyle(Role.fg).tracking(-size * 0.01)
    }

    /// Label: Semi Condensed 500 capitals, tracked .06em.
    func labelStyle(_ size: CGFloat = 12, color: Color = Role.fgTertiary) -> some View {
        font(.label(size)).textCase(.uppercase).tracking(size * 0.06).foregroundStyle(color)
    }

    func bodyStyle(_ size: CGFloat = 15, color: Color = Role.fg) -> some View {
        font(.text(size)).foregroundStyle(color).lineSpacing(size * 0.32)
    }
}

extension Color {
    init(hex: UInt32, opacity: Double = 1) {
        self.init(
            .sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255, opacity: opacity)
    }

    init(light: UInt32, dark: UInt32) {
        self.init(light: Color(hex: light), dark: Color(hex: dark))
    }

    init(light: Color, dark: Color) {
        self.init(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? NSColor(dark) : NSColor(light)
        })
    }

    init(_ rgb: RGB) {
        self.init(.sRGB, red: rgb.red, green: rgb.green, blue: rgb.blue, opacity: 1)
    }
}

// MARK: - Choices

/// Segmented: a grey track with a white thumb that slides; items 13pt, weight 500.
struct Segmented<Value: Hashable>: View {
    @Binding var selection: Value
    let options: [(value: Value, title: String)]
    @Namespace private var thumb

    var body: some View {
        HStack(spacing: 2) {
            ForEach(options, id: \.value) { option in
                let on = option.value == selection
                Button {
                    withAnimation(Motion.animation(Motion.slide)) { selection = option.value }
                } label: {
                    Text(option.title)
                        .font(.textMedium(13))
                        .lineLimit(1)
                        .fixedSize()
                        .foregroundStyle(on ? Role.fg : Role.fgTertiary)
                        .padding(.horizontal, 12)
                        .frame(height: 28)
                        .background {
                            if on {
                                RoundedRectangle(cornerRadius: Radius.control)
                                    .fill(Role.thumb)
                                    .shadow(color: Color.black.opacity(0.06), radius: 1, y: 1)
                                    .overlay(
                                        RoundedRectangle(cornerRadius: Radius.control)
                                            .strokeBorder(Role.thumbRing, lineWidth: 1))
                                    .matchedGeometryEffect(id: "thumb", in: thumb)
                            }
                        }
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(2)
        .background(RoundedRectangle(cornerRadius: Radius.control + 2).fill(Role.raised))
        .fixedSize()
    }
}

/// Tabs: views of one page; the current one takes the light-blue wash.
struct TabBar<Value: Hashable>: View {
    @Binding var selection: Value
    let options: [(value: Value, title: String)]
    @Namespace private var wash

    var body: some View {
        HStack(spacing: 4) {
            ForEach(options, id: \.value) { option in
                TabItem(title: option.title, selected: option.value == selection, wash: wash) {
                    withAnimation(Motion.animation(Motion.slide)) { selection = option.value }
                }
            }
        }
        .fixedSize()
    }
}

private struct TabItem: View {
    let title: String
    let selected: Bool
    let wash: Namespace.ID
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(selected ? .textMedium(14) : .text(14))
                .lineLimit(1)
                .fixedSize()
                .foregroundStyle(selected ? Role.accentText : (hovering ? Role.fg : Role.fgSecondary))
                .padding(.horizontal, 10)
                .frame(height: 32)
                .background {
                    if selected {
                        RoundedRectangle(cornerRadius: Radius.control).fill(Role.wash)
                            .matchedGeometryEffect(id: "wash", in: wash)
                    } else if hovering {
                        RoundedRectangle(cornerRadius: Radius.control).fill(Role.hover)
                    }
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// Switch: 36 × 20, radius 6, a 16 thumb with radius 4; for settings that apply at once.
struct SwitchStyle2B: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View { SwitchBody(configuration: configuration) }
}

private struct SwitchBody: View {
    let configuration: ToggleStyleConfiguration
    @Environment(\.isEnabled) private var isEnabled
    @State private var hovering = false

    var body: some View {
        let on = configuration.isOn
        let fill: Color = !isEnabled
            ? Role.off : on ? (hovering ? Role.blueHover : Role.blue) : (hovering ? Role.ruleStrong : Role.fill2)
        HStack(spacing: 12) {
            configuration.label
            RoundedRectangle(cornerRadius: Radius.control)
                .fill(fill)
                .frame(width: 36, height: 20)
                .overlay(alignment: .leading) {
                    RoundedRectangle(cornerRadius: 4)
                        .fill(isEnabled ? Role.switchThumb : Role.bg)
                        .shadow(color: Color.black.opacity(isEnabled ? 0.2 : 0), radius: 1, y: 1)
                        .frame(width: 16, height: 16)
                        .offset(x: on ? 18 : 2)
                }
                .contentShape(Rectangle())
                .onTapGesture {
                    guard isEnabled else { return }
                    withAnimation(Motion.animation(.timingCurve(0.34, 1.5, 0.64, 1, duration: 0.15))) {
                        configuration.isOn.toggle()
                    }
                }
                .onHover { hovering = $0 }
                .accessibilityElement()
                .accessibilityAddTraits(.isButton)
                .accessibilityValue(on ? Strings.text("settings.on", "開") : Strings.text("settings.off", "關"))
                .accessibilityAction { configuration.isOn.toggle() }
        }
    }
}

/// Checkbox: 18pt, radius 6, deep blue with the tick when on; the label on the right.
struct CheckboxStyle2B: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View { CheckboxBody(configuration: configuration) }
}

private struct CheckboxBody: View {
    let configuration: ToggleStyleConfiguration
    @Environment(\.isEnabled) private var isEnabled
    @State private var hovering = false

    var body: some View {
        let on = configuration.isOn
        Button {
            configuration.isOn.toggle()
        } label: {
            HStack(alignment: .center, spacing: 10) {
                RoundedRectangle(cornerRadius: Radius.control)
                    .fill(!isEnabled ? Role.off : on ? (hovering ? Role.blueHover : Role.blue) : Role.bg)
                    .overlay(
                        RoundedRectangle(cornerRadius: Radius.control)
                            .strokeBorder(
                                on || !isEnabled ? .clear : (hovering ? Role.fgTertiary : Role.ruleStrong),
                                lineWidth: 1))
                    .overlay {
                        if on {
                            Tick().stroke(
                                isEnabled ? Color.white : Role.offInk,
                                style: StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round)
                            )
                            .frame(width: 10, height: 8)
                        }
                    }
                    .frame(width: 18, height: 18)
                configuration.label
                    .font(.text(14))
                    .foregroundStyle(isEnabled ? Role.fg : Role.offInk)
                    .lineLimit(1)
                    .fixedSize()
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// The tick in a checkbox.
struct Tick: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.move(to: CGPoint(x: rect.minX, y: rect.midY))
        path.addLine(to: CGPoint(x: rect.minX + rect.width * 0.36, y: rect.maxY))
        path.addLine(to: CGPoint(x: rect.maxX, y: rect.minY))
        return path
    }
}

/// The chevron of a select, turned down.
struct ChevronDown: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.move(to: CGPoint(x: rect.minX, y: rect.minY))
        path.addLine(to: CGPoint(x: rect.midX, y: rect.maxY))
        path.addLine(to: CGPoint(x: rect.maxX, y: rect.minY))
        return path
    }
}

/// Select: a field-like button (white, 1px line, radius 6) that opens the native list.
struct Select<Value: Hashable>: View {
    @Binding var selection: Value
    let options: [(value: Value, title: String)]

    var advanced: [(value: Value, title: String)] = []

    private func items(_ choices: [(value: Value, title: String)]) -> some View {
        ForEach(choices, id: \.value) { option in
            Button {
                selection = option.value
            } label: {
                if option.value == selection {
                    Label(option.title, systemImage: "checkmark")
                } else {
                    Text(option.title)
                }
            }
        }
    }

    var body: some View {
        Menu {
            items(options)
            if !advanced.isEmpty {
                Divider()
                Menu(Strings.text("settings.advanced", "進階")) { items(advanced) }
            }
        } label: {
            Text((options + advanced).first { $0.value == selection }?.title ?? "")
        }
        .menuStyle(.button)
        .buttonStyle(SelectFieldStyle())
        .menuIndicator(.hidden)
        .fixedSize()
    }
}

private struct SelectFieldStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { SelectFieldBody(configuration: configuration) }
}

private struct SelectFieldBody: View {
    let configuration: ButtonStyleConfiguration
    @Environment(\.isEnabled) private var isEnabled
    @State private var hovering = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.control)
        HStack(spacing: 10) {
            configuration.label
                .font(.text(14))
                .lineLimit(1)
                .foregroundStyle(isEnabled ? Role.fg : Role.offInk)
            ChevronDown()
                .stroke(
                    isEnabled ? (hovering ? Role.fgSecondary : Role.fgTertiary) : Role.offInk,
                    style: StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))
                .frame(width: 8, height: 4.5)
                .offset(y: hovering ? 1 : 0)
        }
        .padding(.leading, 12)
        .padding(.trailing, 12)
        .frame(height: 32)
        .background(shape.fill(isEnabled ? Role.bg : Role.off))
        .overlay(shape.strokeBorder(
            isEnabled ? (hovering ? Role.fgTertiary : Role.ruleStrong) : .clear, lineWidth: 1))
        .contentShape(shape)
        .onHover { hovering = $0 }
    }
}

/// A plain button: white, 1px line, radius 6; red text for one that removes things.
struct ActionButtonStyle: ButtonStyle {
    var destructive = false
    func makeBody(configuration: Configuration) -> some View {
        ActionButtonBody(configuration: configuration, destructive: destructive)
    }
}

private struct ActionButtonBody: View {
    let configuration: ButtonStyleConfiguration
    let destructive: Bool
    @Environment(\.isEnabled) private var isEnabled
    @State private var hovering = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.control)
        configuration.label
            .font(.text(14))
            .lineLimit(1)
            .fixedSize()
            .foregroundStyle(isEnabled ? (destructive ? Role.danger : Role.fg) : Role.offInk)
            .padding(.horizontal, 12)
            .frame(height: 32)
            .background(shape.fill(configuration.isPressed ? Role.raised : (isEnabled ? Role.bg : Role.off)))
            .overlay(shape.strokeBorder(
                isEnabled ? (hovering ? Role.fgTertiary : Role.ruleStrong) : .clear, lineWidth: 1))
            .contentShape(shape)
            .onHover { hovering = $0 }
    }
}

// MARK: - Layout blocks

/// A hairline in the rule colour.
struct Hairline: View {
    var body: some View {
        Rectangle().fill(Role.rule).frame(height: 1)
    }
}

/// Small-capitals label that opens a group of rows.
struct GroupLabel: View {
    let title: String
    var body: some View {
        Text(title).labelStyle().padding(.top, 24).padding(.bottom, 2)
    }
}

/// A settings row: title (and a short line) on the left, control on the right, hairline below.
struct SettingRow<Control: View>: View {
    let title: String
    var detail: String?
    var divider = true
    @ViewBuilder var control: () -> Control

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .center, spacing: 16) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.text(15)).foregroundStyle(Role.fg)
                    if let detail {
                        Text(detail).bodyStyle(13, color: Role.fgTertiary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 16)
                control()
            }
            .frame(minHeight: 36)
            .padding(.vertical, 10)
            if divider { Hairline() }
        }
    }
}

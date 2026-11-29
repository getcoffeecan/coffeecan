// The app's look: flat colour, hairlines, type and space. No shadows, no
// gradients, no materials, and none of the stock macOS controls.

import AppKit
import SwiftUI

extension Color {
    /// A colour that follows the system appearance.
    init(light: UInt32, dark: UInt32) {
        func make(_ hex: UInt32) -> NSColor {
            NSColor(
                srgbRed: CGFloat((hex >> 16) & 0xFF) / 255,
                green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255,
                alpha: 1
            )
        }
        self.init(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? make(dark) : make(light)
        })
    }
}

enum Ink {
    static let background = Color(light: 0xFCFCFB, dark: 0x0E0E0F)
    /// Hovered rows, fields, selected tabs.
    static let surface = Color(light: 0xF2F2F0, dark: 0x1B1B1D)
    static let line = Color(light: 0xE7E7E4, dark: 0x29292C)
    static let text = Color(light: 0x111112, dark: 0xF3F3F2)
    static let muted = Color(light: 0x85857F, dark: 0x8E8E93)
    static let faint = Color(light: 0xB9B9B3, dark: 0x55555A)
    static let up = Color(light: 0x15803D, dark: 0x4ADE80)
    static let down = Color(light: 0xC2410C, dark: 0xFB923C)
    static let alert = Color(light: 0xB91C1C, dark: 0xF87171)

    static func change(_ value: Double?) -> Color {
        guard let value, abs(value) >= 0.5 else { return muted }
        return value > 0 ? up : down
    }
}

extension Font {
    /// Small uppercase labels above figures and sections.
    static let label = Font.system(size: 11, weight: .medium)
    static let body13 = Font.system(size: 13)
    static let body14 = Font.system(size: 14)
    static let figure = Font.system(size: 14).monospacedDigit()
}

struct Eyebrow: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text.uppercased()).font(.label).tracking(0.9).foregroundStyle(Ink.muted)
    }
}

struct Hairline: View {
    var body: some View {
        Rectangle().fill(Ink.line).frame(height: 1)
    }
}

/// The one filled button: ink on paper.
struct PrimaryButtonStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 13, weight: .medium))
            .foregroundStyle(Ink.background)
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(Capsule().fill(Ink.text))
            .opacity(enabled ? (configuration.isPressed ? 0.75 : 1) : 0.3)
            .contentShape(Capsule())
    }
}

/// Text that darkens and gains a flat backing on hover.
struct QuietButtonStyle: ButtonStyle {
    var tint: Color = Ink.muted
    @State private var hovering = false
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 13, weight: .medium))
            .foregroundStyle(hovering ? Ink.text : tint)
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(Capsule().fill(hovering ? Ink.surface : .clear))
            .opacity(enabled ? (configuration.isPressed ? 0.6 : 1) : 0.35)
            .contentShape(Capsule())
            .onHover { hovering = $0 }
    }
}

/// A flat choice: outlined, filled with ink when selected.
struct Chip: View {
    let title: String
    var selected = false
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(selected ? Ink.background : (hovering ? Ink.text : Ink.muted))
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(Capsule().fill(selected ? Ink.text : (hovering ? Ink.surface : .clear)))
                .overlay(Capsule().strokeBorder(selected ? .clear : Ink.line, lineWidth: 1))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

/// A row of text tabs; the selected one sits on a flat pill.
struct Tabs<Value: Hashable>: View {
    let options: [(Value, String)]
    @Binding var selection: Value

    var body: some View {
        HStack(spacing: 2) {
            ForEach(options, id: \.0) { value, title in
                Button {
                    selection = value
                } label: {
                    Text(title)
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(selection == value ? Ink.text : Ink.muted)
                        .padding(.horizontal, 11)
                        .padding(.vertical, 6)
                        .background(Capsule().fill(selection == value ? Ink.surface : .clear))
                        .contentShape(Capsule())
                }
                .buttonStyle(.plain)
            }
        }
    }
}

/// A labelled text field: a flat box whose outline darkens with focus.
/// What a field is for, which decides when what is typed is marked as wrong.
enum FieldKind {
    case text, date, number
    /// A number that may end in a percent sign.
    case percent
    /// A number up to 24 that may end in k.
    case karat

    /// Whether the text cannot be read. An empty field is never wrong here:
    /// whether it may be left empty is for the form to say.
    func refuses(_ text: String) -> Bool {
        let typed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if typed.isEmpty { return false }
        switch self {
        case .text: return false
        case .date: return Dates.parse(typed) == nil
        case .number: return parseNumber(typed) == nil
        case .percent: return parseNumber(typed.replacingOccurrences(of: "%", with: "")) == nil
        case .karat:
            guard let karat = parseNumber(typed.lowercased().replacingOccurrences(of: "k", with: "")) else { return true }
            return karat <= 0 || karat > 24
        }
    }
}

struct Field: View {
    let label: String
    @Binding var text: String
    var kind = FieldKind.text
    var prompt = ""
    var monospaced = false
    /// Turns what is typed into upper case, for codes and symbols.
    var uppercase = false
    /// Most characters the field takes.
    var limit: Int?
    var onSubmit: () -> Void = {}
    /// Told when the field gains or loses the cursor.
    var onFocus: (Bool) -> Void = { _ in }
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !label.isEmpty { Eyebrow(label) }
            TextField("", text: $text, prompt: Text(prompt).foregroundStyle(Ink.faint))
                .textFieldStyle(.plain)
                .font(monospaced ? .system(size: 13, design: .monospaced) : .system(size: 14))
                .foregroundStyle(Ink.text)
                .focused($focused)
                .onSubmit(onSubmit)
                .onChange(of: focused) { onFocus(focused) }
                .onChange(of: text) {
                    // A paste can bring line breaks, which a one-line field would hide.
                    var cleaned = text.replacingOccurrences(of: "\r\n", with: " ")
                        .replacingOccurrences(of: "\n", with: " ").replacingOccurrences(of: "\r", with: " ")
                    if uppercase { cleaned = cleaned.uppercased() }
                    if let limit, cleaned.count > limit { cleaned = String(cleaned.prefix(limit)) }
                    if cleaned != text { text = cleaned }
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 9)
                .background(RoundedRectangle(cornerRadius: 8).fill(focused ? Ink.background : Ink.surface))
                // What cannot be read is outlined in red, focused or not.
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(
                    kind.refuses(text) ? Ink.alert : (focused ? Ink.text : .clear), lineWidth: kind.refuses(text) ? 1.5 : 1))
        }
    }
}

/// Lays children out left to right, wrapping to new lines.
struct Flow: Layout {
    var spacing: CGFloat = 6

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(subviews, width: proposal.width ?? .infinity)
        return CGSize(width: proposal.width ?? rows.map(\.width).max() ?? 0, height: rows.last.map { $0.y + $0.height } ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for row in arrange(subviews, width: bounds.width) {
            for item in row.items {
                subviews[item.index].place(
                    at: CGPoint(x: bounds.minX + item.x, y: bounds.minY + row.y),
                    proposal: ProposedViewSize(item.size)
                )
            }
        }
    }

    private struct Row {
        var items: [(index: Int, x: CGFloat, size: CGSize)] = []
        var y: CGFloat = 0
        var width: CGFloat = 0
        var height: CGFloat = 0
    }

    private func arrange(_ subviews: Subviews, width: CGFloat) -> [Row] {
        var rows = [Row()]
        for (index, subview) in subviews.enumerated() {
            let size = subview.sizeThatFits(.unspecified)
            var row = rows.removeLast()
            if !row.items.isEmpty, row.width + spacing + size.width > width {
                rows.append(row)
                row = Row(y: row.y + row.height + spacing)
            }
            let x = row.items.isEmpty ? 0 : row.width + spacing
            row.items.append((index, x, size))
            row.width = x + size.width
            row.height = max(row.height, size.height)
            rows.append(row)
        }
        return rows
    }
}

enum Format {
    /// When set, amounts and quantities are written as dots. Percentages
    /// and prices per unit still show. Set through `AppModel.hideBalances`.
    nonisolated(unsafe) static var hidden = false
    static let dots = "•••••"

    static func money(_ value: Double?) -> String {
        guard let value else { return "–" }
        if hidden { return dots }
        // Rounds to a whole number; a value that rounds to zero has no sign.
        let rounded = value.rounded()
        return (rounded == 0 ? 0 : rounded).formatted(.number.precision(.fractionLength(0)))
    }

    static func signedMoney(_ value: Double?) -> String {
        guard let value else { return "–" }
        if hidden { return dots }
        return value.formatted(.number.precision(.fractionLength(0)).sign(strategy: .always(includingZero: false)))
    }

    static func percent(_ value: Double?) -> String {
        guard let value else { return "" }
        return value.formatted(.number.precision(.fractionLength(1)).sign(strategy: .always(includingZero: false))) + "%"
    }

    static func quantity(_ value: Double) -> String {
        if hidden { return dots }
        return value.formatted(.number.precision(.fractionLength(0...6)))
    }

    static func price(_ value: Double?, _ currency: String) -> String {
        guard let value else { return "–" }
        return "\(value.formatted(.number.precision(.fractionLength(2)))) \(currency)"
    }
}

// The app's look: flat colour, hairlines, type and space. No shadows, no
// gradients, no materials, and none of the stock macOS controls.

import CoffeeCanCore
import SwiftUI
import Charts
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// Which kind of screen the interface is laid out for.
///
/// There are two layouts. The narrow one is a phone's: a fixed bar, the
/// sidebar as a menu, tables folded into rows. The wide one is the Mac's:
/// the sidebar beside the page, and tables in columns. An iPad, and a phone
/// that unfolds, get the wide one whenever the window has room for it and
/// the narrow one otherwise, so `phone` here means "narrow", not the device.
enum Device {
    #if os(iOS)
    /// Whether the window has room for the wide layout. Set by the root view
    /// from the window's size, which then draws everything again.
    nonisolated(unsafe) static var wide = false
    static var phone: Bool { !wide }
    /// Fingers, not a pointer.
    static let touch = true
    /// What to call the device in a sentence.
    static var name: String { UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone" }
    #else
    static let phone = false
    static let touch = false
    static let name = "Mac"
    #endif

    /// The least window the wide layout fits in, in points.
    static let wideAtLeast = CGSize(width: 900, height: 600)

    /// Space between the content and the edge of a page or panel.
    static var gutter: CGFloat { phone ? 20 : 28 }
    /// Space either side of a page: a touch screen's wide layout is tighter than the Mac's.
    static var margin: CGFloat { phone ? gutter : touch ? 32 : 48 }
    /// The editor panels: a column on the right on the Mac, the whole screen on a phone.
    static var panelWidth: CGFloat? { phone ? nil : 560 }
    /// Space between a table row's content and its edge.
    static var rowEdge: CGFloat { phone ? 2 : 12 }
    /// A development run (COFFEECAN_DEV=1): choices remembered between launches
    /// start from their defaults, so a screenshot does not depend on the last run.
    static let development = ProcessInfo.processInfo.environment["COFFEECAN_DEV"] == "1"
    /// Development only: COFFEECAN_BOTTOM=1 opens pages scrolled to their end,
    /// to check in a screenshot what a phone's screen does not reach.
    static let scrollStart: UnitPoint? = ProcessInfo.processInfo.environment["COFFEECAN_BOTTOM"] == nil ? nil : .bottom
    /// Space above a panel's title: the Mac's has no title bar over it.
    static var panelTop: CGFloat { phone ? 14 : 40 }
}

/// The logo, as bundled with the app (apple/Resources, cut from media/brand
/// by scripts/make-brand.py).
enum Brand {
    #if os(macOS)
    private typealias Picture = NSImage
    #else
    private typealias Picture = UIImage
    #endif

    private static let light = load("mark-light")
    private static let dark = load("mark-dark")

    static func mark(dark wanted: Bool) -> Image? { wanted ? dark : light }
    /// The can with nothing in its slot, in the mark's own frame, and the coin by itself: for the coin that drops.
    private static let canLight = load("can-light")
    private static let canDark = load("can-dark")
    static func can(dark wanted: Bool) -> Image? { wanted ? canDark : canLight }
    static let coin = load("coin")

    private static func load(_ name: String) -> Image? {
        var places = [Bundle.main.url(forResource: name, withExtension: "png")]
        #if DEBUG
        // Run from the package (swift run) there is no bundle: read the checkout.
        let apple = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
        places.append(apple.appendingPathComponent("Resources/\(name).png"))
        #endif
        for url in places.compactMap({ $0 }) {
            guard let picture = Picture(contentsOfFile: url.path) else { continue }
            #if os(macOS)
            return Image(nsImage: picture)
            #else
            return Image(uiImage: picture)
            #endif
        }
        return nil
    }
}

/// The logo at a given height. Nothing is drawn if the picture is missing.
struct BrandMark: View {
    let size: CGFloat
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        if let mark = Brand.mark(dark: scheme == .dark) {
            mark.resizable().interpolation(.high).scaledToFit().frame(width: size, height: size)
        }
    }
}

/// Opens a web address in the browser.
@MainActor
func openInBrowser(_ url: URL) {
    #if os(macOS)
    NSWorkspace.shared.open(url)
    #else
    UIApplication.shared.open(url)
    #endif
}

/// Light, dark, or as the device is set (Settings > Display). The colours
/// follow the appearance of the app, which this sets.
enum Appearance: String, CaseIterable {
    case light, dark, auto

    static let key = "appearance"

    var title: String {
        switch self {
        case .light: "Light"
        case .dark: "Dark"
        case .auto: "Auto"
        }
    }

    /// What was chosen; as the device is set until something is.
    /// Development only: COFFEECAN_APPEARANCE=dark|light comes first.
    static var saved: Appearance {
        if let forced = ProcessInfo.processInfo.environment["COFFEECAN_APPEARANCE"].flatMap(Appearance.init(rawValue:)) { return forced }
        return UserDefaults.standard.string(forKey: key).flatMap(Appearance.init(rawValue:)) ?? .auto
    }

    @MainActor
    static func apply(_ choice: Appearance) {
        #if os(macOS)
        switch choice {
        case .light: NSApplication.shared.appearance = NSAppearance(named: .aqua)
        case .dark: NSApplication.shared.appearance = NSAppearance(named: .darkAqua)
        case .auto: NSApplication.shared.appearance = nil
        }
        #else
        let style: UIUserInterfaceStyle = choice == .light ? .light : choice == .dark ? .dark : .unspecified
        for scene in UIApplication.shared.connectedScenes {
            for window in (scene as? UIWindowScene)?.windows ?? [] { window.overrideUserInterfaceStyle = style }
        }
        #endif
    }
}

extension Color {
    /// A colour that follows the app's appearance.
    init(light: UInt32, dark: UInt32) {
        #if os(macOS)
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
        #else
        func make(_ hex: UInt32) -> UIColor {
            UIColor(
                red: CGFloat((hex >> 16) & 0xFF) / 255,
                green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255,
                alpha: 1
            )
        }
        self.init(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark ? make(dark) : make(light)
        })
        #endif
    }
}

/// The look of the app: its paper, its ink, its accent and its type (Isaac, 2026-12-06, to get away from the plain
/// look every such app has). A look changes colour and type only, never where things are.
///
/// - Tin, after the tin in the logo: warm paper, espresso ink, the label's amber for the one filled button, and a
///   serif for figures and titles.
/// - Paper: the neutral look the app had before.
/// - Ledger: the faintly green paper of an accounts book, green-black ink, a deep green button, the serif again.
/// - Slate: cooler and plainer, blue-grey paper and ink, a steel-blue button, no serif.
///
/// Everybody starts on Tin. COFFEECAN_LOOK=tin|paper|ledger|slate forces one for a development run.
enum Look: String, CaseIterable {
    case tin, paper, ledger, slate

    static let key = "look"

    var title: String {
        switch self {
        case .tin: "Tin"
        case .paper: "Paper"
        case .ledger: "Ledger"
        case .slate: "Slate"
        }
    }

    /// Whether figures and titles are set in the serif.
    var serif: Bool { self == .tin || self == .ledger }

    /// A look's colours, each for light and for dark.
    struct Palette {
        let background, surface, line, text, muted, faint, accent, onAccent: (UInt32, UInt32)
    }

    var palette: Palette {
        switch self {
        case .tin:
            Palette(background: (0xFAF6EE, 0x15110D), surface: (0xF1EADD, 0x221C16), line: (0xE5DCCB, 0x322A21),
                    text: (0x24160C, 0xF5EEE2), muted: (0x85786A, 0x9E9284), faint: (0xBFB3A1, 0x5F5549),
                    accent: (0xF0A818, 0xF0A818), onAccent: (0x24160C, 0x24160C))
        case .paper:
            Palette(background: (0xFCFCFB, 0x0E0E0F), surface: (0xF2F2F0, 0x1B1B1D), line: (0xE7E7E4, 0x29292C),
                    text: (0x111112, 0xF3F3F2), muted: (0x85857F, 0x8E8E93), faint: (0xB9B9B3, 0x55555A),
                    accent: (0x111112, 0xF3F3F2), onAccent: (0xFCFCFB, 0x0E0E0F))
        case .ledger:
            Palette(background: (0xF4F7F1, 0x0F1512), surface: (0xE8EEE3, 0x19211C), line: (0xD7E0D1, 0x27322B),
                    text: (0x14201A, 0xEAF1EA), muted: (0x6F7D72, 0x8B998E), faint: (0xAEB9AE, 0x4E5A51),
                    accent: (0x1E5B40, 0x7FC8A0), onAccent: (0xF4F7F1, 0x0F1512))
        case .slate:
            Palette(background: (0xF6F8FA, 0x0D1117), surface: (0xEBEEF2, 0x161B22), line: (0xDCE1E7, 0x242B35),
                    text: (0x10151C, 0xE6EDF3), muted: (0x6B7684, 0x8B98A8), faint: (0xAAB3BF, 0x4B5563),
                    accent: (0x3B5B7A, 0x8FB4D9), onAccent: (0xFFFFFF, 0x0D1117))
        }
    }

    static var saved: Look {
        if let forced = ProcessInfo.processInfo.environment["COFFEECAN_LOOK"].flatMap(Look.init(rawValue:)) { return forced }
        if let kept = UserDefaults.standard.string(forKey: key).flatMap(Look.init(rawValue:)) { return kept }
        return .tin
    }

    /// The look on screen. Set through `AppModel.look`, which draws everything again.
    nonisolated(unsafe) static var current = Look.saved
}

enum Ink {
    private static func ink(_ pair: (UInt32, UInt32)) -> Color { Color(light: pair.0, dark: pair.1) }
    private static var palette: Look.Palette { Look.current.palette }

    static var background: Color { ink(palette.background) }
    /// Hovered rows, fields, selected tabs.
    static var surface: Color { ink(palette.surface) }
    static var line: Color { ink(palette.line) }
    static var text: Color { ink(palette.text) }
    static var muted: Color { ink(palette.muted) }
    static var faint: Color { ink(palette.faint) }
    static var up: Color { Color(light: 0x15803D, dark: 0x4ADE80) }
    static var down: Color { Color(light: 0xC2410C, dark: 0xFB923C) }
    static var alert: Color { Color(light: 0xB91C1C, dark: 0xF87171) }
    /// The one filled button, and what is written on it.
    static var accent: Color { ink(palette.accent) }
    static var onAccent: Color { ink(palette.onAccent) }

    static func change(_ value: Double?) -> Color {
        guard let value, abs(value) >= 0.5 else { return muted }
        return value > 0 ? up : down
    }
}

extension Font {
    /// The system font at a size chosen for the Mac. Text is a little larger
    /// on a phone, which is held further from a finger than a pointer is.
    static func ui(size: CGFloat, weight: Font.Weight = .regular, design: Font.Design = .default) -> Font {
        // In Tin and Ledger, figures and titles are set in the system's serif; everything smaller stays as it was.
        let design = design == .default && size >= 20 && Look.current.serif ? Font.Design.serif : design
        return .system(size: Device.phone && size < 20 ? size * 1.1 : size, weight: weight, design: design)
    }

    /// Small uppercase labels above figures and sections.
    static var label: Font { Font.ui(size: 11, weight: .medium) }
    static var body13: Font { Font.ui(size: 13) }
    static var body14: Font { Font.ui(size: 14) }
    static var figure: Font { Font.ui(size: 14).monospacedDigit() }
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
            .font(.ui(size: 13, weight: .medium))
            .lineLimit(1)
            .fixedSize(horizontal: Device.phone, vertical: false)
            .foregroundStyle(Ink.onAccent)
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(Capsule().fill(Ink.accent))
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
            .font(.ui(size: 13, weight: .medium))
            // On a phone a button's name is never broken or cut short.
            .lineLimit(Device.phone ? 1 : nil)
            .fixedSize(horizontal: Device.phone, vertical: false)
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
    /// Picked, but not the whole of it (an asset type with a subtype left out): outlined, not filled.
    var partial = false
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(.ui(size: 12, weight: .medium))
                .foregroundStyle(partial ? Ink.text : selected ? Ink.background : (hovering ? Ink.text : Ink.muted))
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(Capsule().fill(partial ? .clear : selected ? Ink.text : (hovering ? Ink.surface : .clear)))
                .overlay(Capsule().strokeBorder(partial ? Ink.text : selected ? .clear : Ink.line, lineWidth: partial ? 1.5 : 1))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

/// A row of text tabs; the selected one sits on a flat pill.
/// A box to find holdings by: a name, a symbol, an account, an owner, a kind (Isaac, 2026-12-04: on the Overview
/// and on Performance).
struct SearchBox: View {
    @Binding var text: String
    var prompt = "Search holdings"

    var body: some View {
        HStack(spacing: 6) {
            Field(label: "", text: $text, prompt: prompt)
            if !text.isEmpty {
                Button { text = "" } label: {
                    Image(systemName: "xmark").font(.ui(size: 10, weight: .bold)).foregroundStyle(Ink.muted)
                        .frame(width: 24, height: 24).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Clear the search")
            }
        }
        .frame(maxWidth: Device.phone ? .infinity : 260)
    }
}

/// What the rows are grouped by: the choice made, and the others one tap away (Isaac, 2026-12-04: a row of seven
/// was too long on a phone and need not be on show all the time; the same on every page and every device).
struct GroupBy<Value: Hashable>: View {
    let options: [(Value, String)]
    @Binding var selection: Value
    /// COFFEECAN_GROUPBY=open shows the choices from the start, for a look at them.
    @State private var open = ProcessInfo.processInfo.environment["COFFEECAN_GROUPBY"] == "open"

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button { open.toggle() } label: {
                HStack(spacing: 8) {
                    Text("Grouped by").font(.body13).foregroundStyle(Ink.faint)
                    HStack(spacing: 6) {
                        Text(options.first { $0.0 == selection }?.1 ?? "")
                            .font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                        Image(systemName: open ? "chevron.up" : "chevron.down")
                            .font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.muted)
                    }
                    .padding(.horizontal, 11)
                    .padding(.vertical, 6)
                    .background(Capsule().fill(Ink.surface))
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if open {
                Flow(spacing: 5) {
                    ForEach(options, id: \.0) { value, title in
                        Chip(title: title, selected: value == selection) {
                            selection = value
                            open = false
                        }
                    }
                }
            }
        }
    }
}

struct Tabs<Value: Hashable>: View {
    let options: [(Value, String)]
    @Binding var selection: Value

    var body: some View {
        if Device.phone {
            // When the row is wider than the phone, it slides.
            ViewThatFits(in: .horizontal) {
                row
                ScrollView(.horizontal) { row }.scrollIndicators(.never)
            }
        } else {
            row
        }
    }

    private var row: some View {
        HStack(spacing: 2) {
            ForEach(options, id: \.0) { value, title in
                Button {
                    selection = value
                } label: {
                    Text(title)
                        .font(.ui(size: 13, weight: .medium))
                        .foregroundStyle(selection == value ? Ink.text : Ink.muted)
                        .lineLimit(1)
                        .fixedSize()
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

/// On a phone: the keyboard that suits the field, and no corrections.
private struct PhoneKeyboard: ViewModifier {
    let kind: FieldKind
    let uppercase: Bool

    func body(content: Content) -> some View {
        #if os(iOS)
        content
            .keyboardType(kind == .text ? .default : .numbersAndPunctuation)
            .textInputAutocapitalization(uppercase ? .characters : (kind == .text ? .sentences : .never))
            .autocorrectionDisabled()
            .submitLabel(.done)
        #else
        content
        #endif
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
    /// Takes the cursor as it comes on screen.
    var autofocus = false
    /// The form was refused over this field: outlined in red until it is put right.
    var wrong = false
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !label.isEmpty { Eyebrow(label) }
            TextField("", text: $text, prompt: Text(prompt).foregroundStyle(Ink.faint))
                .textFieldStyle(.plain)
                .modifier(PhoneKeyboard(kind: kind, uppercase: uppercase))
                .font(monospaced ? .ui(size: 13, design: .monospaced) : .ui(size: 14))
                .foregroundStyle(Ink.text)
                .focused($focused)
                .onAppear { if autofocus { focused = true } }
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
                .padding(.leading, 11)
                .padding(.trailing, kind == .date ? 34 : 11)
                .padding(.vertical, 9)
                .overlay(alignment: .trailing) { if kind == .date { DatePick(text: $text) } }
                .background(RoundedRectangle(cornerRadius: 8).fill(focused ? Ink.background : Ink.surface))
                // What cannot be read is outlined in red, focused or not.
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(
                    wrong || kind.refuses(text) ? Ink.alert : (focused ? Ink.text : .clear), lineWidth: wrong || kind.refuses(text) ? 1.5 : 1))
        }
    }
}

/// A field for a few lines of the user's own words: it grows with what is typed, and keeps its line breaks.
struct NotesField: View {
    let label: String
    @Binding var text: String
    var prompt = ""
    /// Most characters the field takes.
    var limit: Int?
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !label.isEmpty { Eyebrow(label) }
            TextField("", text: $text, prompt: Text(prompt).foregroundStyle(Ink.faint), axis: .vertical)
                .textFieldStyle(.plain)
                .lineLimit(3...12)
                .font(.ui(size: 14))
                .lineSpacing(3)
                .foregroundStyle(Ink.text)
                .focused($focused)
                .onChange(of: text) {
                    if let limit, text.count > limit { text = String(text.prefix(limit)) }
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 9)
                .background(RoundedRectangle(cornerRadius: 8).fill(focused ? Ink.background : Ink.surface))
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(focused ? Ink.text : .clear, lineWidth: 1))
        }
    }
}

/// How a page's figures are worked out, opened from "How this is calculated": one paragraph to a point, set apart
/// from the next, and no wider than reads well.
struct MethodNotes: View {
    let lines: [String]

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ForEach(lines, id: \.self) { line in
                Text(line).font(.body13).lineSpacing(3).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: 640, alignment: .leading)
        .padding(.top, 6).padding(.bottom, 4)
    }
}

/// The calendar at the end of a date field: picks a day in place of typing it.
/// The field stays a text field, so a date can still be typed or pasted.
private struct DatePick: View {
    @Binding var text: String
    @State private var open = false
    @State private var day = Date()

    var body: some View {
        Button {
            day = Dates.parse(text) ?? Date()
            open = true
        } label: {
            Image(systemName: "calendar").font(.ui(size: 13)).foregroundStyle(Ink.muted)
                .frame(width: 34, height: 30).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help("Pick a date")
        .popover(isPresented: $open) {
            VStack(alignment: .trailing, spacing: 6) {
                // Its own binding: a press on the day already shown (today, in an empty field) changes nothing,
                // and still has to count as the choice.
                DatePicker("", selection: Binding(get: { day }, set: { picked($0) }), displayedComponents: .date)
                    .datePickerStyle(.graphical).labelsHidden().tint(Ink.text)
                #if os(iOS)
                Button("Done") { picked(day); open = false }.font(.ui(size: 15, weight: .semibold)).foregroundStyle(Ink.text).buttonStyle(.plain)
                    .padding(.horizontal, 8).padding(.bottom, 4)
                #endif
            }
            .padding(12)
            #if os(iOS)
            .frame(minWidth: 320)
            .presentationCompactAdaptation(.popover)
            #endif
        }
    }

    /// The Mac closes on a press; a phone stays open, for the month and year to be changed, until Done.
    private func picked(_ date: Date) {
        day = date
        text = Dates.show(Dates.iso(date))
        #if os(macOS)
        open = false
        #endif
    }
}

/// The figures under a page's headline: in a row on the Mac, two by two on
/// a phone.
struct Stats<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        if Device.phone {
            LazyVGrid(columns: [GridItem(.flexible(), alignment: .topLeading), GridItem(.flexible(), alignment: .topLeading)],
                      alignment: .leading, spacing: 16) { content }
        } else {
            HStack(alignment: .top, spacing: 34) { content }
        }
    }
}

/// A small figure with its name over it, for a phone's rows, where a table's
/// columns do not fit and the figures go under the name instead.
struct Mini: View {
    let label: String
    let value: String
    var color = Ink.text

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).font(.ui(size: 10)).foregroundStyle(Ink.faint)
            Text(value).font(.ui(size: 12)).monospacedDigit().foregroundStyle(color)
        }
        .lineLimit(1).minimumScaleFactor(0.8)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The clear layer over a chart that says where along it the pointer is, or
/// a finger that was held and then slid: a plain drag scrolls the page.
struct Scrub: View {
    /// Told the x position, in the layer's own space.
    let pick: (CGFloat) -> Void
    let end: () -> Void

    var body: some View {
        Rectangle().fill(.clear).contentShape(Rectangle())
            .onContinuousHover { phase in
                switch phase {
                case .active(let location): pick(location.x)
                case .ended: end()
                }
            }
            .gesture(LongPressGesture(minimumDuration: 0.2)
                .sequenced(before: DragGesture(minimumDistance: 0))
                .onChanged { value in
                    if case .second(true, let drag?) = value { pick(drag.location.x) }
                }
                .onEnded { _ in end() }, including: Device.touch ? .all : .subviews)
    }
}

/// A row of a list: its controls sit beside its text on the Mac, and on a
/// line of their own underneath on a phone, where both do not fit across.
struct Row<Lead: View, Controls: View>: View {
    var spacing: CGFloat = 12
    /// How far the phone's second line is set in, to sit under the text.
    var inset: CGFloat = 0
    @ViewBuilder let lead: Lead
    @ViewBuilder let controls: Controls

    var body: some View {
        if Device.phone {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: spacing) { lead; Spacer(minLength: 0) }
                HStack(spacing: spacing) { controls; Spacer(minLength: 0) }.padding(.leading, inset)
            }
        } else {
            HStack(spacing: spacing) { lead; Spacer(minLength: 12); controls }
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
    static let dots = "•••"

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

    /// A day short enough for the foot of a chart, by how long the chart is: "3 Dec" within about two months,
    /// "Dec 2026" within about three years, "2026" beyond.
    static func axisDate(_ date: Date, days: Double) -> String {
        if days <= 62 { return date.formatted(.dateTime.day().month(.abbreviated)) }
        if days <= 1100 { return date.formatted(.dateTime.month(.abbreviated).year()) }
        return date.formatted(.dateTime.year())
    }

    /// An amount short enough for a chart's scale: 850, 1.2k, 45k, 1.3M.
    /// Empty while balances are hidden.
    static func scale(_ value: Double) -> String {
        if hidden { return "" }
        return openScale(value)
    }

    /// The same for a price, which is nobody's secret: shown even while balances are hidden, and with its
    /// decimals when it is small (74.5, 1.05).
    static func openScale(_ value: Double) -> String {
        let size = abs(value)
        let short: (Double, String) -> String = { divided, unit in
            // Two decimals under ten and one under a hundred, so that neighbouring marks of a narrow scale differ:
            // 1.25M and 1.3M, 17.5k and 18k (the second pair once both read "18k").
            "\(divided.formatted(.number.precision(.fractionLength(abs(divided) < 10 ? 0...2 : abs(divided) < 100 ? 0...1 : 0...0))))\(unit)"
        }
        if size >= 1_000_000 { return short(value / 1_000_000, "M") }
        if size >= 1_000 { return short(value / 1_000, "k") }
        return value.formatted(.number.precision(.fractionLength(0...2)))
    }

    /// "$" for USD and the like; the code itself where the currency has no sign.
    static func sign(_ code: String) -> String {
        let formatter = NumberFormatter()
        formatter.locale = Locale(identifier: "en_US")
        formatter.numberStyle = .currency
        formatter.currencyCode = code
        return formatter.currencySymbol ?? code
    }

    static func price(_ value: Double?, _ currency: String) -> String {
        guard let value else { return "–" }
        return "\(value.formatted(.number.precision(.fractionLength(2)))) \(currency)"
    }
}

/// Sign in with Google, as Google's branding guidelines draw it: their dark
/// button, with the "G" in its own colours.
struct GoogleButton: View {
    let waiting: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                GoogleMark().frame(width: 18, height: 18)
                Text(waiting ? "Waiting for your browser" : "Sign in with Google")
                    .font(.ui(size: 14, weight: .medium))
                    .foregroundStyle(Color(red: 0.89, green: 0.89, blue: 0.89))
            }
            .padding(.leading, 14).padding(.trailing, 18).padding(.vertical, 11)
            .background(Capsule().fill(Color(red: 0.075, green: 0.075, blue: 0.078)))
            .overlay(Capsule().strokeBorder(Color(red: 0.557, green: 0.569, blue: 0.561), lineWidth: 1))
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .disabled(waiting)
    }
}

/// Google's "G": four shapes in a 48-point square, as Google publishes them.
struct GoogleMark: View {
    private static let parts: [(Color, String)] = [
        (Color(red: 0.918, green: 0.263, blue: 0.208), "M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"),
        (Color(red: 0.259, green: 0.522, blue: 0.957), "M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"),
        (Color(red: 0.984, green: 0.737, blue: 0.020), "M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"),
        (Color(red: 0.204, green: 0.659, blue: 0.325), "M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"),
    ]

    var body: some View {
        Canvas { context, size in
            let scale = min(size.width, size.height) / 48
            for (color, drawing) in Self.parts {
                context.fill(Self.path(drawing).applying(CGAffineTransform(scaleX: scale, y: scale)), with: .color(color))
            }
        }
        .accessibilityHidden(true)
    }

    /// Reads the handful of SVG path commands these shapes use.
    static func path(_ drawing: String) -> Path {
        var numbers: [CGFloat] = []
        var commands: [(Character, [CGFloat])] = []
        var command: Character?
        var token = ""
        func flush() {
            if !token.isEmpty, let value = Double(token) { numbers.append(CGFloat(value)) }
            token = ""
        }
        for character in drawing {
            if character.isLetter {
                flush()
                if let command { commands.append((command, numbers)) }
                command = character
                numbers = []
            } else if character == "-" {
                flush()
                token = "-"
            } else if character == "." {
                // A second point starts a new number: ".15-.38" and "1.5.2".
                if token.contains(".") { flush() }
                token.append(character)
            } else if character == " " || character == "," {
                flush()
            } else {
                token.append(character)
            }
        }
        flush()
        if let command { commands.append((command, numbers)) }

        var path = Path()
        var at = CGPoint.zero
        var handle = CGPoint.zero
        for (command, values) in commands {
            let relative = command.isLowercase
            func point(_ x: CGFloat, _ y: CGFloat) -> CGPoint { relative ? CGPoint(x: at.x + x, y: at.y + y) : CGPoint(x: x, y: y) }
            switch Character(command.lowercased()) {
            case "m":
                at = point(values[0], values[1]); path.move(to: at); handle = at
            case "l":
                for i in stride(from: 0, to: values.count - 1, by: 2) { at = point(values[i], values[i + 1]); path.addLine(to: at) }
                handle = at
            case "h":
                for x in values { at = CGPoint(x: relative ? at.x + x : x, y: at.y); path.addLine(to: at) }
                handle = at
            case "v":
                for y in values { at = CGPoint(x: at.x, y: relative ? at.y + y : y); path.addLine(to: at) }
                handle = at
            case "c":
                for i in stride(from: 0, to: values.count - 5, by: 6) {
                    let one = point(values[i], values[i + 1]), two = point(values[i + 2], values[i + 3]), end = point(values[i + 4], values[i + 5])
                    path.addCurve(to: end, control1: one, control2: two)
                    handle = two; at = end
                }
            case "s":
                for i in stride(from: 0, to: values.count - 3, by: 4) {
                    let one = CGPoint(x: 2 * at.x - handle.x, y: 2 * at.y - handle.y)
                    let two = point(values[i], values[i + 1]), end = point(values[i + 2], values[i + 3])
                    path.addCurve(to: end, control1: one, control2: two)
                    handle = two; at = end
                }
            case "z":
                path.closeSubpath()
            default:
                break
            }
        }
        return path
    }
}

extension View {
    /// A few days along the foot of a chart of days (Isaac, 2026-12-05: sparse, so that they do not distract):
    /// three on a phone, four elsewhere, faint, with no lines of their own.
    func dateAxis(from first: Date?, to last: Date?) -> some View {
        let days = (last ?? Date()).timeIntervalSince(first ?? Date()) / 86_400
        return chartXAxis {
            AxisMarks(preset: .aligned, values: .automatic(desiredCount: Device.phone ? 3 : 4)) { value in
                AxisValueLabel {
                    if let date = value.as(Date.self) {
                        Text(Format.axisDate(date, days: days)).font(.ui(size: 10)).foregroundStyle(Ink.faint)
                    }
                }
            }
        }
    }
}

/// The small grey line under a row's title. Where the title is a symbol, the holding's name leads the line and
/// is what gets cut short, never what follows it.
struct Under: View {
    var name: String?
    let rest: String
    var size: CGFloat = 12
    var lines = 1
    var color: Color = Ink.muted

    var body: some View {
        if let name, !name.isEmpty {
            if rest.isEmpty {
                Text(name).font(.ui(size: size)).foregroundStyle(color).lineLimit(1)
            } else if rest.count <= 44 {
                NameThenRest {
                    Text(name).lineLimit(1).truncationMode(.tail)
                    Text("  ·  " + rest).lineLimit(1)
                }
                .font(.ui(size: size)).monospacedDigit().foregroundStyle(color)
            } else {
                VStack(alignment: .leading, spacing: 2) {
                    Text(name).lineLimit(1)
                    Text(rest).lineLimit(lines).multilineTextAlignment(.leading)
                }
                .font(.ui(size: size)).monospacedDigit().foregroundStyle(color)
            }
        } else if !rest.isEmpty {
            Text(rest).font(.ui(size: size)).monospacedDigit().foregroundStyle(color)
                .lineLimit(lines).multilineTextAlignment(.leading)
        }
    }
}

/// A name and what follows it on one line. What follows is whole wherever the line has room for it beside a
/// fair part of the name; in a narrow column it has at most six tenths, so the name is never cut to nothing
/// (Isaac, 2026-12-06: on Income only the dot between them was left).
private struct NameThenRest: Layout {
    private func widths(_ subviews: Subviews, in width: CGFloat?) -> (CGFloat, CGFloat) {
        guard subviews.count == 2 else { return (0, 0) }
        let name = subviews[0].sizeThatFits(.unspecified).width
        let rest = subviews[1].sizeThatFits(.unspecified).width
        guard let width, width.isFinite, name + rest > width else { return (name, rest) }
        let forRest = min(rest, max(width * 0.6, width - name))
        return (max(0, width - forRest), forRest)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let (name, rest) = widths(subviews, in: proposal.width)
        let height = subviews.map { $0.sizeThatFits(.unspecified).height }.max() ?? 0
        return CGSize(width: name + rest, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 2 else { return }
        let (name, rest) = widths(subviews, in: bounds.width)
        subviews[0].place(at: CGPoint(x: bounds.minX, y: bounds.minY), proposal: ProposedViewSize(width: name, height: bounds.height))
        subviews[1].place(at: CGPoint(x: bounds.minX + name, y: bounds.minY), proposal: ProposedViewSize(width: rest, height: bounds.height))
    }
}


/// A small tile for a holding, in place of a company's logo (Isaac, 2026-12-05: no logos are looked up, since any
/// lookup would say which symbols somebody holds): one or two letters of its symbol, or a glyph for what has none
/// (a house, a bank, a document). In a soft tint picked from the holding's key (Isaac, 2026-12-06, of the two
/// mocked: "the colors are not too strong and don't steal the view"). The same holding always gets the same tile,
/// on every device: HoldingTile in Chart.kt picks alike.
struct HoldingTile: View {
    let holding: HoldingView
    let size: CGFloat

    /// The symbol without its exchange ("LON:ABC" is ABC), where the holding goes by one.
    private var letters: String? {
        guard holding.symbolLeads || holding.priceSource == "ticker" else { return nil }
        // Gold entered by weight goes by the price of gold, which is no name for it: it gets its glyph.
        if bullion { return nil }
        // A well-known coin goes by its own sign (the core says which).
        if let sign = tileCoinSign(key: holding.key, assetType: holding.assetType) { return sign }
        let symbol = holding.key.split(separator: ":").last.map(String.init) ?? holding.key
        let plain = symbol.filter { $0.isLetter || $0.isNumber }
        return plain.isEmpty ? nil : String(plain.prefix(2)).uppercased()
    }

    /// Physical gold: kept on the symbol of the price of gold, whatever its asset type is called.
    private var bullion: Bool { holding.key.caseInsensitiveCompare(goldSymbol) == .orderedSame }

    /// What stands for a holding with no symbol, by what it is: the core says which glyph (tiles.rs), so that
    /// every device shows the same; here it is given its picture.
    private var glyph: String {
        if bullion { return "gold" }
        return switch tileGlyph(assetType: holding.assetType, subtype: holding.subtype, name: holding.name, debt: holding.debt) {
        case "card": "creditcard"
        case "house": "house"
        case "bank": "building.columns"
        case "note": "banknote"
        case "gold": "gold"
        case "paper": "doc.text"
        case "case": "briefcase"
        case "coin": "bitcoinsign"
        case "car": "car"
        case "bike": "bicycle"
        case "boat": "sailboat"
        case "watch": "watch.analog"
        case "gem": "diamond"
        case "bag": "handbag"
        case "art": "photo.artframe"
        case "sofa": "sofa"
        case "wine": "wineglass"
        case "music": "guitars"
        case "camera": "camera"
        case "computer": "laptopcomputer"
        case "tag": "tag"
        default: "circle.grid.2x2"
        }
    }

    private var hue: Color {
        // Gold is the colour of gold.
        if bullion { return Hues.yellow }
        // A plain sum of the characters: the same on every launch and every device.
        let sum = holding.key.unicodeScalars.reduce(0) { ($0 &+ Int($1.value) &* 31) % 9973 }
        return Hues.order[sum % Hues.order.count]
    }

    var body: some View {
        Group {
            if let letters {
                // One sign (a coin's) stands larger than two letters.
                Text(letters).font(.system(size: size * (letters.count == 1 ? 0.52 : 0.38), weight: .semibold))
            } else if glyph == "gold" {
                // A bar of gold, drawn: the system has no picture of one.
                GoldBar().stroke(style: StrokeStyle(lineWidth: size * 0.05, lineCap: .round, lineJoin: .round))
                    .frame(width: size * 0.5, height: size * 0.5)
            } else {
                Image(systemName: glyph).font(.system(size: size * 0.42, weight: .medium))
            }
        }
        .foregroundStyle(hue)
        .frame(width: size, height: size)
        .background(RoundedRectangle(cornerRadius: size * 0.28).fill(hue.opacity(0.14)))
    }
}


/// The tile of a kind of holding, where there is no holding yet (the first question of the add form): the glyph a
/// holding of that kind would get, or a sign, in grey (Isaac, 2026-12-11: "grey is fine").
struct KindTile: View {
    /// An SF Symbol's name, "gold" for the bar of gold, or, with `sign`, a character or two.
    let glyph: String
    var sign = false
    let size: CGFloat

    var body: some View {
        Group {
            if sign {
                Text(glyph).font(.system(size: size * (glyph.count == 1 ? 0.52 : 0.38), weight: .semibold))
            } else if glyph == "gold" {
                GoldBar().stroke(style: StrokeStyle(lineWidth: size * 0.05, lineCap: .round, lineJoin: .round))
                    .frame(width: size * 0.5, height: size * 0.5)
            } else {
                Image(systemName: glyph).font(.system(size: size * 0.42, weight: .medium))
            }
        }
        .foregroundStyle(Ink.muted)
        .frame(width: size, height: size)
        .background(RoundedRectangle(cornerRadius: size * 0.28).fill(Ink.muted.opacity(0.12)))
    }
}

/// A small picture of a look, to choose it by: its paper, a figure in its type, a few lines in its inks and its
/// button, with its name under it. Drawn in the look's own colours, whichever look the app is in.
struct LookPreview: View {
    let look: Look
    let selected: Bool
    let action: () -> Void
    @State private var hovering = false

    private func ink(_ pair: (UInt32, UInt32)) -> Color { Color(light: pair.0, dark: pair.1) }

    var body: some View {
        let palette = look.palette
        Button(action: action) {
            VStack(alignment: .leading, spacing: 7) {
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .top) {
                        RoundedRectangle(cornerRadius: 1.5).fill(ink(palette.muted)).frame(width: 34, height: 3)
                        Spacer()
                        Capsule().fill(ink(palette.accent)).frame(width: 30, height: 12)
                    }
                    Text("1,552,644")
                        .font(.system(size: 19, weight: .semibold, design: look.serif ? .serif : .default))
                        .tracking(-0.6).monospacedDigit().foregroundStyle(ink(palette.text)).lineLimit(1)
                        .padding(.top, 5)
                    Text("+624,510").font(.system(size: 9, weight: .medium)).monospacedDigit().foregroundStyle(Ink.up)
                        .padding(.top, 1)
                    Spacer(minLength: 5)
                    VStack(spacing: 5) {
                        ForEach(0..<2, id: \.self) { row in
                            Rectangle().fill(ink(palette.line)).frame(height: 1)
                            HStack(spacing: 6) {
                                RoundedRectangle(cornerRadius: 3).fill(ink(palette.surface)).frame(width: 11, height: 11)
                                RoundedRectangle(cornerRadius: 1.5).fill(ink(palette.text)).frame(width: row == 0 ? 42 : 56, height: 3)
                                Spacer()
                                RoundedRectangle(cornerRadius: 1.5).fill(ink(palette.muted)).frame(width: 26, height: 3)
                            }
                        }
                    }
                }
                .padding(11)
                .frame(width: 148, height: 108, alignment: .topLeading)
                .background(RoundedRectangle(cornerRadius: 10).fill(ink(palette.background)))
                .clipShape(RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(selected ? Ink.text : Ink.line, lineWidth: selected ? 2 : 1))
                HStack(spacing: 5) {
                    Text(look.title).font(.ui(size: 12, weight: .medium)).foregroundStyle(selected || hovering ? Ink.text : Ink.muted)
                    if selected { Image(systemName: "checkmark").font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.text) }
                }
                .padding(.leading, 2)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}


/// On a phone the search and the grouping share one line (Isaac, 2026-12-06): the grouping with a magnifying glass at
/// its end; a tap on the glass puts the search box there in its place, across the whole width, until it is closed.
struct FindOrGroup<Grouping: View>: View {
    @Binding var text: String
    var prompt = "Search holdings"
    @ViewBuilder let grouping: Grouping
    @State private var searching = false

    var body: some View {
        if searching || !text.isEmpty {
            HStack(spacing: 6) {
                Field(label: "", text: $text, prompt: prompt, autofocus: searching)
                Button {
                    text = ""
                    searching = false
                } label: {
                    Image(systemName: "xmark").font(.ui(size: 12, weight: .bold)).foregroundStyle(Ink.muted)
                        .frame(width: 36, height: 36).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        } else {
            HStack(alignment: .top, spacing: 8) {
                grouping
                Spacer(minLength: 0)
                Button { searching = true } label: {
                    Image(systemName: "magnifyingglass").font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.muted)
                        .frame(width: 36, height: 32).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
    }
}


/// A bar of gold seen from the front: wider at its foot, with the line of its stamp. As Android draws it.
private struct GoldBar: Shape {
    func path(in rect: CGRect) -> Path {
        func point(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * rect.width, y: rect.minY + y * rect.height) }
        var path = Path()
        path.move(to: point(0.24, 0.32))
        path.addLine(to: point(0.76, 0.32))
        path.addLine(to: point(0.94, 0.78))
        path.addLine(to: point(0.06, 0.78))
        path.closeSubpath()
        path.move(to: point(0.34, 0.55))
        path.addLine(to: point(0.66, 0.55))
        return path
    }
}

// MARK: Steps, panels and the coin

/// Where a run of steps stands (the import's): a numbered dot and a name for each, the one in hand filled, those
/// done ticked. On a phone only the step in hand has its name.
struct StepTrail: View {
    let names: [String]
    /// The step in hand, from 0; `names.count` when all are done.
    let current: Int

    var body: some View {
        HStack(spacing: Device.phone ? 6 : 10) {
            ForEach(Array(names.enumerated()), id: \.offset) { at, name in
                if at > 0 {
                    Rectangle().fill(at <= current ? Ink.text : Ink.line).frame(width: Device.phone ? 14 : 28, height: 1)
                }
                HStack(spacing: 7) {
                    ZStack {
                        Circle().fill(at == current ? Ink.accent : at < current ? Ink.text : .clear)
                        Circle().strokeBorder(at == current ? Ink.accent : at < current ? Ink.text : Ink.line, lineWidth: 1.2)
                        if at < current {
                            Image(systemName: "checkmark").font(.system(size: 10, weight: .bold)).foregroundStyle(Ink.background)
                        } else {
                            Text("\(at + 1)").font(.system(size: 12, weight: .semibold))
                                .foregroundStyle(at == current ? Ink.onAccent : Ink.muted)
                        }
                    }
                    .frame(width: 24, height: 24)
                    if !Device.phone || at == current {
                        Text(name).font(.ui(size: 13, weight: at == current ? .semibold : .regular))
                            .foregroundStyle(at <= current ? Ink.text : Ink.muted).lineLimit(1)
                    }
                }
            }
        }
    }
}

extension View {
    /// A part of a form with an outline of its own, so that a long page reads as pieces.
    func panel() -> some View {
        self
            .padding(Device.phone ? 16 : 22)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 14).fill(Ink.surface.opacity(0.45)))
            .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(Ink.line, lineWidth: 1))
    }
}

/// The mark with a coin dropping into its slot, over and over: what stands on the screen while something long is
/// written (Isaac, 2026-12-08, for the import). Still where the device asks for less motion.
struct CoinDrop: View {
    let size: CGFloat
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.colorScheme) private var scheme

    /// Where things are in the mark, as shares of its side: the front edge of the slot, the slot's middle and the
    /// coin's width (measured on the masters).
    private static let slot = 0.158, middle = 0.508, coin = 0.255, headroom = 0.42
    private static let period = 1.25

    var body: some View {
        TimelineView(.animation(paused: still)) { moment in
            let turn = still ? 0.99 : moment.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: Self.period) / Self.period
            // It falls for the first six tenths of a turn, faster as it goes, and the can gives a little as it lands.
            let fall = min(turn / 0.6, 1)
            let landed = max(0, min((turn - 0.5) / 0.22, 1))
            let top = size * Self.headroom
            let width = size * Self.coin
            let from = -width / 2, to = top + size * Self.slot + width / 2 + 2
            let y = from + (to - from) * fall * fall
            ZStack(alignment: .bottom) {
                // The can with an empty slot; the mark as it is where that picture is missing.
                Group {
                    if let can = Brand.can(dark: scheme == .dark) {
                        can.resizable().interpolation(.high).scaledToFit().frame(width: size, height: size)
                    } else {
                        BrandMark(size: size)
                    }
                }
                .offset(y: size * 0.012 * sin(.pi * landed))
                // The coin, seen down to the front edge of the slot and no further.
                Group {
                    if let coin = Brand.coin {
                        coin.resizable().interpolation(.high).frame(width: width, height: width)
                    } else {
                        Circle().fill(Color(light: 0xF0B028, dark: 0xF0B028))
                            .overlay(Circle().strokeBorder(Color(light: 0xA9741A, dark: 0xA9741A), lineWidth: max(1, width * 0.045)))
                            .frame(width: width, height: width)
                    }
                }
                .opacity(min(1, fall * 5))
                .position(x: size * Self.middle, y: y)
                .frame(width: size, height: size * (1 + Self.headroom))
                .mask(alignment: .top) { Rectangle().frame(height: top + size * Self.slot) }
                .allowsHitTesting(false)
            }
            .frame(width: size, height: size * (1 + Self.headroom), alignment: .bottom)
        }
        .accessibilityHidden(true)
    }
}

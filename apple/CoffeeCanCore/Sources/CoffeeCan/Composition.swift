// What the portfolio is made of: tiles sized by value, and the same slices
// as a table with their value and share of assets.

import CoffeeCanCore
import SwiftUI

// MARK: Slicing

/// A way to cut the portfolio into slices.
enum Dimension: String, CaseIterable, Identifiable {
    case type = "Asset type"
    case subtype = "Subtype"
    case theme = "Theme"
    case account = "Account"
    case owner = "Owner"
    case tax = "Tax"
    case holding = "Holding"

    var id: String { rawValue }

    /// The ones offered as the first cut. A holding is only a second cut.
    static let primary: [Dimension] = [.type, .subtype, .theme, .account, .owner, .tax]
    /// The ones that can be filtered on.
    static let filters: [Dimension] = [.type, .subtype, .theme, .account, .owner, .tax]

    var title: String { self == .tax ? "Tax treatment" : rawValue }

    /// What to call the slice for things that have no label.
    var unlabelled: String {
        switch self {
        case .type: "No asset type"
        case .subtype: "No subtype"
        case .theme: "No theme"
        case .account, .tax: "Not in an account"
        case .owner: "No owner set"
        case .holding: "Unnamed"
        }
    }
}

/// One piece of a holding: what one owner has of it in one account.
struct Atom {
    let value: Double
    private let labels: [Dimension: String]

    init(holding: HoldingView, position: Position?, value: Double) {
        self.value = value
        var labels: [Dimension: String] = [
            .type: holding.assetType,
            .subtype: holding.subtype,
            .theme: holding.theme,
            .holding: holding.rowTitle,
            .account: position?.account ?? "",
            .owner: position?.owner ?? "",
            .tax: position?.taxTreatment ?? "",
        ]
        for (key, label) in labels {
            let trimmed = label.trimmingCharacters(in: .whitespaces)
            labels[key] = trimmed.isEmpty ? key.unlabelled : trimmed
        }
        self.labels = labels
    }

    /// A sold lot, for the labels it brings to a filter: it is worth nothing now.
    init(sold lot: ClosedLot) {
        self.value = 0
        var labels: [Dimension: String] = [
            .type: lot.assetType, .subtype: lot.subtype, .theme: lot.theme, .holding: lot.name.isEmpty ? lot.holding : lot.name,
            .account: lot.account, .owner: lot.owner, .tax: lot.taxTreatment,
        ]
        for (key, label) in labels {
            let trimmed = label.trimmingCharacters(in: .whitespaces)
            labels[key] = trimmed.isEmpty ? key.unlabelled : trimmed
        }
        self.labels = labels
    }

    func label(_ dimension: Dimension) -> String { labels[dimension] ?? dimension.unlabelled }

    /// Every asset in the view, in pieces. Debts are left out: a tile cannot
    /// be smaller than nothing.
    static func assets(in view: PortfolioView) -> [Atom] {
        var atoms: [Atom] = []
        for holding in view.holdings where !holding.debt {
            let parts = view.positions.filter { $0.holdingId == holding.id }
            if parts.isEmpty {
                if let value = holding.value, value > 0 {
                    atoms.append(Atom(holding: holding, position: nil, value: value))
                }
            } else {
                for part in parts {
                    if let value = part.value, value > 0 {
                        atoms.append(Atom(holding: holding, position: part, value: value))
                    }
                }
            }
        }
        return atoms
    }
}

struct Slice: Identifiable {
    let id: String
    let name: String
    let value: Double
    /// Of everything shown, 0 to 1.
    let share: Double
    let hue: Color
    /// How strongly the tile is filled with its hue.
    let strength: Double
    var children: [Slice] = []

    static func cut(_ atoms: [Atom], by first: Dimension, then second: Dimension?, hues: [String: Color]) -> [Slice] {
        let total = atoms.reduce(0) { $0 + $1.value }
        guard total > 0 else { return [] }
        return groups(atoms, by: first).map { name, members, value in
            let hue = hues[name] ?? Hues.other
            var children: [Slice] = []
            if let second {
                let parts = groups(members, by: second)
                children = parts.enumerated().map { index, part in
                    // Larger parts are filled more strongly, so neighbours differ.
                    let step = parts.count > 1 ? Double(index) / Double(parts.count - 1) : 0
                    return Slice(id: "\(name)/\(part.name)", name: part.name, value: part.value,
                                 share: part.value / total, hue: hue, strength: 0.46 - 0.30 * step)
                }
            }
            return Slice(id: name, name: name, value: value, share: value / total, hue: hue,
                         strength: 0.34, children: children)
        }
    }

    private static func groups(_ atoms: [Atom], by dimension: Dimension) -> [(name: String, members: [Atom], value: Double)] {
        Dictionary(grouping: atoms) { $0.label(dimension) }
            .map { (name: $0.key, members: $0.value, value: $0.value.reduce(0) { $0 + $1.value }) }
            .sorted { $0.value != $1.value ? $0.value > $1.value : $0.name < $1.name }
    }
}

// MARK: Colour

/// The colours of the slices. A slice keeps its colour whatever else is
/// shown or filtered out, and text never wears these: they only fill marks.
enum Hues {
    static let blue = Color(light: 0x2A78D6, dark: 0x3987E5)
    static let orange = Color(light: 0xEB6834, dark: 0xD95926)
    static let aqua = Color(light: 0x1BAF7A, dark: 0x199E70)
    static let yellow = Color(light: 0xEDA100, dark: 0xC98500)
    static let magenta = Color(light: 0xE87BA4, dark: 0xD55181)
    static let green = Color(light: 0x008300, dark: 0x0CA30C)
    static let violet = Color(light: 0x6250D6, dark: 0x9085E9)
    static let red = Color(light: 0xE34948, dark: 0xE66767)
    /// Everything past the eighth slice.
    static let other = Color(light: 0x9A9A94, dark: 0x77777C)

    static let order = [blue, orange, aqua, yellow, magenta, green, violet, red]

    /// The suggested asset types always get the same colour.
    private static let known: [String: Color] = [
        "Stocks": blue, "Real estate": orange, "Bonds": aqua, "Gold": yellow,
        "Private equity": magenta, "Cash": green, "Crypto": violet, "Business ownership": red,
    ]

    /// A colour for each label of a dimension, decided from every label the
    /// portfolio has, not from the ones on screen.
    static func assign(_ labels: Set<String>, for dimension: Dimension) -> [String: Color] {
        var result: [String: Color] = [:]
        var free = order
        if dimension == .type {
            for label in labels {
                if let hue = known[label] {
                    result[label] = hue
                    free.removeAll { $0 == hue }
                }
            }
        }
        for label in labels.sorted() where result[label] == nil {
            result[label] = free.isEmpty ? other : free.removeFirst()
        }
        return result
    }
}

// MARK: Layout

enum Treemap {
    /// Splits `rect` into one rectangle per value, each with an area in
    /// proportion and as close to square as it can be. Values must be
    /// positive and in falling order.
    static func layout(_ values: [Double], in rect: CGRect) -> [CGRect] {
        let total = values.reduce(0, +)
        guard total > 0, rect.width > 0, rect.height > 0 else { return values.map { _ in .zero } }
        let scale = Double(rect.width * rect.height) / total
        let areas = values.map { $0 * scale }
        var result: [CGRect] = []
        var rest = rect
        var index = 0
        while index < areas.count {
            let side = Double(min(rest.width, rest.height))
            var row = [areas[index]]
            var next = index + 1
            while next < areas.count, worst(row + [areas[next]], side) <= worst(row, side) {
                row.append(areas[next])
                next += 1
            }
            let thickness = CGFloat(row.reduce(0, +) / max(side, 0.0001))
            if rest.width >= rest.height {
                // A column down the left edge.
                var y = rest.minY
                for area in row {
                    let height = CGFloat(area) / max(thickness, 0.0001)
                    result.append(CGRect(x: rest.minX, y: y, width: thickness, height: height))
                    y += height
                }
                rest = CGRect(x: rest.minX + thickness, y: rest.minY,
                              width: max(0, rest.width - thickness), height: rest.height)
            } else {
                // A row along the top edge.
                var x = rest.minX
                for area in row {
                    let width = CGFloat(area) / max(thickness, 0.0001)
                    result.append(CGRect(x: x, y: rest.minY, width: width, height: thickness))
                    x += width
                }
                rest = CGRect(x: rest.minX, y: rest.minY + thickness,
                              width: rest.width, height: max(0, rest.height - thickness))
            }
            index = next
        }
        return result
    }

    /// The worst width-to-height ratio in a row laid along `side`.
    private static func worst(_ row: [Double], _ side: Double) -> Double {
        let sum = row.reduce(0, +)
        guard sum > 0, side > 0, let largest = row.max(), let smallest = row.min(), smallest > 0 else { return .infinity }
        return max(side * side * largest / (sum * sum), sum * sum / (side * side * smallest))
    }
}

// MARK: View

struct CompositionView: View {
    /// What is shown: one owner's part when one is picked.
    let view: PortfolioView
    /// The whole portfolio, so colours stay put when the owner changes.
    let whole: PortfolioView
    let edit: (String) -> Void

    @EnvironmentObject private var model: AppModel
    @State private var first = Dimension.type
    @State private var second: Dimension?
    @State private var facets = Facets()
    @State private var filtering = ProcessInfo.processInfo.environment["COFFEECAN_FILTERING"] == "1"
    @State private var hover: String?
    /// The breakdown, or the portfolio against a target plan.
    @State private var showingTargets = false

    var body: some View {
        // Everything is counted at what is owned of it: a property less the
        // mortgage on it.
        let net = atEquity(view: view)
        let loose = unsecuredDebts(view: view)
        let everything = Atom.assets(in: net)
        let chosen = facets.together(Atom.subtypes(of: everything))
        let atoms = everything.filter { atom in chosen.shows(atom.label) }
        let hues = Hues.assign(Set(Atom.assets(in: whole).map { $0.label(first) }), for: first)
        let secured = view.debts - loose
        let slices = Slice.cut(atoms, by: first, then: second, hues: hues)
        let total = atoms.reduce(0) { $0 + $1.value }

        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Eyebrow("Allocation")
                Spacer()
                Tabs(options: [(false, "Breakdown"), (true, "Targets")], selection: $showingTargets)
            }
            if showingTargets {
                TargetsView(view: view, edit: edit).padding(.top, 14)
            } else {
            controls(everything).padding(.top, 14)

            if slices.isEmpty {
                Text(everything.isEmpty ? "Nothing to show yet. Add what you own first." : "Everything is filtered out.")
                    .font(.body14).foregroundStyle(Ink.muted)
                    .frame(maxWidth: .infinity, minHeight: 240)
            } else {
                readout(slices, total: total, name: secured <= 0.5 ? "Assets" : (loose <= 0.5 && atoms.count == everything.count ? "Net worth" : "Assets less debt on them")).padding(.top, 26)
                TreemapView(slices: slices, hover: $hover)
                    .frame(height: 380)
                    .padding(.top, 10)
                    .id(model.hideBalances)
                table(slices).padding(.top, 34).id(model.hideBalances)
                if view.debts > 0 {
                    VStack(alignment: .leading, spacing: 4) {
                        if secured > 0.5 {
                            Text("A property counts at what you own of it: debt of \(Format.money(secured)) \(view.viewCurrency) secured by property is taken off its value.")
                        }
                        if loose > 0.5 {
                            Text("Other debts of \(Format.money(loose)) \(view.viewCurrency) are not in this picture.")
                        }
                    }
                    .font(.body13).foregroundStyle(Ink.muted)
                    .padding(.top, 18)
                    .padding(.leading, Device.rowEdge)
                }
            }
            }
        }
        .onAppear {
            let show = ProcessInfo.processInfo.environment["COFFEECAN_SHOW"]
            if show == "targets" || show == "targetsedit" || show == "rebalance" { showingTargets = true }
            if ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] == "nested" {
                second = .subtype
                filtering = true
            }
            // Development only: COFFEECAN_FILTER="Asset type:Stocks,Crypto" starts narrowed, with the rows closed.
            if let preset = ProcessInfo.processInfo.environment["COFFEECAN_FILTER"]?.split(separator: ":", maxSplits: 1).map(String.init),
               preset.count == 2, let dimension = Dimension.filters.first(where: { $0.rawValue == preset[0] }) {
                for label in preset[1].split(separator: ",") { facets.toggle(dimension, String(label)) }
                filtering = ProcessInfo.processInfo.environment["COFFEECAN_FILTERING"] == "1"
            }
        }
    }

    // MARK: Controls

    private func controls(_ everything: [Atom]) -> some View {
        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                Text("By").font(.body13).foregroundStyle(Ink.faint).frame(width: 34, alignment: .leading)
                Tabs(options: Dimension.primary.map { ($0, $0.rawValue) }, selection: Binding(
                    get: { first },
                    set: { value in
                        first = value
                        if second == value { second = nil }
                    }))
            }
            HStack(spacing: 10) {
                Text("Then").font(.body13).foregroundStyle(Ink.faint).frame(width: 34, alignment: .leading)
                Tabs(options: [(Dimension?.none, "None")]
                    + Dimension.allCases.filter { $0 != first }.map { (Dimension?.some($0), $0.rawValue) },
                     selection: $second)
            }
            FacetFilter(labels: Atom.labels(of: everything), facets: $facets, open: $filtering, subtypes: Atom.subtypes(of: everything))
        }
        .padding(.leading, -11)
        .padding(.leading, 11)
    }

    /// One line above the tiles: the total, or the tile under the pointer.
    /// `name` says what the total is: with debt taken off what it is secured by,
    /// and no other debt, it is the net worth.
    private func readout(_ slices: [Slice], total: Double, name: String) -> some View {
        let all = slices.flatMap { [$0] + $0.children }
        let found = hover.flatMap { id in all.first { $0.id == id } }
        return HStack(alignment: .firstTextBaseline, spacing: 10) {
            if let found {
                Text(found.id.replacingOccurrences(of: "/", with: "  ›  "))
                    .font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                Text("\(Format.money(found.value)) \(view.viewCurrency)").font(.figure).foregroundStyle(Ink.text)
                    .lineLimit(1).fixedSize()
                Text(Format.share(found.share)).font(.figure).foregroundStyle(Ink.muted).lineLimit(1).fixedSize()
            } else {
                Text(name).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                Text("\(Format.money(total)) \(view.viewCurrency)").font(.figure).foregroundStyle(Ink.text)
            }
            Spacer()
        }
        .frame(height: 20)
    }

    // MARK: Table

    private func table(_ slices: [Slice]) -> some View {
        let largest = slices.map(\.share).max() ?? 1
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Eyebrow(second.map { "\(first.title), then \($0.title.lowercased())" } ?? first.title)
                Spacer()
                Eyebrow("Value").frame(width: SliceRow.valueWidth, alignment: .trailing)
                Eyebrow("Share").frame(width: SliceRow.shareWidth, alignment: .trailing)
                if !Device.phone { Color.clear.frame(width: 150, height: 1) }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.bottom, 8)
            Hairline()
            ForEach(slices) { slice in
                SliceRow(slice: slice, largest: largest, child: false, hover: $hover)
                ForEach(slice.children) { child in
                    SliceRow(slice: child, largest: largest, child: true, hover: $hover)
                }
                Hairline()
            }
        }
    }
}

struct SliceRow: View {
    let slice: Slice
    let largest: Double
    let child: Bool
    @Binding var hover: String?

    /// A phone has no room for the bar, and less for the figures.
    static var valueWidth: CGFloat { Device.phone ? 96 : 130 }
    static var shareWidth: CGFloat { Device.phone ? 64 : 80 }

    var body: some View {
        HStack(spacing: 0) {
            RoundedRectangle(cornerRadius: 2)
                .fill(slice.hue.opacity(child ? slice.strength + 0.2 : 1))
                .frame(width: 9, height: 9)
                .padding(.leading, child ? 21 : 0)
                .padding(.trailing, 10)
            Text(slice.name)
                .font(.ui(size: child ? 13 : 15, weight: child ? .regular : .medium))
                .foregroundStyle(Ink.text)
                .lineLimit(1)
            Spacer(minLength: 12)
            Text(Format.money(slice.value))
                .font(child ? .ui(size: 13).monospacedDigit() : .figure)
                .foregroundStyle(child ? Ink.muted : Ink.text)
                .lineLimit(1)
                .frame(width: Self.valueWidth, alignment: .trailing)
            Text(Format.share(slice.share))
                .font(child ? .ui(size: 13).monospacedDigit() : .figure)
                .foregroundStyle(child ? Ink.muted : Ink.text)
                .frame(width: Self.shareWidth, alignment: .trailing)
            if !Device.phone {
            HStack(spacing: 0) {
                Capsule()
                    .fill(slice.hue.opacity(child ? slice.strength + 0.2 : 1))
                    .frame(width: max(3, 126 * slice.share / max(largest, 0.0001)), height: child ? 3 : 4)
                Spacer(minLength: 0)
            }
            .frame(width: 126)
            .padding(.leading, 24)
            }
        }
        .padding(.horizontal, Device.rowEdge)
        .padding(.vertical, child ? 7 : 13)
        .background(RoundedRectangle(cornerRadius: 10).fill(hover == slice.id ? Ink.surface : .clear))
        .contentShape(Rectangle())
        .onHover { inside in
            if inside { hover = slice.id } else if hover == slice.id { hover = nil }
        }
    }
}

// MARK: Tiles

struct TreemapView: View {
    let slices: [Slice]
    @Binding var hover: String?

    /// The surface showing between two tiles.
    private let gap: CGFloat = 2
    private let header: CGFloat = 24

    var body: some View {
        GeometryReader { proxy in
            let rects = Treemap.layout(slices.map(\.value), in: CGRect(origin: .zero, size: proxy.size))
            ZStack(alignment: .topLeading) {
                ForEach(Array(zip(slices, rects)), id: \.0.id) { slice, rect in
                    if slice.children.isEmpty {
                        Tile(slice: slice, hover: $hover).place(rect.insetBy(dx: gap / 2, dy: gap / 2))
                    } else {
                        group(slice, in: rect.insetBy(dx: gap, dy: gap))
                    }
                }
            }
        }
    }

    /// A slice cut a second time: its name on top, its parts beneath.
    @ViewBuilder
    private func group(_ slice: Slice, in rect: CGRect) -> some View {
        let titled = rect.height >= 80 && rect.width >= 100
        let body = titled
            ? CGRect(x: rect.minX, y: rect.minY + header, width: rect.width, height: rect.height - header)
            : rect
        if titled {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(slice.name).font(.ui(size: 12, weight: .semibold)).foregroundStyle(Ink.text).lineLimit(1)
                Text(Format.share(slice.share)).font(.ui(size: 11)).monospacedDigit().foregroundStyle(Ink.muted)
                    .lineLimit(1).fixedSize()
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 3)
            .frame(width: rect.width, height: header, alignment: .leading)
            .offset(x: rect.minX, y: rect.minY)
        }
        let rects = Treemap.layout(slice.children.map(\.value), in: body)
        ForEach(Array(zip(slice.children, rects)), id: \.0.id) { child, part in
            Tile(slice: child, hover: $hover).place(part.insetBy(dx: gap / 2, dy: gap / 2))
        }
    }
}

struct Tile: View {
    let slice: Slice
    @Binding var hover: String?

    var body: some View {
        GeometryReader { proxy in
            let size = proxy.size
            ZStack(alignment: .topLeading) {
                RoundedRectangle(cornerRadius: 4)
                    .fill(slice.hue.opacity(slice.strength + (hover == slice.id ? 0.14 : 0)))
                if size.width >= 58, size.height >= 26 {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(slice.name)
                            .font(.ui(size: 12, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                        if size.height >= 46 {
                            Text(size.width >= 132
                                 ? "\(Format.money(slice.value))  ·  \(Format.share(slice.share))"
                                 : Format.share(slice.share))
                                .font(.ui(size: 11)).monospacedDigit().foregroundStyle(Ink.text.opacity(0.7))
                                .lineLimit(1)
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 7)
                    .frame(width: size.width, alignment: .leading)
                }
            }
            .contentShape(Rectangle())
            .onHover { inside in
                if inside { hover = slice.id } else if hover == slice.id { hover = nil }
            }
            // A finger has no hover: a tap names the tile above, a second lets go.
            .onTapGesture {
                if Device.phone { hover = hover == slice.id ? nil : slice.id }
            }
        }
    }

    func place(_ rect: CGRect) -> some View {
        frame(width: max(0, rect.width), height: max(0, rect.height)).offset(x: rect.minX, y: rect.minY)
    }
}

extension Format {
    /// A share of the whole, 0 to 1, as a percentage.
    static func share(_ value: Double) -> String {
        let percent = value * 100
        if percent > 0, percent < 0.1 { return "<0.1%" }
        return percent.formatted(.number.precision(.fractionLength(1))) + "%"
    }
}

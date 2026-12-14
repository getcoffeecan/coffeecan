// What has been sold: each lot's cost, what it fetched, what it paid while
// held and the return that makes, to search and to look back on. The rows
// live in the spreadsheet's Closed tab; the sums are done in the core.

import Charts
import CoffeeCanCore
import SwiftUI

private enum ClosedColumn {
    static let money: CGFloat = 100
    static let rate: CGFloat = 74
}

/// What the table of sold lots is ordered by, once a heading is clicked.
private enum SoldSort: String { case name, cost, proceeds, income, gain, simple, annual }

struct ClosedView: View {
    /// The whole portfolio: sold lots are narrowed to an owner in the core.
    let view: PortfolioView
    let owner: String?

    @EnvironmentObject private var model: AppModel
    @State private var by = ClosedCut.holding
    @State private var search = ""
    @State private var expanded: Set<String> = []
    @State private var facets = Facets()
    @State private var filtering = false
    /// The row of the Closed tab whose sold lot is open to be put right.
    @State private var editing: UInt32?
    /// Whether the form for something sold before the app knew of it is open.
    @State private var adding = ProcessInfo.processInfo.environment["COFFEECAN_EDIT_SOLD"] == "add"

    /// The heading clicked to order by; none is the core's order (largest gain first, a group's latest sale first).
    @State private var sort = SoldSort(rawValue: ProcessInfo.processInfo.environment["COFFEECAN_SOLDSORT"] ?? "")
    @State private var ascending = false

    /// A heading that orders the table by its column; another click turns the order round.
    private func head(_ title: String, _ column: SoldSort, width: CGFloat?) -> some View {
        Button {
            if sort == column { ascending.toggle() } else { sort = column; ascending = column == .name }
        } label: {
            HStack(spacing: 3) {
                if sort == column {
                    Image(systemName: ascending ? "arrow.up" : "arrow.down")
                        .font(.ui(size: 8, weight: .bold)).foregroundStyle(Ink.muted)
                }
                Eyebrow(title)
            }
            .frame(width: width, alignment: width == nil ? .leading : .trailing)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    /// The figure of a column, for a group or a sold lot; none where there is nothing to go by.
    private func figure(_ measure: ClosedMeasure, cost: Double) -> Double? {
        switch sort {
        case .cost: cost > 0 ? cost : nil
        case .proceeds: measure.proceeds
        case .income: measure.income
        case .gain: measure.measured > 0 ? measure.gain : nil
        case .simple: measure.simplePct
        case .annual: measure.annualPct
        case .name, nil: nil
        }
    }

    /// In the order of the column picked, what has no figure last.
    private func arranged<T>(_ items: [T], name: (T) -> String, figure: (T) -> Double?) -> [T] {
        guard let sort else { return items }
        if sort == .name {
            return items.sorted { a, b in
                let order = name(a).localizedCaseInsensitiveCompare(name(b))
                return ascending ? order == .orderedAscending : order == .orderedDescending
            }
        }
        return items.sorted { a, b in
            switch (figure(a), figure(b)) {
            case let (x?, y?): ascending ? x < y : x > y
            case (_?, nil): true
            default: false
            }
        }
    }

    private func arranged(_ groups: [ClosedGroup]) -> [ClosedGroup] {
        arranged(groups, name: { $0.label }, figure: { figure($0.measure, cost: $0.measure.cost) })
    }

    /// A group's sold lots; under the first heading they go by the day they were sold.
    private func arranged(_ rows: [ClosedRow]) -> [ClosedRow] {
        arranged(rows, name: { $0.lot.saleDate }, figure: { figure($0.measure, cost: ($0.lot.cost ?? 0) * ($0.lot.toView ?? 0)) })
    }

    /// A sold lot can be put right where the spreadsheet can be written to.
    private var canEdit: Bool { !model.viewOnly && !model.sample }

    /// What to call the group of sold lots that have no label of the kind grouped by.
    private var unlabelled: String {
        switch by {
        case .assetType: Dimension.type.unlabelled
        case .subtype: Dimension.subtype.unlabelled
        case .theme: Dimension.theme.unlabelled
        case .account: Dimension.account.unlabelled
        case .owner: Dimension.owner.unlabelled
        case .tax: Dimension.tax.unlabelled
        default: Dimension.holding.unlabelled
        }
    }

    private static let cuts: [(ClosedCut, String)] = [
        (.holding, "Holding"), (.year, "Year sold"), (.assetType, "Asset type"), (.subtype, "Subtype"),
        (.theme, "Theme"), (.account, "Account"), (.owner, "Owner"), (.tax, "Tax"),
    ]

    /// The sold lots the page is of, before anything is picked.
    private var lots: [ClosedLot] {
        view.closed.filter { lot in owner.map { lot.owner.trimmingCharacters(in: .whitespaces) == $0.trimmingCharacters(in: .whitespaces) } ?? true }
    }

    private static func label(_ lot: ClosedLot, _ dimension: Dimension) -> String {
        let text: String = switch dimension {
        case .type: lot.assetType
        case .subtype: lot.subtype
        case .theme: lot.theme
        case .account: lot.account
        case .owner: lot.owner
        case .tax: lot.taxTreatment
        case .holding: lot.name
        }
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        return trimmed.isEmpty ? dimension.unlabelled : trimmed
    }

    /// What the sold lots can be narrowed by: the other pages' kinds, and the subtype.
    private static let narrowing: [Dimension] = [.type, .subtype, .theme, .account, .owner, .tax]

    /// The labels there are to pick from, for each kind.
    private var labels: [Dimension: [String]] {
        var out: [Dimension: [String]] = [:]
        for dimension in Self.narrowing {
            out[dimension] = Set(lots.map { Self.label($0, dimension) }).sorted()
        }
        return out
    }

    /// The subtypes each asset type has among the sold lots.
    private var subtypesByType: [String: [String]] {
        Dictionary(grouping: lots, by: { Self.label($0, .type) }).mapValues { Set($0.map { Self.label($0, .subtype) }).sorted() }
    }

    /// What is picked, as the core takes it: a lot with no label has an empty one.
    private var only: ClosedFilter {
        let chosen = facets.together(subtypesByType)
        func picked(_ dimension: Dimension) -> [String] {
            chosen.picked(dimension).map { $0 == dimension.unlabelled ? "" : $0 }
        }
        return ClosedFilter(assetTypes: picked(.type), subtypes: picked(.subtype), themes: picked(.theme), accounts: picked(.account),
                            owners: picked(.owner), taxes: picked(.tax))
    }

    var body: some View {
        let result = closedReport(view: view, by: by, search: search, owner: owner, only: only)
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Sold")
            if result.all == 0 {
                Text("Nothing sold yet. When you sell something, open it and use “Record a sale” at the bottom of its page: it moves here with what it cost, what it fetched and what it paid you while you held it.")
                    .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 560, alignment: .leading).padding(.top, 40)
                if canEdit {
                    Text("Something you bought and sold before you had the app can be added here directly.")
                        .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: 560, alignment: .leading).padding(.top, 10)
                    addPast.padding(.top, 14)
                }
            } else {
                headline(result.total).padding(.top, 18).id(model.hideBalances)
                notes(result).padding(.top, 18)
                let sold = result.groups.flatMap(\.rows).filter { $0.measure.measured > 0 && $0.measure.simplePct != nil }
                if sold.count > 1 {
                    SoldBubbles(rows: sold).padding(.top, 28).id(model.hideBalances)
                }
                controls.padding(.top, 30)
                if canEdit { addPast.padding(.top, 12) }
                if result.total.lots == 0 {
                    Text(facets.isEmpty ? "Nothing sold matches “\(search)”." : "Nothing sold matches.").font(.body14).foregroundStyle(Ink.muted)
                        .frame(maxWidth: .infinity, minHeight: 120)
                } else {
                    table(result).padding(.top, 14).id(model.hideBalances)
                }
            }
        }
        .onAppear {
            // Development only: COFFEECAN_EDIT_SOLD=1 opens the first sold lot to be put right.
            if ProcessInfo.processInfo.environment["COFFEECAN_EDIT_SOLD"] == "1" {
                editing = result.groups.first?.rows.first?.lot.row
            }
            // Development only: COFFEECAN_FILTER="Asset type:Stocks" starts narrowed, as in Performance.
            if let preset = ProcessInfo.processInfo.environment["COFFEECAN_FILTER"]?.split(separator: ":", maxSplits: 1).map(String.init),
               preset.count == 2, let dimension = Self.narrowing.first(where: { $0.rawValue == preset[0] }), facets.isEmpty {
                for label in preset[1].split(separator: ",") { facets.toggle(dimension, String(label)) }
            }
            // Development only: COFFEECAN_FILTERING=1 shows the rows of labels from the start.
            if ProcessInfo.processInfo.environment["COFFEECAN_FILTERING"] == "1" { filtering = true }
        }
    }

    // MARK: Headline

    private func headline(_ total: ClosedMeasure) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(Format.signedMoney(total.gain))
                    .font(.ui(size: Device.phone ? 48 : 60, weight: .semibold))
                    .tracking(-2)
                    .monospacedDigit()
                    .foregroundStyle(Ink.text)
                VStack(alignment: .leading, spacing: 3) {
                    Text("realised").font(.ui(size: 16, weight: .medium)).foregroundStyle(Ink.muted)
                    Text("on \(total.measured) sold lot\(total.measured == 1 ? "" : "s")").font(.ui(size: 13)).foregroundStyle(Ink.faint)
                }
            }
            Stats {
                stat("Return in all", total.simplePct.map { Format.percent($0) } ?? "–")
                stat("A year", total.annualPct.map { Format.percent($0) } ?? "–")
                stat("Cost", Format.money(total.cost))
                stat("Proceeds", Format.money(total.proceeds))
                stat("Income while held", Format.money(total.income))
            }
            .padding(.top, 6)
        }
    }

    private func stat(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Eyebrow(label)
            Text(value).font(.ui(size: 16, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
        }
    }

    private func notes(_ result: ClosedReport) -> some View {
        var lines = ["Gain is proceeds plus income received while held, less cost. The yearly return weighs each amount by its date. Amounts in other currencies are converted at today's rate."]
        let unmeasured = result.total.lots - result.total.measured
        if unmeasured > 0 {
            lines.append("\(unmeasured) sold lot\(unmeasured == 1 ? " has" : "s have") no cost or no purchase date, so \(unmeasured == 1 ? "it is" : "they are") listed but not in the returns. \(canEdit ? "\(Device.touch ? "Tap" : "Click") \(unmeasured == 1 ? "it" : "one") to fill it in." : "")")
        }
        return VStack(alignment: .leading, spacing: 4) {
            ForEach(lines, id: \.self) { line in
                Text(line).font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// The way to record a sale made before the app knew of the thing sold.
    @ViewBuilder private var addPast: some View {
        if adding {
            SoldEditor(lot: nil, view: view) { adding = false }.frame(maxWidth: 820)
        } else {
            Button("Add a past sale") { adding = true; editing = nil }
                .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10)
        }
    }

    // MARK: Controls

    private var controls: some View {
        VStack(alignment: .leading, spacing: 12) {
            // The grouping and the search share a line, as on the Overview and Performance.
            if Device.phone {
                FindOrGroup(text: $search, prompt: "A name, an account, a year") { GroupBy(options: Self.cuts, selection: $by) }
            } else {
                HStack(alignment: .top) {
                    GroupBy(options: Self.cuts, selection: $by)
                    Spacer()
                    SearchBox(text: $search, prompt: "Search: a name, an account, a year")
                }
            }
            FacetFilter(labels: labels, facets: $facets, open: $filtering, among: Self.narrowing,
                        subtypes: subtypesByType)
        }
    }

    // MARK: Table

    private func table(_ result: ClosedReport) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                head(Self.cuts.first { $0.0 == by }?.1 ?? "", .name, width: nil)
                Spacer()
                if Device.phone {
                    HStack(spacing: 12) {
                        head("Gain", .gain, width: nil)
                        head("Return", .simple, width: nil)
                    }
                }
                if !Device.phone {
                head("Cost", .cost, width: ClosedColumn.money)
                head("Proceeds", .proceeds, width: ClosedColumn.money)
                head("Income", .income, width: ClosedColumn.money)
                head("Gain", .gain, width: ClosedColumn.money)
                head("Return", .simple, width: ClosedColumn.rate)
                head("A year", .annual, width: ClosedColumn.rate)
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.bottom, 8)
            Hairline()
            ForEach(arranged(result.groups), id: \.label) { group in
                // A search opens everything it finds.
                let isOpen = expanded.contains(group.label) || !search.trimmingCharacters(in: .whitespaces).isEmpty
                    || group.rows.contains { editing != nil && $0.lot.row == editing }
                // A group of one sold lot opens straight to its form: there is nothing else in it to see.
                let only = group.rows.count == 1 && canEdit && group.rows[0].lot.row > 0 ? group.rows[0].lot.row : nil
                ClosedLine(name: group.label.isEmpty ? unlabelled : group.label,
                           detail: "\(group.rows.count) sold lot\(group.rows.count == 1 ? "" : "s")",
                           cost: group.measure.cost, measure: group.measure, strong: true, chevron: isOpen,
                           editWord: only.map { editing == $0 ? "Close" : "Edit" }) {
                    if let only {
                        editing = editing == only ? nil : only
                        expanded.remove(group.label)
                    } else {
                        expanded.formSymmetricDifference([group.label])
                    }
                }
                if isOpen {
                    ForEach(Array(arranged(group.rows).enumerated()), id: \.offset) { _, row in
                        let known = canEdit && row.lot.row > 0
                        ClosedLine(name: title(row), detail: detail(row),
                                   cost: (row.lot.cost ?? 0) * (row.lot.toView ?? 0), measure: row.measure,
                                   strong: false, chevron: nil,
                                   editWord: known ? (editing == row.lot.row ? "Close" : "Edit") : nil,
                                   action: known ? { editing = editing == row.lot.row ? nil : row.lot.row } : nil)
                        if known, editing == row.lot.row {
                            SoldEditor(lot: row.lot, view: view) { editing = nil }
                                .padding(.leading, Device.rowEdge + 26).padding(.trailing, Device.rowEdge)
                                .padding(.top, 6).padding(.bottom, 16)
                                .id(row.lot.row)
                        }
                    }
                }
                Hairline()
            }
        }
        .animation(.snappy(duration: 0.18), value: expanded)
    }

    /// What the lot was and when it went.
    private func title(_ row: ClosedRow) -> String {
        let name = row.lot.name.isEmpty ? row.lot.holding : row.lot.name
        return by == .holding ? "Sold \(Dates.show(row.lot.saleDate))" : "\(name), sold \(Dates.show(row.lot.saleDate))"
    }

    private func detail(_ row: ClosedRow) -> String {
        var parts = [Format.quantity(row.lot.quantity)]
        if let bought = row.lot.purchaseDate { parts.append("bought \(Dates.show(bought))") }
        if let days = row.days { parts.append("held \(held(days))") }
        if !row.lot.account.isEmpty { parts.append(row.lot.account) } else if !row.lot.owner.isEmpty { parts.append(row.lot.owner) }
        if !row.lot.note.isEmpty { parts.append(row.lot.note) }
        if row.measure.measured == 0 { parts.append("not in the returns") }
        return parts.joined(separator: "  ·  ")
    }

    private func held(_ days: UInt32) -> String {
        if days < 60 { return "\(days) day\(days == 1 ? "" : "s")" }
        let months = Int((Double(days) / 30.44).rounded())
        if months < 24 { return "\(months) months" }
        let years = Double(days) / 365.25
        return "\(years.formatted(.number.precision(.fractionLength(1)))) years"
    }
}

/// Each sale as a bubble: across, the day it was sold; up, its return; as
/// large as the gain or loss was. A click on one says what it was.
private struct SoldBubbles: View {
    /// A bubble: one sold lot, or all the lots of one thing sold on one day.
    struct Sale: Identifiable {
        let id: String
        let name: String
        let sold: String
        let day: Date
        let quantity: Double
        let lots: Int
        /// With what it paid while held, as everywhere on the page.
        let gain: Double
        /// The return in all.
        let total: Double
        /// The return a year, where something of it was held a year or more.
        let yearly: Double?

        /// Rows that each have a return: a cost and a day of purchase.
        init?(_ rows: [ClosedRow], id: String) {
            guard let lot = rows.first?.lot, let day = Dates.parse(lot.saleDate) else { return nil }
            let measure = rows.count == 1 ? rows[0].measure : closedMeasure(lots: rows.map(\.lot))
            guard let total = measure.simplePct else { return nil }
            self.id = id
            name = lot.name.isEmpty ? lot.holding : lot.name
            sold = lot.saleDate
            self.day = day
            quantity = rows.reduce(0) { $0 + $1.lot.quantity }
            lots = rows.count
            gain = measure.gain
            self.total = total
            yearly = measure.annualPct
        }
    }

    /// The sold lots that have a return.
    let rows: [ClosedRow]
    @State private var picked: String?
    /// A bubble for each position sold on a day, or for each lot.
    @State private var byLot = ProcessInfo.processInfo.environment["COFFEECAN_SOLDBUBBLES"] == "lot"
    /// Up by the return a year, not the return in all: a long hold is then no higher for being long.
    @State private var aYear = ProcessInfo.processInfo.environment["COFFEECAN_SOLDRETURN"] != "total"

    /// Where a bubble stands. Held under a year it has no yearly return, and stands at its return in all.
    private func pct(_ sale: Sale) -> Double { aYear ? sale.yearly ?? sale.total : sale.total }
    /// Standing at its return in all among yearly ones: drawn with a dashed outline.
    private func short(_ sale: Sale) -> Bool { aYear && sale.yearly == nil }

    private var sales: [Sale] {
        if byLot {
            return rows.enumerated().compactMap { index, row in Sale([row], id: "\(index)") }
        }
        let key = { (row: ClosedRow) in "\(row.lot.holding.lowercased())|\(row.lot.saleDate)" }
        return Dictionary(grouping: rows, by: key).compactMap { id, rows in Sale(rows, id: id) }
    }

    /// Across the bubble, in points: its area follows the size of the gain or loss.
    private func width(_ sale: Sale, among sales: [Sale]) -> CGFloat {
        let most = sales.map { abs($0.gain) }.max() ?? 0
        return most > 0 ? 9 + (Device.phone ? 34 : 50) * CGFloat((abs(sale.gain) / most).squareRoot()) : 9
    }

    var body: some View {
        let sales = sales
        let low = min(0, sales.map(pct).min() ?? 0), high = max(0, sales.map(pct).max() ?? 0)
        let room = max(high - low, 1) * 0.16
        let first = sales.map(\.day).min() ?? Date(), last = sales.map(\.day).max() ?? Date()
        // Room at each end, so that a bubble on the first or last day is whole.
        let edge = max(last.timeIntervalSince(first) * 0.05, 86_400 * 3)
        VStack(alignment: .leading, spacing: 10) {
            let heading = Eyebrow(aYear ? "Each sale, by its return a year with income" : "Each sale, by its return with income")
            let choices = HStack(spacing: 6) {
                Chip(title: "By position", selected: !byLot) { byLot = false; picked = nil }
                Chip(title: "By lot", selected: byLot) { byLot = true; picked = nil }
                Chip(title: "Total return", selected: !aYear) { aYear = false }.padding(.leading, 10)
                Chip(title: "A year", selected: aYear) { aYear = true }
            }
            // A phone has no room for the heading and the choices on one line.
            if Device.phone {
                heading
                choices
            } else {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    heading
                    Spacer()
                    choices
                }
            }
            // What the bubble clicked is, on a line of its own, which keeps its room so that the chart does not jump.
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                if let sale = sales.first(where: { $0.id == picked }) {
                    Text(sale.name).font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                    Text("sold \(Dates.show(sale.sold))  ·  \(Format.quantity(sale.quantity))\(sale.lots > 1 ? "  ·  \(sale.lots) lots" : "")")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
                    Text("\(Format.signedMoney(sale.gain)) (\(Format.percent(sale.total))\(aYear ? sale.yearly.map { ", \(Format.percent($0)) a year" } ?? ", held under a year" : ""))")
                        .font(.ui(size: 13, weight: .medium)).monospacedDigit()
                        .foregroundStyle(sale.gain < 0 ? Ink.down : Ink.up).lineLimit(1)
                } else {
                    Text(" ").font(.ui(size: 13, weight: .medium))
                }
                Spacer(minLength: 0)
            }
            Chart {
                RuleMark(y: .value("Nothing", 0)).lineStyle(StrokeStyle(lineWidth: 1)).foregroundStyle(Ink.muted.opacity(0.6))
                // The largest first, so that a small one over a large one can still be seen and clicked.
                ForEach(sales.sorted { abs($0.gain) > abs($1.gain) }) { sale in
                    let ink = sale.gain < 0 ? Ink.down : Ink.up
                    PointMark(x: .value("Sold", sale.day), y: .value("Return", pct(sale)))
                        .symbol {
                            Circle().fill(ink.opacity(picked == sale.id ? 0.3 : 0.12))
                                .overlay(Circle().strokeBorder(ink, style: StrokeStyle(lineWidth: picked == sale.id ? 2 : 1.2,
                                                                                         dash: short(sale) ? [4, 3] : [])))
                                .frame(width: width(sale, among: sales), height: width(sale, among: sales))
                        }
                }
            }
            .chartXScale(domain: first.addingTimeInterval(-edge)...last.addingTimeInterval(edge))
            .chartYScale(domain: (low - room)...(high + room))
            .dateAxis(from: first, to: last)
            .chartYAxis {
                AxisMarks(position: .leading, values: .automatic(desiredCount: 4)) { value in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 1)).foregroundStyle(Ink.line)
                    AxisValueLabel {
                        if let pct = value.as(Double.self) {
                            Text("\(Int(pct.rounded()))%").font(.ui(size: 10)).monospacedDigit().foregroundStyle(Ink.faint)
                        }
                    }
                }
            }
            .chartLegend(.hidden)
            .chartOverlay { proxy in
                GeometryReader { geometry in
                    Rectangle().fill(.clear).contentShape(Rectangle())
                        .onTapGesture { place in
                            let origin = proxy.plotFrame.map { geometry[$0].origin } ?? .zero
                            // The smallest bubble the click is in; a click on none lets go.
                            let hit = sales.filter { sale in
                                guard let x = proxy.position(forX: sale.day), let y = proxy.position(forY: pct(sale)) else { return false }
                                return hypot(place.x - origin.x - x, place.y - origin.y - y) <= max(width(sale, among: sales) / 2, 9) + 3
                            }
                            .min { abs($0.gain) < abs($1.gain) }
                            picked = hit?.id == picked ? nil : hit?.id
                        }
                }
            }
            .frame(height: Device.phone ? 200 : 240)
        }
    }
}

/// A sold lot open to be put right, or to have its record taken out: under
/// its row, in the page.
private struct SoldEditor: View {
    /// The sold lot to put right, or none for a sale made before the app knew of it.
    let lot: ClosedLot?
    let view: PortfolioView
    let done: () -> Void

    @EnvironmentObject private var model: AppModel
    @State private var saleDate: String
    @State private var proceeds: String
    @State private var quantity: String
    @State private var bought: String
    @State private var cost: String
    @State private var income: String
    @State private var note: String
    // Its name is asked only of a sale that is being added.
    @State private var named = ""
    @State private var assetType: String
    @State private var subtype: String
    @State private var theme: String
    @State private var account: String
    @State private var owner: String
    @State private var currency: String
    @State private var saving = false
    @State private var confirmingDelete = ProcessInfo.processInfo.environment["COFFEECAN_CONFIRM_DELETE"] == "1"
    @State private var deleting = false
    @State private var problem: String?

    init(lot: ClosedLot?, view: PortfolioView, done: @escaping () -> Void) {
        self.lot = lot
        self.view = view
        self.done = done
        _saleDate = State(initialValue: lot.map { Dates.show($0.saleDate) } ?? "")
        _proceeds = State(initialValue: lot.map { plain($0.proceeds) } ?? "")
        _quantity = State(initialValue: lot.map { plain($0.quantity) } ?? "1")
        _bought = State(initialValue: lot?.purchaseDate.map(Dates.show) ?? "")
        _cost = State(initialValue: lot?.cost.map(plain) ?? "")
        _income = State(initialValue: lot.map { abs($0.income) < 0.005 ? "" : plain($0.income) } ?? "")
        _note = State(initialValue: lot?.note ?? "")
        _currency = State(initialValue: lot?.currency ?? view.viewCurrency)
        _assetType = State(initialValue: lot?.assetType ?? "")
        _subtype = State(initialValue: lot?.subtype ?? "")
        _theme = State(initialValue: lot?.theme ?? "")
        _account = State(initialValue: lot?.account ?? "")
        _owner = State(initialValue: lot?.owner ?? "")
    }

    private var name: String { lot.map { $0.name.isEmpty ? $0.holding : $0.name } ?? named }

    /// Asset types to pick with a click: the usual ones and whatever the portfolio uses.
    private var types: [String] {
        var out = ["Stocks", "Funds", "Bonds", "Crypto", "Gold", "Cash", "Real estate", "Private equity"]
        for type in view.holdings.map(\.assetType) + view.closed.map(\.assetType)
        where !type.isEmpty && !out.contains(type) && type != "Debt" { out.append(type) }
        return out
    }

    /// Accounts to pick with a click: the portfolio's, and the one it was in if that is gone since.
    private var accounts: [String] {
        var out = view.accounts.map(\.name)
        if let was = lot?.account, !was.isEmpty, !out.contains(was) { out.append(was) }
        return out
    }

    private var owners: [String] {
        var out = view.owners
        if let was = lot?.owner, !was.isEmpty, !out.contains(was) { out.append(was) }
        return out
    }

    /// How it is sorted and whose it was; for a sale being added, its name first.
    @ViewBuilder private var what: some View {
        if lot == nil {
            HStack(alignment: .bottom, spacing: 10) {
                Field(label: "What it was", text: $named, prompt: "A flat, a stock, a fund", autofocus: true)
                Field(label: "Currency", text: $currency, prompt: view.viewCurrency).frame(width: 96)
            }
        }
        VStack(alignment: .leading, spacing: 8) {
            Field(label: "Asset type", text: $assetType, prompt: "Optional")
            Flow(spacing: 5) {
                ForEach(types, id: \.self) { type in
                    Chip(title: type, selected: assetType == type) { assetType = assetType == type ? "" : type }
                }
            }
        }
        HStack(spacing: 10) {
            Field(label: "Subtype", text: $subtype, prompt: "Optional")
            Field(label: "Theme", text: $theme, prompt: "Optional")
        }
        if !accounts.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Eyebrow("Account it was in")
                Flow(spacing: 5) {
                    ForEach(accounts, id: \.self) { held in
                        Chip(title: held, selected: account == held) {
                            account = account == held ? "" : held
                            if account == held, let its = view.accounts.first(where: { $0.name == held })?.owner, !its.isEmpty { owner = its }
                        }
                    }
                }
            }
        }
        if !owners.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Eyebrow("Whose it was")
                Flow(spacing: 5) {
                    ForEach(owners, id: \.self) { person in
                        Chip(title: person, selected: owner == person) { owner = owner == person ? "" : person }
                    }
                }
            }
        }
    }

    var body: some View {
        let code = currency.trimmingCharacters(in: .whitespaces).uppercased()
        let money = code.isEmpty ? "" : ", \(code)"
        VStack(alignment: .leading, spacing: 12) {
            if lot == nil { what }
            let sold = Field(label: "Sold on", text: $saleDate, kind: .date, prompt: Dates.show("2026-11-20"))
            let fetched = Field(label: "Proceeds\(money)", text: $proceeds, kind: .number, prompt: "What it fetched")
            let amount = Field(label: "Quantity", text: $quantity, kind: .number, prompt: "1")
            let since = Field(label: "Bought on", text: $bought, kind: .date, prompt: "Not known")
            let paid = Field(label: "Cost\(money)", text: $cost, kind: .number, prompt: "Not known")
            let earned = Field(label: "Income while held", text: $income, kind: .number, prompt: "None")
            if Device.phone {
                HStack(spacing: 10) { sold; fetched }
                HStack(spacing: 10) { since; paid }
                HStack(spacing: 10) { amount; earned }
            } else {
                HStack(spacing: 10) { sold.frame(width: 154); fetched; amount }
                HStack(spacing: 10) { since.frame(width: 154); paid; earned }
            }
            Field(label: "Note", text: $note, prompt: "Optional")
            if lot != nil { what }
            if let problem {
                Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
            if confirmingDelete, !deleting, lot != nil {
                Text("Delete the record of this sale of \(name)? Nothing goes back into your portfolio.")
                    .font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 4) {
                if deleting {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text("Deleting it from your spreadsheet").font(.body13).foregroundStyle(Ink.muted)
                    }
                    .padding(.leading, 10).padding(.vertical, 6)
                } else if confirmingDelete {
                    Button("Cancel") { confirmingDelete = false }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                } else if lot != nil {
                    Button("Delete") { confirmingDelete = true; problem = nil }.buttonStyle(QuietButtonStyle()).disabled(saving)
                }
                Spacer()
                if saving {
                    Text("Saving to your spreadsheet").font(.ui(size: 12)).foregroundStyle(Ink.muted).padding(.trailing, 6)
                }
                if confirmingDelete {
                    if !deleting {
                        Button { delete() } label: {
                            Text("Delete").font(.ui(size: 13, weight: .medium)).foregroundStyle(.white)
                                .padding(.horizontal, 16).padding(.vertical, 8)
                                .background(Capsule().fill(Ink.alert)).contentShape(Capsule())
                        }
                        .buttonStyle(.plain)
                    }
                } else {
                    Button("Cancel", action: done).buttonStyle(QuietButtonStyle()).disabled(saving)
                    Button(lot == nil ? "Add" : "Save", action: save).buttonStyle(PrimaryButtonStyle()).disabled(saving)
                }
            }
            .padding(.leading, -10)
        }
        .padding(16)
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Ink.line, lineWidth: 1))
    }

    private func save() {
        guard let sold = Dates.normal(saleDate) else { problem = "The day it was sold is not a date. Write it as \(Dates.hint("2026-11-20"))."; return }
        let since = bought.trimmingCharacters(in: .whitespaces)
        let purchased = since.isEmpty ? nil : Dates.normal(since)
        if !since.isEmpty, purchased == nil { problem = "The day it was bought is not a date. Write it as \(Dates.hint("2024-03-15"))."; return }
        guard let fetched = parseNumber(proceeds) else { problem = "Say what it fetched."; return }
        guard let amount = parseNumber(quantity) else { problem = "Say how much was sold."; return }
        let paid = cost.trimmingCharacters(in: .whitespaces)
        if !paid.isEmpty, parseNumber(paid) == nil { problem = "The cost is not a number."; return }
        let earned = income.trimmingCharacters(in: .whitespaces)
        if !earned.isEmpty, parseNumber(earned) == nil { problem = "The income is not a number."; return }
        if lot == nil, named.trimmingCharacters(in: .whitespaces).isEmpty { problem = "Say what it was."; return }
        let now = ClosedEdit(assetType: assetType, subtype: subtype, theme: theme, account: account, owner: owner, quantity: amount, purchaseDate: purchased, cost: parseNumber(paid), saleDate: sold,
                             proceeds: fetched, income: parseNumber(earned) ?? 0, note: note)
        problem = nil
        saving = true
        Task {
            do {
                if let lot {
                    try await model.updateClosed(lot, to: now)
                } else {
                    let tax = view.accounts.first { $0.name == account }?.taxTreatment ?? ""
                    try await model.addClosed(ClosedLot(
                        holding: named, name: named, assetType: assetType, subtype: subtype, theme: theme, account: account,
                        owner: owner, taxTreatment: tax, quantity: amount, purchaseDate: purchased, cost: parseNumber(paid),
                        saleDate: sold, proceeds: fetched, income: parseNumber(earned) ?? 0, payments: [],
                        currency: currency, note: note, toView: nil, row: 0, taxKind: ""))
                }
                done()
            } catch {
                problem = plainWords(error)
                saving = false
            }
        }
    }

    private func delete() {
        guard !deleting, let lot else { return }
        deleting = true
        problem = nil
        Task {
            do {
                try await model.deleteClosed(lot)
                done()
            } catch {
                problem = plainWords(error)
                deleting = false
                confirmingDelete = false
            }
        }
    }
}

/// One row of the table: a group, or a sold lot.
private struct ClosedLine: View {
    let name: String
    let detail: String
    let cost: Double
    let measure: ClosedMeasure
    let strong: Bool
    let chevron: Bool?
    /// On a sold lot that can be put right: the word that says so.
    var editWord: String? = nil
    let action: (() -> Void)?
    @State private var hovering = false

    var body: some View {
        let known = measure.measured > 0
        Button(action: action ?? {}) {
            HStack(spacing: 0) {
                if let chevron {
                    Image(systemName: "chevron.right")
                        .font(.ui(size: 9, weight: .bold))
                        .foregroundStyle(Ink.faint)
                        .rotationEffect(.degrees(chevron ? 90 : 0))
                        .frame(width: 26, alignment: .leading)
                }
                let named = VStack(alignment: .leading, spacing: 3) {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text(name).font(.ui(size: strong ? 15 : 14, weight: strong ? .medium : .regular))
                            .foregroundStyle(Ink.text).lineLimit(1)
                        // Says that the row opens: nothing else on it would.
                        if let editWord {
                            Text(editWord).font(.ui(size: 12, weight: .medium)).foregroundStyle(hovering ? Ink.text : Ink.muted)
                                .padding(.horizontal, 9).padding(.vertical, 3)
                                .overlay(Capsule().stroke(Ink.line, lineWidth: 1))
                        }
                    }
                    if !detail.isEmpty {
                        Text(detail).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 3 : 1)
                            .multilineTextAlignment(.leading)
                    }
                }
                if Device.phone {
                    // The gain and return beside the name, the rest underneath.
                    VStack(alignment: .leading, spacing: 9) {
                        HStack(alignment: .top, spacing: 0) {
                            named
                            Spacer(minLength: 12)
                            VStack(alignment: .trailing, spacing: 3) {
                                Text(known ? Format.signedMoney(measure.gain) : "–")
                                    .font(.ui(size: 14, weight: strong ? .medium : .regular)).monospacedDigit()
                                    .foregroundStyle(known ? Ink.change(measure.gain) : Ink.faint)
                                Text(measure.simplePct.map { Format.percent($0) } ?? "–")
                                    .font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                            }
                            .lineLimit(1).fixedSize()
                        }
                        HStack(spacing: 8) {
                            Mini(label: "Cost", value: cost > 0 ? Format.money(cost) : "–", color: Ink.muted)
                            Mini(label: "Proceeds", value: Format.money(measure.proceeds))
                            Mini(label: "Income", value: abs(measure.income) >= 0.5 ? Format.money(measure.income) : "–", color: Ink.muted)
                            Mini(label: "A year", value: measure.annualPct.map { Format.percent($0) } ?? "–")
                        }
                    }
                    .padding(.leading, chevron == nil ? 26 : 0)
                } else {
                named
                .padding(.leading, chevron == nil ? 26 : 0)
                Spacer(minLength: 12)
                figure(cost > 0 ? Format.money(cost) : "–", Ink.muted, ClosedColumn.money)
                figure(Format.money(measure.proceeds), Ink.text, ClosedColumn.money)
                figure(abs(measure.income) >= 0.5 ? Format.money(measure.income) : "–", Ink.muted, ClosedColumn.money)
                figure(known ? Format.signedMoney(measure.gain) : "–", known ? Ink.change(measure.gain) : Ink.faint, ClosedColumn.money)
                figure(measure.simplePct.map { Format.percent($0) } ?? "–", measure.simplePct == nil ? Ink.faint : Ink.text, ClosedColumn.rate)
                figure(measure.annualPct.map { Format.percent($0) } ?? "–", measure.annualPct == nil ? Ink.faint : Ink.text, ClosedColumn.rate)
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, strong ? 13 : 9)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering && action != nil ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .allowsHitTesting(action != nil)
        .onHover { hovering = $0 }
    }

    private func figure(_ text: String, _ color: Color, _ width: CGFloat) -> some View {
        Text(text).font(.ui(size: 14)).monospacedDigit().foregroundStyle(color)
            .lineLimit(1).fixedSize().frame(width: width, alignment: .trailing)
    }
}

// How the holdings have done: the money-weighted return, the gain, value
// against money put in, and the same figures group by group. The sums are
// done in the core; this file only shows them.

import Charts
import CoffeeCanCore
import SwiftUI

/// The stretch of time the figures cover.
enum PerformancePeriod: String, CaseIterable, Identifiable {
    case month = "1M"
    case quarter = "3M"
    case thisYear = "This year"
    /// The calendar year before this one: the only period that is over.
    case lastYear = "Last year"
    case year = "1Y"
    case threeYears = "3Y"
    case all = "All"

    var id: String { rawValue }

    /// The first day of the period, or nil to measure from each purchase.
    func start(today: Date = Date()) -> String? {
        let calendar = Calendar(identifier: .gregorian)
        let day: Date?
        switch self {
        case .month: day = calendar.date(byAdding: .month, value: -1, to: today)
        case .quarter: day = calendar.date(byAdding: .month, value: -3, to: today)
        case .thisYear: day = calendar.date(from: calendar.dateComponents([.year], from: today))
        case .lastYear:
            day = calendar.date(from: calendar.dateComponents([.year], from: today)).flatMap { calendar.date(byAdding: .year, value: -1, to: $0) }
        case .year: day = calendar.date(byAdding: .year, value: -1, to: today)
        case .threeYears: day = calendar.date(byAdding: .year, value: -3, to: today)
        case .all: day = nil
        }
        return day.map(Dates.iso)
    }

    /// The day the period ends, for one that is over: last year ends as this one begins, on the day "This year"
    /// starts from, so that the two meet. Nil for a period that runs to today.
    func end(today: Date = Date()) -> String? {
        guard self == .lastYear else { return nil }
        let calendar = Calendar(identifier: .gregorian)
        return calendar.date(from: calendar.dateComponents([.year], from: today)).map(Dates.iso)
    }

    /// The year last year was, as a title says it.
    static func lastYearName(today: Date = Date()) -> String {
        String(Calendar(identifier: .gregorian).component(.year, from: today) - 1)
    }
}

extension Dimension {
    var cut: Cut {
        switch self {
        case .type: .assetType
        case .subtype: .subtype
        case .theme: .theme
        case .account: .account
        case .owner: .owner
        case .tax: .tax
        case .holding: .holding
        }
    }
}

/// The columns the table can be sorted by.
private enum PerformanceColumn: String {
    case moneyIn = "Money in"
    case value = "Value"
    case gain = "Gain"
    case simple = "Return"
    case annual = "A year"

    /// What the phone's one button says after "By". Gain and return are told apart by what they are counted in
    /// (Isaac, 2026-12-17: "return just gives absolute value impression like gain").
    func phoneTitle(_ currency: String) -> String {
        switch self {
        case .moneyIn: "money in"
        case .value: "value"
        case .gain: "gain \(Format.sign(currency))"
        case .simple: "gain %"
        case .annual: "yearly %"
        }
    }

    var width: CGFloat {
        switch self {
        case .moneyIn, .value: 104
        case .gain: 108
        case .simple, .annual: 74
        }
    }

    func figure(_ measure: Measure) -> Double {
        switch self {
        case .moneyIn: measure.moneyIn
        case .value: measure.value
        case .gain: measure.gain
        case .simple: measure.simplePct ?? -.infinity
        // On a phone, what was held under a year is placed by its return so far (Isaac, 2026-12-17); under the
        // Mac's "A year" heading, where such a row shows a dash, it stays last.
        case .annual: measure.shownAnnual ?? (Device.phone ? measure.simplePct : nil) ?? -.infinity
        }
    }

    static let all: [PerformanceColumn] = [.moneyIn, .value, .gain, .simple, .annual]
}

extension PerformanceRow {
    /// What tells the rows apart: a holding that is gone has no id, and goes by its name.
    var rowId: String { holdingId.isEmpty || sold ? "sold:\(name)" : holdingId }
}

extension Measure {
    /// A yearly rate is only shown once there is a year to speak of: over a
    /// few weeks it says more about the arithmetic than about the holding.
    var shownAnnual: Double? { days >= 365 ? annualPct : nil }
}

struct PerformanceView: View {
    /// What is shown: one owner's part when one is picked.
    let view: PortfolioView
    let edit: (String) -> Void

    @EnvironmentObject private var model: AppModel
    @State private var period = PerformancePeriod.all
    /// Holding by holding unless another cut was picked. Remembered between launches.
    @AppStorage("performanceBy") private var by = Dimension.holding
    @State private var facets = Facets()
    /// Whether what was sold is counted too, from the day it was bought to the day it was sold. Off each time the app starts.
    @State private var withSold = ProcessInfo.processInfo.environment["COFFEECAN_SOLD"] == "1"
    @State private var filtering = ProcessInfo.processInfo.environment["COFFEECAN_FILTERING"] == "1"
    /// Development only: COFFEECAN_NOTES=method starts with "How this is calculated" open.
    @State private var notesOpen = ProcessInfo.processInfo.environment["COFFEECAN_NOTES"] == "method"
    /// Development only: COFFEECAN_PERFORMANCE_SORT=Gain starts on a column.
    @State private var sort = PerformanceColumn(rawValue: ProcessInfo.processInfo.environment["COFFEECAN_PERFORMANCE_SORT"] ?? "") ?? .value
    @State private var ascending = false
    @State private var expanded: Set<String> = []
    /// What is typed to find holdings by: the page is then of the holdings that match, figures and chart too.
    @State private var search = ProcessInfo.processInfo.environment["COFFEECAN_SEARCH"] ?? ""
    /// Holdings whose lots are shown, by group and holding.
    @State private var openLots: Set<String> = []

    var body: some View {
        // With what was sold counted, its labels are there to pick and to leave out too.
        let everything = Atom.assets(in: view) + (withSold ? view.closed.map { Atom(sold: $0) } : [])
        let query = PerformanceQuery(
            from: period.start(),
            to: period.end(),
            by: by.cut,
            hidden: facets.together(Atom.subtypes(of: everything)).hidden(among: Atom.labels(of: everything)).flatMap { dimension, labels in
                // Things without a label are shown under a stand-in name.
                labels.map { HiddenLabel(cut: dimension.cut, label: $0 == dimension.unlabelled ? "" : $0) }
            },
            withSold: withSold && !view.closed.isEmpty)
        // Prices over time come from the whole history: they are the same
        // whoever owns the holding.
        let searching = !search.trimmingCharacters(in: .whitespaces).isEmpty
        let result = performance(view: searching ? narrowed : view, history: model.history, query: query)

        VStack(alignment: .leading, spacing: 0) {
            if Device.phone {
                // The bar above already names the page.
                Tabs(options: PerformancePeriod.allCases.map { ($0, $0.rawValue) }, selection: $period)
                    .padding(.leading, -11)
            } else {
                HStack {
                    Eyebrow("Performance")
                    Spacer()
                    Tabs(options: PerformancePeriod.allCases.map { ($0, $0.rawValue) }, selection: $period)
                }
            }
            let tableOnly = ProcessInfo.processInfo.environment["COFFEECAN_TABLE_ONLY"] != nil
            if result.total.lots == 0, searching || !facets.isEmpty {
                // Nothing matches what was typed or picked: the search and the filter stay, to change or clear
                // (they went with the rest of the page, and there was no way back).
                Text(searching ? "No holding matches \u{201C}\(search.trimmingCharacters(in: .whitespaces))\u{201D}." : "Nothing matches this filter.")
                    .font(.body14).foregroundStyle(Ink.muted)
                    .frame(maxWidth: .infinity, minHeight: 120)
                controls(everything, result).padding(.top, 10)
            } else if result.total.lots == 0 {
                Text(everything.isEmpty
                     ? "Nothing to measure yet. Add what you own first."
                     : "Nothing here can be measured yet. A return needs a purchase date and a cost on at least one lot.")
                    .font(.body14).foregroundStyle(Ink.muted)
                    .frame(maxWidth: .infinity, minHeight: 200)
            } else {
                if !tableOnly {
                    headline(result).padding(.top, 18).id(model.hideBalances)
                    notes(result).padding(.top, 18)
                }
                if result.chart.dates.count > 2, !tableOnly {
                    PerformanceChartView(chart: result.chart, withSold: result.total.proceeds >= 0.5).padding(.top, 28).id(model.hideBalances)
                }
                controls(everything, result).padding(.top, 34)
                table(result).padding(.top, 14).id(model.hideBalances)
            }
            if !result.leftOut.isEmpty {
                leftOut(result.leftOut).padding(.top, 34).id(model.hideBalances)
            }
        }
        .onAppear {
            let show = ProcessInfo.processInfo.environment["COFFEECAN_SHOW"]
            // The development states that open groups need groups to open.
            if Device.development { by = .holding }
            // Development only: COFFEECAN_FILTER="Asset type:Stocks" starts narrowed, as in Composition.
            if let preset = ProcessInfo.processInfo.environment["COFFEECAN_FILTER"]?.split(separator: ":", maxSplits: 1).map(String.init),
               preset.count == 2, let dimension = Dimension.filters.first(where: { $0.rawValue == preset[0] }), facets.isEmpty {
                for label in preset[1].split(separator: ",") { facets.toggle(dimension, String(label)) }
            }
            if show == "performanceopen" || show == "performancelots" {
                // These states open groups, so they need a cut that has some.
                by = .type
                let grouped = performance(view: view, history: model.history,
                                          query: PerformanceQuery(from: period.start(), to: period.end(), by: Dimension.type.cut, hidden: []))
                expanded = Set(grouped.groups.map(\.label))
                if show == "performancelots" { openLots = Set(lotKeys(grouped)) }
            }
            if let forced = ProcessInfo.processInfo.environment["COFFEECAN_PERIOD"],
               let wanted = PerformancePeriod.allCases.first(where: { $0.rawValue == forced }) {
                period = wanted
            }
        }
    }

    // MARK: Headline

    private func headline(_ result: Performance) -> some View {
        let total = result.total
        // Over less than a year, the return so far; from a year on, per year.
        let yearly = total.shownAnnual
        let rate = yearly ?? total.periodPct ?? total.simplePct
        return VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(rate.map { Format.percent($0) } ?? "–")
                    .font(.ui(size: Device.phone ? 48 : 60, weight: .semibold))
                    .tracking(-2)
                    .monospacedDigit()
                    .foregroundStyle(Ink.text)
                VStack(alignment: .leading, spacing: 3) {
                    if period == .lastYear {
                        // A year that is over is named, and only says where it began when that was not its first day.
                        Text("in \(PerformancePeriod.lastYearName())").font(.ui(size: 16, weight: .medium)).foregroundStyle(Ink.muted)
                        if let since = total.since, since != period.start(), let day = Dates.parse(since) {
                            Text("from \(day.formatted(.dateTime.day().month(.abbreviated).year()))")
                                .font(.ui(size: 13)).foregroundStyle(Ink.faint)
                        }
                    } else {
                        Text(yearly != nil ? "a year" : "so far").font(.ui(size: 16, weight: .medium)).foregroundStyle(Ink.muted)
                        if let since = total.since.flatMap(Dates.parse) {
                            Text("since \(since.formatted(.dateTime.day().month(.abbreviated).year()))")
                                .font(.ui(size: 13)).foregroundStyle(Ink.faint)
                        }
                    }
                }
            }
            let stats = Group {
                stat(abs(total.income) >= 0.5 ? "Gain, with income" : "Gain", Format.signedMoney(total.gain), Ink.change(total.gain))
                if abs(total.income) >= 0.5 {
                    stat("Of it, income", Format.money(total.income), Ink.text)
                }
                stat("Return in all", total.simplePct.map { Format.percent($0) } ?? "–", Ink.text)
                stat(period == .all ? "Money in" : "Start value and added", Format.money(total.moneyIn), Ink.text)
                stat(period == .lastYear ? "Value at year end" : "Value now", Format.money(total.value), Ink.text)
                if total.proceeds >= 0.5 {
                    stat("Sold for", Format.money(total.proceeds), Ink.text)
                }
            }
            if Device.phone {
                LazyVGrid(columns: [GridItem(.flexible(), alignment: .topLeading), GridItem(.flexible(), alignment: .topLeading)],
                          alignment: .leading, spacing: 16) { stats }
                    .padding(.top, 6)
            } else {
                HStack(alignment: .top, spacing: 34) { stats }
                    .padding(.top, 6)
            }
        }
    }

    private func stat(_ label: String, _ value: String, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Eyebrow(label)
            Text(value).font(.ui(size: 16, weight: .medium)).monospacedDigit().foregroundStyle(color)
        }
    }

    /// What the figures cover and what they leave out.
    private func notes(_ result: Performance) -> some View {
        var lines: [String] = [
            "The large figure is your yearly return: the rate your money earned, counting how long each amount was invested. It is the money-weighted return, or IRR. Over less than a year it shows the return so far, not a yearly rate.",
            "Return in all is the gain divided by all the money put in. It takes no account of when the money went in.",
            "The two can be far apart. Money added lately has had little time to grow, so it pulls down the return in all but not the yearly rate."
        ]
        if period == .lastYear {
            lines.append("Last year ends as this year begins: each holding is counted at the last price logged by then. What was bought since is no part of it" + (withSold && !view.closed.isEmpty ? ", and what was sold since counts as still held." : "."))
        }
        if let covered = result.coveredPct, covered < 99.5 {
            let count = Set(result.leftOut.map(\.holdingId)).count
            lines.append("Covers \(covered.formatted(.number.precision(.fractionLength(0))))% of your assets. \(count) holding\(count == 1 ? " is" : "s are") left out, in whole or in part, and listed below.")
        }
        if let since = result.incomeSince.flatMap(Dates.parse) {
            let day = since.formatted(.dateTime.day().month(.abbreviated).year())
            if result.incomeRecorded && result.incomeEstimated {
                lines.append("Includes income since \(day): the payments you recorded where a holding has any, and for the rest an estimate from the yield, dividend, rent or coupon entered on it, counted day by day from the first day it was logged.")
            } else if result.incomeRecorded {
                lines.append("Includes the payments you recorded as received, from \(day).")
            } else {
                lines.append("Includes estimated income since \(day), the first day a rate was logged: the yield, dividend, rent or coupon entered on each holding, counted day by day. Before that, price changes only. Record what a holding actually paid, on its own page, to use that instead.")
            }
            if result.incomeLikely {
                lines.append("Holdings marked “price only” have no income entered, so they did better than shown if they pay any.")
            }
        } else {
            lines.append(result.incomeLikely
                ? "Price changes only so far. Income is counted from the day a yield, dividend, rent or coupon is first logged for a holding, or from the payments you record on its page."
                : "Price changes only.")
        }
        if withSold, !view.closed.isEmpty {
            var sold = "What you sold is counted from the day it was bought to the day it was sold, at what it fetched, with the income recorded for it."
            if result.soldLeftOut > 0 {
                sold += " \(result.soldLeftOut) sold lot\(result.soldLeftOut == 1 ? " is" : "s are") left out for want of a purchase date or a cost."
            }
            if period != .all { sold += " What was sold before the period began is no part of it." }
            lines.append(sold)
        } else {
            lines.append(view.closed.isEmpty ? "Holdings you have sold are not included." : "What you sold is not included: “Include sold” counts it.")
        }
        lines.append("Costs in other currencies are converted at today's rate.")
        // What explains a figure that looks wrong stays by it, short; the method is a tap away.
        let short = result.coveredPct.flatMap { $0 < 99.5 ? "Covers \($0.formatted(.number.precision(.fractionLength(0))))% of assets" : nil }
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 4) {
                if let short, !notesOpen {
                    Button(short) { notesOpen = true }.buttonStyle(QuietButtonStyle()).padding(.leading, -8)
                }
                Button(notesOpen ? "Hide how this is calculated" : "How this is calculated") { notesOpen.toggle() }
                    .buttonStyle(QuietButtonStyle()).padding(.leading, short == nil || notesOpen ? -8 : 0)
            }
            if notesOpen { MethodNotes(lines: lines) }
        }
    }

    // MARK: Controls

    private func lotKey(_ group: PerformanceGroup, _ row: PerformanceRow) -> String {
        "\(group.label)|\(row.rowId)"
    }

    /// Every holding on screen that has more than one lot to show.
    private func lotKeys(_ result: Performance) -> [String] {
        result.groups.flatMap { group in
            group.holdings.filter { $0.lots.count > 1 }.map { lotKey(group, $0) }
        }
    }

    private func controls(_ everything: [Atom], _ result: Performance) -> some View {
        let withLots = lotKeys(result)
        let allOpen = !withLots.isEmpty && withLots.allSatisfy(openLots.contains)
        return VStack(alignment: .leading, spacing: 12) {
            if Device.phone {
                FindOrGroup(text: $search) {
                    GroupBy(options: (Dimension.primary + [.holding]).map { ($0, $0.rawValue) }, selection: $by)
                }
            } else {
                HStack(alignment: .top) {
                    GroupBy(options: (Dimension.primary + [.holding]).map { ($0, $0.rawValue) }, selection: $by)
                    Spacer()
                    SearchBox(text: $search)
                }
            }
            FacetFilter(labels: Atom.labels(of: everything), facets: $facets, open: $filtering, subtypes: Atom.subtypes(of: everything)) {
                if !view.closed.isEmpty {
                    Chip(title: "Include sold", selected: withSold) { withSold.toggle() }
                        .help("Count what you sold too, from the day it was bought to the day it was sold")
                }
                if !withLots.isEmpty {
                    Button(allOpen ? "Hide lots" : "Show all lots") {
                        if allOpen {
                            openLots = []
                        } else {
                            expanded.formUnion(result.groups.map(\.label))
                            openLots = Set(withLots)
                        }
                    }
                    .buttonStyle(QuietButtonStyle())
                    .help(allOpen ? "Fold the lots back into their holdings" : "Show every holding lot by lot")
                }
            }
        }
    }

    /// The portfolio with only the holdings that match what is typed.
    private var narrowed: PortfolioView {
        var some = view
        some.holdings = view.holdings.filter { $0.matches(search) }
        // What was sold is found by the same words.
        let words = search.lowercased().split(separator: " ")
        some.closed = view.closed.filter { lot in
            let text = [lot.holding, lot.name, lot.assetType, lot.subtype, lot.theme, lot.account, lot.owner].joined(separator: " ").lowercased()
            return words.allSatisfy { text.contains($0) }
        }
        return some
    }

    // MARK: Table

    private func table(_ result: Performance) -> some View {
        let groups = result.groups.sorted {
            let (a, b) = (sort.figure($0.measure), sort.figure($1.measure))
            return a == b ? $0.label < $1.label : (ascending ? a < b : a > b)
        }
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Eyebrow(by.title)
                Spacer()
                if Device.phone {
                    // One button in place of five headings: a tap moves to the next thing to order by, as on the
                    // Overview (Isaac, 2026-12-17). Always largest first.
                    Button {
                        let all = PerformanceColumn.all
                        sort = all[((all.firstIndex(of: sort) ?? 0) + 1) % all.count]
                        ascending = false
                    } label: {
                        Eyebrow("By \(sort.phoneTitle(view.viewCurrency))")
                            .padding(.vertical, 8).padding(.leading, 14).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .padding(.vertical, -8)
                }
                ForEach(Device.phone ? [] : PerformanceColumn.all, id: \.self) { column in
                    Button {
                        if sort == column { ascending.toggle() } else { sort = column; ascending = false }
                    } label: {
                        HStack(spacing: 3) {
                            if sort == column {
                                Image(systemName: ascending ? "arrow.up" : "arrow.down")
                                    .font(.ui(size: 8, weight: .bold)).foregroundStyle(Ink.muted)
                            }
                            Eyebrow(column.rawValue)
                        }
                        .frame(width: column.width, alignment: .trailing)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help("Sort by \(column.rawValue.lowercased())")
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.bottom, 8)
            Hairline()
            ForEach(groups, id: \.label) { group in
                // Grouped by holding, a group is one holding: nothing to open.
                let single = by == .holding
                // While searching, the groups stand open on what was found.
                let isOpen = expanded.contains(group.label) || !search.trimmingCharacters(in: .whitespaces).isEmpty
                if single, let row = group.holdings.first {
                    let key = lotKey(group, row)
                    let lotsOpen = openLots.contains(key)
                    let head = view.heading(row.holdingId, group.label)
                    PerformanceLine(name: head.title, under: head.under, detail: sinceText(group.measure, sold: row.sold), mark: row.incomeLikely,
                                    measure: group.measure, strong: true,
                                    chevron: row.lots.count > 1 ? lotsOpen : nil, slot: 26,
                                    toggle: { openLots.formSymmetricDifference([key]) }) {
                        open(row, key)
                    }
                    if lotsOpen, row.lots.count > 1 {
                        ForEach(Array(row.lots.enumerated()), id: \.offset) { _, lot in
                            LotLine(lot: lot, among: row.lots, indent: 26) { open(row, key) }
                        }
                    }
                } else {
                    PerformanceLine(name: group.label.isEmpty ? by.unlabelled : group.label,
                                    detail: "\(group.holdings.count) holding\(group.holdings.count == 1 ? "" : "s")",
                                    mark: false, measure: group.measure, strong: true, chevron: isOpen, slot: 26) {
                        expanded.formSymmetricDifference([group.label])
                    }
                    if isOpen {
                        ForEach(group.holdings, id: \.rowId) { row in
                            let key = lotKey(group, row)
                            let lotsOpen = openLots.contains(key)
                            let head = view.heading(row.holdingId, row.name)
                            PerformanceLine(name: head.title, under: head.under, detail: sinceText(row.measure, sold: row.sold), mark: row.incomeLikely,
                                            measure: row.measure, strong: false,
                                            chevron: row.lots.count > 1 ? lotsOpen : nil, slot: 20, indent: 26,
                                            toggle: { openLots.formSymmetricDifference([key]) }) {
                                open(row, key)
                            }
                            if lotsOpen, row.lots.count > 1 {
                                ForEach(Array(row.lots.enumerated()), id: \.offset) { _, lot in
                                    LotLine(lot: lot, among: row.lots, indent: 46) { open(row, key) }
                                }
                            }
                        }
                    }
                }
                Hairline()
            }
        }
        .animation(.snappy(duration: 0.18), value: expanded)
        .animation(.snappy(duration: 0.18), value: openLots)
    }

    private func sinceText(_ measure: Measure, sold: Bool = false) -> String {
        guard let since = measure.since.flatMap(Dates.parse) else { return "" }
        var text = "since \(since.formatted(.dateTime.month(.abbreviated).year()))"
        if measure.lots > 1 { text = "\(measure.lots) lots, \(text)" }
        if abs(measure.income) >= 0.5 { text += ", income \(Format.money(measure.income))" }
        // Nothing of it is held any more: it is here for what it did while it was.
        if sold { text = "sold for \(Format.money(measure.proceeds)), \(text)" }
        return text
    }

    /// A click on a row opens its holding; one that was sold altogether has none, and opens to its lots.
    private func open(_ row: PerformanceRow, _ key: String) {
        if row.holdingId.isEmpty || row.sold {
            if row.lots.count > 1 { openLots.formSymmetricDifference([key]) }
        } else {
            edit(row.holdingId)
        }
    }

    // MARK: Left out

    private func leftOut(_ rows: [LeftOut]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Not in these figures").padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            Hairline()
            ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                LeftOutLine(row: row) { edit(row.holdingId) }
                Hairline()
            }
        }
    }
}

/// On a phone, the figures that do not fit as columns, on one line under a row.
private func figuresLine(moneyIn: Double, gain: Double, simple: Double?, annual: Double?) -> some View {
    HStack(spacing: 10) {
        Text("in \(Format.money(moneyIn))").foregroundStyle(Ink.muted)
        Text(Format.signedMoney(gain)).foregroundStyle(Ink.change(gain))
        if let simple { Text(Format.percent(simple)).foregroundStyle(Ink.text) }
        if let annual { Text("\(Format.percent(annual)) a year").foregroundStyle(Ink.muted) }
    }
    .font(.ui(size: 12)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.8)
}

/// One row of the table: a group or a holding.
private struct PerformanceLine: View {
    let name: String
    /// The holding's name, where the row is headed by its symbol.
    var under: String?
    let detail: String
    /// Probably pays income that is not counted.
    let mark: Bool
    let measure: Measure
    let strong: Bool
    /// Whether the row is open; nil for a row that does not open.
    let chevron: Bool?
    /// The room kept for the chevron, so names line up with or without one.
    var slot: CGFloat = 0
    var indent: CGFloat = 0
    /// What the chevron does when that differs from the rest of the row.
    var toggle: (() -> Void)?
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 0) {
            if let chevron {
                Button(action: toggle ?? action) {
                    Image(systemName: "chevron.right")
                        .font(.ui(size: 9, weight: .bold))
                        .foregroundStyle(toggle == nil ? Ink.faint : Ink.muted)
                        .rotationEffect(.degrees(chevron ? 90 : 0))
                        .frame(width: slot, alignment: .leading)
                        .frame(maxHeight: .infinity)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(toggle == nil ? "" : (chevron ? "Hide the lots" : "Show the lots"))
            } else {
                Color.clear.frame(width: slot, height: 1)
            }
            Button(action: action) { content }.buttonStyle(.plain)
        }
        .padding(.leading, indent)
        .padding(.horizontal, Device.rowEdge)
        .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
        .onHover { hovering = $0 }
    }

    private var content: some View {
        let line = [detail, mark ? "price only" : ""].filter { !$0.isEmpty }.joined(separator: "  ·  ")
        let named = VStack(alignment: .leading, spacing: 3) {
            Text(name)
                .font(.ui(size: strong ? 15 : 14, weight: strong ? .medium : .regular))
                .foregroundStyle(Ink.text).lineLimit(1)
            Under(name: under, rest: line)
        }
        return Group {
            if Device.phone {
                // The value beside the name, the other four figures on a line beneath.
                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 0) {
                        named
                        Spacer(minLength: 12)
                        Text(Format.money(measure.value))
                            .font(.ui(size: 14, weight: strong ? .medium : .regular)).monospacedDigit()
                            .foregroundStyle(Ink.text).lineLimit(1).fixedSize()
                    }
                    figuresLine(moneyIn: measure.moneyIn, gain: measure.gain, simple: measure.simplePct, annual: measure.shownAnnual)
                }
                .padding(.vertical, strong ? 13 : 9)
                .contentShape(Rectangle())
            } else {
                wide(named)
            }
        }
    }

    private func wide(_ named: some View) -> some View {
            HStack(spacing: 0) {
                named
                Spacer(minLength: 12)
                figure(Format.money(measure.moneyIn), Ink.muted, .moneyIn)
                figure(Format.money(measure.value), Ink.text, .value)
                figure(Format.signedMoney(measure.gain), Ink.change(measure.gain), .gain)
                figure(measure.simplePct.map { Format.percent($0) } ?? "–", Ink.text, .simple)
                figure(measure.shownAnnual.map { Format.percent($0) } ?? "–", measure.shownAnnual == nil ? Ink.faint : Ink.text, .annual)
            }
            .padding(.vertical, strong ? 13 : 9)
            .contentShape(Rectangle())
    }

    private func figure(_ text: String, _ color: Color, _ column: PerformanceColumn) -> some View {
        Text(text)
            .font(.ui(size: 14, weight: strong && column == .value ? .medium : .regular)).monospacedDigit()
            .foregroundStyle(color)
            .lineLimit(1)
            .fixedSize()
            .frame(width: column.width, alignment: .trailing)
    }
}

/// One lot under its holding. A lot that cannot be measured shows why.
private struct LotLine: View {
    let lot: PerformanceLot
    /// The holding's other lots: what differs between them is worth saying.
    let among: [PerformanceLot]
    let indent: CGFloat
    let action: () -> Void
    @State private var hovering = false

    private var detail: String {
        var parts: [String] = []
        if !lot.note.isEmpty { parts.append(lot.note) }
        if !lot.owner.isEmpty, Set(among.map(\.owner)).count > 1 { parts.append(lot.owner) }
        if !lot.account.isEmpty, Set(among.map(\.account)).count > 1 { parts.append(lot.account) }
        if let each = lot.unitCost {
            parts.append("\(Format.quantity(lot.quantity)) at \(Format.price(each, lot.currency))")
        }
        if let sold = lot.sold {
            parts.append("sold \(Dates.show(sold))\(lot.proceeds.map { " for \(Format.money($0))" } ?? "")")
        }
        switch lot.reason {
        case "no_date": parts.append("not measured: no purchase date")
        case "no_cost": parts.append("not measured: no cost")
        default: break
        }
        // Over a period, a lot held before it began is measured from its start.
        if let since = lot.measure?.since, since != lot.bought {
            parts.append("measured from \(Dates.show(since))")
        }
        return parts.joined(separator: "  ·  ")
    }

    var body: some View {
        let measure = lot.measure
        let named = VStack(alignment: .leading, spacing: 2) {
            Text(lot.bought.map(Dates.show) ?? "No date")
                .font(.ui(size: 13)).monospacedDigit()
                .foregroundStyle(measure == nil ? Ink.faint : Ink.text).lineLimit(1)
            if !detail.isEmpty {
                Text(detail).font(.ui(size: 12)).foregroundStyle(measure == nil ? Ink.faint : Ink.muted)
                    .lineLimit(Device.phone ? 3 : 1).multilineTextAlignment(.leading)
            }
        }
        Button(action: action) {
            HStack(spacing: 0) {
                if Device.phone {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(alignment: .top, spacing: 0) {
                            named
                            Spacer(minLength: 12)
                            Text(lot.sold == nil ? Format.money(lot.value) : "sold").font(.ui(size: 13)).monospacedDigit()
                                .foregroundStyle(measure == nil || lot.sold != nil ? Ink.faint : Ink.text).lineLimit(1).fixedSize()
                        }
                        if let measure {
                            figuresLine(moneyIn: measure.moneyIn, gain: measure.gain, simple: measure.simplePct, annual: measure.shownAnnual)
                        }
                    }
                } else {
                named
                Spacer(minLength: 12)
                figure(measure.map { Format.money($0.moneyIn) } ?? "–", measure == nil ? Ink.faint : Ink.muted, .moneyIn)
                figure(lot.sold == nil ? Format.money(lot.value) : "–", measure == nil || lot.sold != nil ? Ink.faint : Ink.text, .value)
                figure(measure.map { Format.signedMoney($0.gain) } ?? "–", measure.map { Ink.change($0.gain) } ?? Ink.faint, .gain)
                figure(measure?.simplePct.map { Format.percent($0) } ?? "–", measure?.simplePct == nil ? Ink.faint : Ink.text, .simple)
                figure(measure?.shownAnnual.map { Format.percent($0) } ?? "–", measure?.shownAnnual == nil ? Ink.faint : Ink.text, .annual)
                }
            }
            .padding(.leading, indent)
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, 7)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(measure == nil ? "Open the holding to fill this in" : "Open the holding")
    }

    private func figure(_ text: String, _ color: Color, _ column: PerformanceColumn) -> some View {
        Text(text)
            .font(.ui(size: 13)).monospacedDigit()
            .foregroundStyle(color)
            .lineLimit(1)
            .fixedSize()
            .frame(width: column.width, alignment: .trailing)
    }
}

private struct LeftOutLine: View {
    let row: LeftOut
    let action: () -> Void
    @State private var hovering = false

    private var reason: String {
        switch row.reason {
        case "cash": "A cash balance with no date for when the money went in: nothing to measure its interest against"
        case "no_date": "No purchase date on a lot"
        case "no_cost": "No cost on a lot"
        case "no_history": "No price was logged for it by the end of the period"
        default: "No value today"
        }
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(row.name).font(.ui(size: 14)).foregroundStyle(Ink.text).lineLimit(1)
                    Text(reason).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 3 : 1)
                        .multilineTextAlignment(.leading)
                }
                Spacer(minLength: 12)
                Text(Format.money(row.value)).font(.figure).foregroundStyle(row.value == nil ? Ink.faint : Ink.muted)
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, 9)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(row.reason == "cash" ? "A money market fund can be given a “Held since” date on its page. A bank balance cannot be measured."
              : row.reason == "no_history" ? "The history has no price for it that far back" : "Open it to fill this in")
    }
}

// MARK: Chart

/// Value against money put in. The gap between the two lines is the gain.
struct PerformanceChartView: View {
    let chart: PerformanceChart
    /// What was sold is counted: the line is then what is held and what the sales fetched.
    var withSold = false
    @State private var hover: Point?
    /// Whether the line of value with income is drawn, where there is income.
    @AppStorage("chartWithIncome") private var withIncome = true

    struct Point: Identifiable, Equatable {
        let date: Date
        let value: Double
        let moneyIn: Double
        /// What it had paid by then, added up and not put back in.
        let income: Double
        var id: Date { date }
    }

    private var points: [Point] {
        chart.dates.indices.compactMap { index in
            Dates.parse(chart.dates[index]).map {
                Point(date: $0, value: chart.value[index], moneyIn: chart.moneyIn[index],
                      income: index < chart.income.count ? chart.income[index] : 0)
            }
        }
    }

    var body: some View {
        let shown = points
        // A third line, value with the income paid so far, when there is income
        // to add and it is wanted.
        let pays = (shown.last?.income ?? 0) >= 0.5
        let paying = pays && withIncome
        let all = shown.flatMap { [$0.value, $0.moneyIn, $0.value + (paying ? $0.income : 0)] }
        let low = all.min() ?? 0
        let high = all.max() ?? 1
        let pad = max((high - low) * 0.12, 1)
        VStack(alignment: .leading, spacing: 8) {
            if let point = hover ?? shown.last {
                // The third line's key: a click takes the line away or brings it back.
                let incomeKey = Group {
                    if pays {
                        Button { withIncome.toggle() } label: {
                            key(paying ? Ink.up : Ink.faint, "With income", paying ? Format.money(point.value + point.income) : "off", dashed: false)
                        }
                        .buttonStyle(.plain)
                        .help(paying ? "Hide the line of value with the income it has paid" : "Show value with the income it has paid, added up and not reinvested")
                    }
                }
                let lines = Group {
                    key(Ink.text, withSold ? "Value and sales" : "Value", Format.money(point.value), dashed: false)
                    if !Device.phone { incomeKey }
                    key(Ink.muted, "Money in", Format.money(point.moneyIn), dashed: true)
                }
                let gain = point.value + (paying ? point.income : 0) - point.moneyIn
                let rest = Group {
                    Text(Format.signedMoney(gain))
                        .font(.ui(size: 13)).monospacedDigit().foregroundStyle(Ink.change(gain))
                    Text(point.date.formatted(.dateTime.day().month(.abbreviated).year()))
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1).minimumScaleFactor(0.75)
                }
                if Device.phone {
                    // Two lines: all of them do not fit across.
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(alignment: .firstTextBaseline, spacing: 14) { lines }
                        HStack(alignment: .firstTextBaseline, spacing: 14) { incomeKey; rest }
                    }
                    .lineLimit(1)
                } else {
                    HStack(alignment: .firstTextBaseline, spacing: 14) { lines; rest; Spacer() }
                }
            }
            Chart {
                ForEach(shown) { point in
                    LineMark(x: .value("Date", point.date), y: .value("Amount", point.moneyIn), series: .value("Line", "Money in"))
                        .interpolationMethod(.stepEnd)
                        .lineStyle(StrokeStyle(lineWidth: 1.4, lineCap: .round, lineJoin: .round, dash: [4, 4]))
                        .foregroundStyle(Ink.muted)
                }
                if paying {
                    ForEach(shown) { point in
                        LineMark(x: .value("Date", point.date), y: .value("Amount", point.value + point.income), series: .value("Line", "With income"))
                            .interpolationMethod(.linear)
                            .lineStyle(StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))
                            .foregroundStyle(Ink.up)
                    }
                }
                ForEach(shown) { point in
                    LineMark(x: .value("Date", point.date), y: .value("Amount", point.value), series: .value("Line", "Value"))
                        .interpolationMethod(.linear)
                        .lineStyle(StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round))
                        .foregroundStyle(Ink.text)
                }
                if let hover {
                    RuleMark(x: .value("Date", hover.date)).lineStyle(StrokeStyle(lineWidth: 1)).foregroundStyle(Ink.line)
                    PointMark(x: .value("Date", hover.date), y: .value("Amount", hover.value))
                        .symbolSize(36)
                        .foregroundStyle(Ink.text)
                }
            }
            .dateAxis(from: shown.first?.date, to: shown.last?.date)
            // A quiet scale, as on the Overview's chart. No figures while balances are hidden.
            .chartYAxis {
                AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { value in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 1)).foregroundStyle(Ink.line)
                    AxisValueLabel {
                        if let amount = value.as(Double.self) {
                            Text(Format.scale(amount)).font(.ui(size: 10)).monospacedDigit().foregroundStyle(Ink.faint)
                        }
                    }
                }
            }
            .chartLegend(.hidden)
            .chartYScale(domain: (low - pad)...(high + pad))
            .chartOverlay { proxy in
                GeometryReader { geometry in
                    Scrub { x in
                        let origin = proxy.plotFrame.map { geometry[$0].origin.x } ?? 0
                        if let date: Date = proxy.value(atX: x - origin) {
                            hover = shown.min { abs($0.date.timeIntervalSince(date)) < abs($1.date.timeIntervalSince(date)) }
                        }
                    } end: { hover = nil }
                }
            }
            .frame(height: 190)
        }
    }

    /// A line's name and figure, with a sample of the line beside it.
    private func key(_ color: Color, _ name: String, _ figure: String, dashed: Bool) -> some View {
        HStack(alignment: .center, spacing: 6) {
            Path { path in
                path.move(to: CGPoint(x: 0, y: 1))
                path.addLine(to: CGPoint(x: 16, y: 1))
            }
            .stroke(color, style: StrokeStyle(lineWidth: 2, dash: dashed ? [4, 3] : []))
            .frame(width: 16, height: 2)
            // The name is kept whole: on a narrow screen the date at the end of the line gives way first.
            Text(name).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1).fixedSize()
            Text(figure).font(.ui(size: 13, weight: .medium)).monospacedDigit().lineLimit(1).fixedSize().foregroundStyle(figure == "off" ? Ink.faint : Ink.text)
        }
        .contentShape(Rectangle())
    }
}

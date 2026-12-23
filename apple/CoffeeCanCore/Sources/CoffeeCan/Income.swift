// What the holdings are expected to pay, month by month: a table with a
// row per holding and a column per month, and bars for a longer stretch.
// The sums are done in the core; this file only shows them.

import Charts
import CoffeeCanCore
import SwiftUI

/// Months counted from year 0, as the core counts them.
private enum Months {
    static let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        return calendar
    }()

    static var now: Int {
        let parts = calendar.dateComponents([.year, .month], from: Date())
        return (parts.year ?? 0) * 12 + (parts.month ?? 1) - 1
    }

    /// `YYYY-MM`, the way the core names a month.
    static func name(_ month: Int) -> String { String(format: "%04d-%02d", month / 12, month % 12 + 1) }

    static func parse(_ name: String) -> Int? {
        let parts = name.split(separator: "-").compactMap { Int($0) }
        return parts.count == 2 ? parts[0] * 12 + parts[1] - 1 : nil
    }

    static let short = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    static func short(_ month: Int) -> String { short[month % 12] }
    static func long(_ month: Int) -> String { "\(short(month)) \(month / 12)" }
}

struct IncomeView: View {
    /// What is shown: one owner's part when one is picked.
    let view: PortfolioView
    let edit: (String) -> Void

    @EnvironmentObject private var model: AppModel
    /// How many months after this one the table starts.
    @State private var offset = 0
    /// Remembered between launches.
    @AppStorage("incomeBy") private var by = Dimension.holding
    @State private var expanded: Set<String> = []
    /// Whether what matures is assumed to be put to work again. Kept between launches.
    @AppStorage("incomeReinvest") private var reinvest = true
    @State private var notesOpen = false
    /// Holdings being marked as paying nothing, and what went wrong if it failed.
    @State private var marking: Set<String> = []
    @State private var markProblem: String?

    private let shown = 12
    private let totalWidth: CGFloat = 64

    var body: some View {
        let first = Months.now + offset
        let result = income(view: view, query: IncomeQuery(start: Months.name(first), months: UInt32(shown), by: by.cut, hidden: [], reinvest: reinvest))
        // The bars cover two years from now, or as far as the table has
        // gone, and a year back when payments have been recorded.
        let recorded = view.holdings.contains { !$0.distributions.isEmpty }
        let back = max(recorded ? 12 : 0, -offset)
        let span = max(24, offset + shown) + back
        let long = income(view: view, query: IncomeQuery(start: Months.name(Months.now - back), months: UInt32(span), by: .assetType, hidden: [], reinvest: reinvest))
        let year = long.amounts.dropFirst(back).prefix(12).reduce(0, +)
        // Months before this one hold what was received, not a forecast.
        let real = result.thisMonth ?? (first < Months.now ? UInt32(shown) : 0)

        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Income")
            if long.total == 0 && result.groups.isEmpty {
                Text("No income to show yet. Open a holding and enter its yield or its dividend; rent, bank interest, coupons and maturities are picked up from what is already entered.")
                    .font(.body14).foregroundStyle(Ink.muted)
                    .frame(maxWidth: 520, minHeight: 160, alignment: .leading)
            } else {
                // Development only: COFFEECAN_TABLE_ONLY leaves the top off, to fit a screenshot.
                if ProcessInfo.processInfo.environment["COFFEECAN_TABLE_ONLY"] == nil {
                    headline(year).padding(.top, 18).id(model.hideBalances)
                    notes(long).padding(.top, 18)
                    IncomeBars(months: long.months, amounts: Array(long.amounts), received: Array(long.received), window: first..<(first + shown))
                        .padding(.top, 28).id(model.hideBalances)
                }
                controls(first).padding(.top, 34)
                table(result, real: real).padding(.top, 14).id(model.hideBalances)
                // A quiet choice at the foot: it changes the forecast, but is rarely touched.
                HStack(spacing: 2) {
                    Text(reinvest ? "Assumes principal is reinvested at maturity." : "Assumes nothing is reinvested at maturity.")
                        .font(.body13).foregroundStyle(Ink.muted)
                    Button(reinvest ? "Assume it is not" : "Assume it is") { reinvest.toggle() }
                        .buttonStyle(QuietButtonStyle())
                }
                .padding(.top, 14)
                .padding(.leading, Device.rowEdge)
            }
            if !result.missing.isEmpty {
                missing(result.missing).padding(.top, 34).id(model.hideBalances)
            }
        }
        .onAppear {
            if Device.development { by = .holding }
            // Development only: COFFEECAN_OFFSET=-6 starts the table six months back.
            if let months = ProcessInfo.processInfo.environment["COFFEECAN_OFFSET"].flatMap({ Int($0) }) { offset = months }
        }
    }

    // MARK: Headline

    private func headline(_ year: Double) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(Format.money(year))
                    .font(.ui(size: Device.phone ? 48 : 60, weight: .semibold))
                    .tracking(-2)
                    .monospacedDigit()
                    .foregroundStyle(Ink.text)
                VStack(alignment: .leading, spacing: 3) {
                    Text("expected").font(.ui(size: 16, weight: .medium)).foregroundStyle(Ink.muted)
                    Text("in the next 12 months").font(.ui(size: 13)).foregroundStyle(Ink.faint)
                }
            }
            Stats {
                stat("A month, on average", Format.money(year / 12))
                if let assets = assetsValue, assets > 0 {
                    stat("Of your assets", Format.percent(year / assets * 100).replacingOccurrences(of: "+", with: ""))
                }
            }
            .padding(.top, 6)
        }
    }

    private var assetsValue: Double? {
        let values = view.holdings.filter { !$0.debt }.compactMap(\.value)
        return values.isEmpty ? nil : values.reduce(0, +)
    }

    private func stat(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Eyebrow(label)
            Text(value).font(.ui(size: 16, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
        }
    }

    private func notes(_ result: Income) -> some View {
        var lines = ["A forecast from today's balances, rates, dividends and exchange rates, before tax. Months behind us, and this month once something is in, show the payments you recorded on each holding's page.",
                     "For a dividend per share or a fund's yield, payments recorded come off the year's amount, and the payments still to come that year share what is left. Rent, interest, coupons and yields are forecast as entered."]
        lines.append(reinvest
            ? "When something matures, what you paid for it is assumed to be put to work again at the rate it had. The gain, and all other income, is not assumed reinvested."
            : "Nothing is assumed reinvested: what has matured stops paying.")
        if result.estimated {
            lines.append("Amounts in grey are estimates: income worked out from a yield, where the months are a guess, and what the principal of a maturity would earn if reinvested.")
        }
        // One line by the figure; how it is worked out is a tap away.
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 4) {
                Text("A forecast, before tax.").font(.body13).foregroundStyle(Ink.muted)
                Button(notesOpen ? "Hide how this is calculated" : "How this is calculated") { notesOpen.toggle() }
                    .buttonStyle(QuietButtonStyle())
            }
            if notesOpen { MethodNotes(lines: lines) }
        }
    }

    // MARK: Controls

    private func controls(_ first: Int) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            GroupBy(options: ([.holding] + Dimension.primary).map { ($0, $0.rawValue) }, selection: $by)
            HStack(spacing: 4) {
                step("chevron.left", "Six months earlier: what you recorded as received", enabled: offset > -120) { offset -= 6 }
                Text("\(Months.long(first)) to \(Months.long(first + shown - 1))")
                    .font(.body13).monospacedDigit().foregroundStyle(Ink.muted)
                step("chevron.right", "Six months later", enabled: offset < 108) { offset += 6 }
            }
            .padding(.leading, -8)
        }
    }

    private func step(_ icon: String, _ help: String, enabled: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon).font(.ui(size: 11, weight: .semibold))
                .foregroundStyle(enabled ? Ink.text : Ink.faint)
                .frame(width: Device.phone ? 36 : 26, height: Device.phone ? 36 : 26)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .help(help)
    }

    // MARK: Table

    private func table(_ result: Income, real: UInt32) -> some View {
        GeometryReader { geometry in
            if Device.phone {
                // Twelve months are wider than a phone: the names stay put and
                // the months slide beside them.
                let nameWidth = min(150, geometry.size.width * 0.4)
                HStack(alignment: .top, spacing: 0) {
                    rows(result, real: real, nameWidth: nameWidth, cell: 50, part: .name)
                        .frame(width: nameWidth + Device.rowEdge)
                    ScrollView(.horizontal) {
                        rows(result, real: real, nameWidth: nameWidth, cell: 50, part: .months)
                    }
                    .scrollIndicators(.never)
                }
            } else {
                // The name takes about a quarter of the width, within limits.
                let nameWidth = min(240, max(150, geometry.size.width * 0.28))
                let cell = max(34, (geometry.size.width - nameWidth - totalWidth - 24) / CGFloat(shown))
                rows(result, real: real, nameWidth: nameWidth, cell: cell, part: .all)
            }
        }
        // A GeometryReader takes what it is given, so the height is spelled out.
        .frame(height: tableHeight(result))
        .animation(.snappy(duration: 0.18), value: expanded)
    }

    /// The table, or on a phone one side of it: the names or the months.
    private func rows(_ result: Income, real: UInt32, nameWidth: CGFloat, cell: CGFloat, part: IncomeLine.Part) -> some View {
            VStack(alignment: .leading, spacing: 0) {
                // On the months' own line, not half-way down to the year under them.
                HStack(alignment: .firstTextBaseline, spacing: 0) {
                    if part != .months {
                        Eyebrow(by.title).frame(width: nameWidth, alignment: .leading)
                    }
                    if part != .name {
                    ForEach(Array(result.months.enumerated()), id: \.offset) { index, name in
                        let month = Months.parse(name) ?? 0
                        VStack(alignment: .trailing, spacing: 1) {
                            Text(Months.short(month).uppercased())
                                .font(.ui(size: 10, weight: .semibold)).tracking(0.6)
                                .foregroundStyle(UInt32(index) == result.thisMonth ? Ink.text : Ink.muted)
                            // The year, where it starts.
                            Text(index == 0 || month % 12 == 0 ? String(month / 12) : " ")
                                .font(.ui(size: 9)).foregroundStyle(Ink.faint)
                        }
                        .frame(width: cell, alignment: .trailing)
                    }
                    Eyebrow("Total").frame(width: totalWidth, alignment: .trailing)
                    }
                }
                .frame(height: 28, alignment: .bottom)
                .padding(.leading, part == .months ? 0 : Device.rowEdge)
                .padding(.trailing, part == .name ? 0 : Device.rowEdge)
                .padding(.bottom, 8)
                Hairline()
                ForEach(result.groups, id: \.label) { group in
                    if by == .holding, let row = group.holdings.first {
                        IncomeLine(name: view.heading(row.holdingId, row.name).title, under: view.heading(row.holdingId, row.name).under, detail: detail(row), amounts: row.amounts, total: row.total,
                                   grey: row.estimated, greyFrom: row.reinvestedFrom, realUntil: real, realNow: row.receivedNow && result.thisMonth != nil, matures: row.matures, principal: row.principal, strong: false,
                                   chevron: nil, nameWidth: nameWidth, cell: cell, totalWidth: totalWidth, part: part) { edit(row.holdingId) }
                    } else {
                        let isOpen = expanded.contains(group.label)
                        IncomeLine(name: group.label.isEmpty ? by.unlabelled : group.label,
                                   detail: "\(group.holdings.count) holding\(group.holdings.count == 1 ? "" : "s")",
                                   amounts: group.amounts, total: group.total, grey: false, matures: nil, principal: 0, strong: true,
                                   chevron: isOpen, nameWidth: nameWidth, cell: cell, totalWidth: totalWidth, part: part) {
                            expanded.formSymmetricDifference([group.label])
                        }
                        if isOpen {
                            ForEach(group.holdings, id: \.holdingId) { row in
                                IncomeLine(name: view.heading(row.holdingId, row.name).title, under: view.heading(row.holdingId, row.name).under, detail: detail(row), amounts: row.amounts, total: row.total,
                                           grey: row.estimated, greyFrom: row.reinvestedFrom, realUntil: real, realNow: row.receivedNow && result.thisMonth != nil, matures: row.matures, principal: row.principal, strong: false,
                                           chevron: nil, indent: Device.phone ? 12 : 20, nameWidth: nameWidth, cell: cell, totalWidth: totalWidth, part: part) { edit(row.holdingId) }
                            }
                        }
                    }
                    Hairline()
                }
                IncomeLine(name: "Total", detail: "", amounts: result.amounts, total: result.total, grey: false, matures: nil,
                           principal: 0, strong: true, chevron: nil, nameWidth: nameWidth, cell: cell, totalWidth: totalWidth, part: part, action: nil)
            }
    }

    private func tableHeight(_ result: Income) -> CGFloat {
        // The heading, with its rule, and the total.
        var height: CGFloat = 38 + 54
        for group in result.groups {
            if by == .holding {
                height += 49
            } else {
                height += 53
                if expanded.contains(group.label) { height += CGFloat(group.holdings.count) * 48 }
            }
        }
        return height
    }

    /// How the holding pays, in a few words.
    private func detail(_ row: IncomeRow) -> String {
        let base = source(row)
        guard let rate = row.reinvestPct else { return base }
        return "\(base), then \(rate.formatted(.number.precision(.fractionLength(0...1))))%"
    }

    private func source(_ row: IncomeRow) -> String {
        let holding = view.holdings.first { $0.id == row.holdingId }
        let rate = holding?.yieldPct.map { "\($0.formatted(.number.precision(.fractionLength(0...2))))%" }
        let months = holding?.payMonths ?? []
        let when = months.isEmpty || months.count == 12 ? "" : ", " + months.map { Months.short[Int($0) - 1] }.joined(separator: " ")
        switch row.source {
        case "dividend":
            let each = holding?.dividend.map { $0.formatted(.number.precision(.fractionLength(0...4))) } ?? ""
            return "\(each) a share a year\(when)"
        case "yield": return "\(rate ?? "") yield\(when)"
        case "interest": return "\(rate ?? "") interest\(when)"
        case "rent": return "rent"
        case "coupon":
            let coupon = holding?.bond?.couponPct.map { "\($0.formatted(.number.precision(.fractionLength(0...3))))% coupon" } ?? "coupon"
            return row.matures == nil ? coupon : "\(coupon), matures"
        case "maturity":
            guard let date = holding?.bond?.maturityDate else { return "paid when it matures" }
            return "matures \(Dates.show(date))"
        case "recorded": return "payments received"
        default: return "monthly income"
        }
    }

    // MARK: Missing

    private func missing(_ rows: [IncomeMissing]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Nothing entered for").padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            if let markProblem {
                Text(markProblem).font(.body13).foregroundStyle(Ink.alert)
                    .padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            }
            Hairline()
            ForEach(rows, id: \.holdingId) { row in
                MissingLine(row: row, busy: marking.contains(row.holdingId), open: { edit(row.holdingId) },
                            payNothing: model.viewOnly ? nil : { markAsPayingNothing(row) })
                Hairline()
            }
        }
    }

    /// Writes down that the holding pays nothing, which takes it off the
    /// list: a monthly income of zero on a property, a yield (or interest
    /// rate) of zero on anything else.
    private func markAsPayingNothing(_ row: IncomeMissing) {
        guard let holding = view.holdings.first(where: { $0.id == row.holdingId }) else { return }
        var changes = HoldingChanges()
        let property = holding.priceSource == "manual" && holding.bond == nil
            && holding.assetType.caseInsensitiveCompare("Real estate") == .orderedSame
        if property { changes.incomeMonthly = 0 } else { changes.yieldPct = 0 }
        marking.insert(row.holdingId)
        markProblem = nil
        Task {
            do {
                try await model.saveHolding(id: row.holdingId, changes: changes, lotEdits: [], newLots: [], deleted: [])
            } catch {
                markProblem = "\(row.name) was not changed: \(plainWords(error))"
            }
            marking.remove(row.holdingId)
        }
    }
}

/// An amount small enough for a month's column: whole units, thousands from
/// a hundred thousand on, and nothing at all for nothing.
private func compact(_ value: Double, tight: Bool = false) -> String {
    if abs(value) < 0.5 { return "" }
    if Format.hidden { return Format.dots }
    // In a narrow column five figures do not fit: 12,500 becomes 12.5k.
    if tight, abs(value) >= 10_000, abs(value) < 100_000 {
        return "\((value / 1000).formatted(.number.precision(.fractionLength(0...1))))k"
    }
    if abs(value) >= 100_000 { return "\((value / 1000).formatted(.number.precision(.fractionLength(0))))k" }
    return value.formatted(.number.precision(.fractionLength(0)))
}

/// One row of the table: a group, a holding or the total.
private struct IncomeLine: View {
    let name: String
    /// The holding's name, where the row is headed by its symbol.
    var under: String?
    let detail: String
    let amounts: [Double]
    let total: Double
    /// Worked out from a yield.
    let grey: Bool
    /// The first month that is a guess at what a maturity earns reinvested.
    var greyFrom: UInt32?
    /// The place of this month: before it the amounts are what was received.
    var realUntil: UInt32 = 0
    /// This month's amount was received: it is no guess either.
    var realNow = false
    let matures: UInt32?
    let principal: Double
    let strong: Bool
    let chevron: Bool?
    var indent: CGFloat = 0
    let nameWidth: CGFloat
    let cell: CGFloat
    let totalWidth: CGFloat
    /// The whole row, or on a phone one side of it.
    var part = Part.all
    let action: (() -> Void)?
    @State private var hovering = false

    enum Part { case all, name, months }

    var body: some View {
        Button(action: action ?? {}) {
            HStack(spacing: 0) {
                if part != .months {
                HStack(spacing: 0) {
                    if let chevron {
                        Image(systemName: "chevron.right")
                            .font(.ui(size: 9, weight: .bold))
                            .foregroundStyle(Ink.faint)
                            .rotationEffect(.degrees(chevron ? 90 : 0))
                            .frame(width: 20, alignment: .leading)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        Text(name).font(.ui(size: strong ? 14 : 13, weight: strong ? .medium : .regular))
                            .foregroundStyle(Ink.text).lineLimit(1)
                        Under(name: under, rest: detail, size: 11)
                    }
                    .padding(.leading, indent)
                    Spacer(minLength: 6)
                }
                .frame(width: nameWidth, alignment: .leading)
                }
                if part != .name {
                ForEach(Array(amounts.enumerated()), id: \.offset) { index, amount in
                    let ends = matures == UInt32(index)
                    let ahead = UInt32(index) >= realUntil && !(realNow && UInt32(index) == realUntil)
                    let guessed = ahead && (grey || greyFrom.map { UInt32(index) >= $0 } ?? false)
                    // A row of totals is in heavier figures and runs to five of them: shortened, they have room
                    // (Isaac, 2026-12-24). The total at the end of the row stays in full.
                    Text(compact(amount, tight: cell < 44 || strong))
                        .font(.ui(size: 12, weight: strong ? .medium : .regular)).monospacedDigit()
                        .foregroundStyle(guessed ? Ink.muted : Ink.text)
                        .lineLimit(1).minimumScaleFactor(0.75)
                        .padding(.bottom, 2)
                        // The month it matures is underlined.
                        .overlay(alignment: .bottom) {
                            if ends { Rectangle().fill(Ink.muted).frame(height: 1) }
                        }
                        .frame(width: cell, alignment: .trailing)
                        .help(ends ? "Matures this month: \(Format.money(principal)) comes back as well" : "")
                }
                Text(Format.hidden ? Format.dots : total.formatted(.number.precision(.fractionLength(0))))
                    .font(.ui(size: 12, weight: .medium)).monospacedDigit()
                    .foregroundStyle(grey ? Ink.muted : Ink.text)
                    .lineLimit(1).minimumScaleFactor(0.75)
                    // On the months' line: they stand over the room kept for a maturity's underline.
                    .padding(.bottom, 2)
                    .frame(width: totalWidth, alignment: .trailing)
                }
            }
            .padding(.leading, part == .months ? 0 : Device.rowEdge)
            .padding(.trailing, part == .name ? 0 : Device.rowEdge)
            .frame(height: strong ? 52 : 47)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering && action != nil ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        // Not disabled: that would grey the total row out.
        .allowsHitTesting(action != nil)
        .onHover { hovering = $0 }
    }
}

private struct MissingLine: View {
    let row: IncomeMissing
    /// Being saved as paying nothing.
    let busy: Bool
    let open: () -> Void
    /// None for a viewer, who can change nothing: the button is not shown.
    let payNothing: (() -> Void)?
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 8) {
            Button(action: open) {
                HStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(row.name).font(.ui(size: 14)).foregroundStyle(Ink.text).lineLimit(1)
                        Text(payNothing == nil
                             ? (row.wanting == "rate" ? "No interest rate entered." : "No income entered.")
                             : row.wanting == "rate"
                             ? "No interest rate entered. Open it to add one."
                             : "No income entered. Open it to add a yield or a yearly amount.")
                            .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 3 : 1)
                            .multilineTextAlignment(.leading)
                    }
                    Spacer(minLength: 12)
                    if !Device.phone {
                        Text(Format.money(row.value)).font(.figure).foregroundStyle(Ink.muted)
                    }
                }
                .padding(.vertical, 9)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if let payNothing {
            Button(busy ? "Saving" : row.wanting == "rate" ? "Pays no interest" : "Pays no income", action: payNothing)
                .buttonStyle(QuietButtonStyle())
                .disabled(busy)
                .lineLimit(1).fixedSize()
                .frame(width: Device.phone ? nil : 128, alignment: .trailing)
                .help(row.wanting == "rate"
                      ? "Sets its interest rate to 0 and takes it off this list"
                      : "Marks it as paying no income and takes it off this list")
            }
        }
        .padding(.leading, Device.rowEdge)
        .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
        .onHover { hovering = $0 }
    }
}

// MARK: Bars

/// A bar per month over a longer stretch. What was recorded as received is in full ink and what is expected
/// is lighter (Isaac, 2026-12-23: the two tones had marked the months in the table, and read as received and
/// expected). The months in the table have a line under them.
private struct IncomeBars: View {
    let months: [String]
    let amounts: [Double]
    /// Of each amount, what was received.
    var received: [Double] = []
    let window: Range<Int>
    @State private var hover: Int?

    private func key(_ color: Color, _ name: String) -> some View {
        HStack(spacing: 5) {
            RoundedRectangle(cornerRadius: 2).fill(color).frame(width: 9, height: 9)
            Text(name).font(.ui(size: 11)).foregroundStyle(Ink.muted)
        }
    }

    var body: some View {
        let numbers = months.compactMap(Months.parse)
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                let at = hover ?? numbers.first
                if let at, let index = numbers.firstIndex(of: at), index < amounts.count {
                    Text(Months.long(at)).font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    Text(Format.money(amounts[index])).font(.ui(size: 13, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
                }
                Spacer()
                if received.contains(where: { $0 != 0 }) { key(Ink.text, "Received") }
                key(Ink.muted.opacity(0.55), "Expected")
            }
            Chart {
                ForEach(Array(numbers.enumerated()), id: \.offset) { index, month in
                    let amount = index < amounts.count ? amounts[index] : 0
                    let came = min(max(index < received.count ? received[index] : 0, 0), max(amount, 0))
                    // A band per month, named so the bands keep their order. What came in stands under what is
                    // still expected of the month.
                    if came > 0 {
                        BarMark(x: .value("Month", months[index]), y: .value("Income", came), width: .ratio(0.62))
                            .clipShape(UnevenRoundedRectangle(topLeadingRadius: amount - came > 0 ? 0 : 3, topTrailingRadius: amount - came > 0 ? 0 : 3))
                            .foregroundStyle(Ink.text.opacity(hover == nil || hover == month ? 1 : 0.6))
                    }
                    if amount - came > 0 || came == 0 {
                        BarMark(x: .value("Month", months[index]), y: .value("Income", amount - came), width: .ratio(0.62))
                            .clipShape(UnevenRoundedRectangle(topLeadingRadius: 3, topTrailingRadius: 3))
                            .foregroundStyle(Ink.muted.opacity(hover == month ? 0.9 : 0.55))
                    }
                }
            }
            .chartXScale(domain: months)
            .chartXAxis {
                AxisMarks(values: months) { value in
                    if let name = value.as(String.self), let index = months.firstIndex(of: name), index < numbers.count,
                       (index == 0 && !Device.phone && numbers[0] % 3 != 2) || numbers[index] % (Device.phone ? 6 : 3) == 0 {
                        AxisValueLabel(centered: true) {
                            // A phone has room for the year alone where one begins.
                            Text(numbers[index] % 12 != 0 ? Months.short(numbers[index])
                                 : Device.phone ? String(numbers[index] / 12) : Months.long(numbers[index]))
                                .font(.ui(size: 10)).foregroundStyle(Ink.faint)
                        }
                    }
                }
            }
            // A quiet scale: bars say little without one.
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
            .chartOverlay { proxy in
                GeometryReader { geometry in
                    Scrub { x in
                        let origin = proxy.plotFrame.map { geometry[$0].origin.x } ?? 0
                        let name: String? = proxy.value(atX: x - origin)
                        hover = name.flatMap(Months.parse)
                    } end: { hover = nil }
                    // The months in the table, marked along the foot.
                    if let plot = proxy.plotFrame.map({ geometry[$0] }),
                       let from = numbers.firstIndex(where: { window.contains($0) }),
                       let to = numbers.lastIndex(where: { window.contains($0) }),
                       let start = proxy.position(forX: months[from]), let end = proxy.position(forX: months[to]) {
                        let step = numbers.count > 1 ? plot.width / CGFloat(numbers.count) : plot.width
                        Rectangle().fill(Ink.text)
                            .frame(width: end - start + step * 0.8, height: 2)
                            .position(x: plot.minX + (start + end) / 2, y: plot.maxY + 1)
                            .allowsHitTesting(false)
                    }
                }
            }
            .frame(height: 150)
        }
    }
}

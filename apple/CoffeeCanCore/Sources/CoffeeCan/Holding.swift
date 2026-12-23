// One holding, to read: what it is and what it is worth, how it has done,
// what it was bought for lot by lot, and what it pays. Editing is a button
// away and not the first thing shown. The sums are done in the core.

import Charts
import CoffeeCanCore
import SwiftUI

/// What the page's chart draws.
private enum HoldingChart: String, Identifiable {
    case value = "Value"
    case price = "Price"
    case income = "Income"

    var id: String { rawValue }
}

/// One line of a list of facts: a name and what it is.
private struct Fact: Identifiable {
    let id = UUID()
    let label: String
    let value: String
    var tint = Ink.text
    /// Set when the fact leads somewhere, such as the property a loan is on.
    var action: (() -> Void)?

    init(_ label: String, _ value: String, tint: Color = Ink.text, action: (() -> Void)? = nil) {
        self.label = label
        self.value = value
        self.tint = tint
        self.action = action
    }
}

struct HoldingPage: View {
    /// The holding as it is shown: one owner's part when the app is narrowed to one.
    let holding: HoldingView
    /// The portfolio on screen, to find a property's loans and a debt's property.
    let view: PortfolioView
    /// The name of the page this one was opened from.
    let from: String
    let back: () -> Void
    let edit: () -> Void
    /// Opens another holding's page.
    let open: (String) -> Void

    @EnvironmentObject private var model: AppModel
    @AppStorage("incomeReinvest") private var reinvest = true
    /// The chart picked on the page, once one has been.
    @State private var picked: HoldingChart?

    /// The chart to show: the one picked, or else the one that goes with the
    /// page it was opened from. Development only: COFFEECAN_CHART=Income
    /// starts on another.
    private var chart: HoldingChart {
        picked ?? HoldingChart(rawValue: ProcessInfo.processInfo.environment["COFFEECAN_CHART"] ?? "")
            ?? (from == HoldingChart.income.rawValue ? .income : .value)
    }
    @State private var range = ChartRange.all
    @State private var showingAllPayments = false
    /// A payment being typed on the page, in the table of those received. Development only:
    /// COFFEECAN_SHOW=holding with COFFEECAN_ADD_INCOME=1 opens the row.
    @State private var addingPayment = ProcessInfo.processInfo.environment["COFFEECAN_ADD_INCOME"] == "1"
    @State private var paymentDate = Dates.show(Dates.iso(Date()))
    @State private var paymentAmount = ""
    @State private var paymentAccount: String?
    @State private var paymentProblem: String?
    @State private var savingPayment = false
    /// A lot being typed on the page, under those held. Development only: COFFEECAN_ADD_LOT=1 opens the row.
    @State private var addingLot = ProcessInfo.processInfo.environment["COFFEECAN_ADD_LOT"] == "1"
    @State private var lotQuantity = ""
    @State private var lotDate = Dates.show(Dates.iso(Date()))
    @State private var lotCost = ""
    @State private var lotAccount: String?
    @State private var lotProblem: String?
    @State private var savingLot = false
    /// The notes are open until folded. Development only: COFFEECAN_NOTES=0 starts with them folded.
    @State private var notesOpen = ProcessInfo.processInfo.environment["COFFEECAN_NOTES"] != "0"

    /// A portfolio of this holding alone, for the sums that take a portfolio.
    private var alone: PortfolioView {
        var one = view
        one.holdings = [holding]
        one.positions = view.positions.filter { $0.holdingId == holding.id }
        return one
    }

    private var sign: Double { holding.debt ? -1 : 1 }
    private var isGold: Bool { holding.key.caseInsensitiveCompare(goldSymbol) == .orderedSame }
    private var isProperty: Bool {
        holding.priceSource == "manual" && !holding.debt && holding.offPlan == nil
            && holding.assetType.caseInsensitiveCompare("Real estate") == .orderedSame
    }

    private func measured(from start: String?, to end: String? = nil) -> Performance {
        performance(view: alone, history: model.history, query: PerformanceQuery(from: start, to: end, by: .holding, hidden: []))
    }

    var body: some View {
        let everything = measured(from: nil)
        let row = everything.groups.first?.holdings.first
        let months = incomeMonths()
        let prices = pricePoints()
        let charts = availableCharts(everything, prices: prices, income: months)

        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 2) {
                Button(action: back) {
                    HStack(spacing: 6) {
                        Image(systemName: "chevron.left").font(.ui(size: 10, weight: .bold))
                        Text(from)
                    }
                }
                .buttonStyle(QuietButtonStyle())
                .keyboardShortcut(.cancelAction)
                Spacer()
                if !model.viewOnly { Button("Edit", action: edit).buttonStyle(QuietButtonStyle(tint: Ink.text)) }
            }
            .padding(.leading, -10)

            headline(everything.total, next: months.next).padding(.top, 18).id(model.hideBalances)

            if let shown = charts.contains(chart) ? chart : charts.first {
                VStack(alignment: .leading, spacing: 10) {
                    // On a phone the two rows of tabs do not fit side by side.
                    let layout = Device.phone ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6)) : AnyLayout(HStackLayout())
                    layout {
                        if charts.count > 1 {
                            Tabs(options: charts.map { ($0, $0.rawValue) }, selection: Binding(get: { shown }, set: { picked = $0 }))
                                .padding(.leading, -11)
                        } else {
                            Eyebrow(shown.rawValue)
                        }
                        if !Device.phone { Spacer() }
                        if shown != .income {
                            Tabs(options: ChartRange.allCases.map { ($0, $0.rawValue) }, selection: $range)
                                .padding(.leading, Device.phone ? -11 : 0)
                        }
                    }
                    switch shown {
                    case .value: PerformanceChartView(chart: ranged(everything.chart))
                    case .price: PriceChart(points: ranged(prices), unit: priceUnit)
                    case .income: MonthBars(months: months.names, amounts: months.amounts, firstAhead: months.firstAhead,
                                            currency: view.viewCurrency)
                    }
                }
                .padding(.top, 30)
                .id("\(model.hideBalances) \(shown.rawValue)")
            }

            // Side by side, or one under the other on a phone.
            let pair = Device.phone ? AnyLayout(VStackLayout(alignment: .leading, spacing: 30)) : AnyLayout(HStackLayout(alignment: .top, spacing: 48))
            pair {
                facts("Position", position(row))
                facts("Details", details())
            }
            .padding(.top, Device.phone ? 30 : 38)
            .id(model.hideBalances)

            if let special = special(), !special.rows.isEmpty {
                facts(special.title, special.rows, columns: 2).padding(.top, 34).id(model.hideBalances)
            }
            if !holding.notes.isEmpty {
                notes.padding(.top, 34)
            }
            if !holding.scheduled.isEmpty {
                scheduled.padding(.top, 34).id(model.hideBalances)
            }
            if !holding.debt, everything.total.lots > 0 {
                periods(everything.total).padding(.top, 34).id(model.hideBalances)
            }
            if !holding.lots.isEmpty {
                lots(row).padding(.top, 34).id(model.hideBalances)
            }
            if !holding.debt, months.next > 0.5 || !holding.distributions.isEmpty || canAddPayment {
                income(months).padding(.top, 34).id(model.hideBalances)
            }
        }
    }

    // MARK: Headline

    private func headline(_ total: Measure, next: Double) -> some View {
        let labels = [holding.assetType, holding.subtype, holding.theme].filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        return VStack(alignment: .leading, spacing: 10) {
            Eyebrow(labels.isEmpty ? (holding.debt ? "Debt" : "Holding") : labels.joined(separator: "  ·  "))
            HStack(alignment: .center, spacing: 10) {
                HoldingTile(holding: holding, size: Device.phone ? 30 : 36)
                Text(holding.name).font(.ui(size: Device.phone ? 24 : 30, weight: .semibold)).tracking(-0.6).foregroundStyle(Ink.text).lineLimit(1)
                if holding.name != holding.key, !holding.key.isEmpty {
                    Text(holding.key).font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.faint).lineLimit(1)
                }
            }
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(Format.money(holding.value.map { $0 * sign }))
                    .font(.ui(size: Device.phone ? 42 : 56, weight: .semibold)).tracking(-1.8).monospacedDigit().foregroundStyle(Ink.text)
                    .lineLimit(1).minimumScaleFactor(0.5)
                Text(view.viewCurrency).font(.ui(size: 18, weight: .medium)).foregroundStyle(Ink.faint)
            }
            // The last known price, and why today's is missing (Isaac, 2026-12-05: the date alone said nothing of
            // what was wrong).
            if let warning = holding.priceDate.map({ "Last known price, from \(Dates.show($0))." + (holding.problem.map { " " + $0 } ?? "") }) ?? holding.problem {
                Text(warning).font(.body13).foregroundStyle(Ink.down).fixedSize(horizontal: false, vertical: true)
            }
            Stats {
                if holding.dayChange != nil {
                    stat("Today", Format.signedMoney(holding.dayChange.map { $0 * sign }), Format.percent(holding.dayChangePct),
                         Ink.change(holding.dayChange.map { $0 * sign }))
                }
                if !holding.debt {
                    if total.lots > 0 {
                        // With what it has paid, when that is counted.
                        stat(abs(total.income) >= 0.5 ? "Gain, with income" : "Gain", Format.signedMoney(total.gain),
                             total.simplePct.map { Format.percent($0) } ?? "", Ink.change(total.gain))
                        if let yearly = total.shownAnnual {
                            stat("A year", Format.percent(yearly), "", Ink.text)
                        }
                    } else if let gain = holding.gain {
                        stat("Gain", Format.signedMoney(gain), Format.percent(holding.gainPct), Ink.change(gain))
                    }
                    if next > 0.5 {
                        let yield = holding.value.flatMap { $0 > 0 ? next / $0 * 100 : nil }
                        stat("Income, next 12 months", Format.money(next),
                             yield.map { "\($0.formatted(.number.precision(.fractionLength(0...1))))%" } ?? "", Ink.text)
                    }
                } else if let rate = holding.yieldPct {
                    stat("Interest", "\(rate.formatted(.number.precision(.fractionLength(0...3))))%", "", Ink.text)
                }
            }
            .padding(.top, 8)
        }
    }

    private func stat(_ label: String, _ value: String, _ detail: String, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Eyebrow(label)
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(value).font(.ui(size: 16, weight: .medium)).monospacedDigit().foregroundStyle(color)
                if !detail.isEmpty {
                    Text(detail).font(.ui(size: 13)).monospacedDigit().foregroundStyle(Ink.muted)
                }
            }
            .lineLimit(1)
        }
    }

    // MARK: Charts

    private func availableCharts(_ everything: Performance, prices: [PriceChart.Point],
                                 income: (names: [String], amounts: [Double], firstAhead: Int, next: Double)) -> [HoldingChart] {
        var found: [HoldingChart] = []
        if everything.chart.dates.count > 2 { found.append(.value) }
        // The price of a property under construction is a figure of the sums, not one anyone quotes.
        if prices.count > 2, holding.offPlan == nil { found.append(.price) }
        if !holding.debt, income.amounts.contains(where: { abs($0) >= 0.5 }) { found.append(.income) }
        return found
    }

    /// The holding's price on each logged day, as the log has it, and today's as it is now.
    private func pricePoints() -> [PriceChart.Point] {
        guard let history = model.history,
              let series = history.unitPrices.first(where: { $0.holdingId == holding.id }),
              series.values.count == history.dates.count else { return [] }
        // A bond's price is per 1 of face in the log and per 100 on screen.
        let scale: Double = holding.bond != nil ? 100 : 1
        var points: [PriceChart.Point] = history.dates.indices.compactMap { index in
            guard let price = series.values[index], let date = Dates.parse(history.dates[index]) else { return nil }
            return PriceChart.Point(date: date, price: price * scale, estimated: history.estimated[index])
        }
        // The log has a day's price as it was when the app was first opened that day, or none yet for today. The
        // line ends on the price the page shows, unless that one is itself an older, last known price.
        if let price = holding.price, holding.priceDate == nil, !points.isEmpty, let today = Dates.parse(Dates.iso(Date())) {
            let now = PriceChart.Point(date: today, price: price * scale, estimated: false)
            if let last = points.last, last.date >= today { points[points.count - 1] = now } else { points.append(now) }
        }
        return points
    }

    private var priceUnit: String {
        holding.bond != nil ? "per 100" : holding.priceCurrency
    }

    private func ranged(_ points: [PriceChart.Point]) -> [PriceChart.Point] {
        guard let last = points.last?.date, let start = range.start(from: last) else { return points }
        return points.filter { $0.date >= start }
    }

    private func ranged(_ chart: PerformanceChart) -> PerformanceChart {
        guard let last = chart.dates.last.flatMap(Dates.parse), let start = range.start(from: last) else { return chart }
        let kept = chart.dates.indices.filter { (Dates.parse(chart.dates[$0]) ?? .distantPast) >= start }
        return PerformanceChart(dates: kept.map { chart.dates[$0] }, value: kept.map { chart.value[$0] }, moneyIn: kept.map { chart.moneyIn[$0] },
                                income: kept.map { $0 < chart.income.count ? chart.income[$0] : 0 })
    }

    /// What it paid in the last twelve months and is expected to pay in the
    /// next twelve, month by month, in the view currency.
    private func incomeMonths() -> (names: [String], amounts: [Double], firstAhead: Int, next: Double) {
        guard !holding.debt else { return ([], [], 0, 0) }
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        let parts = calendar.dateComponents([.year, .month], from: Date())
        let now = (parts.year ?? 0) * 12 + (parts.month ?? 1) - 1
        let start = now - 12
        let name = String(format: "%04d-%02d", start / 12, start % 12 + 1)
        let result = CoffeeCanCore.income(view: alone, query: IncomeQuery(start: name, months: 24, by: .holding, hidden: [], reinvest: reinvest))
        let amounts = Array(result.amounts)
        let ahead = min(12, amounts.count)
        return (result.months, amounts, ahead, amounts.dropFirst(ahead).reduce(0, +))
    }

    // MARK: Notes

    /// What the user keeps with the holding. Its heading folds it away.
    private var notes: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button {
                notesOpen.toggle()
            } label: {
                HStack(spacing: 6) {
                    Eyebrow("Notes")
                    Image(systemName: notesOpen ? "chevron.up" : "chevron.down").font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.muted)
                    Spacer(minLength: 0)
                }
                .padding(.bottom, 8)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            Hairline()
            if notesOpen {
                Text(Self.linked(holding.notes))
                    .font(.ui(size: 14)).lineSpacing(4).foregroundStyle(Ink.text).tint(Ink.text)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 640, alignment: .leading)
                    .padding(.vertical, 12)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The notes with their web and mail addresses made links.
    static func linked(_ notes: String) -> AttributedString {
        var text = AttributedString(notes)
        guard let finder = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.link.rawValue) else { return text }
        for match in finder.matches(in: notes, range: NSRange(notes.startIndex..., in: notes)) {
            guard let url = match.url, ["http", "https", "mailto"].contains(url.scheme?.lowercased() ?? ""),
                  let range = Range(match.range, in: notes),
                  let from = AttributedString.Index(range.lowerBound, within: text),
                  let to = AttributedString.Index(range.upperBound, within: text) else { continue }
            text[from..<to].link = url
            text[from..<to].underlineStyle = .single
        }
        return text
    }

    // MARK: Facts

    private func facts(_ title: String, _ rows: [Fact], columns: Int = 1) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow(title).padding(.bottom, 8)
            Hairline()
            if columns == 2, !Device.phone {
                // Two columns of the same facts, read down the first and then the second.
                let half = (rows.count + 1) / 2
                HStack(alignment: .top, spacing: 48) {
                    VStack(spacing: 0) { ForEach(rows.prefix(half)) { factRow($0) } }
                    VStack(spacing: 0) { ForEach(rows.dropFirst(half)) { factRow($0) } }
                }
            } else {
                ForEach(rows) { factRow($0) }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func factRow(_ fact: Fact) -> some View {
        VStack(spacing: 0) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(fact.label).font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 12)
                if let action = fact.action {
                    Button(action: action) {
                        HStack(spacing: 5) {
                            Text(fact.value)
                            Image(systemName: "chevron.right").font(.ui(size: 8, weight: .bold))
                        }
                        .font(.ui(size: 14)).foregroundStyle(Ink.text)
                    }
                    .buttonStyle(.plain)
                } else {
                    Text(fact.value).font(.ui(size: 14)).monospacedDigit().foregroundStyle(fact.tint)
                        .multilineTextAlignment(.trailing)
                }
            }
            .padding(.vertical, 8)
            Hairline()
        }
    }

    private func percent(_ value: Double, digits: Int = 2) -> String {
        "\(value.formatted(.number.precision(.fractionLength(0...digits))))%"
    }

    private func own(_ amount: Double) -> String { "\(Format.money(amount)) \(holding.currency)" }

    /// How much is held, at what price, and what that comes to.
    private func position(_ row: PerformanceRow?) -> [Fact] {
        var rows: [Fact] = []
        let quantity = holding.quantity
        if let plan = holding.offPlan, plan.contractPrice > 0 {
            rows.append(Fact("Paid so far", "\(own(plan.paid)), \(percent(plan.paid / plan.contractPrice * 100, digits: 1))"))
        } else if holding.bond != nil {
            rows.append(Fact("Face amount", Format.quantity(quantity)))
        } else if isGold {
            rows.append(Fact("Pure gold", Format.hidden ? Format.dots : "\(quantity.formatted(.number.precision(.fractionLength(0...3)))) oz"))
        } else if (isProperty || (holding.debt && holding.priceSource == "manual")), quantity != 1 {
            rows.append(Fact(holding.debt ? "Share owed" : "Share owned", percent(quantity * 100)))
        } else if holding.commitment == nil, !(holding.priceSource == "manual" && quantity == 1) {
            rows.append(Fact(holding.priceSource == "ticker" ? "Shares" : "Quantity", Format.quantity(quantity)))
        }
        if holding.offPlan == nil, let price = holding.price {
            let typed = holding.priceSource == "manual"
            let shown = holding.bond != nil
                ? "\((price * 100).formatted(.number.precision(.fractionLength(2)))) per 100"
                : typed && Format.hidden ? Format.dots : Format.price(price, holding.priceCurrency)
            rows.append(Fact(typed ? (holding.debt ? "Balance" : "Value, as typed") : "Price", shown))
        }
        rows.append(Fact(holding.debt ? "Owed" : "Value", "\(Format.money(holding.value)) \(view.viewCurrency)"))
        if !holding.debt {
            let paid = holding.lots.compactMap(\.costBasis).reduce(0, +)
            if paid > 0 {
                rows.append(Fact("Cost", own(paid)))
                if holding.priceSource == "ticker" || holding.priceSource == "formula", quantity > 0, !Format.hidden {
                    rows.append(Fact("Average cost", Format.price(paid / quantity, holding.currency)))
                }
            }
            if let gain = holding.gain {
                rows.append(Fact("Gain on price", "\(Format.signedMoney(gain))  \(Format.percent(holding.gainPct))", tint: Ink.change(gain)))
            }
            if let income = row?.measure.income, abs(income) >= 0.5 {
                rows.append(Fact("Income received or counted", Format.money(income)))
            }
        }
        if let day = holding.dayChange {
            rows.append(Fact("Today", "\(Format.signedMoney(day * sign))  \(Format.percent(holding.dayChangePct))", tint: Ink.change(day * sign)))
        }
        return rows
    }

    /// What it is, where it is held and how it is priced.
    private func details() -> [Fact] {
        var rows: [Fact] = []
        let accounts = Array(Set(holding.lots.map(\.account).filter { !$0.isEmpty })).sorted()
        let owners = Array(Set(holding.lots.map(\.owner).filter { !$0.isEmpty })).sorted()
        if !accounts.isEmpty { rows.append(Fact(accounts.count == 1 ? "Account" : "Accounts", accounts.joined(separator: ", "))) }
        if !owners.isEmpty { rows.append(Fact(owners.count == 1 ? "Owner" : "Owners", owners.joined(separator: ", "))) }
        let source: String
        switch holding.priceSource {
        case "ticker": source = "Google Finance"
        case "formula": source = "A formula in the spreadsheet"
        case "estimated": source = "Estimated from cost to maturity"
        case "manual": source = "Typed by hand"
        default: source = "No price yet"
        }
        rows.append(Fact("Priced by", source))
        if let quoted = holding.asOf, holding.priceSource == "ticker" { rows.append(Fact("Last trade", quoted)) }
        if holding.priceSource == "manual", holding.bond == nil {
            rows.append(Fact("Last checked", holding.reviewed.map(Dates.show) ?? "Not since it was entered"))
        }
        if holding.currency != view.viewCurrency { rows.append(Fact("Currency", holding.currency)) }
        if let rate = holding.yieldPct, !holding.debt, rate > 0 { rows.append(Fact("Yield entered", percent(rate, digits: 3))) }
        if let each = holding.dividend {
            rows.append(Fact("Dividend a share, a year", "\(each.formatted(.number.precision(.fractionLength(0...4)))) \(holding.currency)"))
        }
        if !holding.payMonths.isEmpty, holding.payMonths.count < 12 {
            let names = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
            rows.append(Fact("Pays in", holding.payMonths.map { names[Int($0) - 1] }.joined(separator: " ")))
        }
        if !holding.taxKind.isEmpty { rows.append(Fact("Income taxed as", holding.taxKind.capitalized)) }
        if !holding.countsAs.isEmpty {
            rows.append(Fact("Counts as", holding.countsAs.map { "\($0.label) \(percent($0.pct, digits: 1))" }.joined(separator: ", ")))
        }
        if holding.notInvestable { rows.append(Fact("Target plans", "Left out")) }
        return rows
    }

    /// The facts only this kind of holding has.
    private func special() -> (title: String, rows: [Fact])? {
        if let bond = holding.bond {
            var rows: [Fact] = []
            if let maturity = bond.maturityDate { rows.append(Fact("Matures", Dates.show(maturity))) }
            if let coupon = bond.couponPct { rows.append(Fact("Coupon", percent(coupon, digits: 3))) }
            if let times = bond.couponFrequency { rows.append(Fact("Coupons a year", plain(times))) }
            if !bond.identifier.isEmpty { rows.append(Fact("Identifier", bond.identifier)) }
            if holding.priceSource == "estimated", bond.couponPct == nil, let rate = holding.yieldPct {
                rows.append(Fact("Rate", "\(percent(rate, digits: 3)) a year"))
            }
            return ("Bond", rows)
        }
        if let plan = holding.offPlan {
            var rows = [
                Fact("Contract price", own(plan.contractPrice)),
                Fact("Worth now, the whole of it", plan.fullValue.map(own) ?? "–"),
                Fact("Paid toward the price", own(plan.paid)),
                Fact("Still to pay", own(plan.unpaid)),
            ]
            let fees = holding.lots.filter(\.fee).compactMap(\.costBasis).reduce(0, +)
            let later = holding.scheduled.filter(\.fee).compactMap(\.costBasis).reduce(0, +)
            if fees > 0 { rows.append(Fact("Fees and taxes paid, on top", own(fees))) }
            if later > 0 { rows.append(Fact("Fees and taxes still to come", own(later))) }
            if let worth = plan.fullValue { rows.append(Fact("Counted at: worth less what is to pay", own(worth - plan.unpaid))) }
            rows += secured()
            return ("Under construction", rows)
        }
        if holding.commitment != nil, let fund = privateFunds(view: alone).funds.first?.measure {
            let times: (Double?) -> String = { $0.map { "\($0.formatted(.number.precision(.fractionLength(2))))x" } ?? "–" }
            return ("Private fund", [
                Fact("Committed", Format.money(fund.commitment)),
                Fact("Paid in", Format.money(fund.called)),
                Fact("Still to be called", fund.unfunded >= 0.5 ? Format.money(fund.unfunded) : "–"),
                Fact("Paid back", fund.distributed >= 0.5 ? Format.money(fund.distributed) : "–"),
                Fact("Multiple, value and paid back", times(fund.tvpi)),
                Fact("Multiple, paid back alone", times(fund.dpi)),
                Fact("A year, by the dates of calls", fund.irrPct.map { Format.percent($0) } ?? "–"),
            ])
        }
        if holding.debt {
            var rows: [Fact] = []
            if let rate = holding.yieldPct { rows.append(Fact("Interest rate", percent(rate, digits: 3))) }
            if let security = view.holdings.first(where: { $0.id == holding.securedBy }) {
                rows.append(Fact("Secured by", security.name.isEmpty ? security.key : security.name) { open(security.id) })
            }
            let borrowed = holding.lots.compactMap(\.costBasis).reduce(0, +)
            if borrowed > 0 { rows.append(Fact("Original amount", own(borrowed))) }
            if let started = holding.lots.compactMap(\.purchaseDate).min() { rows.append(Fact("Started", Dates.show(started))) }
            return ("Debt", rows)
        }
        if isProperty {
            var rows: [Fact] = []
            if let rent = holding.incomeMonthly, rent > 0 { rows.append(Fact("Net income a month", own(rent))) }
            rows += secured()
            return ("Property", rows)
        }
        return nil
    }

    /// The loans on a property, and what is left of it after them.
    private func secured() -> [Fact] {
        let loans = view.holdings.filter { $0.debt && $0.securedBy == holding.id }
        var rows = loans.map { loan in
            Fact("Loan: \(loan.name.isEmpty ? loan.key : loan.name)", Format.money(loan.value)) { open(loan.id) }
        }
        let owed = loans.compactMap(\.value).reduce(0, +)
        if owed > 0, let value = holding.value {
            rows.append(Fact("Equity", "\(Format.money(value - owed)) \(view.viewCurrency)"))
            if value > 0 { rows.append(Fact("Loan to value", percent(owed / value * 100, digits: 0))) }
        }
        return rows
    }

    // MARK: Scheduled payments

    private var scheduled: some View {
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow(holding.offPlan != nil ? "Payments still to come" : "Calls still to come").padding(.bottom, 8)
            Hairline()
            ForEach(holding.scheduled, id: \.id) { lot in
                HStack(spacing: 12) {
                    Text(lot.purchaseDate.map(Dates.show) ?? "No date").font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                        .frame(width: Device.phone ? 92 : 110, alignment: .leading)
                    Text([lot.note, lot.fee ? "on top of the price" : "", lot.account.isEmpty ? lot.owner : lot.account].filter { !$0.isEmpty }.joined(separator: "  ·  "))
                        .font(.body13).foregroundStyle(Ink.muted).lineLimit(1)
                    Spacer(minLength: 12)
                    Text(lot.costBasis.map(own) ?? "–").font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                }
                .padding(.vertical, 8)
                Hairline()
            }
        }
    }

    // MARK: Performance by period

    private enum PeriodColumn {
        static let from: CGFloat = 130
        static let money: CGFloat = 130
        static let rate: CGFloat = 86
    }

    private func periods(_ everything: Measure) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Eyebrow("Performance")
                Spacer()
                if !Device.phone {
                    Eyebrow("Measured from").frame(width: PeriodColumn.from, alignment: .trailing)
                    Eyebrow("Start and added").frame(width: PeriodColumn.money, alignment: .trailing)
                    Eyebrow("Gain").frame(width: PeriodColumn.money, alignment: .trailing)
                    Eyebrow("Return").frame(width: PeriodColumn.rate, alignment: .trailing)
                    Eyebrow("A year").frame(width: PeriodColumn.rate, alignment: .trailing)
                }
            }
            .padding(.bottom, 8)
            Hairline()
            ForEach(PerformancePeriod.allCases) { period in
                let measure = period == .all ? everything : measured(from: period.start(), to: period.end()).total
                if Device.phone {
                    // The columns do not fit: the figures go under the period.
                    VStack(alignment: .leading, spacing: 8) {
                        HStack(alignment: .firstTextBaseline) {
                            Text(Self.periodName(period)).font(.ui(size: 14, weight: period == .all ? .medium : .regular)).foregroundStyle(Ink.text)
                            Spacer(minLength: 8)
                            Text(measure.since.map { "from \(Dates.show($0))" } ?? "").font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                        }
                        HStack(alignment: .top, spacing: 8) {
                            Mini(label: "Start and added", value: Format.money(measure.moneyIn), color: Ink.muted)
                            Mini(label: "Gain", value: Format.signedMoney(measure.gain), color: Ink.change(measure.gain))
                            Mini(label: "Return", value: measure.simplePct.map { Format.percent($0) } ?? "–")
                            Mini(label: "A year", value: measure.shownAnnual.map { Format.percent($0) } ?? "–",
                                 color: measure.shownAnnual == nil ? Ink.faint : Ink.text)
                        }
                    }
                    .padding(.vertical, 10)
                } else {
                HStack(spacing: 0) {
                    Text(Self.periodName(period)).font(.ui(size: 14, weight: period == .all ? .medium : .regular)).foregroundStyle(Ink.text)
                    Spacer()
                    figure(measure.since.map(Dates.show) ?? "–", Ink.muted, PeriodColumn.from)
                    figure(Format.money(measure.moneyIn), Ink.muted, PeriodColumn.money)
                    figure(Format.signedMoney(measure.gain), Ink.change(measure.gain), PeriodColumn.money)
                    // The gain over what was put in, as the Performance view has it.
                    figure(measure.simplePct.map { Format.percent($0) } ?? "–", Ink.text, PeriodColumn.rate)
                    figure(measure.shownAnnual.map { Format.percent($0) } ?? "–", measure.shownAnnual == nil ? Ink.faint : Ink.text, PeriodColumn.rate)
                }
                .padding(.vertical, 9)
                }
                Hairline()
            }
            Text("A period starts from what the holding was worth on its first day, by the logged history, and adds what was bought since. The return weighs each amount by its date, and counts income where it is recorded or entered.")
                .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true).padding(.top, 10)
        }
    }

    private static func periodName(_ period: PerformancePeriod) -> String {
        switch period {
        case .month: "1 month"
        case .quarter: "3 months"
        case .thisYear: "This year"
        case .lastYear: "Last year"
        case .year: "1 year"
        case .threeYears: "3 years"
        case .all: "Since it was bought"
        }
    }

    private func figure(_ text: String, _ color: Color, _ width: CGFloat) -> some View {
        Text(text).font(.ui(size: 14)).monospacedDigit().foregroundStyle(color)
            .lineLimit(1).fixedSize().frame(width: width, alignment: .trailing)
    }

    // MARK: Lots

    private enum LotColumn {
        static let quantity: CGFloat = 96
        static let money: CGFloat = 110
        static let rate: CGFloat = 80
    }

    /// What the lots are ordered by, once a heading is clicked (Isaac, 2026-12-05); until then, as the
    /// spreadsheet has them.
    private enum LotSort { case date, quantity, cost, value, gain, simple, annual }
    // COFFEECAN_LOTSORT=value or date presets it in a development run.
    @State private var lotSort: LotSort? = ["value": LotSort.value, "date": .date][ProcessInfo.processInfo.environment["COFFEECAN_LOTSORT"] ?? ""]
    @State private var lotAscending = false

    /// A heading of the lots' table: a click orders by it, another turns the order round.
    private func lotHead(_ title: String, _ column: LotSort, width: CGFloat?) -> some View {
        Button {
            if lotSort == column { lotAscending.toggle() } else { lotSort = column; lotAscending = column == .date }
        } label: {
            HStack(spacing: 3) {
                if lotSort == column {
                    Image(systemName: lotAscending ? "arrow.up" : "arrow.down")
                        .font(.ui(size: 8, weight: .bold)).foregroundStyle(Ink.muted)
                }
                Eyebrow(title)
            }
            .frame(width: width, alignment: width == nil ? .leading : .trailing)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(column == .date ? "Sort by the day it was bought" : "Sort by \(title.lowercased())")
    }

    /// The lots in the order asked for. One without the figure comes last, whichever way round.
    private func orderedLots(_ row: PerformanceRow?) -> [LotView] {
        guard let lotSort else { return holding.lots }
        func figure(_ lot: LotView) -> Double? {
            let measured = row?.lots.first { $0.lotId == lot.id }
            let measure = lot.fee ? nil : measured?.measure
            switch lotSort {
            case .date: return lot.purchaseDate.flatMap(Dates.parse)?.timeIntervalSince1970
            case .quantity: return lot.quantity
            case .cost: return lot.costBasis
            case .value:
                if lot.fee { return nil }
                return measured?.value ?? holding.value.flatMap { holding.quantity != 0 ? $0 * (lot.quantity ?? 0) / holding.quantity : nil }
            case .gain: return measure?.gain
            case .simple: return measure?.simplePct
            case .annual: return measure?.shownAnnual
            }
        }
        return holding.lots.sorted { a, b in
            switch (figure(a), figure(b)) {
            case let (x?, y?): return lotAscending ? x < y : x > y
            case (_?, nil): return true
            default: return false
            }
        }
    }

    private var lotsTitle: String {
        if holding.offPlan != nil { return "Payments made" }
        if holding.commitment != nil { return "Capital calls" }
        if isProperty || holding.debt { return "Owners" }
        return holding.lots.count == 1 ? "Lot" : "Lots"
    }

    /// Whether a lot's quantity is a number of things, worth a column.
    private var countsUnits: Bool {
        holding.offPlan == nil && holding.commitment == nil && !(holding.priceSource == "manual" && holding.bond == nil)
    }

    private func lots(_ row: PerformanceRow?) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                // The first heading orders by the day bought, the others by their figure.
                lotHead(lotsTitle, .date, width: nil)
                Spacer()
                if Device.phone {
                    lotHead(holding.debt ? "Owed" : "Value", .value, width: LotColumn.money)
                } else {
                if countsUnits { lotHead(holding.bond != nil ? "Face" : "Quantity", .quantity, width: LotColumn.quantity) }
                lotHead(holding.debt ? "Amount" : "Cost", .cost, width: LotColumn.money)
                lotHead(holding.debt ? "Owed" : "Value", .value, width: LotColumn.money)
                if !holding.debt {
                    lotHead("Gain", .gain, width: LotColumn.money)
                    lotHead("Return", .simple, width: LotColumn.rate)
                    lotHead("A year", .annual, width: LotColumn.rate)
                }
                }
            }
            .padding(.bottom, 8)
            Hairline()
            ForEach(orderedLots(row), id: \.id) { lot in
                let measured = row?.lots.first { $0.lotId == lot.id }
                // A fee holds nothing: a gain and a return of its own would say nothing.
                let measure = lot.fee ? nil : measured?.measure
                let worth: Double? = lot.fee ? nil : measured?.value ?? holding.value.flatMap { value in
                    holding.quantity != 0 ? value * (lot.quantity ?? 0) / holding.quantity : nil
                }
                if Device.phone {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack(alignment: .firstTextBaseline) {
                            Text(lot.purchaseDate.map(Dates.show) ?? "No date").font(.ui(size: 14)).monospacedDigit()
                                .foregroundStyle(lot.purchaseDate == nil ? Ink.faint : Ink.text)
                            Spacer(minLength: 8)
                            Text(Format.money(worth)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                        }
                        let where_ = lotDetail(lot, measured)
                        if !where_.isEmpty {
                            Text(where_).font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                        }
                        HStack(alignment: .top, spacing: 8) {
                            if countsUnits { Mini(label: holding.bond != nil ? "Face" : "Quantity", value: Format.quantity(lot.quantity ?? 0)) }
                            Mini(label: holding.debt ? "Amount" : "Cost", value: lot.costBasis.map { Format.money($0) } ?? "–", color: Ink.muted)
                            if !holding.debt {
                                Mini(label: "Gain", value: measure.map { Format.signedMoney($0.gain) } ?? "–",
                                     color: measure.map { Ink.change($0.gain) } ?? Ink.faint)
                                Mini(label: "Return", value: measure?.simplePct.map { Format.percent($0) } ?? "–",
                                     color: measure?.simplePct == nil ? Ink.faint : Ink.text)
                                Mini(label: "A year", value: measure?.shownAnnual.map { Format.percent($0) } ?? "–",
                                     color: measure?.shownAnnual == nil ? Ink.faint : Ink.text)
                            }
                        }
                    }
                    .padding(.vertical, 10)
                } else {
                HStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(lot.purchaseDate.map(Dates.show) ?? "No date").font(.ui(size: 14)).monospacedDigit()
                            .foregroundStyle(lot.purchaseDate == nil ? Ink.faint : Ink.text)
                        let where_ = lotDetail(lot, measured)
                        if !where_.isEmpty {
                            Text(where_).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 12)
                    if countsUnits { figure(Format.quantity(lot.quantity ?? 0), Ink.text, LotColumn.quantity) }
                    figure(lot.costBasis.map { Format.money($0) } ?? "–", Ink.muted, LotColumn.money)
                    figure(Format.money(worth), Ink.text, LotColumn.money)
                    if !holding.debt {
                        figure(measure.map { Format.signedMoney($0.gain) } ?? "–", measure.map { Ink.change($0.gain) } ?? Ink.faint, LotColumn.money)
                        figure(measure?.simplePct.map { Format.percent($0) } ?? "–", measure?.simplePct == nil ? Ink.faint : Ink.text, LotColumn.rate)
                        figure(measure?.shownAnnual.map { Format.percent($0) } ?? "–", measure?.shownAnnual == nil ? Ink.faint : Ink.text, LotColumn.rate)
                    }
                }
                .padding(.vertical, 8)
                }
                Hairline()
            }
            if lotAsk != .none {
                if addingLot {
                    lotRow.padding(.vertical, 12)
                    Hairline()
                } else {
                    Button("Add a lot") { addingLot = true; lotProblem = nil }
                        .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10).padding(.top, 6)
                }
            }
            if holding.currency != view.viewCurrency, !holding.debt {
                Text("Cost is in \(holding.currency), as entered. Value and gain are in \(view.viewCurrency).")
                    .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true).padding(.top, 10)
            }
        }
    }

    /// Whether a lot can be typed here, and what it asks for, is the core's to say (form.rs lot_ask).
    private var lotAsk: LotAsk {
        model.viewOnly ? .none : formLotAsk(holding: holding, holdings: view.holdings, dates: Dates.forCore)
    }

    /// The account the new lot goes in: the one picked, or where the last lot is.
    private var lotHeldIn: String { lotAccount ?? holding.lots.last?.account ?? "" }

    /// One lot, typed under the table: how much, the day bought and what it cost, and the account when there is a choice.
    private var lotRow: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .bottom, spacing: 8) {
                Field(label: lotAsk == .face ? "Face amount" : "Quantity", text: $lotQuantity, kind: .number,
                      prompt: lotAsk == .face ? "10,000" : "1", autofocus: true)
                    .frame(width: Device.phone ? 92 : 110)
                Field(label: "Bought", text: $lotDate, kind: .date, prompt: Dates.show("2024-03-15"))
                    .frame(width: Device.phone ? 124 : 144)
                Field(label: holding.currency.isEmpty ? "Total cost" : "Total cost, \(holding.currency)", text: $lotCost,
                      kind: .number, prompt: "Optional", onSubmit: saveLot)
                    .frame(maxWidth: Device.phone ? .infinity : 170)
                if !Device.phone { Spacer(minLength: 0); lotButtons }
            }
            if heldIn.count > 1 || (heldIn.count == 1 && holding.lots.contains { $0.account.isEmpty }) {
                Flow(spacing: 5) {
                    ForEach(heldIn, id: \.self) { name in
                        Chip(title: name, selected: lotHeldIn == name) { lotAccount = name }
                    }
                    Chip(title: "No account", selected: lotHeldIn.isEmpty) { lotAccount = "" }
                }
            }
            if let lotProblem {
                Text(lotProblem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
            if Device.phone { lotButtons }
        }
    }

    private var lotButtons: some View {
        HStack(spacing: 4) {
            Button("Cancel") { addingLot = false; lotProblem = nil }.buttonStyle(QuietButtonStyle()).disabled(savingLot)
            Button("Add", action: saveLot).buttonStyle(PrimaryButtonStyle()).disabled(savingLot)
        }
    }

    private func saveLot() {
        guard !savingLot else { return }
        let read = formWithLot(holding: holding, holdings: view.holdings, quantity: lotQuantity, date: lotDate, cost: lotCost,
                               account: lotHeldIn, dates: Dates.forCore)
        if let problem = read.problem { lotProblem = problem; return }
        guard let changing = read.update else { return }
        savingLot = true
        lotProblem = nil
        Task {
            do {
                try await model.saveHolding(id: holding.id, changes: changing.changes, lotEdits: changing.lotEdits,
                                            newLots: changing.newLots, deleted: changing.deletedLots)
                addingLot = false
                lotQuantity = ""
                lotCost = ""
                lotAccount = nil
            } catch {
                lotProblem = plainWords(error)
            }
            savingLot = false
        }
    }

    private func lotDetail(_ lot: LotView, _ measured: PerformanceLot?) -> String {
        var parts: [String] = []
        if !lot.note.isEmpty { parts.append(lot.note) }
        if !lot.account.isEmpty { parts.append(lot.account) }
        if !lot.owner.isEmpty { parts.append(lot.owner) }
        if (isProperty || holding.debt), let share = lot.quantity, holding.lots.count > 1 { parts.append(percent(share * 100)) }
        if countsUnits, let each = measured?.unitCost, !Format.hidden { parts.append("at \(Format.price(each, holding.currency))") }
        if lot.fee { parts.append("fee or tax, on top of the price") }
        if lot.planned { parts.append("planned, to be confirmed") }
        switch measured?.reason {
        case "no_date": parts.append("no purchase date, so no return")
        case "no_cost": parts.append("no cost, so no return")
        default: break
        }
        return parts.joined(separator: "  ·  ")
    }

    // MARK: Income

    private func income(_ months: (names: [String], amounts: [Double], firstAhead: Int, next: Double)) -> some View {
        let received = holding.distributions.sorted { $0.date > $1.date }
        let last = months.amounts.prefix(months.firstAhead).reduce(0, +)
        let paid = holding.lots.compactMap(\.costBasis).reduce(0, +) * (holding.currencyRate ?? 1)
        var rows: [Fact] = []
        if months.next > 0.5 {
            rows.append(Fact("Expected, next 12 months", "\(Format.money(months.next)) \(view.viewCurrency)"))
            if let value = holding.value, value > 0 { rows.append(Fact("As a share of its value", percent(months.next / value * 100))) }
            if paid > 0 { rows.append(Fact("As a share of what it cost", percent(months.next / paid * 100))) }
        }
        if last > 0.5 { rows.append(Fact("Recorded, last 12 months", "\(Format.money(last)) \(view.viewCurrency)")) }
        if !received.isEmpty {
            rows.append(Fact("Recorded in all", own(received.reduce(0) { $0 + $1.amount })))
        }
        return VStack(alignment: .leading, spacing: 0) {
            if !rows.isEmpty { facts("Income", rows, columns: rows.count > 3 ? 2 : 1) }
            if !received.isEmpty || canAddPayment {
                HStack(alignment: .firstTextBaseline) {
                    Eyebrow(holding.commitment != nil ? "Distributions received" : "Payments received")
                    Spacer()
                    if canAddPayment, !addingPayment {
                        Button("Add income") { addingPayment = true; paymentProblem = nil }
                            .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.trailing, -10)
                    }
                }
                .padding(.top, rows.isEmpty ? 0 : 26).padding(.bottom, 8)
                Hairline()
                if addingPayment {
                    paymentRow.padding(.vertical, 10)
                    Hairline()
                }
                ForEach(Array((showingAllPayments ? received : Array(received.prefix(6))).enumerated()), id: \.offset) { _, payment in
                    HStack(spacing: 12) {
                        Text(Dates.show(payment.date)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                            .frame(width: Device.phone ? 92 : 110, alignment: .leading)
                        Text([payment.kind.capitalized, payment.note].filter { !$0.isEmpty }.joined(separator: "  ·  "))
                            .font(.body13).foregroundStyle(Ink.muted).lineLimit(1)
                        Spacer(minLength: 12)
                        Text(own(payment.amount)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                    }
                    .padding(.vertical, 8)
                    Hairline()
                }
                if received.count > 6 {
                    Button(showingAllPayments ? "Show the latest only" : "Show all \(received.count)") { showingAllPayments.toggle() }
                        .buttonStyle(QuietButtonStyle()).padding(.leading, -10).padding(.top, 6)
                }
            }
        }
    }
    /// A payment can be typed here: the spreadsheet can be changed, and the holding is one that can pay.
    private var canAddPayment: Bool {
        !model.viewOnly && !holding.debt && holding.offPlan == nil
            && holding.subtype.caseInsensitiveCompare("Physical cash") != .orderedSame
    }

    /// The accounts this holding is held in. With more than one, the payment asks which was paid.
    private var heldIn: [String] {
        var seen: [String] = []
        for name in holding.lots.map(\.account) where !name.isEmpty && !seen.contains(name) { seen.append(name) }
        return seen
    }

    /// The account the payment is recorded for: the one picked, or the only one the holding is held in.
    private var paidAccount: String {
        paymentAccount ?? (heldIn.count == 1 ? heldIn[0] : "")
    }

    /// One payment, typed in the table itself: a date, the amount, and the account when there is a choice.
    private var paymentRow: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .bottom, spacing: 8) {
                Field(label: "Date", text: $paymentDate, kind: .date, prompt: Dates.show("2026-09-15"))
                    .frame(width: Device.phone ? 132 : 140)
                Field(label: holding.currency.isEmpty ? "Amount" : "Amount, \(holding.currency)", text: $paymentAmount,
                      kind: .number, prompt: "In total", onSubmit: savePayment, autofocus: true)
                    .frame(maxWidth: Device.phone ? .infinity : 160)
                if !Device.phone { Spacer(minLength: 0); paymentButtons }
            }
            if heldIn.count > 1 {
                Flow(spacing: 5) {
                    ForEach(heldIn, id: \.self) { name in
                        Chip(title: name, selected: paidAccount == name) { paymentAccount = name }
                    }
                    Chip(title: "No account", selected: paidAccount.isEmpty) { paymentAccount = "" }
                }
            }
            if let paymentProblem {
                Text(paymentProblem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
            if Device.phone { paymentButtons }
        }
    }

    private var paymentButtons: some View {
        HStack(spacing: 4) {
            Button("Cancel") { addingPayment = false; paymentProblem = nil }.buttonStyle(QuietButtonStyle()).disabled(savingPayment)
            Button("Add", action: savePayment).buttonStyle(PrimaryButtonStyle()).disabled(savingPayment)
        }
    }

    private func savePayment() {
        guard !savingPayment else { return }
        let read = formWithPayment(holding: holding, holdings: view.holdings, date: paymentDate, amount: paymentAmount,
                                   account: paidAccount, dates: Dates.forCore)
        if let problem = read.problem { paymentProblem = problem; return }
        savingPayment = true
        paymentProblem = nil
        Task {
            do {
                try await model.saveDistributions(holdingId: holding.id, payments: read.payments)
                addingPayment = false
                paymentAmount = ""
                paymentAccount = nil
            } catch {
                paymentProblem = plainWords(error)
            }
            savingPayment = false
        }
    }
}

// MARK: Price chart

/// The price over time: one flat line, no axes.
private struct PriceChart: View {
    struct Point: Identifiable, Equatable {
        let date: Date
        let price: Double
        let estimated: Bool
        var id: Date { date }
    }

    let points: [Point]
    /// What the price is in: a currency, or "per 100" for a bond.
    let unit: String
    @State private var hover: Point?

    var body: some View {
        let low = points.map(\.price).min() ?? 0
        let high = points.map(\.price).max() ?? 1
        let pad = max((high - low) * 0.12, abs(high) * 0.001, 0.0001)
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if let point = hover ?? points.last {
                    Text("\(point.price.formatted(.number.precision(.fractionLength(2)))) \(unit)")
                        .font(.ui(size: 13, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
                    Text(point.date.formatted(.dateTime.day().month(.abbreviated).year()) + (point.estimated ? " · estimated" : ""))
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    if let first = points.first, first.price > 0, hover == nil {
                        let change = (point.price / first.price - 1) * 100
                        Text(Format.percent(change)).font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.change(change * 100))
                    }
                }
                Spacer()
            }
            .lineLimit(1)
            Chart {
                ForEach(points) { point in
                    LineMark(x: .value("Date", point.date), y: .value("Price", point.price))
                        .interpolationMethod(.linear)
                        .lineStyle(StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))
                        .foregroundStyle(Ink.text)
                }
                if let hover {
                    RuleMark(x: .value("Date", hover.date)).lineStyle(StrokeStyle(lineWidth: 1)).foregroundStyle(Ink.line)
                    PointMark(x: .value("Date", hover.date), y: .value("Price", hover.price))
                        .symbolSize(36).foregroundStyle(Ink.text)
                }
            }
            .dateAxis(from: points.first?.date, to: points.last?.date)
            // A quiet scale, as on the other charts. A price is shown whether or not balances are hidden.
            .chartYAxis {
                AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { value in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 1)).foregroundStyle(Ink.line)
                    AxisValueLabel {
                        if let amount = value.as(Double.self) {
                            Text(Format.openScale(amount)).font(.ui(size: 10)).monospacedDigit().foregroundStyle(Ink.faint)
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
                            hover = points.min { abs($0.date.timeIntervalSince(date)) < abs($1.date.timeIntervalSince(date)) }
                        }
                    } end: { hover = nil }
                }
            }
            .frame(height: 190)
        }
    }
}

// MARK: Income by month

/// A bar a month: what was recorded behind us, and what is expected ahead,
/// fainter, as estimates are elsewhere in the app.
private struct MonthBars: View {
    /// `YYYY-MM`, oldest first.
    let months: [String]
    let amounts: [Double]
    /// The place of this month: before it the amounts are what was recorded.
    let firstAhead: Int
    let currency: String
    @State private var hover: String?

    private static let short = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    private func name(_ month: String, long: Bool) -> String {
        let parts = month.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 2, (1...12).contains(parts[1]) else { return month }
        return long ? "\(Self.short[parts[1] - 1]) \(parts[0])" : Self.short[parts[1] - 1]
    }

    /// How many months apart the names under the bars are: fewer fit on a phone.
    private static var step: Int { Device.phone ? 6 : 3 }

    /// Under the bars: the month, with its year where a year is first seen.
    private func tick(_ index: Int) -> String {
        let month = months[index]
        let year = month.prefix(4)
        let firstOfYear = index < Self.step || months[index - Self.step].prefix(4) != year
        let parts = month.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 2, (1...12).contains(parts[1]) else { return month }
        return firstOfYear ? "\(Self.short[parts[1] - 1]) ’\(String(year.suffix(2)))" : Self.short[parts[1] - 1]
    }

    var body: some View {
        let count = min(months.count, amounts.count)
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if let hover, let index = months.firstIndex(of: hover), index < count {
                    Text(name(hover, long: true)).font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    Text("\(Format.money(amounts[index])) \(currency)").font(.ui(size: 13, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
                    Text(index < firstAhead ? "recorded" : "expected").font(.ui(size: 12)).foregroundStyle(Ink.faint)
                } else {
                    Text("Recorded in the last 12 months, expected in the next 12").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                }
                Spacer()
            }
            .lineLimit(1)
            Chart {
                ForEach(0..<count, id: \.self) { index in
                    BarMark(x: .value("Month", months[index]), y: .value("Income", amounts[index]), width: .ratio(0.62))
                        .clipShape(UnevenRoundedRectangle(topLeadingRadius: 3, topTrailingRadius: 3))
                        .foregroundStyle(hover == months[index] ? Ink.text : index < firstAhead ? Ink.text.opacity(0.82) : Ink.faint)
                }
            }
            .chartXScale(domain: Array(months.prefix(count)))
            .chartXAxis {
                AxisMarks(values: Array(months.prefix(count))) { value in
                    if let month = value.as(String.self), let index = months.firstIndex(of: month), index % Self.step == 0 {
                        AxisValueLabel(centered: true) {
                            Text(tick(index)).font(.ui(size: 10)).foregroundStyle(Ink.faint)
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
                        hover = proxy.value(atX: x - origin)
                    } end: { hover = nil }
                }
            }
            .frame(height: 190)
        }
    }
}

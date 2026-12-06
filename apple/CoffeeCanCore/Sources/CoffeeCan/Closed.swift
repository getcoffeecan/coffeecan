// What has been sold: each lot's cost, what it fetched, what it paid while
// held and the return that makes, to search and to look back on. The rows
// live in the spreadsheet's Closed tab; the sums are done in the core.

import CoffeeCanCore
import SwiftUI

private enum ClosedColumn {
    static let money: CGFloat = 100
    static let rate: CGFloat = 74
}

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

    /// The labels there are to pick from, for each kind.
    private var labels: [Dimension: [String]] {
        var out: [Dimension: [String]] = [:]
        for dimension in Dimension.filters {
            out[dimension] = Set(lots.map { Self.label($0, dimension) }).sorted()
        }
        return out
    }

    /// What is picked, as the core takes it: a lot with no label has an empty one.
    private var only: ClosedFilter {
        func picked(_ dimension: Dimension) -> [String] {
            facets.picked(dimension).map { $0 == dimension.unlabelled ? "" : $0 }
        }
        return ClosedFilter(assetTypes: picked(.type), themes: picked(.theme), accounts: picked(.account),
                            owners: picked(.owner), taxes: picked(.tax))
    }

    var body: some View {
        let result = closedReport(view: view, by: by, search: search, owner: owner, only: only)
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Sold")
            if result.all == 0 {
                Text("Nothing sold yet. When you sell something, open it and use “Record a sale” at the bottom of its page: it moves here with what it cost, what it fetched and what it paid you while you held it.")
                    .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 560, minHeight: 140, alignment: .leading)
            } else {
                headline(result.total).padding(.top, 18).id(model.hideBalances)
                notes(result).padding(.top, 18)
                controls.padding(.top, 30)
                if result.total.lots == 0 {
                    Text(facets.isEmpty ? "Nothing sold matches “\(search)”." : "Nothing sold matches.").font(.body14).foregroundStyle(Ink.muted)
                        .frame(maxWidth: .infinity, minHeight: 120)
                } else {
                    table(result).padding(.top, 14).id(model.hideBalances)
                }
            }
        }
        .onAppear {
            // Development only: COFFEECAN_FILTER="Asset type:Stocks" starts narrowed, as in Performance.
            if let preset = ProcessInfo.processInfo.environment["COFFEECAN_FILTER"]?.split(separator: ":", maxSplits: 1).map(String.init),
               preset.count == 2, let dimension = Dimension.filters.first(where: { $0.rawValue == preset[0] }), facets.isEmpty {
                for label in preset[1].split(separator: ",") { facets.toggle(dimension, String(label)) }
            }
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
            lines.append("\(unmeasured) sold lot\(unmeasured == 1 ? " has" : "s have") no cost or no purchase date, so \(unmeasured == 1 ? "it is" : "they are") listed but not in the returns. You can fill these in on the Closed tab of your spreadsheet.")
        }
        return VStack(alignment: .leading, spacing: 4) {
            ForEach(lines, id: \.self) { line in
                Text(line).font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    // MARK: Controls

    private var controls: some View {
        VStack(alignment: .leading, spacing: 12) {
            Field(label: "", text: $search, prompt: Device.phone ? "Search: a name, an account, a year" : "Search: a name, an account, an owner, a year, a word from a note")
                .frame(maxWidth: 460)
            FacetFilter(labels: labels, facets: $facets, open: $filtering)
            GroupBy(options: Self.cuts, selection: $by)
        }
    }

    // MARK: Table

    private func table(_ result: ClosedReport) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Eyebrow(Self.cuts.first { $0.0 == by }?.1 ?? "")
                Spacer()
                if Device.phone { Eyebrow("Gain · Return") }
                if !Device.phone {
                Eyebrow("Cost").frame(width: ClosedColumn.money, alignment: .trailing)
                Eyebrow("Proceeds").frame(width: ClosedColumn.money, alignment: .trailing)
                Eyebrow("Income").frame(width: ClosedColumn.money, alignment: .trailing)
                Eyebrow("Gain").frame(width: ClosedColumn.money, alignment: .trailing)
                Eyebrow("Return").frame(width: ClosedColumn.rate, alignment: .trailing)
                Eyebrow("A year").frame(width: ClosedColumn.rate, alignment: .trailing)
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.bottom, 8)
            Hairline()
            ForEach(result.groups, id: \.label) { group in
                // A search opens everything it finds.
                let isOpen = expanded.contains(group.label) || !search.trimmingCharacters(in: .whitespaces).isEmpty
                ClosedLine(name: group.label.isEmpty ? "None" : group.label,
                           detail: "\(group.rows.count) sold lot\(group.rows.count == 1 ? "" : "s")",
                           cost: group.measure.cost, measure: group.measure, strong: true, chevron: isOpen) {
                    expanded.formSymmetricDifference([group.label])
                }
                if isOpen {
                    ForEach(Array(group.rows.enumerated()), id: \.offset) { _, row in
                        ClosedLine(name: title(row), detail: detail(row),
                                   cost: (row.lot.cost ?? 0) * (row.lot.toView ?? 0), measure: row.measure,
                                   strong: false, chevron: nil, action: nil)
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

/// One row of the table: a group, or a sold lot.
private struct ClosedLine: View {
    let name: String
    let detail: String
    let cost: Double
    let measure: ClosedMeasure
    let strong: Bool
    let chevron: Bool?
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
                    Text(name).font(.ui(size: strong ? 15 : 14, weight: strong ? .medium : .regular))
                        .foregroundStyle(Ink.text).lineLimit(1)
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

// Private funds side by side: what was committed, what has been called and
// is still to come, what came back, and the multiples and yearly return
// that makes. The sums are done in the core.

import CoffeeCanCore
import SwiftUI

private enum FundColumn {
    static let money: CGFloat = 96
    static let small: CGFloat = 62
}

struct PrivateFundsView: View {
    /// What is shown: one owner's part when one is picked.
    let view: PortfolioView
    let edit: (String) -> Void

    @EnvironmentObject private var model: AppModel

    var body: some View {
        let result = privateFunds(view: view)
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Private funds")
            if result.funds.isEmpty {
                Text("No private funds yet. Add one with Add, under “My own value”, by picking “Private fund”: what you committed, what it is worth now, and each capital call.")
                    .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 560, minHeight: 140, alignment: .leading)
            } else {
                headline(result.total).padding(.top, 18).id(model.hideBalances)
                notes.padding(.top, 18)
                table(result).padding(.top, 34).id(model.hideBalances)
            }
        }
    }

    private func headline(_ total: PrivateMeasure) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(Format.money(total.unfunded))
                    .font(.ui(size: Device.phone ? 48 : 60, weight: .semibold))
                    .tracking(-2)
                    .monospacedDigit()
                    .foregroundStyle(Ink.text)
                VStack(alignment: .leading, spacing: 3) {
                    Text("still to be called").font(.ui(size: 16, weight: .medium)).foregroundStyle(Ink.muted)
                    Text("of \(Format.money(total.commitment)) committed").font(.ui(size: 13)).foregroundStyle(Ink.faint)
                }
            }
            Stats {
                stat("Paid in", Format.money(total.called))
                stat("Paid back", Format.money(total.distributed))
                stat("Value now", Format.money(total.value))
                stat("Multiple", multiple(total.tvpi))
                stat("A year", total.irrPct.map { Format.percent($0) } ?? "–")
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

    private func multiple(_ value: Double?) -> String {
        value.map { "\($0.formatted(.number.precision(.fractionLength(2))))x" } ?? "–"
    }

    private var notes: some View {
        Text("Still to be called is the commitment less what has been paid in: money to keep within reach. The multiple is value now plus what was paid back, over what was paid in; “back” is what was paid back alone, over paid in. The yearly return weighs each call and each distribution by its date. Values are the funds' own, as you last typed them.")
            .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: 680, alignment: .leading)
    }

    private func table(_ result: PrivateReport) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Eyebrow("Fund")
                Spacer()
                if Device.phone { Eyebrow("Value · Multiple") }
                if !Device.phone {
                Eyebrow("Committed").frame(width: FundColumn.money, alignment: .trailing)
                Eyebrow("Paid in").frame(width: FundColumn.money, alignment: .trailing)
                Eyebrow("To call").frame(width: FundColumn.money, alignment: .trailing)
                Eyebrow("Paid back").frame(width: FundColumn.money, alignment: .trailing)
                Eyebrow("Value").frame(width: FundColumn.money, alignment: .trailing)
                Eyebrow("Back").frame(width: FundColumn.small, alignment: .trailing)
                Eyebrow("Multiple").frame(width: FundColumn.small + 10, alignment: .trailing)
                Eyebrow("A year").frame(width: FundColumn.small + 6, alignment: .trailing)
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.bottom, 8)
            Hairline()
            ForEach(result.funds, id: \.holdingId) { fund in
                FundLine(name: fund.name, detail: detail(fund), measure: fund.measure, strong: false) { edit(fund.holdingId) }
                Hairline()
            }
            if result.funds.count > 1 {
                FundLine(name: "Total", detail: "", measure: result.total, strong: true, action: nil)
            }
        }
    }

    private func detail(_ fund: PrivateFund) -> String {
        var parts: [String] = []
        if !fund.assetType.isEmpty { parts.append(fund.assetType) }
        if let vintage = fund.vintage { parts.append("since \(String(vintage))") }
        parts.append("\(fund.calls) call\(fund.calls == 1 ? "" : "s")")
        if fund.measure.irrPct == nil, fund.calls > 0 { parts.append("a call has no date") }
        return parts.joined(separator: "  ·  ")
    }
}

/// One fund, or the total.
private struct FundLine: View {
    let name: String
    let detail: String
    let measure: PrivateMeasure
    let strong: Bool
    let action: (() -> Void)?
    @State private var hovering = false

    var body: some View {
        let named = VStack(alignment: .leading, spacing: 3) {
            Text(name).font(.ui(size: strong ? 15 : 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
            if !detail.isEmpty {
                Text(detail).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 2 : 1)
                    .multilineTextAlignment(.leading)
            }
        }
        Button(action: action ?? {}) {
            HStack(spacing: 0) {
                if Device.phone {
                    // Eight columns do not fit: the value and multiple beside the
                    // name, the rest as small figures underneath.
                    VStack(alignment: .leading, spacing: 9) {
                        HStack(alignment: .top, spacing: 0) {
                            named
                            Spacer(minLength: 12)
                            VStack(alignment: .trailing, spacing: 3) {
                                Text(Format.money(measure.value)).font(.ui(size: 14, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
                                Text(times(measure.tvpi)).font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                            }
                            .lineLimit(1).fixedSize()
                        }
                        HStack(spacing: 8) {
                            Mini(label: "Committed", value: Format.money(measure.commitment), color: Ink.muted)
                            Mini(label: "Paid in", value: Format.money(measure.called))
                            Mini(label: "To call", value: measure.unfunded >= 0.5 ? Format.money(measure.unfunded) : "–")
                        }
                        HStack(spacing: 8) {
                            Mini(label: "Paid back", value: measure.distributed >= 0.5 ? Format.money(measure.distributed) : "–", color: Ink.muted)
                            Mini(label: "Back", value: times(measure.dpi), color: Ink.muted)
                            Mini(label: "A year", value: measure.irrPct.map { Format.percent($0) } ?? "–")
                        }
                    }
                } else {
                named
                Spacer(minLength: 12)
                figure(Format.money(measure.commitment), Ink.muted, FundColumn.money)
                figure(Format.money(measure.called), Ink.text, FundColumn.money)
                figure(measure.unfunded >= 0.5 ? Format.money(measure.unfunded) : "–", measure.unfunded >= 0.5 ? Ink.text : Ink.faint, FundColumn.money)
                figure(measure.distributed >= 0.5 ? Format.money(measure.distributed) : "–", Ink.muted, FundColumn.money)
                figure(Format.money(measure.value), Ink.text, FundColumn.money)
                figure(times(measure.dpi), Ink.muted, FundColumn.small)
                figure(times(measure.tvpi), Ink.text, FundColumn.small + 10)
                figure(measure.irrPct.map { Format.percent($0) } ?? "–", measure.irrPct == nil ? Ink.faint : Ink.text, FundColumn.small + 6)
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, strong ? 13 : 10)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering && action != nil ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .allowsHitTesting(action != nil)
        .onHover { hovering = $0 }
    }

    private func times(_ value: Double?) -> String {
        value.map { "\($0.formatted(.number.precision(.fractionLength(2))))x" } ?? "–"
    }

    private func figure(_ text: String, _ color: Color, _ width: CGFloat) -> some View {
        Text(text).font(.ui(size: 14, weight: strong ? .medium : .regular)).monospacedDigit().foregroundStyle(color)
            .lineLimit(1).fixedSize().frame(width: width, alignment: .trailing)
    }
}

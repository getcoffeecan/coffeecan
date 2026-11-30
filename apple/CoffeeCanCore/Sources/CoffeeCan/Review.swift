// A quiet list of what is worth a look: what matures soon, values typed by
// hand that have sat a while, and details that are missing. Each value can
// be ticked as still right or retyped on the spot. Nothing here interrupts:
// the list waits until it is opened.

import CoffeeCanCore
import SwiftUI

struct ReviewView: View {
    /// The whole portfolio: a review is not narrowed to an owner.
    let view: PortfolioView
    let edit: (String) -> Void

    @EnvironmentObject private var model: AppModel
    /// What was ticked or retyped since the page was opened, to show as done.
    @State private var done: [Finished] = []
    @State private var busy: Set<String> = []
    @State private var typed: [String: String] = [:]
    @State private var problem: String?

    struct Finished: Identifiable, Equatable {
        let id: String
        let name: String
        let what: String
    }

    var body: some View {
        let result = review(view: view)
        let left = Int(result.due)
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Review")
            headline(left: left).padding(.top, 18)
            if let problem {
                Text(problem).font(.body13).foregroundStyle(Ink.alert).padding(.top, 12)
            }
            if !result.maturing.isEmpty {
                section("Maturing") {
                    ForEach(result.maturing, id: \.holdingId) { item in
                        maturity(item)
                        Hairline()
                    }
                }
            }
            if !result.stale.isEmpty {
                section("Still right?", trailing: result.stale.count > 1 ? ("All still right", { confirm(result.stale) }) : nil) {
                    ForEach(result.stale, id: \.holdingId) { item in
                        stale(item)
                        Hairline()
                    }
                }
            }
            if !done.isEmpty {
                section("Done just now") {
                    ForEach(done) { entry in
                        HStack(spacing: 12) {
                            tick(on: true)
                            Text(entry.name).font(.system(size: 14)).foregroundStyle(Ink.muted).strikethrough(color: Ink.faint)
                            Text(entry.what).font(.system(size: 12)).foregroundStyle(Ink.faint)
                            Spacer()
                        }
                        .padding(.horizontal, 12).padding(.vertical, 9)
                        Hairline()
                    }
                }
            }
            if !result.gaps.isEmpty {
                section("Worth completing") {
                    ForEach(result.gaps, id: \.kind) { gap in
                        VStack(alignment: .leading, spacing: 8) {
                            Text(title(gap.kind)).font(.system(size: 14)).foregroundStyle(Ink.text)
                            Flow(spacing: 5) {
                                ForEach(gap.holdings, id: \.holdingId) { holding in
                                    Chip(title: holding.name) { edit(holding.holdingId) }
                                }
                            }
                        }
                        .padding(.horizontal, 12).padding(.vertical, 12)
                        Hairline()
                    }
                }
            }
        }
        .animation(.snappy(duration: 0.22), value: done)
        .animation(.snappy(duration: 0.22), value: left)
    }

    // MARK: Headline

    private func headline(left: Int) -> some View {
        let total = left + done.count
        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                if left == 0 {
                    Image(systemName: "checkmark.circle.fill").font(.system(size: 44, weight: .medium)).foregroundStyle(Ink.up)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("All up to date").font(.system(size: 28, weight: .semibold)).tracking(-0.5).foregroundStyle(Ink.text)
                        Text("Nothing needs a look.").font(.system(size: 13)).foregroundStyle(Ink.faint)
                    }
                } else {
                    Text("\(left)")
                        .font(.system(size: 60, weight: .semibold)).tracking(-2).monospacedDigit().foregroundStyle(Ink.text)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(left == 1 ? "thing to look at" : "things to look at").font(.system(size: 16, weight: .medium)).foregroundStyle(Ink.muted)
                        if !done.isEmpty {
                            Text("\(done.count) done just now").font(.system(size: 13)).foregroundStyle(Ink.faint)
                        }
                    }
                }
            }
            if total > 0, !done.isEmpty {
                // How far through the list this sitting has got.
                GeometryReader { geometry in
                    ZStack(alignment: .leading) {
                        Capsule().fill(Ink.surface)
                        Capsule().fill(Ink.up).frame(width: geometry.size.width * CGFloat(done.count) / CGFloat(total))
                    }
                }
                .frame(width: 260, height: 4)
            }
            Text("Prices from the market look after themselves. What you type by hand, a balance, a property's value, a private fund, comes back here when it has sat a while: balances after about a month, other values after about three. Tick it if it is still right, or type the new figure.")
                .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 620, alignment: .leading)
        }
    }

    private func section<Content: View>(_ title: String, trailing: (String, () -> Void)? = nil,
                                        @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Eyebrow(title)
                Spacer()
                if let trailing {
                    Button(trailing.0, action: trailing.1).buttonStyle(QuietButtonStyle())
                }
            }
            .padding(.horizontal, 12).padding(.bottom, 8)
            Hairline()
            content()
        }
        .padding(.top, 34)
    }

    // MARK: Rows

    private func tick(on: Bool) -> some View {
        ZStack {
            Circle().strokeBorder(on ? Ink.up : Ink.line, lineWidth: 1.5)
            if on {
                Circle().fill(Ink.up)
                Image(systemName: "checkmark").font(.system(size: 10, weight: .bold)).foregroundStyle(Ink.background)
            }
        }
        .frame(width: 22, height: 22)
    }

    private func maturity(_ item: ReviewItem) -> some View {
        let days = Int(item.days ?? 0)
        let when = item.date.map(Dates.show) ?? ""
        let detail = days < 0
            ? "Matured \(-days) day\(days == -1 ? "" : "s") ago, on \(when). Record the sale or remove it."
            : days == 0 ? "Matures today." : "Matures in \(days) day\(days == 1 ? "" : "s"), on \(when)."
        return HStack(spacing: 12) {
            Image(systemName: days < 0 ? "clock.badge.exclamationmark" : "clock")
                .font(.system(size: 14)).foregroundStyle(days < 0 ? Ink.down : Ink.muted).frame(width: 22)
            VStack(alignment: .leading, spacing: 3) {
                Text(item.name).font(.system(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                Text(detail).font(.system(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
            }
            Spacer(minLength: 12)
            Text(Format.money(item.value)).font(.figure).foregroundStyle(Ink.text)
            Button("Open") { edit(item.holdingId) }.buttonStyle(QuietButtonStyle())
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
    }

    private func stale(_ item: ReviewItem) -> some View {
        let what = item.kind == "balance" ? (item.debt ? "Balance owed" : "Balance") : "Value"
        let age = item.days.map { "last confirmed \($0) days ago" } ?? "never confirmed"
        let working = busy.contains(item.holdingId)
        let entered = typed[item.holdingId] ?? ""
        let changed = parseNumber(entered).map { $0 != item.typed } ?? false
        return HStack(spacing: 12) {
            Button { confirm([item]) } label: { tick(on: working) }
                .buttonStyle(.plain)
                .disabled(working)
                .help("Still right")
            VStack(alignment: .leading, spacing: 3) {
                Text(item.name).font(.system(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                Text("\(what) \(age)").font(.system(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
            }
            Spacer(minLength: 12)
            if let current = item.typed, !model.hideBalances {
                // One figure stands for the whole holding: retype it here.
                Field(label: "", text: Binding(get: { typed[item.holdingId] ?? plain(current) }, set: { typed[item.holdingId] = $0 }),
                      kind: .number, prompt: plain(current)) {
                    if changed { update(item) }
                }
                .frame(width: 130)
                Text(item.currency).font(.system(size: 12)).foregroundStyle(Ink.faint).frame(width: 34, alignment: .leading)
                Button("Update") { update(item) }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    .disabled(!changed || working)
                    .opacity(changed ? 1 : 0)
            } else {
                Text(Format.money(item.value)).font(.figure).foregroundStyle(Ink.text)
            }
            Button("Open") { edit(item.holdingId) }.buttonStyle(QuietButtonStyle())
        }
        .padding(.horizontal, 12).padding(.vertical, 8)
    }

    private func title(_ kind: String) -> String {
        switch kind {
        case "no_price": "No price today, so not counted anywhere"
        case "no_cost_or_date": "A purchase with no cost or no date, so left out of the returns"
        default: "No income entered: add a yield or mark it as paying none"
        }
    }

    // MARK: Doing

    /// Ticks holdings as still right.
    private func confirm(_ items: [ReviewItem]) {
        let ids = items.map(\.holdingId)
        busy.formUnion(ids)
        problem = nil
        Task {
            do {
                try await model.markReviewed(ids)
                done.append(contentsOf: items.map { Finished(id: $0.holdingId, name: $0.name, what: "still right") })
            } catch {
                problem = error.localizedDescription
            }
            busy.subtract(ids)
        }
    }

    /// Saves a figure retyped in the list, which also marks it as looked at.
    private func update(_ item: ReviewItem) {
        guard let value = parseNumber(typed[item.holdingId] ?? ""), value >= 0 else {
            problem = "Enter the new figure for \(item.name) as a number."
            return
        }
        busy.insert(item.holdingId)
        problem = nil
        Task {
            do {
                var changes = HoldingChanges()
                changes.price = .manual(value)
                try await model.saveHolding(id: item.holdingId, changes: changes, lotEdits: [], newLots: [], deleted: [])
                typed[item.holdingId] = nil
                done.append(Finished(id: item.holdingId, name: item.name, what: "updated to \(Format.money(value)) \(item.currency)"))
            } catch {
                problem = "\(item.name) was not changed: \(error.localizedDescription)"
            }
            busy.remove(item.holdingId)
        }
    }
}

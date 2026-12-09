// A quiet list of what is worth a look: what matures soon, values typed by
// hand that have sat a while, and details that are missing. Each value can
// be ticked as still right or retyped on the spot. Nothing here interrupts:
// the list waits until it is opened.

import CoffeeCanCore
import SwiftUI

extension ExpectedPayment {
    /// What tells one payment from another: the holding, the month, and the
    /// account where the holding sits in more than one.
    var key: String { account.isEmpty ? "\(holdingId)|\(month)" : "\(holdingId)|\(month)|\(account)" }
}

struct ReviewView: View {
    /// The whole portfolio: a review is not narrowed to an owner.
    let view: PortfolioView
    let edit: (String) -> Void

    @EnvironmentObject private var model: AppModel
    /// What was ticked or retyped since the page was opened, to show as done.
    @State private var done: [Finished] = []
    /// The paragraph that explains the page shows until it has been seen once, and whenever the list is empty.
    @AppStorage("reviewIntroSeen") private var introSeen = false
    @State private var busy: Set<String> = []
    /// Rows already dealt with, whose save is still on its way: they leave
    /// the list at once and do not wait for the spreadsheet.
    @State private var settled: Set<String> = []
    @State private var typed: [String: String] = [:]
    /// What was typed for a payment due: the amount and the day, by row.
    @State private var paidAmount: [String: String] = [:]
    @State private var paidDate: [String: String] = [:]
    @State private var problem: String?

    struct Finished: Identifiable, Equatable {
        let id: String
        let name: String
        let what: String
    }

    var body: some View {
        let found = review(view: view)
        let payments = model.duePayments(in: view).filter { !settled.contains($0.key) }
        let waiting = found.stale.filter { !settled.contains($0.holdingId) }
        let result = (maturing: found.maturing, stale: waiting, gaps: found.gaps)
        let asked = found.unconfirmed.filter { !settled.contains(confirmKey($0)) }
        let left = found.maturing.count + waiting.count + payments.count + found.upcoming.count + asked.count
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
            if !found.upcoming.isEmpty {
                section("Payments coming up") {
                    ForEach(Array(found.upcoming.enumerated()), id: \.offset) { _, payment in
                        coming(payment)
                        Hairline()
                    }
                }
            }
            if !asked.isEmpty {
                section("Payments to confirm") {
                    ForEach(asked, id: \.self) { payment in
                        unconfirmed(payment)
                        Hairline()
                    }
                }
            }
            if !payments.isEmpty {
                // The sample keeps nothing, and the setting is the user's own: not offered there.
                section("Payments to record", trailing: model.sample ? nil : ("Turn these off", { model.paymentPrompts = false })) {
                    ForEach(payments, id: \.key) { payment in
                        expected(payment)
                        Hairline()
                    }
                }
            }
            if !result.stale.isEmpty {
                section("Balances and values to check", trailing: result.stale.count > 1 ? ("No change to any", { confirm(result.stale) }) : nil) {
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
                            Text(entry.name).font(.ui(size: 14)).foregroundStyle(Ink.muted).strikethrough(color: Ink.faint)
                            Text(entry.what).font(.ui(size: 12)).foregroundStyle(Ink.faint).lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, Device.rowEdge).padding(.vertical, 9)
                        Hairline()
                    }
                }
            }
            if !result.gaps.isEmpty {
                section("Worth completing") {
                    ForEach(result.gaps, id: \.kind) { gap in
                        VStack(alignment: .leading, spacing: 8) {
                            Text(title(gap.kind)).font(.ui(size: 14)).foregroundStyle(Ink.text)
                            Flow(spacing: 5) {
                                ForEach(gap.holdings, id: \.holdingId) { holding in
                                    Chip(title: holding.name) { edit(holding.holdingId) }
                                }
                            }
                        }
                        .padding(.horizontal, Device.rowEdge).padding(.vertical, 12)
                        Hairline()
                    }
                }
            }
            if !model.paymentPrompts {
                Text("Payment prompts are off. You can turn them back on in Settings, under Review.")
                    .font(.body13).foregroundStyle(Ink.muted).padding(.top, 26).padding(.leading, 12)
            }
        }
        .animation(.snappy(duration: 0.22), value: done)
        .animation(.snappy(duration: 0.22), value: left)
        .onAppear {
            // Development only: COFFEECAN_TRY_CONFIRM="amount|date" confirms the
            // first payment asked about with those figures. Dev sheet only.
            if Device.development, let trial = ProcessInfo.processInfo.environment["COFFEECAN_TRY_CONFIRM"],
               let first = review(view: view).unconfirmed.first {
                let parts = trial.split(separator: "|").map(String.init)
                if parts.count == 2 {
                    paidAmount[confirmKey(first)] = parts[0]
                    paidDate[confirmKey(first)] = Dates.show(parts[1])
                    DispatchQueue.main.asyncAfter(deadline: .now() + 1) { confirm(first) }
                }
            }
        }
    }

    // MARK: Headline

    private func headline(left: Int) -> some View {
        let total = left + done.count
        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                if left == 0 {
                    Image(systemName: "checkmark.circle.fill").font(.ui(size: 44, weight: .medium)).foregroundStyle(Ink.up)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("All up to date").font(.ui(size: 28, weight: .semibold)).tracking(-0.5).foregroundStyle(Ink.text)
                        Text("Nothing needs a look.").font(.ui(size: 13)).foregroundStyle(Ink.faint)
                    }
                } else {
                    Text("\(left)")
                        .font(.ui(size: Device.phone ? 48 : 60, weight: .semibold)).tracking(-2).monospacedDigit().foregroundStyle(Ink.text)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(left == 1 ? "thing to look at" : "things to look at").font(.ui(size: 16, weight: .medium)).foregroundStyle(Ink.muted)
                        if !done.isEmpty {
                            Text("\(done.count) done just now").font(.ui(size: 13)).foregroundStyle(Ink.faint)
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
                .frame(width: Device.phone ? nil : 260, height: 4)
            }
            Text(model.sample ? "Sample data: try it. What you tick or type here is not kept."
                 : total == 0 || !(introSeen || Device.development)
                 ? "Prices from the market look after themselves. What you type by hand, a balance, a property's value, a private fund, comes back here when it has not been updated for a while: balances after about a month, other values after about three. Type the new figure, or say there is no change."
                 : "Update what you entered by hand, or mark it unchanged.")
                .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 620, alignment: .leading)
                .onDisappear { introSeen = true }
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
            .padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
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
                Image(systemName: "checkmark").font(.ui(size: 10, weight: .bold)).foregroundStyle(Ink.background)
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
                .font(.ui(size: 14)).foregroundStyle(days < 0 ? Ink.down : Ink.muted).frame(width: 22)
            VStack(alignment: .leading, spacing: 3) {
                Text(item.name).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                Text(detail).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 4 : 1)
            }
            Spacer(minLength: 12)
            Text(Format.money(item.value)).font(.figure).foregroundStyle(Ink.text)
            Button("Open") { edit(item.holdingId) }.buttonStyle(QuietButtonStyle())
        }
        .padding(.horizontal, Device.rowEdge).padding(.vertical, 10)
    }

    /// An instalment or a capital call that was entered ahead and is near.
    private func coming(_ payment: UpcomingPayment) -> some View {
        let what = payment.kind == "call" ? "Capital call" : "Instalment"
        let when = payment.days <= 0 ? "due today" : "due in \(payment.days) day\(payment.days == 1 ? "" : "s")"
        let whose = payment.owner.isEmpty ? "" : ", \(payment.owner)"
        return HStack(spacing: 12) {
            Image(systemName: "calendar").font(.ui(size: 14)).foregroundStyle(Ink.muted).frame(width: 22)
            VStack(alignment: .leading, spacing: 3) {
                Text(payment.name).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                // On a phone the amount has no column of its own.
                if let amount = payment.amount, Device.phone {
                    Text("\(Format.money(amount)) \(payment.currency)").font(.ui(size: 13)).monospacedDigit().foregroundStyle(Ink.text)
                }
                Text("\(what) \(when), on \(Dates.show(payment.date))\(whose). Afterwards this page asks what was paid; open it if the date has already moved.")
                    .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 4 : 1)
                    .multilineTextAlignment(.leading)
            }
            Spacer(minLength: 12)
            if let amount = payment.amount, !Device.phone {
                Text("\(Format.money(amount)) \(payment.currency)").font(.figure).foregroundStyle(Ink.text).lineLimit(1).fixedSize()
            }
            Button("Open") { edit(payment.holdingId) }.buttonStyle(QuietButtonStyle())
        }
        .padding(.horizontal, Device.rowEdge).padding(.vertical, 10)
    }

    private func confirmKey(_ payment: UpcomingPayment) -> String { "confirm|\(payment.holdingId)|\(payment.date)" }

    /// A scheduled payment whose day has come: what was paid, and when.
    private func unconfirmed(_ payment: UpcomingPayment) -> some View {
        let key = confirmKey(payment)
        let working = busy.contains(key)
        let what = payment.kind == "call" ? "Capital call" : "Instalment"
        let planned = payment.amount.map(plain) ?? ""
        return Row(spacing: Device.phone ? 8 : 10, inset: 30) {
            Image(systemName: "calendar.badge.checkmark").font(.ui(size: 14)).foregroundStyle(Ink.muted).frame(width: 22)
            VStack(alignment: .leading, spacing: 3) {
                Text(payment.name).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                Text("\(what) planned for \(Dates.show(payment.date)). What was paid, and when?")
                    .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 3 : 1).multilineTextAlignment(.leading)
            }
            if Device.phone {
                Spacer(minLength: 4)
                Button("Open") { edit(payment.holdingId) }.buttonStyle(QuietButtonStyle())
            }
        } controls: {
            if !model.hideBalances {
                Field(label: "", text: Binding(get: { paidAmount[key] ?? planned }, set: { paidAmount[key] = $0 }),
                      kind: .number, prompt: planned)
                    .frame(width: Device.phone ? 100 : 120)
                if !Device.phone {
                    Text(payment.currency).font(.ui(size: 12)).foregroundStyle(Ink.faint).frame(width: 30, alignment: .leading)
                }
            }
            Field(label: "", text: Binding(get: { paidDate[key] ?? Dates.show(payment.date) }, set: { paidDate[key] = $0 }),
                  kind: .date, prompt: Dates.show(payment.date))
                .frame(width: Device.phone ? 124 : 136)  // on the Mac, room for the calendar beside a whole date; a phone's row has none to spare
            if Device.phone { Spacer(minLength: 0) }
            Button(working ? "Saving" : "Confirm") { confirm(payment) }
                .buttonStyle(QuietButtonStyle(tint: Ink.text)).disabled(working)
            if !Device.phone { Button("Open") { edit(payment.holdingId) }.buttonStyle(QuietButtonStyle()) }
        }
        .padding(.horizontal, Device.rowEdge).padding(.vertical, Device.phone ? 12 : 8)
    }

    /// Writes what was actually paid onto the rows of a scheduled payment,
    /// which then stop being a plan. A date still ahead keeps it one.
    private func confirm(_ payment: UpcomingPayment) {
        let key = confirmKey(payment)
        guard let holding = view.holdings.first(where: { $0.id == payment.holdingId }) else { return }
        let rows = holding.lots.filter { $0.planned && $0.purchaseDate == payment.date }
        let before = rows.compactMap(\.costBasis).reduce(0, +)
        guard let amount = parseNumber(paidAmount[key] ?? payment.amount.map(plain) ?? ""), amount > 0 else {
            problem = "Enter what was paid for \(payment.name) as a number, or open it to change the schedule."
            return
        }
        guard let date = Dates.normal(paidDate[key] ?? Dates.show(payment.date)) else {
            problem = "Write the day \(payment.name) was paid as \(Dates.hint(payment.date))."
            return
        }
        let later = date > Dates.iso(Date())
        let edits = rows.map { row -> LotEdit in
            var changes = LotChanges()
            if date != row.purchaseDate { changes.purchaseDate = date }
            if before > 0, abs(amount - before) > 0.005, let cost = row.costBasis {
                changes.costBasis = (cost * amount / before * 100).rounded() / 100
            }
            // Moved to a day still to come, it stays a plan.
            if !later { changes.planned = false }
            return LotEdit(lotId: row.id, changes: changes)
        }
        settled.insert(key)
        busy.insert(key)
        done.append(Finished(id: key, name: payment.name,
                             what: later ? "moved to \(Dates.show(date))" : "confirmed \(Format.money(amount)) \(payment.currency)"))
        problem = nil
        // The sample portfolio: shown as done, nothing written.
        if model.sample { busy.remove(key); return }
        Task {
            do {
                try await model.saveHolding(id: holding.id, changes: HoldingChanges(), lotEdits: edits, newLots: [], deleted: [])
                paidAmount[key] = nil
                paidDate[key] = nil
            } catch {
                settled.remove(key)
                done.removeAll { $0.id == key }
                problem = "\(payment.name) was not saved: \(plainWords(error))"
            }
            busy.remove(key)
        }
    }

    private static let months = ["January", "February", "March", "April", "May", "June", "July", "August",
                                 "September", "October", "November", "December"]

    /// A payment that was due: what arrived, and when.
    private func expected(_ payment: ExpectedPayment) -> some View {
        let working = busy.contains(payment.key)
        let number: Int = payment.month.split(separator: "-").last.flatMap { Int($0) } ?? 0
        let month: String = (1...12).contains(number) ? Self.months[number - 1] : payment.month
        let what = payment.kind == "rent" ? "Rent" : payment.kind == "interest" ? "Interest" : "Dividend"
        return Row(spacing: 10, inset: 32) {
            Image(systemName: "arrow.down.circle").font(.ui(size: 15)).foregroundStyle(Ink.muted).frame(width: 22)
            VStack(alignment: .leading, spacing: 3) {
                Text(payment.name).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                // A holding in several accounts has a line for each, to enter as each statement shows it.
                // The account comes first, so a long name loses its end and not the whole of it.
                Text(payment.account.isEmpty ? "\(what) due in \(month). How much arrived?" : "\(payment.account)  ·  \(what) due in \(month)")
                    .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 3 : 2)
            }
            .help(payment.account.isEmpty ? "\(payment.name): \(what.lowercased()) due in \(month)"
                  : "\(payment.name) in \(payment.account): \(what.lowercased()) due in \(month)")
            if Device.phone {
                // Beside the name: the line of fields below has no room for them.
                Spacer(minLength: 4)
                Button("Open") { edit(payment.holdingId) }.buttonStyle(QuietButtonStyle())
                dismiss(payment, month: month, working: working)
            }
        } controls: {
            if !model.hideBalances {
                Field(label: "", text: Binding(get: { paidAmount[payment.key] ?? plain(payment.amount) }, set: { paidAmount[payment.key] = $0 }),
                      kind: .number, prompt: plain(payment.amount))
                    .frame(width: Device.phone ? 96 : 104)
                if !Device.phone {
                    Text(payment.currency).font(.ui(size: 12)).foregroundStyle(Ink.faint).frame(width: 30, alignment: .leading)
                }
            }
            Field(label: "", text: Binding(get: { paidDate[payment.key] ?? Dates.show(payment.date) }, set: { paidDate[payment.key] = $0 }),
                  kind: .date, prompt: Dates.show(payment.date))
                .frame(width: Device.phone ? 124 : 136)  // on the Mac, room for the calendar beside a whole date; a phone's row has none to spare
            if Device.phone { Spacer(minLength: 0) }
            Button(working ? "Saving" : "Record") { record(payment) }
                .buttonStyle(QuietButtonStyle(tint: Ink.text)).disabled(working)
            if !Device.phone {
                dismiss(payment, month: month, working: working)
                Button("Open") { edit(payment.holdingId) }.buttonStyle(QuietButtonStyle())
                    .help("Open \(payment.name) to see or change its payments")
            }
        }
        .padding(.horizontal, Device.rowEdge).padding(.vertical, Device.phone ? 12 : 8)
    }

    private func dismiss(_ payment: ExpectedPayment, month: String, working: Bool) -> some View {
        Button("Dismiss") {
            // In the sample it leaves the list for now; what the user dismissed in their own portfolio is another matter.
            if model.sample { settled.insert(payment.key) } else { model.skipPayment(payment) }
            done.append(Finished(id: payment.key, name: label(payment), what: "dismissed for \(month)"))
        }
        .buttonStyle(QuietButtonStyle()).disabled(working)
        .help("Not paid, or already recorded: stop asking about \(month)")
    }

    /// The holding's name, with the account where there is one line for each.
    private func label(_ payment: ExpectedPayment) -> String {
        payment.account.isEmpty ? payment.name : "\(payment.name), \(payment.account)"
    }

    /// Adds the payment to what the holding is recorded as having paid.
    private func record(_ payment: ExpectedPayment) {
        guard let holding = view.holdings.first(where: { $0.id == payment.holdingId }) else { return }
        guard let amount = parseNumber(paidAmount[payment.key] ?? plain(payment.amount)), amount > 0 else {
            problem = "Enter what \(payment.name) paid as a number, or press Dismiss."
            return
        }
        guard let date = Dates.normal(paidDate[payment.key] ?? Dates.show(payment.date)) else {
            problem = "Write the day \(payment.name) paid as \(Dates.hint(payment.date))."
            return
        }
        settled.insert(payment.key)
        done.append(Finished(id: payment.key, name: label(payment), what: "recorded \(Format.money(amount)) \(payment.currency)"))
        problem = nil
        if model.sample { return }
        Task {
            do {
                // Read again when its turn comes: an earlier payment for the
                // same holding may have been saved in the meantime.
                let current = model.view?.holdings.first { $0.id == holding.id }?.distributions ?? holding.distributions
                // Its account goes in the note: that is how the next look knows this part is done.
                let all = current + [Distribution(date: date, amount: amount, kind: payment.kind, note: payment.account)]
                try await model.saveDistributions(holdingId: holding.id, payments: all)
                paidAmount[payment.key] = nil
                paidDate[payment.key] = nil
            } catch {
                settled.remove(payment.key)
                done.removeAll { $0.id == payment.key }
                problem = "\(payment.name) was not saved: \(plainWords(error))"
            }
        }
    }

    private func stale(_ item: ReviewItem) -> some View {
        let what = item.kind == "balance" ? (item.debt ? "Balance owed" : "Balance") : "Value"
        // How long since the figure was typed or looked at here.
        let age = item.days.map { "not updated in \($0) days" } ?? "not checked since it was entered"
        let working = busy.contains(item.holdingId)
        let entered = typed[item.holdingId] ?? ""
        let changed = parseNumber(entered).map { $0 != item.typed } ?? false
        return Row(spacing: Device.phone ? 8 : 12, inset: 30) {
            Button { confirm([item]) } label: { tick(on: working) }
                .buttonStyle(.plain)
                .disabled(working)
                .help("No change: the figure is still right")
            VStack(alignment: .leading, spacing: 3) {
                Text(item.name).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                Text("\(what) \(age)").font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
            }
        } controls: {
            if let current = item.typed, !model.hideBalances {
                // One figure stands for the whole holding: retype it here.
                Field(label: "", text: Binding(get: { typed[item.holdingId] ?? plain(current) }, set: { typed[item.holdingId] = $0 }),
                      kind: .number, prompt: plain(current)) {
                    if changed { update(item) }
                }
                .frame(width: Device.phone ? 100 : 130)
                Text(item.currency).font(.ui(size: 12)).foregroundStyle(Ink.faint)
                    .frame(width: Device.phone ? nil : 34, alignment: .leading)
                if Device.phone { Spacer(minLength: 0) }
                if changed || !Device.phone {
                    Button("Update") { update(item) }
                        .buttonStyle(QuietButtonStyle(tint: Ink.text))
                        .disabled(!changed || working)
                        .opacity(changed ? 1 : 0)
                }
            } else {
                Text(Format.money(item.value)).font(.figure).foregroundStyle(Ink.text)
                if Device.phone { Spacer(minLength: 0) }
            }
            // The same as the circle, spelled out. On a phone the circle is enough
            // once a new figure is being typed.
            if !(Device.phone && changed) {
                Button("No change") { confirm([item]) }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text)).disabled(working)
            }
            Button("Open") { edit(item.holdingId) }.buttonStyle(QuietButtonStyle())
        }
        .padding(.horizontal, Device.rowEdge).padding(.vertical, Device.phone ? 12 : 8)
    }

    private func title(_ kind: String) -> String {
        switch kind {
        case "no_price": "No price today, so not counted anywhere"
        case "no_cost_or_date": "A purchase with no cost or no date, so left out of the returns"
        case "no_maturity": "A bond or deposit with no day of maturity: open it and choose what it is"
        default: "No income entered: add a yield or mark it as paying none"
        }
    }

    // MARK: Doing

    /// Ticks holdings as still right.
    private func confirm(_ items: [ReviewItem]) {
        let ids = items.map(\.holdingId)
        // Shown as done straight away; the save follows.
        settled.formUnion(ids)
        done.append(contentsOf: items.map { Finished(id: $0.holdingId, name: $0.name, what: "no change") })
        problem = nil
        if model.sample { return }
        Task {
            do {
                try await model.markReviewed(ids)
            } catch {
                // It did not save: put the rows back and say so.
                settled.subtract(ids)
                done.removeAll { ids.contains($0.id) }
                problem = "That was not saved: \(plainWords(error))"
            }
        }
    }

    /// Saves a figure retyped in the list, which also marks it as looked at.
    private func update(_ item: ReviewItem) {
        guard let value = parseNumber(typed[item.holdingId] ?? ""), value >= 0 else {
            problem = "Enter the new figure for \(item.name) as a number."
            return
        }
        problem = nil
        if model.sample {
            settled.insert(item.holdingId)
            done.append(Finished(id: item.holdingId, name: item.name, what: "updated to \(Format.money(value)) \(item.currency)"))
            return
        }
        busy.insert(item.holdingId)
        Task {
            do {
                var changes = HoldingChanges()
                changes.price = .manual(value)
                try await model.saveHolding(id: item.holdingId, changes: changes, lotEdits: [], newLots: [], deleted: [])
                typed[item.holdingId] = nil
                done.append(Finished(id: item.holdingId, name: item.name, what: "updated to \(Format.money(value)) \(item.currency)"))
            } catch {
                problem = "\(item.name) was not changed: \(plainWords(error))"
            }
            busy.remove(item.holdingId)
        }
    }
}

// The portfolio against a target plan: a named set of groups, each with a
// share it should be and a band it may drift in. Plans are kept in the
// spreadsheet's Targets tab; the sums are done in the core.

import CoffeeCanCore
import SwiftUI

/// A group while it is being edited.
private struct GroupDraft: Identifiable, Equatable {
    let id = UUID()
    var name = ""
    var target = ""
    var band = "20"
    var includes: [String] = []

    init() {}

    init(_ group: TargetGroup) {
        name = group.name
        target = plain(group.targetPct)
        band = plain(group.bandPct)
        includes = group.includes
    }
}

private func percent(_ text: String) -> Double? {
    parseNumber(text.replacingOccurrences(of: "%", with: ""))
}

struct TargetsView: View {
    /// What is shown: one owner's part when one is picked.
    let view: PortfolioView
    let edit: (String) -> Void

    @EnvironmentObject private var model: AppModel
    @AppStorage("targetPlan") private var chosen = ""
    /// Development only: COFFEECAN_EXPAND="In no group" starts with that row open.
    @State private var expanded: Set<String> = Set([ProcessInfo.processInfo.environment["COFFEECAN_EXPAND"]].compactMap { $0 })
    /// Whether the holdings left out of target plans are listed.
    @State private var showingLeftOut = false
    /// Why a holding could not be left out of the plans.
    @State private var fault: String?
    /// While rebalancing: what is typed as the change to each group, by the
    /// group's name. Nil when not. A calculation only: nothing is saved.
    @State private var proposed: [String: String]?
    /// While rebalancing: how much to sell of each position, as typed, by `pickKey`.
    /// A group with any such amount sells their sum, whatever is typed for the group.
    @State private var picked: [String: String] = [:]
    /// The rate the gain on what is sold is taxed at, as typed: an estimate for planning. Kept between launches.
    @AppStorage("rebalanceTaxRate") private var taxRate = ""
    // The plan being edited: nil when none is.
    @State private var groups: [GroupDraft]?
    @State private var name = ""
    /// The name the plan had when editing began; empty for a new one.
    @State private var original = ""
    @State private var saving = false
    @State private var problem: String?

    private var plan: TargetPlan? {
        view.plans.first { $0.name == chosen } ?? view.plans.first
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if groups != nil {
                editor
            } else if let plan {
                let result = allocation(view: view, plan: plan)
                picker(plan, result)
                table(result).padding(.top, 22).id(model.hideBalances)
                if proposed != nil { saleSection(result).padding(.top, 26) }
                reconciliation(result).padding(.top, 26).id(model.hideBalances)
                notes(result).padding(.top, 18).id(model.hideBalances)
            } else {
                VStack(alignment: .leading, spacing: 14) {
                    Text("A plan says what share of your assets each group should be, and how far it may drift before it is worth acting on. You can keep several: one by asset type, one for growth against defensive, and so on.")
                        .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: 560, alignment: .leading)
                    Button("Start a plan from what you hold") { begin(starterPlan(view: view, name: "By asset type"), new: true) }
                        .buttonStyle(PrimaryButtonStyle())
                }
                .padding(.top, 20)
            }
        }
        // The amounts are for one plan, and cannot be shown as dots.
        .onChange(of: chosen) { proposed = nil; picked = [:] }
        .onChange(of: model.hideBalances) { proposed = nil; picked = [:] }
        .onAppear {
            // Development only: COFFEECAN_SHOW=rebalance opens with the proposal.
            if ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] == "rebalance", let plan {
                propose(allocation(view: view, plan: plan))
                // COFFEECAN_PROPOSE="Real estate=-100000;Cash=+40000" types those amounts over it.
                for pair in (ProcessInfo.processInfo.environment["COFFEECAN_PROPOSE"] ?? "").split(separator: ";") {
                    let parts = pair.split(separator: "=", maxSplits: 1).map(String.init)
                    if parts.count == 2 { proposed?[parts[0]] = parts[1] }
                }
                // COFFEECAN_PICK="Apple Inc|Schwab ..123=5000" types that amount to sell on the position.
                let all = salePositions(view: view, result: allocation(view: view, plan: plan))
                for pair in (ProcessInfo.processInfo.environment["COFFEECAN_PICK"] ?? "").split(separator: ";") {
                    let parts = pair.split(separator: "=", maxSplits: 1).map(String.init)
                    let named = parts.first?.split(separator: "|", maxSplits: 1, omittingEmptySubsequences: false).map(String.init) ?? []
                    if parts.count == 2, named.count == 2, let position = all.first(where: { $0.name == named[0] && $0.account == named[1] }) {
                        picked[Self.pickKey(position)] = parts[1]
                        expanded.insert(position.group)
                    }
                }
            }
            if ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] == "targetsedit" {
                if let plan { begin(plan, new: false) } else { begin(starterPlan(view: view, name: "By asset type"), new: true) }
            }
        }
    }

    // MARK: Choosing

    // MARK: Proposed changes

    /// Fills in the changes that bring the plan back inside its bands, and
    /// opens the groups to sell from: which positions is the user's choice.
    private func propose(_ result: Allocation) {
        let amounts = proposeRebalance(result: result)
        proposed = Dictionary(uniqueKeysWithValues: zip(result.rows.map(\.group), amounts).map { ($0, Self.typed($1)) })
        picked = [:]
        expanded.formUnion(zip(result.rows, amounts).filter { $0.1 < 0 }.map(\.0.group))
    }

    /// An amount as the field shows it: signed, grouped, empty for none.
    private static func typed(_ amount: Double) -> String {
        abs(amount) < 0.5 ? "" : (amount > 0 ? "+" : "") + plain(amount.rounded())
    }

    private static func number(_ text: String) -> Double? {
        parseNumber(text.replacingOccurrences(of: "−", with: "-"))
    }

    private static func pickKey(_ position: SalePosition) -> String {
        [position.group, position.holdingId, position.account].joined(separator: "\u{1F}")
    }

    /// What is typed on a position: a purchase (positive) when it starts
    /// with "+", and otherwise a sale (negative), with or without a minus.
    private func moved(_ position: SalePosition) -> Double {
        let text = (picked[Self.pickKey(position)] ?? "").trimmingCharacters(in: .whitespaces)
        let amount = abs(Self.number(text) ?? 0)
        return text.hasPrefix("+") ? amount : -amount
    }

    /// How much of a position is to be sold.
    private func selling(_ position: SalePosition) -> Double { max(0, -moved(position)) }

    /// How much is to be added to a position.
    private func buying(_ position: SalePosition) -> Double { max(0, moved(position)) }

    /// Whether amounts are typed on positions of this group: it then changes by their sum.
    private func hasPicks(_ group: String, _ positions: [SalePosition]) -> Bool {
        positions.contains { $0.group == group && moved($0) != 0 }
    }

    /// The change to a group: what is bought of its positions less what is
    /// sold of them when any has an amount, and otherwise what is typed for
    /// the group. Nothing, or what cannot be read, is no change.
    private func change(_ group: String, _ positions: [SalePosition]) -> Double {
        hasPicks(group, positions)
            ? positions.filter { $0.group == group }.map(moved).reduce(0, +)
            : Self.number(proposed?[group] ?? "") ?? 0
    }

    /// What a group sells and what it buys. They differ from its change when
    /// one of its positions is sold to add to another.
    private func turnover(_ group: String, _ positions: [SalePosition]) -> (sold: Double, bought: Double) {
        guard hasPicks(group, positions) else {
            let typed = change(group, positions)
            return (max(0, -typed), max(0, typed))
        }
        let own = positions.filter { $0.group == group }
        return (own.map(selling).reduce(0, +), own.map(buying).reduce(0, +))
    }

    /// The tax rate typed, as a percent; nothing typed is no tax.
    private var rate: Double { max(0, percent(taxRate) ?? 0) }

    /// The lots the sales chosen position by position would sell, and the tax on them.
    private func sale(_ result: Allocation, _ positions: [SalePosition]) -> SalePlan {
        let picks = positions.filter { selling($0) > 0 }.map {
            SalePick(group: $0.group, holdingId: $0.holdingId, account: $0.account, amount: selling($0))
        }
        return rebalanceSale(view: view, result: result, picks: picks, taxRatePct: rate)
    }

    /// What the sales leave, after the tax on them, that the purchases have
    /// not used (positive), or what the purchases ask for beyond it (negative).
    private func leftToPlace(_ result: Allocation, _ positions: [SalePosition], _ sold: SalePlan) -> Double {
        -result.rows.map { change($0.group, positions) }.reduce(0, +) - sold.tax
    }

    /// The field for a group's change, with the button that puts what is left
    /// to place into it. A group that sells what is typed on its positions
    /// shows their sum, which is changed there.
    @ViewBuilder
    private func proposedCell(_ row: AllocationRow, left: Double, positions: [SalePosition]) -> some View {
        if hasPicks(row.group, positions) {
            Text(Self.typed(change(row.group, positions))).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                .frame(width: Column.field - 22, alignment: .leading)
                .padding(.horizontal, 11).padding(.vertical, 9)
                .help("What is bought of its positions less what is sold")
        } else {
            let text = Binding(get: { proposed?[row.group] ?? "" }, set: { proposed?[row.group] = $0 })
            HStack(spacing: 2) {
                if abs(left) >= 1 {
                    Button("Fill") { proposed?[row.group] = Self.typed(change(row.group, positions) + left) }
                        .buttonStyle(QuietButtonStyle())
                        .help("Put what is left to place here")
                }
                Field(label: "", text: text, kind: .number, prompt: abs(row.rebalance) < 0.5 ? "0" : Self.typed(row.rebalance))
                    .frame(width: Column.field)
            }
        }
    }

    /// A position of a group while rebalancing: what it is worth, and how
    /// much of it to sell, or with a "+" how much to add to it.
    private func positionLine(_ position: SalePosition, _ sold: SalePlan, left: Double) -> some View {
        let key = Self.pickKey(position)
        let text = Binding(get: { picked[key] ?? "" }, set: { picked[key] = $0 })
        let lots = sold.lots.filter { $0.group == position.group && $0.holdingId == position.holdingId && $0.account == position.account }
        var about = [position.account.isEmpty ? "No account" : position.account]
        if !position.taxed { about.append("not taxed") }
        // What selling that much of it comes to: said beside the amount.
        let gain = lots.map(\.gain).reduce(0, +)
        let over = selling(position) > position.value + 0.5
        let remaining = max(0, position.value - selling(position)) + buying(position)
        let outcome = over ? "more than it holds"
            : lots.isEmpty ? ""
            : lots.contains { $0.cost == nil } ? "cost not recorded"
            : "\(gain < 0 ? "loss" : "gain") \(Format.money(abs(gain)))"
        if Device.phone, !outcome.isEmpty { about.append(outcome) }
        let field = HStack(spacing: 2) {
            if abs(left) >= 1 {
                Button("Fill") { picked[key] = Self.typed(moved(position) + left) }
                    .buttonStyle(QuietButtonStyle())
                    .help("Put what is left to place here")
            }
            Field(label: "", text: text, kind: .number, prompt: "Sell or +buy").frame(width: Column.field)
        }
        return VStack(alignment: .leading, spacing: 0) {
            Button { edit(position.holdingId) } label: {
                HStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: 2) {
                        let head = view.heading(position.holdingId, position.name)
                        Text(head.title).font(.ui(size: 14)).foregroundStyle(Ink.text).lineLimit(1)
                        Under(name: head.under, rest: about.joined(separator: " · "), lines: Device.phone ? 2 : 1)
                    }
                    .padding(.leading, 26)
                    Spacer(minLength: 12)
                    // What would be left of it.
                    VStack(alignment: .trailing, spacing: 2) {
                        Text(Format.money(remaining)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                        Was(position.value, now: remaining)
                    }
                    .frame(width: Device.phone ? nil : Column.value, alignment: .trailing)
                    if !Device.phone {
                        Text(outcome).font(.ui(size: 13)).monospacedDigit().foregroundStyle(over ? Ink.alert : Ink.muted)
                            .lineLimit(1).frame(width: Column.target + Column.actual + Column.drift, alignment: .trailing)
                        // The field lies over this.
                        Color.clear.frame(width: Column.proposed, height: 1)
                    }
                }
                .padding(.horizontal, Device.rowEdge).padding(.vertical, 8)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .overlay(alignment: .trailing) {
                if !Device.phone { field.padding(.trailing, Device.rowEdge) }
            }
            if Device.phone {
                field.padding(.leading, Device.rowEdge + 26).padding(.bottom, 8)
            }
        }
    }

    private func picker(_ plan: TargetPlan, _ result: Allocation) -> some View {
        let plans = Flow(spacing: 6) {
            ForEach(view.plans, id: \.name) { other in
                Chip(title: other.name, selected: other.name == plan.name) { chosen = other.name }
            }
        }
        let buttons = Group {
            if proposed != nil {
                Button("Start again") { propose(result) }.buttonStyle(QuietButtonStyle())
                Button("Done") { proposed = nil; picked = [:] }.buttonStyle(QuietButtonStyle(tint: Ink.text))
            } else if !model.hideBalances, result.total > 0 {
                Button("Rebalance") { propose(result) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
            }
            if !model.viewOnly {
                Button("Edit") { begin(plan, new: false) }.buttonStyle(QuietButtonStyle())
                Button("New plan") { begin(starterPlan(view: view, name: ""), new: true) }.buttonStyle(QuietButtonStyle())
            }
        }
        return Group {
            if Device.phone {
                VStack(alignment: .leading, spacing: 8) {
                    plans
                    HStack(spacing: 6) { buttons }.padding(.leading, -10)
                }
            } else {
                HStack(spacing: 6) { plans; Spacer(minLength: 12); buttons }
            }
        }
    }

    private func begin(_ plan: TargetPlan, new: Bool) {
        name = plan.name
        original = new ? "" : plan.name
        groups = plan.groups.map(GroupDraft.init)
        problem = nil
    }

    // MARK: Table

    private enum Column {
        static let target: CGFloat = 70
        static let actual: CGFloat = 70
        static let drift: CGFloat = 132
        static let value: CGFloat = 110
        static let rebalance: CGFloat = 120
        /// While rebalancing: the field, and the column it stands in (with room for "Fill"), in place of To rebalance.
        static let field: CGFloat = 118
        static let proposed: CGFloat = 176
    }

    private func table(_ result: Allocation) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Eyebrow("Group")
                Spacer()
                if Device.phone {
                    Eyebrow("Value · Drift")
                } else {
                    Eyebrow("Value").frame(width: Column.value, alignment: .trailing)
                    Eyebrow("Target").frame(width: Column.target, alignment: .trailing)
                    Eyebrow("Actual").frame(width: Column.actual, alignment: .trailing)
                    Eyebrow("Drift").frame(width: Column.drift, alignment: .trailing)
                    if proposed != nil {
                        // Value, Actual and Drift are then as they would be with the amounts typed; the amount to target is an empty field's grey text.
                        Eyebrow("Proposed").frame(width: Column.proposed, alignment: .trailing)
                    } else {
                        Eyebrow("To rebalance").frame(width: Column.rebalance, alignment: .trailing)
                    }
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.bottom, 8)
            Hairline()
            let positions = proposed == nil ? [] : salePositions(view: view, result: result)
            let sold = sale(result, positions)
            let left = leftToPlace(result, positions, sold)
            let afters = proposed == nil ? [] : allocationAfter(result: result, amounts: result.rows.map { change($0.group, positions) }, tax: sold.tax)
            // What the plan holds once the tax on the sales has left it: the shares are of that.
            let total = proposed == nil ? result.total : allocationTotalAfter(result: result, tax: sold.tax)
            ForEach(Array(result.rows.enumerated()), id: \.element.group) { index, row in
                line(row, label: row.group, total: total, after: afters.indices.contains(index) ? afters[index] : nil, left: left,
                     positions: positions, sold: sold)
                Hairline()
            }
            if result.unassigned.value > 0 {
                line(Self.sharing(result.unassigned, of: total), label: "In no group", total: total, after: nil, left: 0, positions: [], sold: sold)
                Hairline()
            }
            HStack(spacing: 0) {
                let whole = abs(result.targetTotalPct - 100) < 0.05
                if Device.phone {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Total").font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.text)
                        Text("Targets add up to \(share(result.targetTotalPct))").font(.ui(size: 12)).monospacedDigit()
                            .foregroundStyle(whole ? Ink.muted : Ink.alert)
                    }
                    .padding(.leading, 26)
                    Spacer()
                    VStack(alignment: .trailing, spacing: 3) {
                        Text(Format.money(total)).font(.ui(size: 14, weight: .medium)).monospacedDigit()
                        Was(result.total, now: total)
                        if proposed != nil { placing(left).font(.ui(size: 12)) }
                    }
                } else {
                Text("Total").font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.text)
                Spacer()
                VStack(alignment: .trailing, spacing: 3) {
                    Text(Format.money(total)).font(.ui(size: 14, weight: .medium)).monospacedDigit()
                    Was(result.total, now: total)
                }
                .frame(width: Column.value, alignment: .trailing)
                if proposed != nil {
                    placing(left).font(.ui(size: 14))
                        .frame(width: Column.target + Column.actual + Column.drift + Column.proposed, alignment: .trailing)
                } else {
                Text(share(result.targetTotalPct)).font(.ui(size: 14, weight: .medium)).monospacedDigit()
                    .foregroundStyle(whole ? Ink.text : Ink.alert)
                    .frame(width: Column.target, alignment: .trailing)
                Color.clear.frame(width: Column.actual + Column.drift + Column.rebalance, height: 1)
                }
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, 13)
        }
        .animation(.snappy(duration: 0.18), value: expanded)
    }

    private func share(_ percent: Double) -> String {
        "\(percent.formatted(.number.precision(.fractionLength(0...1))))%"
    }

    /// A row that is not changed, with its share of another total.
    private static func sharing(_ row: AllocationRow, of total: Double) -> AllocationRow {
        var with = row
        if total > 0 { with.actualPct = row.value / total * 100 }
        return with
    }

    /// Whether the proposed changes add up to zero, and what is left if not.
    private func placing(_ left: Double) -> Text {
        abs(left) < 1
            ? Text(rate > 0 ? "The sales pay for the purchases and the tax" : "The changes add up to zero").foregroundStyle(Ink.muted)
            : Text("Left to place  \(Format.signedMoney(left))").foregroundStyle(Ink.alert).monospacedDigit()
    }

    /// What is sold, the gain on it and the tax, with the rate to type.
    private func saleSection(_ result: Allocation) -> some View {
        let positions = salePositions(view: view, result: result)
        let sold = sale(result, positions)
        let moves = result.rows.map { turnover($0.group, positions) }
        let selling = moves.map(\.sold).reduce(0, +)
        let bought = moves.map(\.bought).reduce(0, +)
        // Sales typed for a group, with no position chosen: what they would gain is not known.
        let unchosen = max(0, selling - sold.proceeds - sold.short)
        func line(_ label: String, _ value: String) -> some View {
            HStack(spacing: 0) {
                Text(label).font(.ui(size: 14)).foregroundStyle(Ink.text)
                Spacer(minLength: 12)
                Text(value).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
            }
            .padding(.horizontal, Device.rowEdge).padding(.vertical, 8)
        }
        func remark(_ text: String, _ color: Color) -> some View {
            Text(text).font(.body13).foregroundStyle(color).fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, Device.rowEdge).padding(.top, 8)
        }
        return VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Sales and tax").padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            Hairline()
            line("Sold", Format.money(selling))
            line(sold.gain < 0 ? "Loss on what is sold" : "Gain on what is sold", Format.money(abs(sold.gain)))
            HStack(spacing: 8) {
                Text("Your tax rate on gains, %").font(.ui(size: 14)).foregroundStyle(Ink.text)
                Spacer(minLength: 12)
                Field(label: "", text: $taxRate, kind: .percent, prompt: "0").frame(width: 80)
            }
            .padding(.horizontal, Device.rowEdge).padding(.vertical, 4)
            line("Estimated tax", Format.money(sold.tax))
            line("Left for purchases", Format.money(selling - sold.tax))
            line("Bought", Format.money(bought))
            Hairline()
            if unchosen >= 1 {
                remark("\(Format.money(unchosen)) of the sales has no position chosen: no gain is counted for it. Open the group and enter how much to sell of each position.", Ink.alert)
            }
            if sold.short >= 1 {
                remark("\(Format.money(sold.short)) is more than the positions it is typed on hold.", Ink.alert)
            }
            remark("An estimate for planning: one rate on the whole gain. Of a position you choose, the lots that cost the most for what they are worth are sold first. A lot with no cost recorded counts as all gain.", Ink.muted)
        }
    }

    @ViewBuilder
    private func line(_ row: AllocationRow, label: String, total: Double, after: AllocationAfter?, left: Double,
                      positions: [SalePosition], sold: SalePlan) -> some View {
        let isOpen = expanded.contains(label)
        // While rebalancing the value, the share and the drift are as they would be with the amounts typed,
        // and so is what the group still needs to be inside its band.
        let shown = after.map { then -> AllocationRow in
            var with = row
            with.value = then.value
            with.rebalance = row.targetPct / 100 * total - then.value
            with.actualPct = then.actualPct
            with.driftPct = then.driftPct
            with.outside = then.outside
            return with
        } ?? row
        let still = after == nil ? 0 : leastMove(row: shown, total: total)
        TargetLine(row: shown, label: label, isOpen: isOpen, proposing: proposed != nil, hasField: after != nil, least: still,
                   was: after == nil ? nil : row.value, before: after == nil ? nil : row) {
            expanded.formSymmetricDifference([label])
        }
        // The field is not part of the row's button: it lies over the room the row leaves for it.
        .overlay(alignment: .trailing) {
            if after != nil, !Device.phone {
                proposedCell(row, left: left, positions: positions)
                    .frame(width: Column.proposed, alignment: .trailing)
                    .padding(.trailing, Device.rowEdge)
            }
        }
        if after != nil, Device.phone {
            HStack(spacing: 8) {
                proposedCell(row, left: left, positions: positions)
                Spacer(minLength: 0)
            }
            .padding(.leading, Device.rowEdge + 26).padding(.trailing, Device.rowEdge).padding(.bottom, 10)
        }
        if isOpen, after != nil {
            // While rebalancing a group opens to its positions, account by account: what to sell is chosen there.
            ForEach(positions.filter { $0.group == row.group }, id: \.self) { position in
                positionLine(position, sold, left: left)
            }
        } else if isOpen {
            ForEach(row.holdings, id: \.holdingId) { holding in
                // What no group names can be left out of the plans from here.
                HeldLine(holding: holding, share: total > 0 ? holding.value / total * 100 : 0,
                         aside: row.group.isEmpty && !model.viewOnly ? ("Leave out of target plans", { leaveOut(holding) }) : nil) { edit(holding.holdingId) }
            }
        }
    }

    /// Marks a holding as left out of target plans. Putting it back is done
    /// from the holding itself, which is rarer and should be meant.
    private func leaveOut(_ holding: AllocationHolding) {
        fault = nil
        Task {
            do {
                var changes = HoldingChanges()
                changes.notInvestable = true
                try await model.saveHolding(id: holding.holdingId, changes: changes, lotEdits: [], newLots: [], deleted: [])
            } catch {
                fault = "\(holding.name) was not changed: \(plainWords(error))"
            }
        }
    }

    private func notes(_ result: Allocation) -> some View {
        var lines: [String] = []
        if proposed != nil {
            lines.append("A calculation only: nothing is saved or traded. Groups beyond their band are brought back just inside it, none past its target, and nothing is bought that the sales do not pay for. Groups inside their band are left alone. Which positions to sell is yours to choose: open a group and enter amounts there. Value, Actual and Drift are as they would be with the amounts typed, and the total is less the estimated tax. An empty field of a group shows, in grey, what would bring it to target.")
        }
        if abs(result.targetTotalPct - 100) >= 0.05 {
            lines.append("The targets add up to \(share(result.targetTotalPct)), not 100%. Edit the plan to fix that.")
        }
        if result.unassigned.value > 0 {
            lines.append("Some holdings are in no group. Edit the plan to give them one, or open “In no group” to leave them out of target plans.")
        }
        lines.append("Drift is how far the actual share is from the target, as a percent of the target. Beyond the group's band it is coloured: green when over the target, red when under. To rebalance is what to buy (+) or sell (−) to be back on target.")
        lines.append("A property counts at what you own of it, its value less the mortgage on it.")
        if !result.unvalued.isEmpty {
            lines.append("No value today, so counted nowhere: \(result.unvalued.joined(separator: ", ")).")
        }
        return VStack(alignment: .leading, spacing: 4) {
            if let fault {
                Text(fault).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
            ForEach(lines, id: \.self) { line in
                Text(line).font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.leading, Device.rowEdge)
    }

    // MARK: Against net worth

    /// From the plan's total to net worth, naming everything in between, so
    /// it is plain that nothing has gone missing.
    private func reconciliation(_ result: Allocation) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Against your net worth").padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            Hairline()
            sum("In this plan", result.total)
            if result.leftOut > 0.5 {
                Button { showingLeftOut.toggle() } label: {
                    HStack(spacing: 0) {
                        Text("Left out of target plans").font(.ui(size: 14)).foregroundStyle(Ink.text).lineLimit(1)
                        Image(systemName: "chevron.right")
                            .font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.faint)
                            .rotationEffect(.degrees(showingLeftOut ? 90 : 0))
                            .padding(.leading, 8)
                        Spacer(minLength: 12)
                        Text(Format.signedMoney(result.leftOut)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                    }
                    .padding(.horizontal, Device.rowEdge).padding(.vertical, 8)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                if showingLeftOut {
                    ForEach(result.leftOutHoldings, id: \.holdingId) { holding in
                        HeldLine(holding: holding, share: nil) { edit(holding.holdingId) }
                    }
                }
            }
            if result.debtsNotCounted > 0.5 {
                sum("Debts not secured by anything", -result.debtsNotCounted)
            }
            if result.owedBeyondValue > 0.5 {
                sum("Owed on property beyond what it is worth", -result.owedBeyondValue)
            }
            Hairline()
            sum("Net worth", result.netWorth, strong: true)
        }
        .animation(.snappy(duration: 0.18), value: showingLeftOut)
    }

    private func sum(_ label: String, _ amount: Double, strong: Bool = false) -> some View {
        HStack(spacing: 0) {
            Text(label).font(.ui(size: 14, weight: strong ? .medium : .regular)).foregroundStyle(Ink.text)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 12)
            Text(strong || label == "In this plan" ? Format.money(amount) : Format.signedMoney(amount))
                .font(.ui(size: 14, weight: strong ? .medium : .regular)).monospacedDigit()
                .foregroundStyle(amount < 0 ? Ink.muted : Ink.text)
        }
        .padding(.horizontal, Device.rowEdge)
        .padding(.vertical, strong ? 11 : 8)
    }

    // MARK: Editing a plan

    /// The asset types and subtypes a group can be made of: those in use,
    /// and any the plan already names.
    private func labels(_ kind: String) -> [String] {
        var found: [String] = []
        let add: (String) -> Void = { label in
            let label = label.trimmingCharacters(in: .whitespaces)
            if !label.isEmpty, !found.contains(where: { $0.caseInsensitiveCompare(label) == .orderedSame }) { found.append(label) }
        }
        for holding in view.holdings where !holding.debt {
            add(kind == "type" ? holding.assetType : holding.subtype)
        }
        for group in groups ?? [] {
            for entry in group.includes where entry.hasPrefix(kind + ":") { add(String(entry.dropFirst(kind.count + 1))) }
        }
        return found.sorted()
    }

    private func has(_ group: GroupDraft, _ kind: String, _ label: String) -> Bool {
        group.includes.contains { $0.caseInsensitiveCompare("\(kind):\(label)") == .orderedSame }
    }

    /// Puts a type or subtype in a group, or takes it out. It can be in one
    /// group only, so it leaves any other.
    private func toggle(_ id: UUID, _ kind: String, _ label: String) {
        guard var all = groups else { return }
        let entry = "\(kind):\(label)"
        let same: (String) -> Bool = { $0.caseInsensitiveCompare(entry) == .orderedSame }
        for index in all.indices {
            let had = all[index].includes.contains(where: same)
            all[index].includes.removeAll(where: same)
            if all[index].id == id, !had { all[index].includes.append(entry) }
        }
        groups = all
    }

    private var editor: some View {
        let all = groups ?? []
        let sum = all.compactMap { percent($0.target) }.reduce(0, +)
        let types = labels("type")
        let subtypes = labels("subtype")
        return VStack(alignment: .leading, spacing: 22) {
            Field(label: "Plan name", text: $name, prompt: "By asset type, Growth and defensive").frame(maxWidth: 360)
            ForEach(all) { group in
                let binding = Binding(
                    get: { groups?.first { $0.id == group.id } ?? group },
                    set: { value in
                        if let index = groups?.firstIndex(where: { $0.id == group.id }) { groups?[index] = value }
                    })
                VStack(alignment: .leading, spacing: 10) {
                    let named = Field(label: "Group", text: binding.name, prompt: "US stocks, Defensive")
                    let figures = Group {
                        Field(label: "Target %", text: binding.target, kind: .percent, prompt: "25").frame(width: 100)
                        Field(label: "Band %", text: binding.band, kind: .percent, prompt: "20").frame(width: 100)
                        Button("Remove") { groups?.removeAll { $0.id == group.id } }
                            .buttonStyle(QuietButtonStyle())
                            .padding(.bottom, 3)
                    }
                    if Device.phone {
                        named
                        HStack(alignment: .bottom, spacing: 10) { figures }
                    } else {
                        HStack(alignment: .bottom, spacing: 10) {
                            named.frame(maxWidth: 260)
                            figures
                        }
                    }
                    Flow(spacing: 5) {
                        ForEach(types, id: \.self) { label in
                            Chip(title: label, selected: has(group, "type", label)) { toggle(group.id, "type", label) }
                        }
                    }
                    if !subtypes.isEmpty {
                        Flow(spacing: 5) {
                            ForEach(subtypes, id: \.self) { label in
                                Chip(title: label, selected: has(group, "subtype", label)) { toggle(group.id, "subtype", label) }
                            }
                        }
                    }
                    let single = group.includes.filter { $0.hasPrefix("holding:") }.map { String($0.dropFirst(8)) }
                    if !single.isEmpty {
                        Text("Also these holdings, set in the spreadsheet: \(single.joined(separator: ", ")).")
                            .font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    }
                }
                Hairline()
            }
            HStack(spacing: 14) {
                Button("Add a group") { groups?.append(GroupDraft()) }.buttonStyle(QuietButtonStyle()).padding(.leading, -10)
                Text("Targets add up to \(share(sum))")
                    .font(.body13).monospacedDigit().foregroundStyle(abs(sum - 100) < 0.05 ? Ink.muted : Ink.alert)
            }
            Text("Pick what each group is made of: asset types on the first line, subtypes on the second. A holding goes to the group that names its subtype before one that names its type, so “US stocks” can sit beside a general “Stocks”. The band is how far a group may drift, as a percent of its target: 20 on a target of 10 means 8 to 12.")
                .font(.ui(size: 12)).lineSpacing(2).foregroundStyle(Ink.muted)
                .fixedSize(horizontal: false, vertical: true).frame(maxWidth: 640, alignment: .leading)
            if let problem {
                Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 6) {
                Button(saving ? "Saving" : "Save plan") { save() }.buttonStyle(PrimaryButtonStyle()).disabled(saving)
                Button("Cancel") { groups = nil; problem = nil }.buttonStyle(QuietButtonStyle()).disabled(saving)
                Spacer()
                if !original.isEmpty {
                    Button("Delete plan") { write(view.plans.filter { $0.name != original }, then: "") }
                        .buttonStyle(QuietButtonStyle(tint: Ink.alert)).disabled(saving)
                }
            }
        }
        .padding(.top, 8)
    }

    private func save() {
        let title = name.trimmingCharacters(in: .whitespaces)
        guard !title.isEmpty else { problem = "Give the plan a name."; return }
        var made: [TargetGroup] = []
        for group in groups ?? [] {
            let label = group.name.trimmingCharacters(in: .whitespaces)
            guard !label.isEmpty else { problem = "Every group needs a name."; return }
            guard let target = percent(group.target), target >= 0 else { problem = "Enter the target of \(label) as a percent."; return }
            guard let band = percent(group.band.isEmpty ? "20" : group.band), band >= 0 else { problem = "Enter the band of \(label) as a percent."; return }
            made.append(TargetGroup(name: label, targetPct: target, bandPct: band, includes: group.includes))
        }
        let plan = TargetPlan(name: title, groups: made)
        var plans = view.plans
        if let index = plans.firstIndex(where: { $0.name == original }), !original.isEmpty {
            plans[index] = plan
        } else {
            plans.append(plan)
        }
        write(plans, then: title)
    }

    private func write(_ plans: [TargetPlan], then choose: String) {
        saving = true
        problem = nil
        Task {
            do {
                try await model.savePlans(plans)
                chosen = choose
                groups = nil
            } catch {
                problem = plainWords(error)
            }
            saving = false
        }
    }
}

/// One group of the plan.
private struct TargetLine: View {
    let row: AllocationRow
    let label: String
    let isOpen: Bool
    /// While rebalancing the last column is the field for the change: see the table's heading.
    var proposing = false
    /// Whether the row has such a field, which lies over the room left for it.
    var hasField = false
    /// While rebalancing, the least it has to be bought or sold to be inside its band again; zero when it is.
    var least: Double = 0
    /// While rebalancing, what it is worth today: shown under the value when the amounts typed change it.
    var was: Double? = nil
    /// While rebalancing, the group as it is today: its drift is shown under the new one, in the colour it has,
    /// so that a group brought back inside its band can be told from one that never left it.
    var before: AllocationRow? = nil
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 0) {
                Image(systemName: "chevron.right")
                    .font(.ui(size: 9, weight: .bold))
                    .foregroundStyle(Ink.faint)
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: 26, alignment: .leading)
                if Device.phone {
                    // No room for five columns: the shares and what to do go under the name.
                    VStack(alignment: .leading, spacing: 3) {
                        Text(label).font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                        Text("\(share(row.actualPct))\(row.targetPct > 0 ? " of a target \(share(row.targetPct))" : ", no target")")
                            .font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted).lineLimit(1)
                        if proposing {
                            // The amount to target is the field's grey text; here, what the amounts typed still leave.
                            if least >= 1 {
                                Text("needs \(row.driftPct ?? 0 < 0 ? "+" : "−")\(Format.money(least)) to be in its band")
                                    .font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.text).lineLimit(1)
                            }
                        } else if abs(row.rebalance) >= 0.5 {
                            Text("\(row.rebalance > 0 ? "Buy" : "Sell") \(Format.money(abs(row.rebalance))) to rebalance")
                                .font(.ui(size: 12)).monospacedDigit().foregroundStyle(row.outside ? Ink.text : Ink.muted).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 12)
                    VStack(alignment: .trailing, spacing: 3) {
                        Text(Format.money(row.value)).font(.ui(size: 14, weight: .medium)).monospacedDigit()
                            .foregroundStyle(Ink.text).lineLimit(1)
                        if let was { Was(was, now: row.value) }
                        drift.font(.ui(size: 12))
                        wasDrift
                    }
                } else {
                VStack(alignment: .leading, spacing: 3) {
                    Text(label).font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                    Text(least >= 1 ? "needs \(row.driftPct ?? 0 < 0 ? "+" : "−")\(Format.money(least)) to be in its band"
                         : "\(row.holdings.count) holding\(row.holdings.count == 1 ? "" : "s")")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted)
                }
                Spacer(minLength: 12)
                VStack(alignment: .trailing, spacing: 3) {
                    figure(Format.money(row.value), Ink.text, 110)
                    if let was { Was(was, now: row.value) }
                }
                figure(row.targetPct > 0 ? share(row.targetPct) : "–", Ink.muted, 70)
                figure(share(row.actualPct), Ink.text, 70)
                VStack(alignment: .trailing, spacing: 3) {
                    drift
                    wasDrift
                }
                .frame(width: 132, alignment: .trailing)
                if proposing {
                    // The field lies over this.
                    Color.clear.frame(width: 176, height: 1)
                } else {
                figure(abs(row.rebalance) < 0.5 ? "–" : Format.signedMoney(row.rebalance), row.outside ? Ink.text : Ink.muted, 120)
                }
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, 13)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }

    /// A drift as it is shown, to one decimal: one that rounds to nothing has no sign.
    private static func driftText(_ exact: Double) -> (value: Double, text: String) {
        let value = (exact * 10).rounded() / 10 + 0
        return (value, value == 0 ? "0%" : "\(value > 0 ? "+" : "−")\(abs(value).formatted(.number.precision(.fractionLength(0...1))))%")
    }

    /// While rebalancing, the drift as it is today, where the amounts typed change it: in its colour when it is
    /// beyond the band, so the row says what was wrong and, above it, whether it still is.
    @ViewBuilder
    private var wasDrift: some View {
        if let before, let exact = before.driftPct {
            let old = Self.driftText(exact)
            if row.driftPct.map({ Self.driftText($0).text }) != old.text {
                Text("was \(old.text)").font(.ui(size: 12)).monospacedDigit()
                    .foregroundStyle(before.outside ? (old.value >= 0 ? Ink.up : Ink.down) : Ink.muted)
                    .lineLimit(1).fixedSize()
            }
        }
    }

    /// The drift: grey inside the band; beyond it, green when over the
    /// target and red when under.
    @ViewBuilder
    private var drift: some View {
        if let exact = row.driftPct {
            let (value, text) = Self.driftText(exact)
            if row.outside {
                Text(text)
                    .font(.ui(size: 14, weight: .semibold)).monospacedDigit()
                    .foregroundStyle(value >= 0 ? Ink.up : Ink.down)
                    .lineLimit(1).fixedSize()
                    .help("Beyond its band of \(share(row.bandPct))")
            } else {
                Text(text).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.muted)
                    .help("Inside its band of \(share(row.bandPct))")
            }
        } else if row.outside {
            Text("no target").font(.ui(size: 14, weight: .semibold))
                .foregroundStyle(Ink.down)
                .lineLimit(1).fixedSize()
        } else {
            Text("–").font(.ui(size: 14)).foregroundStyle(Ink.faint)
        }
    }

    private func share(_ percent: Double) -> String {
        "\(percent.formatted(.number.precision(.fractionLength(0...1))))%"
    }

    private func figure(_ text: String, _ color: Color, _ width: CGFloat) -> some View {
        Text(text).font(.ui(size: 14)).monospacedDigit().foregroundStyle(color)
            .lineLimit(1).fixedSize().frame(width: width, alignment: .trailing)
    }
}

/// Under a figure that the amounts typed have changed: what it is today. Nothing when it is the same.
private struct Was: View {
    let value: Double
    let now: Double

    init(_ value: Double, now: Double) {
        self.value = value
        self.now = now
    }

    var body: some View {
        if abs(value - now) >= 0.5 {
            Text("was \(Format.money(value))").font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                .lineLimit(1).fixedSize()
        }
    }
}

/// A holding inside a group.
private struct HeldLine: View {
    let holding: AllocationHolding
    /// Its share of the plan; nil for a holding that is not in it.
    let share: Double?
    /// A second thing to do with it, beside opening it: its title and what it does.
    var aside: (String, () -> Void)? = nil
    let action: () -> Void
    @State private var hovering = false
    @EnvironmentObject private var model: AppModel

    var body: some View {
        // Where the columns leave the end of the row empty the button goes there; otherwise under the name.
        let beside = !Device.phone && share != nil
        return VStack(alignment: .leading, spacing: 0) {
            row.overlay(alignment: .trailing) {
                if let aside, beside {
                    Button(aside.0, action: aside.1)
                        .buttonStyle(QuietButtonStyle())
                        .padding(.trailing, Device.rowEdge - 10)
                }
            }
            if let aside, !beside {
                Button(aside.0, action: aside.1)
                    .buttonStyle(QuietButtonStyle())
                    .padding(.leading, Device.rowEdge + 16)
                    .padding(.bottom, 4)
            }
        }
    }

    private var row: some View {
        Button(action: action) {
            HStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 2) {
                    let head = model.view?.heading(holding.holdingId, holding.name) ?? (title: holding.name, under: nil)
                    Text(head.title).font(.ui(size: 14)).foregroundStyle(Ink.text).lineLimit(1)
                    if holding.partPct < 99.95 {
                        Under(name: head.under, rest: "\(holding.partPct.formatted(.number.precision(.fractionLength(0...1))))% of it counts here")
                    } else if let under = head.under {
                        Under(name: under, rest: "")
                    } else if holding.loan > 0.5 {
                        Text("worth \(Format.money(holding.value + holding.loan)), with \(Format.money(holding.loan)) owed on it")
                            .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 2 : 1)
                            .multilineTextAlignment(.leading)
                    }
                }
                .padding(.leading, 26)
                Spacer(minLength: 12)
                if Device.phone {
                    VStack(alignment: .trailing, spacing: 2) {
                        Text(Format.money(holding.value)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                        if let share {
                            Text("\(share.formatted(.number.precision(.fractionLength(0...1))))%")
                                .font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                        }
                    }
                } else {
                Text(Format.money(holding.value)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                    .frame(width: 110, alignment: .trailing)
                if share != nil { Color.clear.frame(width: 70, height: 1) }
                if let share {
                    Text("\(share.formatted(.number.precision(.fractionLength(0...1))))%")
                        .font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.muted)
                        .frame(width: 70, alignment: .trailing)
                    Color.clear.frame(width: 252, height: 1)
                }
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, 8)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

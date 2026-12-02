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
    /// Whether an amount has been typed over since the changes were last worked out.
    @State private var proposalEdited = false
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
        .onChange(of: chosen) { proposed = nil }
        .onChange(of: model.hideBalances) { proposed = nil }
        // A new rate changes what has to be sold: work it out again, unless amounts have been typed over.
        .onChange(of: taxRate) {
            if proposed != nil, !proposalEdited, let plan { propose(allocation(view: view, plan: plan)) }
        }
        .onAppear {
            // Development only: COFFEECAN_SHOW=rebalance opens with the proposal.
            if ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] == "rebalance", let plan {
                propose(allocation(view: view, plan: plan))
                // COFFEECAN_PROPOSE="Real estate=-100000;Cash=+40000" types those amounts over it.
                for pair in (ProcessInfo.processInfo.environment["COFFEECAN_PROPOSE"] ?? "").split(separator: ";") {
                    let parts = pair.split(separator: "=", maxSplits: 1).map(String.init)
                    if parts.count == 2 { proposed?[parts[0]] = parts[1]; proposalEdited = true }
                }
            }
            if ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] == "targetsedit" {
                if let plan { begin(plan, new: false) } else { begin(starterPlan(view: view, name: "By asset type"), new: true) }
            }
        }
    }

    // MARK: Choosing

    // MARK: Proposed changes

    /// Fills in the changes that bring the plan back inside its bands.
    private func propose(_ result: Allocation) {
        let amounts = proposeRebalance(view: view, result: result, taxRatePct: rate)
        proposed = Dictionary(uniqueKeysWithValues: zip(result.rows.map(\.group), amounts).map { ($0, Self.typed($1)) })
        proposalEdited = false
    }

    /// The tax rate typed, as a percent; nothing typed is no tax.
    private var rate: Double { max(0, percent(taxRate) ?? 0) }

    /// The lots the proposed sales would sell, and the tax on them.
    private func sale(_ result: Allocation) -> SalePlan {
        rebalanceSale(view: view, result: result, amounts: result.rows.map { change($0.group) }, taxRatePct: rate)
    }

    /// An amount as the field shows it: signed, grouped, empty for none.
    private static func typed(_ amount: Double) -> String {
        abs(amount) < 0.5 ? "" : (amount > 0 ? "+" : "") + plain(amount.rounded())
    }

    /// What is typed for a group, as an amount: nothing, or what cannot be read, is no change.
    private func change(_ group: String) -> Double {
        parseNumber((proposed?[group] ?? "").replacingOccurrences(of: "−", with: "-")) ?? 0
    }

    /// What the sales leave, after the tax on them, that the purchases have
    /// not used (positive), or what the purchases ask for beyond it (negative).
    private func leftToPlace(_ result: Allocation) -> Double {
        -result.rows.map { change($0.group) }.reduce(0, +) - sale(result).tax
    }

    /// The field for a group's change, with the button that puts what is left to place into it.
    private func proposedCell(_ row: AllocationRow, left: Double) -> some View {
        let text = Binding(get: { proposed?[row.group] ?? "" }, set: { typed in
            if typed != proposed?[row.group] { proposalEdited = true }
            proposed?[row.group] = typed
        })
        return HStack(spacing: 2) {
            if abs(left) >= 1 {
                Button("Fill") {
                    proposed?[row.group] = Self.typed(change(row.group) + left)
                    proposalEdited = true
                }
                    .buttonStyle(QuietButtonStyle())
                    .help("Put what is left to place here")
            }
            Field(label: "", text: text, kind: .number, prompt: abs(row.rebalance) < 0.5 ? "0" : Self.typed(row.rebalance))
                .frame(width: Column.field)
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
                Button("Done") { proposed = nil }.buttonStyle(QuietButtonStyle(tint: Ink.text))
            } else if !model.hideBalances, result.total > 0 {
                Button("Rebalance") { propose(result) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
            }
            Button("Edit") { begin(plan, new: false) }.buttonStyle(QuietButtonStyle())
            Button("New plan") { begin(starterPlan(view: view, name: ""), new: true) }.buttonStyle(QuietButtonStyle())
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
        /// While rebalancing: the field, the column it stands in (with room for "Fill"), and where it leads.
        static let field: CGFloat = 118
        static let proposed: CGFloat = 176
        static let after: CGFloat = 86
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
                    if proposed != nil {
                        // The target moves under the name and the amount to target into the empty fields, to make room.
                        Eyebrow("Actual").frame(width: Column.actual, alignment: .trailing)
                        Eyebrow("Drift").frame(width: Column.drift, alignment: .trailing)
                        Eyebrow("Proposed").frame(width: Column.proposed, alignment: .trailing)
                        Eyebrow("After").frame(width: Column.after, alignment: .trailing)
                    } else {
                        Eyebrow("Target").frame(width: Column.target, alignment: .trailing)
                        Eyebrow("Actual").frame(width: Column.actual, alignment: .trailing)
                        Eyebrow("Drift").frame(width: Column.drift, alignment: .trailing)
                        Eyebrow("To rebalance").frame(width: Column.rebalance, alignment: .trailing)
                    }
                }
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.bottom, 8)
            Hairline()
            let left = leftToPlace(result)
            let afters = proposed == nil ? [] : allocationAfter(result: result, amounts: result.rows.map { change($0.group) })
            ForEach(Array(result.rows.enumerated()), id: \.element.group) { index, row in
                line(row, label: row.group, total: result.total, after: afters.indices.contains(index) ? afters[index] : nil, left: left)
                Hairline()
            }
            if result.unassigned.value > 0 {
                line(result.unassigned, label: "In no group", total: result.total, after: nil, left: 0)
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
                        Text(Format.money(result.total)).font(.ui(size: 14, weight: .medium)).monospacedDigit()
                        if proposed != nil { placing(left).font(.ui(size: 12)) }
                    }
                } else {
                Text("Total").font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.text)
                Spacer()
                Text(Format.money(result.total)).font(.ui(size: 14, weight: .medium)).monospacedDigit()
                    .frame(width: Column.value, alignment: .trailing)
                if proposed != nil {
                    placing(left).font(.ui(size: 14))
                        .frame(width: Column.actual + Column.drift + Column.proposed + Column.after, alignment: .trailing)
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

    /// Whether the proposed changes add up to zero, and what is left if not.
    private func placing(_ left: Double) -> Text {
        abs(left) < 1
            ? Text(rate > 0 ? "The sales pay for the purchases and the tax" : "The changes add up to zero").foregroundStyle(Ink.muted)
            : Text("Left to place  \(Format.signedMoney(left))").foregroundStyle(Ink.alert).monospacedDigit()
    }

    /// What the proposed sales sell, the gain on it and the tax, with the rate to type.
    private func saleSection(_ result: Allocation) -> some View {
        let sold = sale(result)
        let bought = result.rows.map { max(0, change($0.group)) }.reduce(0, +)
        let unknown = sold.lots.contains { $0.cost == nil && $0.taxed }
        func line(_ label: String, _ value: String, muted: Bool = false) -> some View {
            HStack(spacing: 0) {
                Text(label).font(.ui(size: 14)).foregroundStyle(Ink.text)
                Spacer(minLength: 12)
                Text(value).font(.ui(size: 14)).monospacedDigit().foregroundStyle(muted ? Ink.muted : Ink.text)
            }
            .padding(.horizontal, Device.rowEdge).padding(.vertical, 8)
        }
        return VStack(alignment: .leading, spacing: 0) {
            Eyebrow("Sales and tax").padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            Hairline()
            line("Sold", Format.money(sold.proceeds))
            line(sold.gain < 0 ? "Loss on what is sold" : "Gain on what is sold", Format.money(abs(sold.gain)))
            HStack(spacing: 8) {
                Text("Your tax rate on gains, %").font(.ui(size: 14)).foregroundStyle(Ink.text)
                Spacer(minLength: 12)
                Field(label: "", text: $taxRate, kind: .percent, prompt: "0").frame(width: 80)
            }
            .padding(.horizontal, Device.rowEdge).padding(.vertical, 4)
            line("Estimated tax", Format.money(sold.tax))
            line("Left for purchases", Format.money(sold.proceeds - sold.tax))
            line("Bought", Format.money(bought))
            Hairline()
            if sold.short >= 1 {
                Text("\(Format.money(sold.short)) of the sales is more than those groups hold.")
                    .font(.body13).foregroundStyle(Ink.alert).padding(.horizontal, Device.rowEdge).padding(.top, 8)
            }
            if !sold.lots.isEmpty {
                Eyebrow("What to sell").padding(.horizontal, Device.rowEdge).padding(.top, 22).padding(.bottom, 8)
                Hairline()
                ForEach(Array(sold.lots.enumerated()), id: \.offset) { _, lot in
                    Button { edit(lot.holdingId) } label: {
                        HStack(spacing: 0) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(lot.name).font(.ui(size: 14)).foregroundStyle(Ink.text).lineLimit(1)
                                Text(Self.about(lot)).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(Device.phone ? 2 : 1)
                                    .multilineTextAlignment(.leading)
                            }
                            Spacer(minLength: 12)
                            VStack(alignment: .trailing, spacing: 2) {
                                Text(Format.money(lot.proceeds)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(Ink.text)
                                Text(lot.cost == nil ? "no cost recorded" : "\(lot.gain < 0 ? "loss" : "gain") \(Format.money(abs(lot.gain)))")
                                    .font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                            }
                        }
                        .padding(.horizontal, Device.rowEdge).padding(.vertical, 8)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
                Hairline()
            }
            Text("An estimate for planning: one rate on the whole gain, and the lots that cost the least tax sold first (those at a loss, those in accounts where a sale is not taxed, then the highest cost for their value)."
                 + (unknown ? " A lot with no cost recorded counts as all gain." : ""))
                .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, Device.rowEdge).padding(.top, 10)
        }
    }

    /// A lot to sell, in a line: how much of it, where it is, when it was bought.
    private static func about(_ lot: SoldLot) -> String {
        var parts = [lot.part > 0.9995 ? "the whole lot" : "\((lot.part * 100).formatted(.number.precision(.fractionLength(0...1))))% of the lot"]
        if let bought = lot.purchaseDate { parts.append("bought \(Dates.show(bought))") }
        if !lot.account.isEmpty { parts.append(lot.account) }
        if !lot.taxed { parts.append("not taxed") }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder
    private func line(_ row: AllocationRow, label: String, total: Double, after: AllocationAfter?, left: Double) -> some View {
        let isOpen = expanded.contains(label)
        TargetLine(row: row, label: label, isOpen: isOpen, proposing: proposed != nil, after: after) {
            expanded.formSymmetricDifference([label])
        }
        // The field is not part of the row's button: it lies over the room the row leaves for it.
        .overlay(alignment: .trailing) {
            if after != nil, !Device.phone {
                proposedCell(row, left: left)
                    .frame(width: Column.proposed, alignment: .trailing)
                    .padding(.trailing, Device.rowEdge + Column.after)
            }
        }
        if let after, Device.phone {
            HStack(spacing: 8) {
                proposedCell(row, left: left)
                Text("then \(share(after.actualPct))").font(.ui(size: 12)).monospacedDigit()
                    .foregroundStyle(after.outside ? Ink.down : Ink.muted)
                Spacer(minLength: 0)
            }
            .padding(.leading, Device.rowEdge + 26).padding(.trailing, Device.rowEdge).padding(.bottom, 10)
        }
        if isOpen {
            ForEach(row.holdings, id: \.holdingId) { holding in
                // What no group names can be left out of the plans from here.
                HeldLine(holding: holding, share: total > 0 ? holding.value / total * 100 : 0,
                         aside: row.group.isEmpty ? ("Leave out of target plans", { leaveOut(holding) }) : nil) { edit(holding.holdingId) }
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
                fault = "\(holding.name) was not changed: \(error.localizedDescription)"
            }
        }
    }

    private func notes(_ result: Allocation) -> some View {
        var lines: [String] = []
        if proposed != nil {
            lines.append("A calculation only: nothing is saved or traded. Groups beyond their band are brought back just inside it, none past its target, and nothing is bought that the sales do not pay for after tax. Groups inside their band are left alone. An empty field shows, in grey, what would bring that group to target.")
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
                problem = error.localizedDescription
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
    /// While rebalancing the columns are others: see the table's heading.
    var proposing = false
    /// Where the group would stand after the proposed change; nil for what has no field.
    var after: AllocationAfter?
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
                        if abs(row.rebalance) >= 0.5 {
                            Text("\(row.rebalance > 0 ? "Buy" : "Sell") \(Format.money(abs(row.rebalance))) to rebalance")
                                .font(.ui(size: 12)).monospacedDigit().foregroundStyle(row.outside ? Ink.text : Ink.muted).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 12)
                    VStack(alignment: .trailing, spacing: 3) {
                        Text(Format.money(row.value)).font(.ui(size: 14, weight: .medium)).monospacedDigit()
                            .foregroundStyle(Ink.text).lineLimit(1)
                        drift.font(.ui(size: 12))
                    }
                } else {
                VStack(alignment: .leading, spacing: 3) {
                    Text(label).font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                    Text(proposing && row.targetPct > 0 ? "target \(share(row.targetPct))"
                         : "\(row.holdings.count) holding\(row.holdings.count == 1 ? "" : "s")")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted)
                }
                Spacer(minLength: 12)
                figure(Format.money(row.value), Ink.text, 110)
                if proposing {
                    figure(share(row.actualPct), Ink.text, 70)
                    drift.frame(width: 132, alignment: .trailing)
                    // The field lies over this.
                    Color.clear.frame(width: 176, height: 1)
                    figure(after.map { share($0.actualPct) } ?? "", after?.outside == true ? Ink.down : Ink.text, 86)
                } else {
                figure(row.targetPct > 0 ? share(row.targetPct) : "–", Ink.muted, 70)
                figure(share(row.actualPct), Ink.text, 70)
                drift.frame(width: 132, alignment: .trailing)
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

    /// The drift: grey inside the band; beyond it, green when over the
    /// target and red when under.
    @ViewBuilder
    private var drift: some View {
        if let value = row.driftPct {
            let text = "\(value >= 0 ? "+" : "−")\(abs(value).formatted(.number.precision(.fractionLength(0...1))))%"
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

/// A holding inside a group.
private struct HeldLine: View {
    let holding: AllocationHolding
    /// Its share of the plan; nil for a holding that is not in it.
    let share: Double?
    /// A second thing to do with it, beside opening it: its title and what it does.
    var aside: (String, () -> Void)? = nil
    let action: () -> Void
    @State private var hovering = false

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
                    Text(holding.name).font(.ui(size: 14)).foregroundStyle(Ink.text).lineLimit(1)
                    if holding.partPct < 99.95 {
                        Text("\(holding.partPct.formatted(.number.precision(.fractionLength(0...1))))% of it counts here")
                            .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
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

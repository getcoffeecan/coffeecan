// An estimate of a year's US federal income tax: what the portfolio is
// expected to pay, plus a few figures typed here and kept in the
// spreadsheet's settings. The sums and the rules are the core's.
//
// The page is one sum. The lines of portfolio income open to the holdings
// counted on them, and a holding opens to how its income is taxed.

import CoffeeCanCore
import SwiftUI

struct TaxesView: View {
    /// What is shown: one owner's part when one is picked.
    let view: PortfolioView
    /// The figures saved in the spreadsheet.
    let saved: TaxInputs
    /// The owner picked in the sidebar, if one is.
    var owner: String?
    /// Opens a holding's page.
    let open: (String) -> Void

    @EnvironmentObject private var model: AppModel
    @AppStorage("incomeReinvest") private var reinvest = true
    @State private var status = "single"
    @State private var earned = ""
    @State private var spouseEarned = ""
    @State private var earnedForeign = false
    @State private var spouseForeign = false
    @State private var shortGains = ""
    @State private var longGains = ""
    @State private var deduction = ""
    /// The figures on their way to the spreadsheet, and how that went.
    @State private var waiting: Task<Void, Never>?
    @State private var sent: TaxInputs?
    @State private var keeping = Keeping.idle
    /// The fuller account of what the estimate covers, shown when asked for.
    @State private var covers = false
    /// The lines of the sum that stand open, the holding whose way of being
    /// taxed is open, and the one being saved.
    @State private var openLines: Set<String> = []
    @State private var opened: String?
    @State private var changing: String?
    @State private var changeFault: String?
    /// The last holding whose way of being taxed was changed here.
    @State private var moved: Moved?

    private enum Keeping: Equatable { case idle, saving, saved, failed(String) }

    private struct Moved: Equatable {
        let id: String
        let name: String
        /// The line it was on and what was said of it before, to put it back.
        let from: String
        let was: String
    }

    private var environment: [String: String] { ProcessInfo.processInfo.environment }

    /// Whether what is typed is kept: not for a viewer, the sample, or after the trial.
    private var kept: Bool { !model.viewOnly && !License.shared.readOnly }

    /// The figures as typed. A field that cannot be read counts as nothing;
    /// the field itself is outlined in red.
    private func draft(year: UInt32) -> TaxInputs {
        let short = parseNumber(shortGains) ?? 0
        let long = parseNumber(longGains) ?? 0
        // Gains keep the year they were typed in: untouched, the year they had.
        let gainsYear: UInt32 = short == saved.shortTermGains && long == saved.longTermGains
            ? saved.gainsYear
            : (short == 0 && long == 0 ? 0 : year)
        return TaxInputs(filingStatus: status,
                         earned: parseNumber(earned) ?? 0,
                         spouseEarned: parseNumber(spouseEarned) ?? 0,
                         earnedForeign: earnedForeign,
                         spouseEarnedForeign: spouseForeign,
                         shortTermGains: short,
                         longTermGains: long,
                         gainsYear: gainsYear,
                         deduction: parseNumber(deduction).flatMap { $0 > 0 ? $0 : nil })
    }

    private func load(_ inputs: TaxInputs) {
        let text: (Double) -> String = { $0 == 0 ? "" : plain($0) }
        status = inputs.filingStatus
        earned = text(inputs.earned)
        spouseEarned = text(inputs.spouseEarned)
        earnedForeign = inputs.earnedForeign
        spouseForeign = inputs.spouseEarnedForeign
        shortGains = text(inputs.shortTermGains)
        longGains = text(inputs.longTermGains)
        deduction = inputs.deduction.map(plain) ?? ""
    }

    var body: some View {
        let sold = taxRealised(view: view)
        let inputs = draft(year: sold.year)
        let result = taxEstimate(view: view, inputs: inputs, reinvest: reinvest)
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Eyebrow("Taxes")
                Spacer()
                Text(result.tablesStale
                     ? "\(String(result.year)) rates, the latest the app has · US federal"
                     : "\(String(result.year)) · US federal · an estimate")
                    .font(.body13).foregroundStyle(Ink.muted).lineLimit(1)
            }
            if view.viewCurrency != "USD" {
                otherCurrency.padding(.top, 18)
            } else {
                // Development only: COFFEECAN_TAX_LIST=1 leaves the sum alone, which is otherwise below a capture.
                if environment["COFFEECAN_TAX_LIST"] != "1" {
                    headline(result).padding(.top, 18).id(model.hideBalances)
                    notes.padding(.top, 18)
                    figures(inputs, result, sold).padding(.top, 34)
                }
                sum(result, sold).padding(.top, 34).id(model.hideBalances)
            }
        }
        .onAppear {
            load(saved)
            // Development only: COFFEECAN_TAX_OPEN=1 opens the first line and its first holding.
            if environment["COFFEECAN_TAX_OPEN"] == "1", let first = result.income.groups.first {
                openLines = [first.line, "gain-short", "gain-long"]
                opened = first.rows.first?.holdingId
            }
        }
        // Another device's change is shown; the echo of what was just sent is not typed over.
        .onChange(of: saved) { if saved != sent { load(saved) } }
        .onChange(of: inputs) { keep(inputs) }
        .onChange(of: view) { reveal(result) }
        .onDisappear {
            // What was typed is not lost by leaving the page.
            waiting?.cancel()
            if kept, inputs != saved, sent != inputs { Task { await save(inputs) } }
        }
    }

    // MARK: Headline

    private func headline(_ result: TaxEstimate) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(Format.money(result.totalTax))
                    .font(.ui(size: Device.phone ? 48 : 60, weight: .semibold))
                    .tracking(-2)
                    .monospacedDigit()
                    .foregroundStyle(Ink.text)
                VStack(alignment: .leading, spacing: 3) {
                    Text("federal tax").font(.ui(size: 16, weight: .medium)).foregroundStyle(Ink.muted)
                    Text("on a year of this income, at \(String(result.year)) rates").font(.ui(size: 13)).foregroundStyle(Ink.faint)
                }
            }
            Stats {
                stat("Of all income", rate(result.effectivePct))
                stat("On the next dollar", rate(result.marginalPct))
                stat("After federal tax", Format.money(result.netIncome))
            }
            .padding(.top, 6)
        }
    }

    private func rate(_ percent: Double?) -> String {
        percent.map { "\($0.formatted(.number.precision(.fractionLength(0...1))))%" } ?? "–"
    }

    private func stat(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Eyebrow(label)
            Text(value).font(.ui(size: 16, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
        }
    }

    /// One line, and the rest for whoever asks.
    private var notes: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Text("An estimate for planning, not a tax return.").font(.body13).foregroundStyle(Ink.muted)
                Button(covers ? "Hide" : "What it covers") { covers.toggle() }
                    .buttonStyle(.plain).font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text)
            }
            if covers {
                Text("It covers the income tax brackets, the lower rates on long-term gains and qualified dividends, the net investment income tax and the foreign earned income exclusion. State tax, payroll tax, the alternative minimum tax and credits are left out.")
                    .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                Text("Portfolio income is the next 12 months from the Income view, for taxable accounts only. Earned income and realised gains are what you type.")
                    .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// The tables are in dollars: another currency gets no figure, and a way out.
    private var otherCurrency: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("This estimate works in US dollars, and this profile is shown in \(view.viewCurrency).")
                .font(.ui(size: 15)).foregroundStyle(Ink.text).fixedSize(horizontal: false, vertical: true)
            if model.viewOnly {
                Text("The display currency is set by whoever shares the profile with you.")
                    .font(.body13).foregroundStyle(Ink.muted)
            } else {
                Button("Show the profile in USD") { model.setViewCurrency("USD") }.buttonStyle(PrimaryButtonStyle())
            }
        }
    }

    // MARK: Your figures

    private func figures(_ inputs: TaxInputs, _ result: TaxEstimate, _ sold: Realised) -> some View {
        let joint = status == "joint"
        return VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 10) {
                Eyebrow("Your figures")
                keepingNote
            }
            if model.hideBalances {
                Text("Hidden while balances are hidden.").font(.body13).foregroundStyle(Ink.muted)
            } else {
                Flow(spacing: 6) {
                    Chip(title: "Single", selected: status == "single") { status = "single" }
                    Chip(title: "Married filing jointly", selected: joint) { status = "joint" }
                    Chip(title: "Head of household", selected: status == "head") { status = "head" }
                }
                HStack(alignment: .bottom, spacing: 10) {
                    Field(label: joint ? "Your earned income" : "Earned income", text: $earned, kind: .number, prompt: "Wages for the year, before tax")
                        .frame(maxWidth: 260)
                    Chip(title: "Earned abroad", selected: earnedForeign) { earnedForeign.toggle() }
                        .padding(.bottom, 4)
                }
                if joint {
                    HStack(alignment: .bottom, spacing: 10) {
                        Field(label: "Spouse's earned income", text: $spouseEarned, kind: .number, prompt: "Wages for the year, before tax")
                            .frame(maxWidth: 260)
                        Chip(title: "Earned abroad", selected: spouseForeign) { spouseForeign.toggle() }
                            .padding(.bottom, 4)
                    }
                }
                let amounts = Group {
                    Field(label: "Short-term gain or loss", text: $shortGains, kind: .number, prompt: "A loss as -5,000")
                    Field(label: "Long-term gain or loss", text: $longGains, kind: .number, prompt: "A loss as -5,000")
                    Field(label: "Itemised deductions", text: $deduction, kind: .number, prompt: "Empty for the standard one")
                }
                if Device.phone {
                    VStack(spacing: 16) { amounts }
                } else {
                    HStack(spacing: 10) { amounts }.frame(maxWidth: 640)
                }
                gains(inputs, result, sold)
                if case .failed(let problem) = keeping {
                    Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// Beside the heading: what became of what was typed.
    @ViewBuilder
    private var keepingNote: some View {
        if !kept {
            Text(model.viewOnly ? "Try figures: they are not kept" : "Not kept after the trial")
                .font(.ui(size: 12)).foregroundStyle(Ink.muted)
        } else {
            switch keeping {
            case .saving: Text("Saving").font(.ui(size: 12)).foregroundStyle(Ink.muted)
            case .saved: Text("Saved in your spreadsheet").font(.ui(size: 12)).foregroundStyle(Ink.muted)
            default: EmptyView()
            }
        }
    }

    /// Under the gains: the year's sales as the Sold page has them, and gains of a year that is over.
    @ViewBuilder
    private func gains(_ inputs: TaxInputs, _ result: TaxEstimate, _ sold: Realised) -> some View {
        if let year = result.gainsPassedOver {
            HStack(spacing: 8) {
                Text("The gains above were typed for \(String(year)), which is over: they are not counted.")
                    .font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                Button("Clear them") { shortGains = ""; longGains = "" }.buttonStyle(QuietButtonStyle())
            }
        }
        let offered = sold.sales > 0
            && (sold.shortTerm.rounded() != inputs.shortTermGains.rounded() || sold.longTerm.rounded() != inputs.longTermGains.rounded()
                || result.gainsPassedOver != nil)
        if offered {
            let lots = sold.sales == 1 ? "1 sold lot" : "\(sold.sales) sold lots"
            let missing = sold.leftOut == 0 ? "" : sold.leftOut == 1
                ? " One more has no purchase date or cost and is not in it."
                : " \(sold.leftOut) more have no purchase date or cost and are not in it."
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text("From what you sold in \(String(sold.year)): short-term \(signed(sold.shortTerm)), long-term \(signed(sold.longTerm)), from \(lots) in taxable accounts.\(missing)")
                    .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                Button("Use these") {
                    shortGains = sold.shortTerm.rounded() == 0 ? "" : plain(sold.shortTerm.rounded())
                    longGains = sold.longTerm.rounded() == 0 ? "" : plain(sold.longTerm.rounded())
                }
                .buttonStyle(QuietButtonStyle())
            }
        } else {
            Text("Realised in the year: short-term is what you held a year or less, long-term over a year. Type a loss as a negative number.")
                .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
        }
    }

    /// Keeps what is typed a moment after the typing stops.
    private func keep(_ inputs: TaxInputs) {
        waiting?.cancel()
        guard kept, inputs != saved else { return }
        waiting = Task {
            try? await Task.sleep(nanoseconds: 1_200_000_000)
            if !Task.isCancelled { await save(inputs) }
        }
    }

    private func save(_ inputs: TaxInputs) async {
        sent = inputs
        keeping = .saving
        do {
            try await model.setTaxInputs(inputs)
            keeping = .saved
        } catch {
            keeping = .failed("Not saved: \(plainWords(error))")
        }
    }

    // MARK: The sum

    private func sum(_ result: TaxEstimate, _ sold: Realised) -> some View {
        let income = result.income
        let counted = income.groups.filter { $0.rates != "none" }
        let exempt = income.groups.filter { $0.rates == "none" }
        return VStack(alignment: .leading, spacing: 0) {
            HStack {
                Eyebrow("How it adds up")
                Spacer()
                if let owner {
                    Text("Portfolio income is \(owner)'s alone").font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
                }
            }
            .padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            Hairline()
            if let moved, let now = income.rows.first(where: { $0.holdingId == moved.id })?.line, now != moved.from {
                HStack(spacing: 8) {
                    Text("\(moved.name) is now under \(TaxLineName.title(now)).").font(.ui(size: 13)).foregroundStyle(Ink.text)
                        .fixedSize(horizontal: false, vertical: true)
                    Button("Undo") { tax(id: moved.id, name: moved.name, line: now, said: moved.was, as: moved.was, undoing: true) }
                        .buttonStyle(QuietButtonStyle()).disabled(changing != nil)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, Device.rowEdge).padding(.vertical, 4)
                Hairline()
            }
            if income.rows.isEmpty, income.sheltered < 0.5 {
                Text("No income from holdings yet. Enter yields, dividends and rent on the Income view.")
                    .font(.body13).foregroundStyle(Ink.muted).padding(.horizontal, Device.rowEdge).padding(.vertical, 10)
            }
            ForEach(counted, id: \.line) { opening($0) }
            line("Earned income", result.earned)
            gain("short", "Short-term gain or loss", result.shortTermGains,
                 note: result.netShortTerm > 0 ? "ordinary rates" : "", sold: sold, from: sold.shortTerm)
            gain("long", "Long-term gain or loss", result.longTermGains,
                 note: result.netLongTerm > 0 ? "lower rates" : "", sold: sold, from: sold.longTerm)
            if netted(result) {
                Text(netting(result)).font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, Device.rowEdge).padding(.vertical, 6)
            }
            line("Gross income", result.grossIncome, strong: true, always: true)
            Hairline()
            line("Foreign earned income excluded", -result.excluded)
            line(result.deductionIsStandard ? "Standard deduction" : "Itemised deductions", -result.deduction, always: true)
            line("Taxable income", result.taxableIncome, strong: true, always: true)
            Hairline()
            line("Income tax at the ordinary rates", result.ordinaryTax, always: true)
            line("Tax on long-term gains and qualified dividends", result.preferentialTax, always: true)
            line("Net investment income tax", result.investmentTax, always: true)
            line("Total federal tax", result.totalTax, strong: true, always: true)
            Hairline()
            // Not in the sum: said after it, and open to the same look.
            ForEach(exempt, id: \.line) { opening($0) }
            if income.sheltered >= 0.5 {
                opening(TaxedGroup(line: "sheltered", rates: "none", total: income.sheltered, rows: income.shelteredRows))
            }
            salesOut(sold)
        }
    }

    /// A line of portfolio income: it opens to the holdings counted on it.
    @ViewBuilder
    private func opening(_ group: TaxedGroup) -> some View {
        let isOpen = openLines.contains(group.line)
        let off = group.rates == "none"
        Button {
            if isOpen { openLines.remove(group.line) } else { openLines.insert(group.line) }
        } label: {
            HStack(spacing: 8) {
                Text(TaxLineName.title(group.line)).font(.ui(size: 14)).foregroundStyle(off ? Ink.muted : Ink.text)
                    .fixedSize(horizontal: false, vertical: true)
                Text(TaxLineName.rates(group.rates)).font(.ui(size: 12)).foregroundStyle(Ink.muted)
                Turn(open: isOpen)
                Spacer(minLength: 12)
                Text(Format.money(group.total)).font(.ui(size: 14)).monospacedDigit().foregroundStyle(off ? Ink.muted : Ink.text)
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, 8)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(TaxLineName.title(group.line)), \(group.rows.count) holdings")
        .accessibilityValue(isOpen ? "open" : "closed")
        if isOpen {
            ForEach(group.rows, id: \.holdingId) { row in
                SourceLine(row: row, isOpen: opened == row.holdingId, changing: changing == row.holdingId,
                           // What is in a sheltered account has nothing to say of its tax here.
                           canChange: kept && !row.choices.isEmpty,
                           toggle: { opened = opened == row.holdingId ? nil : row.holdingId; changeFault = nil },
                           choose: { kind in tax(id: row.holdingId, name: row.name, line: row.line, said: row.taxKind, as: kind) },
                           page: { open(row.holdingId) })
                if opened == row.holdingId, let changeFault {
                    Text(changeFault).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                        .padding(.leading, Device.rowEdge + 18).padding(.trailing, Device.rowEdge).padding(.bottom, 10)
                }
            }
        }
    }

    /// A line of realised gains: where the year has sales of that kind it
    /// opens to them, as a line of income opens to its holdings.
    @ViewBuilder
    private func gain(_ term: String, _ label: String, _ amount: Double, note: String, sold: Realised, from: Double) -> some View {
        let lots = sold.lots.filter { $0.term == term }
        if lots.isEmpty {
            line(label, amount, note: abs(amount) >= 0.5 ? note : "")
        } else {
            let key = "gain-\(term)"
            let isOpen = openLines.contains(key)
            saleHead(key, label, note: note, amount: signed(amount), off: false, count: lots.count)
            if isOpen {
                ForEach(lots, id: \.index) { sale($0) }
                // The figure counted is the one typed: where it is not what was sold, both are said.
                if amount.rounded() != from.rounded() {
                    Text("What you sold in \(String(sold.year)) comes to \(signed(from)); the figure counted is the one typed above.")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                        .padding(.leading, Device.rowEdge + 18).padding(.trailing, Device.rowEdge).padding(.vertical, 6)
                }
            }
        }
    }

    /// After the total: the year's sales that are in neither line, to be put back or placed.
    @ViewBuilder
    private func salesOut(_ sold: Realised) -> some View {
        let lots = sold.lots.filter { $0.term == "exempt" || $0.term == "left_out" }
        if !lots.isEmpty {
            let total = lots.compactMap(\.gain).reduce(0, +)
            saleHead("gain-out", "Sales not counted", note: "", amount: signed(total), off: true, count: lots.count)
            if openLines.contains("gain-out") { ForEach(lots, id: \.index) { sale($0) } }
        }
    }

    private func saleHead(_ key: String, _ label: String, note: String, amount: String, off: Bool, count: Int) -> some View {
        let isOpen = openLines.contains(key)
        return Button {
            if isOpen { openLines.remove(key) } else { openLines.insert(key) }
        } label: {
            HStack(spacing: 8) {
                Text(label).font(.ui(size: 14)).foregroundStyle(off ? Ink.muted : Ink.text).fixedSize(horizontal: false, vertical: true)
                if !note.isEmpty { Text(note).font(.ui(size: 12)).foregroundStyle(Ink.muted) }
                Turn(open: isOpen)
                Spacer(minLength: 12)
                Text(amount).font(.ui(size: 14)).monospacedDigit().foregroundStyle(off ? Ink.muted : Ink.text)
            }
            .padding(.horizontal, Device.rowEdge).padding(.vertical, 8)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(label), \(count) sold lots")
        .accessibilityValue(isOpen ? "open" : "closed")
    }

    /// One sold lot under its line. It opens to how its gain or loss is taxed.
    @ViewBuilder
    private func sale(_ lot: RealisedLot) -> some View {
        let key = "sale-\(lot.index)"
        let canChange = kept && !lot.choices.isEmpty
        let isOpen = opened == key
        let why = lot.gain == nil ? "no cost" : lot.term == "left_out" ? "no purchase date" : lot.taxKind.isEmpty ? "" : "as you said"
        Button {
            if canChange { opened = isOpen ? nil : key; changeFault = nil }
        } label: {
            HStack(spacing: 8) {
                Text(lot.name).font(.ui(size: 13)).foregroundStyle(Ink.text).lineLimit(1)
                Text("sold \(Dates.show(lot.sold))").font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
                if !why.isEmpty { Text(why).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1) }
                if canChange { Turn(open: isOpen) }
                Spacer(minLength: 12)
                Text(lot.gain.map(signed) ?? "–").font(.ui(size: 13)).monospacedDigit().foregroundStyle(Ink.muted)
            }
            .padding(.leading, Device.rowEdge + 18).padding(.trailing, Device.rowEdge).padding(.vertical, 7)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityHint(canChange ? "Opens how it is taxed" : "")
        if isOpen {
            VStack(alignment: .leading, spacing: 10) {
                Text(changing == key ? "Saving" : "Its gain or loss is taxed as").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                Flow(spacing: 6) {
                    ForEach(lot.choices, id: \.self) { kind in
                        Chip(title: TaxLineName.sale(kind, usual: lot.usual), selected: lot.taxKind == kind) { tax(sale: lot, as: kind) }
                    }
                }
                .disabled(changing != nil)
                if let changeFault { Text(changeFault).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true) }
            }
            .padding(.leading, Device.rowEdge + 18).padding(.trailing, Device.rowEdge).padding(.top, 2).padding(.bottom, 12)
        }
    }

    /// Says how a sold lot is taxed: kept on the sale, in the Sold tab's column Taxed as.
    private func tax(sale lot: RealisedLot, as kind: String) {
        guard changing == nil, kind != lot.taxKind, view.closed.indices.contains(Int(lot.index)) else { return }
        let was = view.closed[Int(lot.index)]
        changing = "sale-\(lot.index)"
        changeFault = nil
        Task {
            do {
                try await model.setClosedTax(was, kind: kind)
                opened = nil
                // It may have left the line it was on: every line of sales it can be on is opened.
                openLines.formUnion(["gain-short", "gain-long", "gain-out"])
            } catch {
                changeFault = "\(lot.name) was not changed: \(plainWords(error))"
            }
            changing = nil
        }
    }

    /// Says how a holding's income is taxed: kept on the holding, in the
    /// spreadsheet's column Taxed as. Empty hands it back to the app.
    private func tax(id: String, name: String, line: String, said: String, as kind: String, undoing: Bool = false) {
        guard changing == nil, kind != said || undoing else { return }
        changing = id
        changeFault = nil
        Task {
            do {
                var changes = HoldingChanges()
                changes.taxKind = kind
                try await model.saveHolding(id: id, changes: changes, lotEdits: [], newLots: [], deleted: [])
                opened = nil
                moved = undoing ? nil : Moved(id: id, name: name, from: line, was: said)
            } catch {
                changeFault = "\(name) was not changed: \(plainWords(error))"
            }
            changing = nil
        }
    }

    /// Opens the line a holding has just moved to, so it is not lost from sight.
    private func reveal(_ result: TaxEstimate) {
        guard let moved, let now = result.income.rows.first(where: { $0.holdingId == moved.id })?.line else { return }
        openLines.insert(now)
    }

    /// Whether a loss changed what is taxed.
    private func netted(_ result: TaxEstimate) -> Bool {
        result.shortTermGains < 0 || result.longTermGains < 0
    }

    /// What became of a loss, in a sentence.
    private func netting(_ result: TaxEstimate) -> String {
        if result.lossDeducted > 0 {
            var text = "The losses are more than the gains. \(Format.money(result.lossDeducted)) comes off other income this year, the most allowed"
            text += result.lossCarried >= 0.5
                ? ", and \(Format.money(result.lossCarried)) is carried to later years."
                : "."
            return text
        }
        if result.netShortTerm > 0 {
            return "The loss comes off the gain: \(Format.money(result.netShortTerm)) is taxed as a short-term gain."
        }
        if result.netLongTerm > 0 {
            return "The loss comes off the gain: \(Format.money(result.netLongTerm)) is taxed as a long-term gain."
        }
        return "The loss and the gain cancel out."
    }

    /// An amount with a true minus before a loss or a deduction.
    private func signed(_ amount: Double) -> String {
        amount.rounded() < 0 && !model.hideBalances ? "−\(Format.money(-amount))" : Format.money(amount)
    }

    /// One line of the sum. A line with nothing on it is left out unless it
    /// is one of the fixed ones.
    @ViewBuilder
    private func line(_ label: String, _ amount: Double, note: String = "", strong: Bool = false, always: Bool = false) -> some View {
        if always || abs(amount) >= 0.5 {
            HStack(spacing: 8) {
                Text(label).font(.ui(size: 14, weight: strong ? .medium : .regular)).foregroundStyle(Ink.text)
                    .fixedSize(horizontal: false, vertical: true)
                if !note.isEmpty { Text(note).font(.ui(size: 12)).foregroundStyle(Ink.muted) }
                Spacer(minLength: 12)
                Text(signed(amount)).font(.ui(size: 14, weight: strong ? .medium : .regular)).monospacedDigit()
                    .foregroundStyle(Ink.text)
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, strong ? 11 : 8)
        }
    }
}

/// The words for a line of portfolio income and for the rates it is taxed at.
enum TaxLineName {
    static func title(_ line: String) -> String {
        switch line {
        case "qualified_dividends": "Qualified dividends"
        case "ordinary_dividends": "Ordinary dividends"
        case "rent": "Rental income"
        case "exempt": "Tax-exempt income"
        case "sheltered": "In tax-deferred and tax-free accounts"
        default: "Interest"
        }
    }

    static func rates(_ rates: String) -> String {
        switch rates {
        case "lower": "lower rates"
        case "none": "not counted"
        default: "ordinary rates"
        }
    }

    /// What a choice of how a sale is taxed is called, for one whose usual place is `usual`.
    static func sale(_ kind: String, usual: String) -> String {
        switch kind {
        case "short": "Short-term"
        case "long": "Long-term"
        case "exempt": "Not counted"
        default:
            switch usual {
            case "short": "Usual: short-term, held a year or less"
            case "long": "Usual: long-term, held over a year"
            case "exempt": "Usual for a home you lived in: not counted"
            default: "As it is: no purchase date"
            }
        }
    }

    /// What a choice of how income is taxed is called, for a holding whose usual line is `usual`.
    static func choice(_ kind: String, usual: String) -> String {
        switch kind {
        case "qualified": "Qualified dividends"
        case "ordinary": "Ordinary income"
        case "exempt": "Tax-exempt"
        default: "Usual for its type: \(title(usual).lowercased())"
        }
    }
}

/// The small arrow of a line that opens: it points down while open.
private struct Turn: View {
    let open: Bool

    var body: some View {
        Image(systemName: "chevron.right")
            .font(.system(size: 10, weight: .semibold))
            .foregroundStyle(Ink.faint)
            .rotationEffect(.degrees(open ? 90 : 0))
            .accessibilityHidden(true)
    }
}

/// One holding under a line of the sum. It opens to how its income is
/// taxed, to be put right where the app read it wrongly.
private struct SourceLine: View {
    let row: TaxedIncome
    let isOpen: Bool
    let changing: Bool
    let canChange: Bool
    let toggle: () -> Void
    let choose: (String) -> Void
    let page: () -> Void
    @State private var hovering = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button(action: canChange ? toggle : page) {
                HStack(spacing: 8) {
                    Text(row.name).font(.ui(size: 13)).foregroundStyle(Ink.text).lineLimit(1)
                    if !row.taxKind.isEmpty {
                        Text("as you said").font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
                    }
                    if canChange { Turn(open: isOpen) }
                    Spacer(minLength: 12)
                    Text(Format.money(row.amount)).font(.ui(size: 13)).monospacedDigit().foregroundStyle(Ink.muted)
                }
                .padding(.leading, Device.rowEdge + 18).padding(.trailing, Device.rowEdge)
                .padding(.vertical, 7)
                .background(RoundedRectangle(cornerRadius: 10).fill(hovering && !isOpen ? Ink.surface : .clear))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { hovering = $0 }
            .accessibilityHint(canChange ? "Opens how its income is taxed" : "Opens the holding")
            if isOpen {
                VStack(alignment: .leading, spacing: 10) {
                    Text(changing ? "Saving" : "Its income is taxed as").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    Flow(spacing: 6) {
                        ForEach(row.choices, id: \.self) { kind in
                            Chip(title: TaxLineName.choice(kind, usual: row.usual), selected: row.taxKind == kind) { choose(kind) }
                        }
                    }
                    .disabled(changing)
                    Button("Open the holding", action: page).buttonStyle(QuietButtonStyle())
                }
                .padding(.leading, Device.rowEdge + 18).padding(.trailing, Device.rowEdge)
                .padding(.top, 2).padding(.bottom, 12)
            }
        }
    }
}

// An estimate of a year's US federal income tax: what the portfolio is
// expected to pay, plus a few figures typed here and kept in the
// spreadsheet's settings. The sums are done in the core.

import CoffeeCanCore
import SwiftUI

struct TaxesView: View {
    /// What is shown: one owner's part when one is picked.
    let view: PortfolioView
    /// The figures saved in the spreadsheet.
    let saved: TaxInputs
    let edit: (String) -> Void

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
    @State private var saving = false
    @State private var problem: String?
    /// The holding whose way of being taxed is open to change, and the one being saved.
    @State private var opened: String?
    @State private var changing: String?
    @State private var changeFault: String?

    /// The figures as typed. A field that cannot be read counts as nothing;
    /// the field itself is outlined in red.
    private var draft: TaxInputs {
        TaxInputs(filingStatus: status,
                  earned: parseNumber(earned) ?? 0,
                  spouseEarned: parseNumber(spouseEarned) ?? 0,
                  earnedForeign: earnedForeign,
                  spouseEarnedForeign: spouseForeign,
                  shortTermGains: parseNumber(shortGains) ?? 0,
                  longTermGains: parseNumber(longGains) ?? 0,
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
        let inputs = draft
        let result = taxEstimate(view: view, inputs: inputs, reinvest: reinvest)
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Eyebrow("Taxes")
                Spacer()
                Text("\(String(result.year)) · US federal · an estimate").font(.body13).foregroundStyle(Ink.muted).lineLimit(1)
            }
            // Development only: COFFEECAN_TAX_LIST=1 leaves the list of holdings alone, which is otherwise below a capture.
            if ProcessInfo.processInfo.environment["COFFEECAN_TAX_LIST"] != "1" {
                headline(result).padding(.top, 18).id(model.hideBalances)
                notes.padding(.top, 18)
                figures(inputs).padding(.top, 34)
                calculation(result).padding(.top, 34).id(model.hideBalances)
            }
            sources(result.income).padding(.top, 34).id(model.hideBalances)
        }
        .onAppear {
            load(saved)
            // Development only: COFFEECAN_TAX_OPEN=1 opens the first holding's way of being taxed.
            if ProcessInfo.processInfo.environment["COFFEECAN_TAX_OPEN"] == "1" {
                opened = taxEstimate(view: view, inputs: saved, reinvest: reinvest).income.groups.first?.rows.first?.holdingId
            }
        }
        .onChange(of: saved) { load(saved) }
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
                    Text("on a year at today's income").font(.ui(size: 13)).foregroundStyle(Ink.faint)
                }
            }
            Stats {
                stat("Of all income", rate(result.effectivePct))
                stat("On the next dollar", rate(result.marginalPct))
                stat("Income after tax", Format.money(result.netIncome))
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

    private var notes: some View {
        var lines = [
            "An estimate, not a tax return. It covers the income tax brackets, the lower rates on long-term gains and qualified dividends, the net investment income tax and the foreign earned income exclusion. State tax, payroll tax, the alternative minimum tax and credits are left out.",
            "Portfolio income is the next 12 months from the Income view, for taxable accounts only. Earned income and realised gains are what you type below.",
        ]
        if view.viewCurrency != "USD" {
            lines.append("Amounts are in \(view.viewCurrency) and are read as if they were dollars. Switch the view currency to USD for a figure that means something.")
        }
        return VStack(alignment: .leading, spacing: 4) {
            ForEach(lines, id: \.self) { line in
                Text(line).font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    // MARK: Your figures

    private func figures(_ inputs: TaxInputs) -> some View {
        let joint = status == "joint"
        return VStack(alignment: .leading, spacing: 16) {
            Eyebrow("Your figures")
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
                Text("Realised in the year: short-term is what you held a year or less, long-term over a year. Type a loss as a negative number.")
                    .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                if inputs != saved, model.viewOnly {
                    // A viewer may try figures: they are counted above and kept nowhere.
                    Text("The figures above use what you typed. They are not kept: this profile is shared with you to view.")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                } else if inputs != saved {
                    let explained = Text("The figures above already use what you typed. Saving keeps it in your spreadsheet's Settings tab.")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    HStack(spacing: 6) {
                        Button(saving ? "Saving" : "Save") { save(inputs) }
                            .buttonStyle(PrimaryButtonStyle())
                            .disabled(saving)
                        Button("Revert") { load(saved); problem = nil }
                            .buttonStyle(QuietButtonStyle())
                            .disabled(saving)
                        if !Device.phone { explained }
                    }
                    if Device.phone { explained }
                }
                if let problem {
                    Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private func save(_ inputs: TaxInputs) {
        saving = true
        problem = nil
        Task {
            do {
                try await model.setTaxInputs(inputs)
            } catch {
                problem = plainWords(error)
            }
            saving = false
        }
    }

    // MARK: Calculation

    private func calculation(_ result: TaxEstimate) -> some View {
        let income = result.income
        return VStack(alignment: .leading, spacing: 0) {
            Eyebrow("How it adds up").padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            Hairline()
            line("Interest", income.interest)
            line("Rental income", income.rent)
            line("Ordinary dividends", income.ordinaryDividends)
            line("Qualified dividends", income.qualifiedDividends, note: "lower rates")
            line("Earned income", result.earned)
            line(result.shortTermGains < 0 ? "Short-term loss" : "Short-term gain", result.shortTermGains)
            line(result.longTermGains < 0 ? "Long-term loss" : "Long-term gain", result.longTermGains,
                 note: result.netLongTerm > 0 ? "lower rates" : "")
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
        }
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
                Text(Format.money(amount)).font(.ui(size: 14, weight: strong ? .medium : .regular)).monospacedDigit()
                    .foregroundStyle(amount < 0 ? Ink.muted : Ink.text)
            }
            .padding(.horizontal, Device.rowEdge)
            .padding(.vertical, strong ? 11 : 8)
        }
    }

    // MARK: From the portfolio

    private func sources(_ income: PortfolioIncome) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Eyebrow("From your portfolio").padding(.horizontal, Device.rowEdge).padding(.bottom, 8)
            Hairline()
            if income.rows.isEmpty {
                Text("No taxable income from holdings yet. Enter yields, dividends and rent on the Income view.")
                    .font(.body13).foregroundStyle(Ink.muted).padding(.horizontal, Device.rowEdge).padding(.vertical, 12)
                Hairline()
            }
            ForEach(income.groups, id: \.line) { group in
                groupHead(group)
                Hairline()
                ForEach(group.rows, id: \.holdingId) { row in
                    SourceLine(row: row, open: opened == row.holdingId, changing: changing == row.holdingId,
                               canChange: !model.viewOnly,
                               toggle: { opened = opened == row.holdingId ? nil : row.holdingId; changeFault = nil },
                               choose: { kind in tax(row, as: kind) },
                               edit: { edit(row.holdingId) })
                    if opened == row.holdingId, let changeFault {
                        Text(changeFault).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                            .padding(.horizontal, Device.rowEdge).padding(.bottom, 10)
                    }
                    Hairline()
                }
            }
            if income.sheltered >= 0.5 {
                Text("Left out: \(Format.money(income.sheltered)) paid inside tax-deferred and tax-free accounts.")
                    .font(.body13).foregroundStyle(Ink.muted).padding(.horizontal, Device.rowEdge).padding(.top, 10)
            }
        }
    }

    /// A line of the sum, heading the holdings counted on it.
    private func groupHead(_ group: TaxedGroup) -> some View {
        HStack(spacing: 8) {
            Text(TaxLineName.title(group.line)).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
            Text(TaxLineName.rates(group.rates)).font(.ui(size: 12)).foregroundStyle(Ink.muted)
            Spacer(minLength: 12)
            Text(Format.money(group.total)).font(.ui(size: 14, weight: .medium)).monospacedDigit()
                .foregroundStyle(group.rates == "none" ? Ink.muted : Ink.text)
        }
        .padding(.horizontal, Device.rowEdge)
        .padding(.top, 18).padding(.bottom, 9)
    }

    /// Says how a holding's income is taxed: kept on the holding, in the
    /// spreadsheet's column Taxed as. Empty hands it back to the app.
    private func tax(_ row: TaxedIncome, as kind: String) {
        guard changing == nil, kind != row.taxKind else { return }
        changing = row.holdingId
        changeFault = nil
        Task {
            do {
                var changes = HoldingChanges()
                changes.taxKind = kind
                try await model.saveHolding(id: row.holdingId, changes: changes, lotEdits: [], newLots: [], deleted: [])
                opened = nil
            } catch {
                changeFault = "\(row.name) was not changed: \(plainWords(error))"
            }
            changing = nil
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
        case "exempt": "Tax-exempt"
        default: "Interest"
        }
    }

    static func rates(_ rates: String) -> String {
        switch rates {
        case "lower": "lower rates"
        case "none": "not taxed, left out"
        default: "ordinary rates"
        }
    }
}

/// One holding's taxable income. A click opens how its income is taxed, to
/// be put right where the app read it wrongly.
private struct SourceLine: View {
    let row: TaxedIncome
    let open: Bool
    let changing: Bool
    let canChange: Bool
    let toggle: () -> Void
    let choose: (String) -> Void
    let edit: () -> Void
    @State private var hovering = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button(action: canChange ? toggle : edit) {
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(row.name).font(.ui(size: 14)).foregroundStyle(Ink.text).lineLimit(1)
                        if !row.taxKind.isEmpty {
                            Text("Taxed as you said").font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
                        }
                    }
                    Spacer(minLength: 12)
                    if canChange, hovering || open || Device.touch {
                        Text(open ? "Close" : "Not right?").font(.ui(size: 12, weight: .medium)).foregroundStyle(Ink.muted)
                    }
                    Text(Format.money(row.amount)).font(.figure)
                        .foregroundStyle(row.line == "exempt" ? Ink.faint : Ink.text)
                }
                .padding(.horizontal, Device.rowEdge)
                .padding(.vertical, 9)
                .background(RoundedRectangle(cornerRadius: 10).fill(hovering && !open ? Ink.surface : .clear))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { hovering = $0 }
            if open {
                VStack(alignment: .leading, spacing: 10) {
                    Text(changing ? "Saving" : "Its income is taxed as").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    Flow(spacing: 6) {
                        Chip(title: "Usual for its type", selected: row.taxKind.isEmpty) { choose("") }
                        Chip(title: "Qualified dividends", selected: row.taxKind == "qualified") { choose("qualified") }
                        Chip(title: "Ordinary income", selected: row.taxKind == "ordinary") { choose("ordinary") }
                        Chip(title: "Tax-exempt", selected: row.taxKind == "exempt") { choose("exempt") }
                    }
                    .disabled(changing)
                    Button("Open the holding", action: edit).buttonStyle(QuietButtonStyle())
                }
                .padding(.horizontal, Device.rowEdge)
                .padding(.top, 2).padding(.bottom, 12)
            }
        }
    }
}

// Bringing an account in line with a file from a bank or a broker (the Mac only).
//
// No bank is known by name. The file is shown as a table, each column is said to be something (the app
// suggests from the headings, and what was said is kept in the spreadsheet for the next file of the same
// shape), and then every change the file would make is listed for the user to agree to. Nothing is written
// before that. The reading and comparing are the core's (import.rs); this file is the screens.
//
// The file is read on this Mac and goes nowhere: only the holdings taken from it are written to the
// user's own spreadsheet.

#if os(macOS)
import AppKit
import CoffeeCanCore
import SwiftUI
import UniformTypeIdentifiers

struct ImportView: View {
    @EnvironmentObject private var model: AppModel
    /// The whole portfolio, whoever is picked in the sidebar: accounts and setups are everybody's.
    let view: PortfolioView
    let close: () -> Void

    private enum Stage { case file, columns, review, working, done }

    @State private var stage = Stage.file
    @State private var account = ""
    @State private var newAccount = ""
    @State private var fileName = ""
    @State private var table: ImportTable?
    @State private var mapping: ImportMapping?
    /// True when the columns came from a setup kept earlier, not from a guess.
    @State private var remembered = false
    /// The day the file is of, `YYYY-MM-DD`: from the file when it says, else the day the file was saved.
    @State private var statement = ""
    @State private var column: Int?
    /// For a bank's balance: the holding it is the balance of, or the name of a new one.
    @State private var balanceOf = ""
    @State private var newBalanceName = ""
    @State private var proposals: [ImportProposal] = []
    @State private var extract: ImportExtract?
    @State private var ticked: Set<Int> = []
    @State private var ownValue: Set<Int> = []
    /// Whether Google has a price for each new symbol, by proposal, once it has been asked.
    @State private var priced: [Int: Bool] = [:]
    /// How many symbols are still to be asked about. Nothing is taken until all are.
    @State private var asking = 0
    /// Goes up with every new list of changes, so that answers to an old one are dropped.
    @State private var round = 0
    @State private var progress = ""
    @State private var problem: String?
    @State private var taken = 0
    @State private var dropping = false

    private var accountName: String {
        account.isEmpty ? newAccount.trimmingCharacters(in: .whitespaces) : account
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            HStack(alignment: .firstTextBaseline) {
                Eyebrow("Import from a file")
                Spacer()
                Button(stage == .done ? "Done" : "Cancel", action: close).buttonStyle(QuietButtonStyle())
                    .disabled(stage == .working)
            }
            switch stage {
            case .file: fileStep
            case .columns: columnsStep
            case .review: reviewStep
            case .working: Text(progress).font(.body14).foregroundStyle(Ink.muted)
            case .done: doneStep
            }
            if let problem {
                Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onAppear(perform: startForDevelopment)
    }

    // MARK: 1. The account and the file

    private var fileStep: some View {
        VStack(alignment: .leading, spacing: 22) {
            Text("A file of what an account holds, as your broker lets you download it (often called positions), or a bank's list of transactions with a balance. It is read on this Mac; only what you agree to is written to your spreadsheet.")
                .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true).frame(maxWidth: 620, alignment: .leading)
            VStack(alignment: .leading, spacing: 10) {
                label("Which account is the file of?")
                Flow(spacing: 5) {
                    ForEach(view.accounts, id: \.id) { known in
                        let kept = view.importSetups.contains { $0.account.caseInsensitiveCompare(known.name) == .orderedSame }
                        Chip(title: known.name + (kept ? "  ·  set up" : ""), selected: account == known.name) {
                            account = known.name
                            newAccount = ""
                        }
                    }
                }
                Field(label: "", text: $newAccount, prompt: view.accounts.isEmpty ? "Its name, such as Schwab brokerage" : "Or a new account's name")
                    .frame(maxWidth: 320)
                    .onChange(of: newAccount) { _, typed in if !typed.isEmpty { account = "" } }
            }
            VStack(alignment: .leading, spacing: 10) {
                label("The file")
                Button(action: choose) {
                    VStack(spacing: 6) {
                        Text(fileName.isEmpty ? "Choose a file, or drop one here" : fileName)
                            .font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                        Text("CSV, as downloaded. Nothing has to be tidied first.").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    }
                    .frame(maxWidth: 620, minHeight: 110)
                    .background(RoundedRectangle(cornerRadius: 10).fill(dropping ? Ink.surface : .clear))
                    .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Ink.line, style: StrokeStyle(lineWidth: 1, dash: [5, 4])))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .onDrop(of: [.fileURL], isTargeted: $dropping) { providers in
                    _ = providers.first?.loadObject(ofClass: URL.self) { url, _ in
                        if let url { Task { @MainActor in load(url) } }
                    }
                    return true
                }
            }
            Button("Next: the columns") { stage = .columns }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(table == nil || accountName.isEmpty)
        }
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.commaSeparatedText, .tabSeparatedText, .plainText]
        panel.allowsMultipleSelection = false
        if panel.runModal() == .OK, let url = panel.url { load(url) }
    }

    private func load(_ url: URL) {
        problem = nil
        guard let data = try? Data(contentsOf: url) else {
            problem = "The file could not be opened."
            return
        }
        guard data.count < 20_000_000 else {
            problem = "The file is larger than a list of holdings would be. Choose the export of one account."
            return
        }
        let read = importRead(bytes: data)
        guard read.rows.contains(where: { $0.count > 1 }) else {
            problem = "The file has no columns to read. It should be a CSV, as the bank or broker gives it."
            return
        }
        fileName = url.lastPathComponent
        table = read
        column = nil
        let saved = (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
        statement = read.statementDate ?? saved.map(Dates.iso) ?? Dates.iso(Date())
        settle()
    }

    /// The columns for this file and account: as kept before, or else as the headings suggest.
    private func settle() {
        guard let table else { return }
        if let kept = importSetupFor(kept: view.importSetups, account: accountName, table: table) {
            mapping = kept
            remembered = true
        } else {
            mapping = importSuggest(table: table)
            remembered = false
        }
    }

    // MARK: 2. Which column is what

    private var columnsStep: some View {
        VStack(alignment: .leading, spacing: 22) {
            if let table, let mapping {
                Text(remembered
                     ? "Read the way you set it up last time. Check it, and change what is not right."
                     : "Each column the app could tell is marked. Click a column to say what it is; leave the others as Not used.")
                    .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                VStack(alignment: .leading, spacing: 10) {
                    label("The file is")
                    HStack(spacing: 5) {
                        Chip(title: "What an account holds", selected: mapping.kind == .holdings) { setKind(.holdings) }
                        Chip(title: "A bank's list with a balance", selected: mapping.kind == .balance) { setKind(.balance) }
                    }
                }
                VStack(alignment: .leading, spacing: 10) {
                    label("Headings")
                    HStack(spacing: 5) {
                        Chip(title: "None", selected: mapping.header == nil) { setHeader(nil) }
                        ForEach(0..<min(table.rows.count, 8), id: \.self) { row in
                            if table.rows[row].count > 1 {
                                Chip(title: "Row \(row + 1)", selected: mapping.header == UInt32(row)) { setHeader(UInt32(row)) }
                            }
                        }
                    }
                }
                grid(table, mapping)
                if let column {
                    VStack(alignment: .leading, spacing: 10) {
                        label("Column \(column + 1)" + (heading(column).isEmpty ? "" : ", \(heading(column))") + ", is")
                        Flow(spacing: 5) {
                            Chip(title: "Not used", selected: use(of: column) == nil) { assign(nil, to: column) }
                            ForEach(importFields(kind: mapping.kind), id: \.self) { field in
                                Chip(title: Self.name(field), selected: use(of: column) == field) { assign(field, to: column) }
                            }
                        }
                    }
                }
                if mapping.kind == .holdings, !mapping.columns.contains(where: { $0.field == .symbol || $0.field == .name }) {
                    // A file of one holding's lots has no column for what it is: the user says.
                    VStack(alignment: .leading, spacing: 10) {
                        label("No column says what each row is. The whole file is the lots of")
                        Flow(spacing: 5) {
                            ForEach(view.holdings.filter { holding in holding.lots.contains { $0.account.caseInsensitiveCompare(accountName) == .orderedSame } }, id: \.id) { holding in
                                Chip(title: holding.key, selected: (mapping.subject ?? "").caseInsensitiveCompare(holding.key) == .orderedSame) {
                                    self.mapping?.subject = holding.key
                                }
                            }
                        }
                        Field(label: "", text: Binding(get: { self.mapping?.subject ?? "" }, set: { self.mapping?.subject = $0.isEmpty ? nil : $0 }),
                              prompt: "Or its symbol", uppercase: true)
                            .frame(maxWidth: 220)
                    }
                }
                if dated(mapping) {
                    VStack(alignment: .leading, spacing: 10) {
                        label("A date like 03/04/2026 is")
                        HStack(spacing: 5) {
                            Chip(title: "Told from the file", selected: mapping.dayFirst == nil) { self.mapping?.dayFirst = nil }
                            Chip(title: "March 4", selected: mapping.dayFirst == false) { self.mapping?.dayFirst = false }
                            Chip(title: "3 April", selected: mapping.dayFirst == true) { self.mapping?.dayFirst = true }
                        }
                    }
                }
                VStack(alignment: .leading, spacing: 10) {
                    label("Figures are written")
                    HStack(spacing: 5) {
                        Chip(title: "Either way", selected: mapping.decimalComma == nil) { self.mapping?.decimalComma = nil }
                        Chip(title: "1,234.56", selected: mapping.decimalComma == false) { self.mapping?.decimalComma = false }
                        Chip(title: "1.234,56", selected: mapping.decimalComma == true) { self.mapping?.decimalComma = true }
                    }
                }
                Field(label: "The file is of (year-month-day)", text: $statement, prompt: "2026-12-04", monospaced: true)
                    .frame(maxWidth: 220)
                let found = importExtract(table: table, mapping: mapping)
                ForEach(found.problems, id: \.self) { text in
                    Text(text).font(.body13).foregroundStyle(Ink.alert)
                }
                if found.problems.isEmpty {
                    Text(Self.summary(found, mapping.kind)).font(.body13).foregroundStyle(Ink.muted)
                }
                HStack(spacing: 8) {
                    Button("Back") { stage = .file }.buttonStyle(QuietButtonStyle())
                    Button("Next: what would change") { review(found) }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(!found.problems.isEmpty || Dates.parse(statement) == nil)
                }
            }
        }
    }

    /// What the file came to, in a line under the table.
    static func summary(_ found: ImportExtract, _ kind: ImportKind) -> String {
        if kind == .balance {
            let day = found.balanceDate.map { ", on " + Dates.show($0) } ?? ""
            return "The latest balance is " + Format.money(found.balance) + day + "."
        }
        let rows = found.positions.count
        let read = "\(rows) row" + (rows == 1 ? "" : "s") + " read"
        return found.skipped.isEmpty ? read + "." : read + ", \(found.skipped.count) left out."
    }

    private func grid(_ table: ImportTable, _ mapping: ImportMapping) -> some View {
        let width: CGFloat = 132
        let first = Int(mapping.header ?? 0)
        let rows = Array(table.rows.enumerated()).filter { $0.offset >= first && !$0.element.isEmpty }.prefix(9)
        return ScrollView(.horizontal) {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 0) {
                    ForEach(0..<Int(table.columns), id: \.self) { index in
                        let field = use(of: index)
                        Button { column = index } label: {
                            Text(field.map(Self.name) ?? "Not used")
                                .font(.ui(size: 12, weight: .medium))
                                .foregroundStyle(field == nil ? Ink.faint : Ink.text)
                                .lineLimit(1)
                                .padding(.horizontal, 8).padding(.vertical, 6)
                                .frame(width: width - 8, alignment: .leading)
                                .background(RoundedRectangle(cornerRadius: 6).fill(column == index ? Ink.surface : .clear))
                                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(column == index ? Ink.text : Ink.line, lineWidth: 1))
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .frame(width: width, alignment: .leading)
                    }
                }
                .padding(.bottom, 8)
                ForEach(Array(rows), id: \.offset) { index, row in
                    HStack(spacing: 0) {
                        ForEach(0..<Int(table.columns), id: \.self) { at in
                            Text(at < row.count ? row[at] : "")
                                .font(.ui(size: 12, weight: UInt32(index) == mapping.header ? .semibold : .regular)).monospacedDigit()
                                .foregroundStyle(use(of: at) == nil ? Ink.faint : Ink.text)
                                .lineLimit(1)
                                .frame(width: width - 12, alignment: .leading)
                                .padding(.trailing, 12).padding(.vertical, 6)
                        }
                    }
                    Hairline()
                }
            }
        }
        .scrollIndicators(.visible)
    }

    private func heading(_ column: Int) -> String {
        guard let table, let header = mapping?.header, Int(header) < table.rows.count else { return "" }
        let row = table.rows[Int(header)]
        return column < row.count ? row[column] : ""
    }

    private func use(of column: Int) -> ImportField? {
        mapping?.columns.first { Int($0.column) == column }?.field
    }

    private func assign(_ field: ImportField?, to column: Int) {
        // A field is one column's, and a column is one field's.
        mapping?.columns.removeAll { Int($0.column) == column || $0.field == field }
        if let field { mapping?.columns.append(ColumnUse(column: UInt32(column), field: field)) }
    }

    private func setKind(_ kind: ImportKind) {
        guard let table, mapping?.kind != kind else { return }
        // The other kind's fields mean nothing here: start from what the headings say for this one.
        var fresh = importSuggest(table: table)
        if fresh.kind != kind {
            fresh.kind = kind
            fresh.columns = []
        }
        fresh.header = mapping?.header
        mapping = fresh
        remembered = false
    }

    private func setHeader(_ row: UInt32?) {
        guard let table else { return }
        mapping?.header = row
        mapping?.headings = importHeadings(table: table, header: row)
    }

    private func dated(_ mapping: ImportMapping) -> Bool {
        mapping.columns.contains { $0.field == .date || $0.field == .purchaseDate }
    }

    static func name(_ field: ImportField) -> String {
        switch field {
        case .symbol: "Symbol"
        case .name: "Name"
        case .quantity: "Quantity"
        case .cost: "Cost, in all"
        case .unitCost: "Cost of one"
        case .purchaseDate: "Date bought"
        case .price: "Price of one"
        case .value: "Value, in all"
        case .currency: "Currency"
        case .assetType: "Kind of asset"
        case .note: "Note"
        case .date: "Date"
        case .balance: "Balance"
        }
    }

    // MARK: 3. What would change

    private func review(_ found: ImportExtract) {
        problem = nil
        var found = found
        if mapping?.kind == .balance {
            // The balance is one amount held in the account: an existing holding's, or a new one's.
            let name = balanceOf.isEmpty ? newBalanceName.trimmingCharacters(in: .whitespaces) : balanceOf
            found.positions = [FileRow(line: 0, symbol: "", label: name, name: name, quantity: nil, cost: nil, bought: nil,
                                       price: nil, value: found.balance, currency: mapping?.currency, assetType: "Cash", note: "")]
        }
        extract = found
        proposals = importReconcile(view: view, account: accountName, extract: found, statement: statement)
        // Ticked to start with: what adds. What takes away, or what the app has later news of, waits to be asked.
        ticked = Set(proposals.indices.filter { !proposals[$0].confirm && proposals[$0].change != .same })
        ownValue = []
        stage = .review
        askAboutSymbols()
    }

    /// Asks Google about each new symbol, one after another (Isaac, 2026-12-04: which of the two a new holding
    /// starts on should be what Google can do). One it has no price for starts on the file's price.
    private func askAboutSymbols() {
        round += 1
        let this = round
        priced = [:]
        guard let extract else { return }
        let wanted: [(Int, String)] = proposals.indices.compactMap { index in
            guard proposals[index].change == .add, let at = proposals[index].position,
                  extract.positions.indices.contains(Int(at)) else { return nil }
            let row = extract.positions[Int(at)]
            return importHasTicker(row: row) ? (index, row.symbol) : nil
        }
        asking = wanted.count
        guard !wanted.isEmpty else { return }
        Task {
            for (index, symbol) in wanted {
                // No answer (no connection, say) leaves it to be followed, as before: the user can still change it.
                let found = try? await model.checkSymbol(symbol)
                guard this == round else { return }
                if let found {
                    priced[index] = found.price != nil
                    if found.price == nil { ownValue.insert(index) }
                }
                asking -= 1
            }
        }
    }

    private var reviewStep: some View {
        let changes = proposals.indices.filter { proposals[$0].change != .same }
        let same = proposals.count - changes.count
        return VStack(alignment: .leading, spacing: 22) {
            if mapping?.kind == .balance {
                balanceTarget
            }
            Text(changes.isEmpty
                 ? "The file and the app agree: there is nothing to change in \(accountName)."
                 : "This is what taking the file would change in \(accountName). Untick what you do not want. What takes something away is never ticked for you.")
                .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            VStack(alignment: .leading, spacing: 0) {
                Hairline()
                ForEach(changes, id: \.self) { index in
                    row(index)
                    Hairline()
                }
            }
            if same > 0 {
                Text("\(same) the same in both.").font(.body13).foregroundStyle(Ink.muted)
            }
            if let skipped = extract?.skipped, !skipped.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Left out of the file").font(.ui(size: 12, weight: .medium)).foregroundStyle(Ink.muted)
                    ForEach(skipped, id: \.line) { row in
                        Text("Row \(row.line), \(row.reason): \(row.text)").font(.ui(size: 12)).foregroundStyle(Ink.faint).lineLimit(1)
                    }
                }
            }
            HStack(spacing: 8) {
                Button("Back") { stage = .columns }.buttonStyle(QuietButtonStyle())
                Button(asking > 0 ? "Checking symbols" : ticked.isEmpty ? "Nothing to take" : "Take \(ticked.count) change\(ticked.count == 1 ? "" : "s")") { take() }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(ticked.isEmpty || asking > 0)
                if changes.isEmpty {
                    Button("Keep this setup and finish") { finish() }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                }
            }
        }
    }

    /// For a bank's balance: which holding it is the balance of.
    private var balanceTarget: some View {
        let own = view.holdings.filter { holding in
            holding.priceSource == "manual" && holding.lots.contains { $0.account.caseInsensitiveCompare(accountName) == .orderedSame }
        }
        return VStack(alignment: .leading, spacing: 10) {
            label("The balance is of")
            Flow(spacing: 5) {
                ForEach(own, id: \.id) { holding in
                    Chip(title: holding.name.isEmpty ? holding.key : holding.name, selected: balanceOf == holding.key) {
                        balanceOf = holding.key
                        newBalanceName = ""
                        if let table, let mapping { review(importExtract(table: table, mapping: mapping)) }
                    }
                }
            }
            HStack(spacing: 8) {
                Field(label: "", text: $newBalanceName, prompt: own.isEmpty ? "A name for it, such as Chase checking" : "Or a new one's name")
                    .frame(maxWidth: 300)
                Button("Use this name") {
                    balanceOf = ""
                    if let table, let mapping { review(importExtract(table: table, mapping: mapping)) }
                }
                .buttonStyle(QuietButtonStyle())
                .disabled(newBalanceName.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
    }

    private func row(_ index: Int) -> some View {
        let proposal = proposals[index]
        let on = ticked.contains(index)
        // A new holding with a symbol can be followed by it, or held at the price the file gives.
        let rowOfFile = proposal.position.flatMap { at in extract?.positions.indices.contains(Int(at)) == true ? extract?.positions[Int(at)] : nil }
        let followable = proposal.change == .add && (rowOfFile.map { importHasTicker(row: $0) } ?? false)
        return HStack(alignment: .top, spacing: 12) {
            Button {
                if on { ticked.remove(index) } else { ticked.insert(index) }
            } label: {
                RoundedRectangle(cornerRadius: 4)
                    .fill(on ? Ink.text : .clear)
                    .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(on ? Ink.text : Ink.muted, lineWidth: 1.2))
                    .overlay(Image(systemName: "checkmark").font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.background).opacity(on ? 1 : 0))
                    .frame(width: 16, height: 16)
                    .padding(.top, 2)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            VStack(alignment: .leading, spacing: 5) {
                Text(proposal.title).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                Text(Self.words(proposal)).font(.body13).monospacedDigit().foregroundStyle(Ink.muted)
                if !proposal.caution.isEmpty {
                    Text(proposal.caution).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                }
                if followable, priced[index] == nil, asking > 0 {
                    Text("Asking Google whether it has a price for this").font(.ui(size: 12)).foregroundStyle(Ink.faint)
                } else if followable, priced[index] == false {
                    Text("Google has no price for this symbol, so it starts at the file's price, which you keep up by hand.")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                }
                if followable, on {
                    HStack(spacing: 5) {
                        Chip(title: "Follow its price by the symbol", selected: !ownValue.contains(index)) { ownValue.remove(index) }
                        Chip(title: "Hold it at the file's price", selected: ownValue.contains(index)) { ownValue.insert(index) }
                    }
                    .padding(.top, 2)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 12)
    }

    static func words(_ proposal: ImportProposal) -> String {
        let figure: (Double?) -> String = { $0.map { $0.formatted(.number.precision(.fractionLength(0...6))) } ?? "–" }
        switch proposal.change {
        case .add: return "New in the app" + (proposal.to.map { ": \(figure($0))" } ?? "")
        case .addHere: return "In the app, and not yet in this account: \(figure(proposal.to))"
        case .more: return "\(figure(proposal.from)) in the app, \(figure(proposal.to)) in the file: a lot for the difference"
        case .less: return "\(figure(proposal.from)) in the app, \(figure(proposal.to)) in the file"
        case .gone: return "\(figure(proposal.from)) in the app, none in the file"
        case .setValue: return "\(figure(proposal.from)) in the app, \(figure(proposal.to)) in the file"
        case .lots: return "\(figure(proposal.to)) in the file, lot by lot"
        case .same: return "The same in both"
        }
    }

    // MARK: 4. Taking the changes

    private func take() {
        guard let extract else { return }
        let chosen = ticked.sorted()
        let name = accountName
        stage = .working
        problem = nil
        Task {
            do {
                // A new account has to be there before a lot can be put in it.
                if !view.accounts.contains(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) {
                    progress = "Adding the account \(name)"
                    try await model.addAccount(name: name, owner: "", taxTreatment: "")
                }
                for (done, index) in chosen.enumerated() {
                    let proposal = proposals[index]
                    progress = "\(done + 1) of \(chosen.count): \(proposal.title)"
                    // Against the portfolio as it is now: each change is written before the next is worked out.
                    guard let now = model.view else { break }
                    let steps = importSteps(view: now, account: name, extract: extract, proposal: proposal,
                                            ownValue: ownValue.contains(index), statement: statement)
                    try await carryOut(steps)
                    taken += 1
                }
                try await keepSetup()
                stage = .done
            } catch {
                problem = "It stopped after \(taken) change\(taken == 1 ? "" : "s"): \(error.localizedDescription)"
                stage = .done
            }
        }
    }

    /// One proposal's steps: a new holding by itself, anything else as one save of the holding it is about.
    private func carryOut(_ steps: [ImportStep]) async throws {
        var holding: String?
        var changes = HoldingChanges()
        var edits: [LotEdit] = []
        var added: [NewLot] = []
        var deleted: [String] = []
        var valued: String?
        for step in steps {
            switch step {
            case .addHolding(let new, let lots):
                try await model.addHolding(new, lots: lots)
            case .addLot(let id, let lot):
                holding = id
                added.append(lot)
            case .shortenLot(let lotId, let quantity, let cost):
                var change = LotChanges()
                change.quantity = quantity
                change.costBasis = cost
                edits.append(LotEdit(lotId: lotId, changes: change))
            case .deleteLot(let lotId):
                deleted.append(lotId)
            case .setPrice(let id, let price):
                holding = id
                valued = id
                changes.price = .manual(price)
            }
        }
        // A lot's holding, where no step named it.
        if holding == nil, let lot = edits.first?.lotId ?? deleted.first {
            holding = model.view?.holdings.first { $0.lots.contains { $0.id == lot } }?.id
        }
        if let holding, !(edits.isEmpty && added.isEmpty && deleted.isEmpty && valued == nil) {
            try await model.saveHolding(id: holding, changes: changes, lotEdits: edits, newLots: added, deleted: deleted)
        }
        // A value typed from a statement is a value looked at today.
        if let valued { try await model.markReviewed([valued]) }
    }

    private func keepSetup() async throws {
        guard var mapping, let table else { return }
        mapping.headings = importHeadings(table: table, header: mapping.header)
        progress = "Keeping this setup for next time"
        try await model.saveImportSetup(ImportSetup(account: accountName, mapping: mapping))
    }

    private func finish() {
        stage = .working
        Task {
            do { try await keepSetup() } catch { problem = error.localizedDescription }
            stage = .done
        }
    }

    private var doneStep: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(taken == 0 ? "Nothing was changed." : "\(taken) change\(taken == 1 ? "" : "s") made in \(accountName).")
                .font(.ui(size: 17, weight: .medium)).foregroundStyle(Ink.text)
            Text("The next file with the same columns for this account will be read the same way.")
                .font(.body13).foregroundStyle(Ink.muted)
            Button("Done", action: close).buttonStyle(PrimaryButtonStyle())
        }
    }

    private func label(_ text: String) -> some View {
        Text(text).font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text)
    }

    /// A development run can open on a file and a stage, for a look at the screens:
    /// COFFEECAN_IMPORT_FILE=path, COFFEECAN_IMPORT_ACCOUNT=name, COFFEECAN_IMPORT_STAGE=columns|review|take.
    private func startForDevelopment() {
        let environment = ProcessInfo.processInfo.environment
        guard table == nil, let path = environment["COFFEECAN_IMPORT_FILE"] else { return }
        newAccount = environment["COFFEECAN_IMPORT_ACCOUNT"] ?? ""
        if view.accounts.contains(where: { $0.name == newAccount }) {
            account = newAccount
            newAccount = ""
        }
        load(URL(fileURLWithPath: path))
        guard let table, let mapping else { return }
        column = 0
        switch environment["COFFEECAN_IMPORT_STAGE"] {
        case "columns": stage = .columns
        case "review": review(importExtract(table: table, mapping: mapping))
        // Takes what is ticked without being asked (the dev sheet only: a development run is never the user's own).
        case "take":
            review(importExtract(table: table, mapping: mapping))
            take()
        default: break
        }
    }
}
#endif

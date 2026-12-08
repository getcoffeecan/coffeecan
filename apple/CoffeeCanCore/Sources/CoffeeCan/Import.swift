// Bringing an account in line with a file from a bank or a broker (the Mac first; iPhone and iPad since 2026-12-06).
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
#endif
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
    /// When each of the latest changes went to Google, for `turn`.
    @State private var paced: [Date] = []
    /// The Files picker, on a touch device.
    @State private var fileAsk: FileAsk?
    #if !os(macOS)
    /// The copies of a file that is not read right, on their way to the share sheet.
    @State private var sharing: SharedFiles?
    #endif
    @State private var account = ""
    @State private var newAccount = ""
    @State private var fileName = ""
    @State private var table: ImportTable?
    @State private var mapping: ImportMapping?
    /// The other files, when several were given at once: each one holding's lots, read with the first one's columns.
    @State private var more: [Extra] = []
    /// Lot details given beside a positions file that has no dates of purchase: read as they come, and put in place
    /// of the position's one row where they add up to it (Isaac, 2026-12-04: asked for at the end, few would stay).
    @State private var attached: [Attached] = []
    /// The positions file as read, before any lot details are put into it.
    @State private var base: ImportExtract?
    @State private var droppingLots = false
    /// Lots being typed for a holding that came in without its days, and those already put in, by symbol.
    private struct Draft { var date = ""; var quantity = ""; var cost = "" }
    private struct Entered { let bought: String; let quantity: Double; let cost: Double? }
    @State private var drafts: [String: [Draft]] = [:]
    @State private var entered: [String: [Entered]] = [:]
    @State private var draftNote: [String: String] = [:]

    private struct Attached {
        let name: String
        var url: URL?
        /// Its first lines, to know it by when its name and title do not say what it is of.
        var preview: [String] = []
        var rows: [FileRow]
        /// Why it is not used, or what it gave, in a line.
        var note = ""
        var used = false
        /// A date of the file's that reads two ways (03/07/2025), when none of its dates says which is the month.
        var doubt: String?
        /// The holdings whose lots here can be read two ways: the user is asked which.
        var asks: [String] = []
    }
    /// What the user said of a holding's lot details: a list with known lots in it, or only what was missing.
    @State private var lotsSaid: [String: LotsReading] = [:]

    /// Which way round such dates are, once the user has said: for every lot details file of this import.
    @State private var saidDayFirst: Bool?

    /// True on the second, optional, round: each holding's lot details, a file to each, after the account's own file.
    @State private var forLots = false

    private struct Extra {
        let name: String
        let table: ImportTable
        /// The holding the file is the lots of.
        var subject: String
    }
    /// True when the columns came from a setup kept earlier, not from a guess.
    @State private var remembered = false
    /// The day the file is of, `YYYY-MM-DD`: from the file when it says, else the day the file was saved.
    @State private var statement = ""
    @State private var column: Int?
    /// Whether the options that are rarely wrong (what the file is, where its headings are, how it writes dates and
    /// figures, its day) are shown. They show themselves when the file could not be read.
    @State private var moreOptions = false
    /// For a bank's balance: the holding it is the balance of, or the name of a new one.
    @State private var balanceOf = ""
    @State private var newBalanceName = ""
    /// For a new one: the kind of bank account it is.
    @State private var bankKind = "Checking"
    @State private var proposals: [ImportProposal] = []
    /// The payments of the files one by one, with what becomes of each, as the portfolio stands before the changes.
    @State private var incomeSeen: ImportIncomeFound?
    @State private var extract: ImportExtract?
    @State private var ticked: Set<Int> = []
    /// The kind each new holding comes in as, where the user has said: by its symbol, or its name without one.
    /// Not said, it is what the row reads as (Isaac, 2026-12-04: a best guess, always open to being changed).
    @State private var presets: [String: ImportPreset] = [:]
    /// The row whose kinds are shown to choose from.
    @State private var choosingKind: Int?
    /// COFFEECAN_IMPORT_KIND=n shows the kinds of the row n (from nothing) open, for a look at them.
    private static let kindShown = ProcessInfo.processInfo.environment["COFFEECAN_IMPORT_KIND"].flatMap { Int($0) }
    /// The symbol the user typed for a row whose own Google has no price for (a London share listed as VODL
    /// that Google knows as LON:VOD), by the row's key, and what came of looking it up.
    @State private var symbolText: [String: String] = [:]
    @State private var symbolNote: [String: String] = [:]
    /// The asset type the user typed for a new holding, in place of the one its kind gives: free text, as in the editor.
    @State private var assetTypes: [String: String] = [:]
    /// Whether Google has a price for each new symbol, by proposal, once it has been asked.
    @State private var priced: [Int: Bool] = [:]
    /// The same answers by symbol, kept while the import is open: the list is worked out again more than once.
    @State private var answered: [String: Bool] = [:]
    /// What the user typed for a bond's maturity and coupon, by its symbol.
    @State private var bondText: [String: BondText] = [:]

    private struct BondText {
        var maturity: String
        var coupon: String
    }
    /// How many symbols are still to be asked about. Nothing is taken until all are.
    @State private var asking = 0
    /// The changes still waiting for Google's word on their symbol: not listed until it comes (Isaac, 2026-12-05:
    /// the whole list at once was distracting, and the line that said it was being asked was hard to find).
    @State private var waiting: Set<Int> = []
    /// Goes up with every new list of changes, so that answers to an old one are dropped.
    @State private var round = 0
    @State private var progress = ""
    @State private var problem: String?
    /// Every file given in this import, as it was: what a copy with nothing of the user's in it is made from.
    @State private var givenFiles: [(name: String, bytes: Data)] = []
    /// Those copies, while the user looks through them before sending them (the page shows only this then).
    @State private var report: [Scrubbed]?
    @State private var reportNote = ""
    @State private var taken = 0
    /// How far the writing has come, from 0 to 1, for the bar under the coin.
    @State private var headway = 0.0
    /// A symbol being typed for a name of the file, by that name.
    @State private var aliasText: [String: String] = [:]
    /// How much of a holding the user says is held, where only transactions say (by its symbol or name), and what
    /// is being typed for it.
    @State private var heldNow: [String: Double] = [:]
    /// How much of each thing a file given as transactions says is held, and at what price, in a table of its own:
    /// a suggestion for "Held now", by symbol or name in capitals.
    @State private var hints: [String: (quantity: Double, price: Double?)] = [:]
    /// Files with rows of several accounts: the accounts found, the files as given before any was picked, and the
    /// one the user says is being imported.
    @State private var accountsFound: [String] = []
    @State private var allAccounts: ImportGathered?
    @State private var pickedAccount: String?
    @State private var heldText: [String: String] = [:]
    /// Whether the dividends and interest in the transactions are recorded too, and what was: payments, the
    /// holdings they went to, and those with nowhere to go.
    @State private var withIncome = true
    @State private var recorded = (payments: 0, holdings: 0, leftOut: 0)
    @State private var dropping = false
    @State private var droppingActivity = false
    /// The positions file, when one was given, and what it is called.
    @State private var positionsTable: ImportTable?
    @State private var positionsName = ""
    /// The main table is a bank's list that was given in the Transactions box: its name is shown there.
    @State private var bankInTransactions = false
    /// Every table of transactions found in the files given, the names of those files, and what the files say
    /// of each security (its name, its exchange).
    @State private var activity: [ImportActivity] = []
    @State private var activityNames: [String] = []
    @State private var instruments: [Instrument] = []
    /// The tables of transactions that are not the one on the columns screen.
    @State private var otherActivity: [ImportActivity] = []
    /// Which table the columns screen shows: nil for the first (the positions, or the only one), else one of the
    /// tables of transactions read beside it.
    @State private var shownActivity: Int?

    /// Where the user is, beside the page's name.
    private var stepName: String {
        switch stage {
        case .file: forLots ? "  ·  lot details" : "  ·  1 of 3, the file"
        case .columns: "  ·  2 of 3, the columns"
        case .review: "  ·  3 of 3, the changes"
        case .working, .done: ""
        }
    }

    private var accountName: String {
        account.isEmpty ? newAccount.trimmingCharacters(in: .whitespaces) : account
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            HStack(alignment: .firstTextBaseline) {
                Eyebrow("Import from a file" + (forLots ? stepName : ""))
                Spacer()
                Button(stage == .done ? "Done" : "Cancel", action: close).buttonStyle(QuietButtonStyle())
                    .disabled(stage == .working)
            }
            // Where the import stands (Isaac, 2026-12-08: the page was "a shapeless form with text").
            if report == nil, !forLots {
                StepTrail(names: ["The file", "The columns", "The changes"],
                          current: stage == .file ? 0 : stage == .columns ? 1 : stage == .review ? 2 : 3)
            }
            if let report {
                reportStep(report)
            } else {
                switch stage {
                case .file: fileStep.panel()
                case .columns: columnsStep.panel()
                case .review: reviewStep.panel()
                // The whole of what is left of the screen while it works (Isaac, 2026-12-08: "now it is a square taking
                // half the screen"), with the can in the middle of it.
                case .working:
                    workingStep
                        .containerRelativeFrame(.vertical) { height, _ in max(Device.phone ? 420 : 460, height - (Device.phone ? 170 : 260)) }
                        .panel()
                case .done: doneStep.panel()
                }
                if let problem {
                    Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                }
                // A way out for a file the import does not read (Isaac, 2026-12-05): a copy with nothing of the
                // user's in it, shown first, which they send themselves.
                if !givenFiles.isEmpty, stage == .file || stage == .columns || stage == .review {
                    Button("Not reading your file right?") { makeReport() }
                        .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Device.phone ? Device.rowEdge : 0)
        .asksForFiles($fileAsk)
        #if !os(macOS)
        .sheet(item: $sharing) { shared in ShareSheet(files: shared.files) }
        #endif
        .onAppear {
            startFromEditor()
            startForDevelopment()
        }
    }

    // MARK: 1. The account and the file

    private var fileStep: some View {
        VStack(alignment: .leading, spacing: 22) {
            Text(forLots
                 ? "Lot details for \(accountName): one file for each holding, as your broker exports them."
                 : "Download the account's positions from your broker as CSV, its transactions, or both. The positions say what you hold; the transactions give each holding the dates and costs of its purchases. A bank's transactions with a balance work too.")
                .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true).frame(maxWidth: 620, alignment: .leading)
            if !forLots {
            VStack(alignment: .leading, spacing: 10) {
                label("Which account are the files of?")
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
            }
            // Side by side where there is room; one under the other on a phone.
            (Device.phone ? AnyLayout(VStackLayout(alignment: .leading, spacing: 18)) : AnyLayout(HStackLayout(alignment: .top, spacing: 14))) {
                fileBox("Positions", given: positionsName.isEmpty || bankInTransactions ? [] : [positionsName],
                        hint: "What the account holds today. Alone, each holding comes in at its quantity and cost, with no dates.",
                        targeted: $dropping) { give($0, asTransactions: false) }
                fileBox("Transactions", given: activityNames + (bankInTransactions && !positionsName.isEmpty ? [positionsName] : []),
                        hint: "Every purchase and sale, as far back as the download goes. Alone, they give the account's holdings in the app their lots.",
                        targeted: $droppingActivity) { give($0, asTransactions: true) }
            }
            .frame(maxWidth: 760)
            if accountsFound.count > 1 {
                VStack(alignment: .leading, spacing: 8) {
                    label("These files have rows of \(accountsFound.count) accounts. Which one is this?")
                    Flow(spacing: 5) {
                        ForEach(accountsFound, id: \.self) { name in
                            Chip(title: name, selected: pickedAccount == name) { pick(account: name) }
                        }
                    }
                    Text("Only its rows are read. Import the others one at a time, each into its own account.")
                        .font(.ui(size: 12)).foregroundStyle(Ink.faint)
                }
            }
            Text("A statement that has both in one file can go in either box. Files are read on this \(Device.name), and only what you agree to is written to your spreadsheet.")
                .font(.ui(size: 12)).foregroundStyle(Ink.faint).fixedSize(horizontal: false, vertical: true).frame(maxWidth: 620, alignment: .leading)
            // What to download and what it has been read with: on the site, one click away.
            Button("Which file to download") {
                if let url = URL(string: "https://getcoffeecan.com/import") { openInBrowser(url) }
            }
            .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
            HStack(spacing: 8) {
                Button("Next: the columns") { stage = .columns }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(table == nil || accountName.isEmpty || (accountsFound.count > 1 && pickedAccount == nil))
                if table != nil {
                    Button("Start again") { again(lots: false) }.buttonStyle(QuietButtonStyle())
                }
            }
        }
    }

    /// One of the two places a file is given: chosen with a click, or dropped.
    private func fileBox(_ title: String, given: [String], hint: String, targeted: Binding<Bool>,
                         take: @escaping ([URL]) -> Void) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            label(title)
            Button {
                FileAsk.ask(through: $fileAsk, take: take)
            } label: {
                VStack(spacing: 6) {
                    if given.isEmpty {
                        Text(Device.touch ? "Choose a file" : "Choose a file, or drop one here").font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                    } else {
                        ForEach(given, id: \.self) { name in
                            Text(name).font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                        }
                    }
                    Text(hint).font(.ui(size: 12)).foregroundStyle(Ink.muted).multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 14)
                .frame(maxWidth: .infinity, minHeight: 120)
                .background(RoundedRectangle(cornerRadius: 10).fill(targeted.wrappedValue ? Ink.surface : .clear))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Ink.line, style: StrokeStyle(lineWidth: 1, dash: [5, 4])))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onDrop(of: [.fileURL], isTargeted: targeted) { providers in
                // Every file dropped, once each has said where it is.
                let group = DispatchGroup()
                let found = Dropped()
                for provider in providers {
                    group.enter()
                    _ = provider.loadObject(ofClass: URL.self) { url, _ in
                        if let url { found.add(url) }
                        group.leave()
                    }
                }
                group.notify(queue: .main) { take(found.urls) }
                return true
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// Files given in one of the two boxes. Each is looked through for both kinds of thing, whichever box it was
    /// given in (Isaac, 2026-12-05): its positions, where the import has none yet, and its transactions.
    private func give(_ urls: [URL], asTransactions: Bool) {
        problem = nil
        var files: [ImportGiven] = []
        var saved: [String: Date] = [:]
        for url in urls {
            let name = url.lastPathComponent
            guard let data = try? Data(contentsOf: url) else {
                problem = "\(name) could not be opened."
                return
            }
            guard data.count < 20_000_000 else {
                problem = "\(name) is larger than an account's file would be."
                return
            }
            files.append(ImportGiven(name: name, bytes: data, asTransactions: asTransactions))
            givenFiles.removeAll { $0.name == name }
            givenFiles.append((name, data))
            saved[name] = (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
        }
        // The sorting of the files into positions, transactions and hints is the core's (import.rs `gather`), where
        // every layout met so far is tested.
        // Where an account was picked out of a file of several, more files are added to the files as given.
        let before = allAccounts ?? gathered
        let now = importGather(before: before, files: files, kept: view.importSetups, account: accountName,
                               holdings: view.holdings.map(\.key))
        if positionsTable == nil, let held = now.positions {
            statement = held.statementDate ?? saved[now.positionsName].map(Dates.iso) ?? Dates.iso(Date())
        }
        // Rows of more than one account (Isaac, 2026-12-05): asked which, never read together.
        accountsFound = importAccountsIn(gathered: now)
        allAccounts = accountsFound.count > 1 ? now : nil
        if let picked = pickedAccount, accountsFound.contains(picked) {
            adopt(importOnlyAccount(gathered: now, account: picked))
        } else {
            pickedAccount = nil
            adopt(now)
        }
        problem = now.problem
        settleFiles()
    }

    /// The files given so far, as the core keeps them.
    private var gathered: ImportGathered {
        ImportGathered(positions: positionsTable, positionsName: positionsName, bankInTransactions: bankInTransactions,
                       activity: activity, activityNames: activityNames, instruments: instruments,
                       hints: hints.map { ImportHint(key: $0.key, quantity: $0.value.quantity, price: $0.value.price) },
                       problem: nil)
    }

    private func adopt(_ now: ImportGathered) {
        positionsTable = now.positions
        positionsName = now.positionsName
        bankInTransactions = now.bankInTransactions
        activity = now.activity
        activityNames = now.activityNames
        instruments = now.instruments
        hints = Dictionary(now.hints.map { ($0.key, (quantity: $0.quantity, price: $0.price)) }, uniquingKeysWith: { $1 })
    }

    /// Which of a file's accounts is being imported: only its rows are read from here on.
    private func pick(account name: String) {
        guard let all = allAccounts else { return }
        pickedAccount = name
        adopt(importOnlyAccount(gathered: all, account: name))
        settleFiles()
    }

    /// What the columns screen shows, from the files given: the positions where there are any, else the first
    /// table of transactions (the others are read as their headings say).
    private func settleFiles() {
        column = nil
        shownActivity = nil
        more = []
        if let positionsTable {
            fileName = positionsName
            table = positionsTable
            otherActivity = activity
            settle()
        } else if let first = activity.first {
            fileName = activityNames.first ?? ""
            table = first.table
            otherActivity = Array(activity.dropFirst())
            if statement.isEmpty { statement = first.table.statementDate ?? Dates.iso(Date()) }
            settle()
        }
    }

    /// One file, from a holding's editor or a development run: a positions file, a statement, or a holding's lots.
    private func load(_ urls: [URL]) {
        give(urls, asTransactions: false)
        guard let first = urls.first, table != nil else { return }
        // A lots file's holding, from its name where its title does not say.
        if mapping?.subject == nil, mapping?.kind == .holdings,
           mapping?.columns.contains(where: { $0.field == .symbol || $0.field == .name }) == false {
            mapping?.subject = symbol(in: first)
        }
    }

    /// A symbol a file's name begins with: one of the account's holdings, or a word all in capitals.
    private func symbol(in url: URL) -> String? {
        let stem = url.deletingPathExtension().lastPathComponent
        guard let word = stem.split(whereSeparator: { !($0.isLetter || $0.isNumber || $0 == ".") }).first.map(String.init) else { return nil }
        let held = view.holdings.contains { holding in
            holding.key.caseInsensitiveCompare(word) == .orderedSame
                || holding.key.uppercased().hasSuffix(":" + word.uppercased())
        }
        let capitals = word.count <= 6 && word == word.uppercased() && word.contains(where: \.isLetter)
        return held || capitals ? word.uppercased() : nil
    }

    /// What the files come to, with the columns of the table on screen as they are said: the positions with the
    /// lots the transactions give them, or, without positions, what the transactions alone leave held.
    private func reading(_ table: ImportTable, _ mapping: ImportMapping) -> ImportExtract {
        // Transactions alone are fitted to what the app holds in the account; with positions, to those. Either
        // way a holding whose lots the app already knows as well is left as it is (core `merge`).
        if mapping.kind == .activity {
            return importMerge(view: view, account: accountName, positions: nil,
                               activity: [ImportActivity(table: table, mapping: mapping)] + otherActivity, instruments: instruments)
        }
        let held = importExtract(table: table, mapping: mapping)
        // Positions alone go the same way, so that lots the app already has for a holding are not counted as
        // missing their days.
        guard mapping.kind == .holdings, !forLots, more.isEmpty, held.problems.isEmpty else { return held }
        return importMerge(view: view, account: accountName, positions: held, activity: otherActivity, instruments: instruments)
    }

    /// The columns for this file and account: as kept before, or else as the headings suggest.
    private func settle() {
        guard let table else { return }
        // A setup kept for these headings, unless it is of the other kind of file: positions are never read by a
        // setup for transactions (one kept by mistake asked a positions table for its date).
        if let kept = importSetupFor(kept: view.importSetups, account: accountName, table: table),
           (kept.kind == .activity) == (positionsTable == nil && !activity.isEmpty) {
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
                     : "Each column the app could tell is marked. \(Device.touch ? "Tap" : "Click") a column to say what it is; leave the others as Not used.")
                    .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                tablePicker
                grid(shown?.table ?? table, shown?.mapping ?? mapping)
                if let column {
                    VStack(alignment: .leading, spacing: 10) {
                        label("Column \(column + 1)" + (heading(column).isEmpty ? "" : ", \(heading(column))") + ", is")
                        Flow(spacing: 5) {
                            Chip(title: "Not used", selected: use(of: column) == nil) { assign(nil, to: column) }
                            ForEach(importFields(kind: (shown?.mapping ?? mapping).kind), id: \.self) { field in
                                Chip(title: Self.name(field), selected: use(of: column) == field) { assign(field, to: column) }
                            }
                        }
                    }
                }
                if shownActivity == nil, mapping.kind == .holdings || mapping.kind == .activity, !mapping.columns.contains(where: { $0.field == .symbol || $0.field == .name }) {
                    // A file of one holding's lots has no column for what it is: the user says, for each file.
                    VStack(alignment: .leading, spacing: 10) {
                        label(mapping.kind == .activity ? "No column says what each row is of. These transactions are all of"
                              : more.isEmpty ? "No column says what each row is. The whole file is the lots of" : "Each file is the lots of")
                        if more.isEmpty {
                            Flow(spacing: 5) {
                                ForEach(view.holdings.filter { holding in holding.lots.contains { $0.account.caseInsensitiveCompare(accountName) == .orderedSame } }, id: \.id) { holding in
                                    Chip(title: holding.key, selected: (mapping.subject ?? "").caseInsensitiveCompare(holding.key) == .orderedSame) {
                                        self.mapping?.subject = holding.key
                                    }
                                }
                            }
                        }
                        subject(fileName, Binding(get: { self.mapping?.subject ?? "" }, set: { self.mapping?.subject = $0.isEmpty ? nil : $0 }))
                        ForEach(more.indices, id: \.self) { index in
                            subject(more[index].name, Binding(get: { more[index].subject }, set: { more[index].subject = $0 }))
                        }
                    }
                }
                wordsAsked
                if let doubt = dateDoubt {
                    // Before anything is read by a guess: which is the month.
                    VStack(alignment: .leading, spacing: 8) {
                        Text("The dates in this file can be read two ways. \(doubt) is")
                            .font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                        HStack(spacing: 5) {
                            Chip(title: Self.spelled(doubt, dayFirst: false), selected: false) { settleDates(dayFirst: false) }
                            Chip(title: Self.spelled(doubt, dayFirst: true), selected: false) { settleDates(dayFirst: true) }
                        }
                    }
                }
                let found = reading(table, mapping)
                namesAsked(found)
                ForEach(found.problems, id: \.self) { text in
                    Text(text).font(.body13).foregroundStyle(Ink.alert)
                }
                if found.problems.isEmpty {
                    Text(Self.summary(found, mapping.kind)).font(.body13).foregroundStyle(Ink.muted)
                    // Which rows, and why: a count alone leaves the user to wonder (Isaac, 2026-12-04).
                    leftOut(found.skipped)
                }
                // What is rarely wrong, out of the way until it is asked for or is needed.
                let needed = !found.problems.isEmpty || table.header == nil
                Button {
                    moreOptions.toggle()
                } label: {
                    HStack(spacing: 6) {
                        Text("More about how the file is read").font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.muted)
                        Image(systemName: moreOptions || needed ? "chevron.up" : "chevron.down").font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.muted)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(needed)
                if moreOptions || needed {
                VStack(alignment: .leading, spacing: 10) {
                    label("The file is")
                    HStack(spacing: 5) {
                        Chip(title: "What an account holds", selected: mapping.kind == .holdings) { setKind(.holdings) }
                        Chip(title: "Transactions", selected: mapping.kind == .activity) { setKind(.activity) }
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
                }
                HStack(spacing: 8) {
                    Button("Back") { stage = .file }.buttonStyle(QuietButtonStyle())
                    Button("Next: what would change") { review(found) }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(!found.problems.isEmpty || Dates.parse(statement) == nil || dateDoubt != nil)
                }
            }
        }
    }

    /// The rows of the file that were not taken, each with its row number and the reason.
    @ViewBuilder
    private func leftOut(_ skipped: [SkippedRow]) -> some View {
        if !skipped.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text("Left out of the file").font(.ui(size: 12, weight: .medium)).foregroundStyle(Ink.muted)
                // By their place in the list: two files may each leave out their row 6.
                ForEach(Array(skipped.enumerated()), id: \.offset) { _, row in
                    Text("Row \(row.line), \(row.reason): \(row.text)").font(.ui(size: 12)).foregroundStyle(Ink.faint).lineLimit(1)
                }
            }
        }
    }

    /// The dividends and interest the transactions list (Isaac, 2026-12-05: so that they need not be typed), as
    /// one thing to take or leave. They are recorded once the changes are in, so that a holding new in this
    /// import can have its own.
    @ViewBuilder
    private var incomeBox: some View {
        // Only what is new (Isaac, 2026-12-08): what is recorded already, or has nowhere to go, is not listed.
        if !incomeNew.isEmpty {
            HStack(alignment: .top, spacing: 12) {
                Button { withIncome.toggle() } label: {
                    RoundedRectangle(cornerRadius: 4)
                        .fill(withIncome ? Ink.text : .clear)
                        .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(withIncome ? Ink.text : Ink.muted, lineWidth: 1.2))
                        .overlay(Image(systemName: "checkmark").font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.background).opacity(withIncome ? 1 : 0))
                        .frame(width: 16, height: 16)
                        .padding(.top, 2)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                VStack(alignment: .leading, spacing: 8) {
                    let lines = incomeNew
                    let adding = lines
                    Text("Income: \(adding.count) payment\(adding.count == 1 ? "" : "s") of dividends and interest to record, \(Self.cents(adding.map(\.amount).reduce(0, +))) in all")
                        .font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                    // Each payment, holding by holding (Isaac, 2026-12-08: one line for all of them had to be taken on faith).
                    if !lines.isEmpty {
                        ScrollView {
                            VStack(alignment: .leading, spacing: 10) {
                                ForEach(incomeTitles(lines), id: \.self) { title in
                                    let own = lines.filter { $0.title == title }.sorted { $0.date > $1.date }
                                    VStack(alignment: .leading, spacing: 3) {
                                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                                            Text(title).font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                                            if let estimate = incomeEstimate(title) {
                                                Text(estimate).font(.body13).foregroundStyle(Ink.muted).lineLimit(1)
                                            }
                                        }
                                        ForEach(Array(own.enumerated()), id: \.offset) { _, line in
                                            HStack(spacing: 10) {
                                                Text(Dates.show(line.date)).frame(width: Device.phone ? 92 : 110, alignment: .leading)
                                                Text(line.kind).frame(maxWidth: .infinity, alignment: .leading).lineLimit(1)
                                                if let word = incomeFate(line.fate) {
                                                    Text(word).foregroundStyle(Ink.muted).lineLimit(1)
                                                }
                                                Text(Self.cents(line.amount)).monospacedDigit()
                                                    .foregroundStyle(line.fate == .added || line.fate == .withItsHolding ? Ink.text : Ink.muted)
                                            }
                                            .font(.body13).foregroundStyle(Ink.text)
                                        }
                                    }
                                }
                            }
                            .padding(12)
                        }
                        .frame(maxWidth: 620, maxHeight: 260)
                        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Ink.line, lineWidth: 1))
                    }
                }
            }
        }
    }

    /// The payments of the files that are new to the app: what taking the income records.
    private var incomeNew: [ImportPaidLine] {
        (incomeSeen?.lines ?? []).filter { $0.fate == .added || $0.fate == .withItsHolding }
    }

    /// The holdings of the payments, those with something to record first, each in the order met.
    private func incomeTitles(_ lines: [ImportPaidLine]) -> [String] {
        var titles: [String] = []
        for line in lines.filter({ $0.fate == .added || $0.fate == .withItsHolding }) + lines where !titles.contains(line.title) {
            titles.append(line.title)
        }
        return titles
    }

    private func incomeFate(_ fate: ImportPaidFate) -> String? {
        switch fate {
        // One whose holding this import brings in is recorded like any other, once the holding is there.
        case .added, .withItsHolding: return nil
        case .recorded: return Device.phone ? "recorded" : "already recorded"
        case .leftOut: return "left out"
        }
    }

    /// The estimate a holding without one is given from the pace of its payments.
    private func incomeEstimate(_ title: String) -> String? {
        guard let found = incomeSeen?.holdings.first(where: { $0.title == title }) else { return nil }
        if let dividend = found.dividend { return "sets its estimate: \(Self.cents(dividend)) a unit a year" }
        if let rate = found.yieldPct { return "sets its estimate: \(Format.percent(rate)) a year" }
        return nil
    }

    /// Of what was made of the transactions, only what is said nowhere else on the page (Isaac, 2026-12-05: the
    /// list shows what was found and the section above what is missing): more bought than is held, and lots that
    /// have no positions file to be checked against.
    @ViewBuilder
    private func notes(_ lines: [String]) -> some View {
        // "Check that against what you hold" is no longer said here: each such holding has its "Held now" field.
        let warnings = lines.filter { $0.contains("more than the") }
        if !warnings.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(Array(warnings.enumerated()), id: \.offset) { _, line in
                    Text(line).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// What the file came to, in a line under the table.
    static func summary(_ found: ImportExtract, _ kind: ImportKind) -> String {
        if kind == .activity {
            let lots = found.positions.count
            let held = Set(found.positions.map(\.symbol)).count
            return "\(lots) lot" + (lots == 1 ? "" : "s") + " still held, of \(held) holding" + (held == 1 ? "" : "s") + ", after every purchase and sale."
        }
        if kind == .balance {
            let day = found.balanceDate.map { ", on " + Dates.show($0) } ?? ""
            return "The latest balance is " + (found.balance.map(Self.cents) ?? "–") + day + "."
        }
        let rows = found.positions.count
        let read = "\(rows) row" + (rows == 1 ? "" : "s") + " read"
        return found.skipped.isEmpty ? read + "." : read + ", \(found.skipped.count) left out."
    }

    private func grid(_ table: ImportTable, _ mapping: ImportMapping) -> some View {
        let width: CGFloat = 132
        let first = Int(mapping.header ?? 0)
        // Every row, in a box that scrolls (Isaac, 2026-12-05: the first eight alone read as if the rest were not read).
        let rows = Array(table.rows.enumerated()).filter { $0.offset >= first && !$0.element.isEmpty }.prefix(2000)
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
                ScrollView(.vertical) {
                    LazyVStack(alignment: .leading, spacing: 0) {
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
                .frame(height: min(CGFloat(rows.count) * 28, 310))
            }
        }
        .scrollIndicators(.visible)
    }

    /// One file and the symbol of the holding it is the lots of.
    private func subject(_ file: String, _ symbol: Binding<String>) -> some View {
        HStack(spacing: 12) {
            Field(label: "", text: symbol, prompt: "Its symbol", uppercase: true).frame(width: 150)
            if !more.isEmpty {
                Text(file).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
            }
        }
    }

    /// The table on the columns screen and how it is read: the first, or the table of transactions picked.
    private var shown: (table: ImportTable, mapping: ImportMapping)? {
        if let at = shownActivity, otherActivity.indices.contains(at) { return (otherActivity[at].table, otherActivity[at].mapping) }
        guard let table, let mapping else { return nil }
        return (table, mapping)
    }

    private func heading(_ column: Int) -> String {
        guard let shown, let header = shown.mapping.header, Int(header) < shown.table.rows.count else { return "" }
        let row = shown.table.rows[Int(header)]
        return column < row.count ? row[column] : ""
    }

    private func use(of column: Int) -> ImportField? {
        shown?.mapping.columns.first { Int($0.column) == column }?.field
    }

    private func assign(_ field: ImportField?, to column: Int) {
        // A field is one column's, and a column is one field's.
        func set(_ mapping: inout ImportMapping) {
            mapping.columns.removeAll { Int($0.column) == column || $0.field == field }
            if let field { mapping.columns.append(ColumnUse(column: UInt32(column), field: field)) }
        }
        if let at = shownActivity, otherActivity.indices.contains(at) {
            set(&otherActivity[at].mapping)
        } else if var own = mapping {
            set(&own)
            mapping = own
        }
        remembered = false
    }

    /// Which file's table is on the screen, where the import has more than one (Isaac, 2026-12-05: the positions
    /// stood there while the questions under them were about the transactions, with nothing to say so).
    @ViewBuilder
    private var tablePicker: some View {
        if !otherActivity.isEmpty, let mapping {
            HStack(spacing: 5) {
                Chip(title: (mapping.kind == .activity ? "Transactions" : mapping.kind == .balance ? "Bank list" : "Positions")
                     + " · " + Self.rowCount(table, mapping), selected: shownActivity == nil) {
                    shownActivity = nil
                    column = nil
                }
                ForEach(otherActivity.indices, id: \.self) { at in
                    Chip(title: "Transactions · " + Self.rowCount(otherActivity[at].table, otherActivity[at].mapping), selected: shownActivity == at) {
                        shownActivity = at
                        column = nil
                    }
                }
            }
        }
    }

    private static func rowCount(_ table: ImportTable?, _ mapping: ImportMapping) -> String {
        let rows = max(0, (table?.rows.count ?? 0) - (mapping.header.map { Int($0) + 1 } ?? 0))
        return "\(rows) row\(rows == 1 ? "" : "s")"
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
        case .action: "Bought or sold"
        case .amount: "Money, in all"
        case .fees: "Charged"
        }
    }

    // MARK: 3. What would change

    private func review(_ found: ImportExtract) {
        problem = nil
        var found = found
        if mapping?.kind == .balance {
            // The balance is one amount held in the account: an existing holding's, or a new one's. Nothing said
            // yet: the account's one such holding, else a new one named as the account, a checking account unless
            // the names say savings (Isaac, 2026-12-04: with no name, nothing was offered at all).
            if balanceOf.isEmpty, newBalanceName.trimmingCharacters(in: .whitespaces).isEmpty {
                let own = balanceHoldings
                if own.count == 1 {
                    balanceOf = own[0].key
                } else {
                    newBalanceName = accountName
                    bankKind = (accountName + " " + fileName).localizedCaseInsensitiveContains("sav") ? "Savings" : "Checking"
                }
            }
            let name = balanceOf.isEmpty ? newBalanceName.trimmingCharacters(in: .whitespaces) : balanceOf
            found.positions = [FileRow(line: 0, symbol: "", label: name, name: name, quantity: nil, cost: nil, bought: nil,
                                       price: nil, value: found.balance, currency: mapping?.currency, assetType: "Cash, \(bankKind)", note: "")]
            // A bank's list is of the day of its last row.
            if let day = found.balanceDate { statement = day }
        }
        // Transactions alone: where the file said in a table of its own how much is held, that is the start for
        // "Held now", and its price the holding's.
        if positionsTable == nil, mapping?.kind == .activity {
            for index in found.positions.indices {
                let key = Self.key(found.positions[index])
                guard let hint = hints[key.uppercased()] else { continue }
                if heldNow[key] == nil { heldNow[key] = hint.quantity }
                if let price = hint.price { found.positions[index].price = price }
            }
        }
        base = found
        stage = .review
        settleChanges()
    }

    /// The list of changes: from the file as read, with any lot details put in where they fit. The fitting is the
    /// core's (import.rs place_lots): a lot details download may list every lot of a holding, the ones the
    /// transactions already gave among them, or only what was missing (Isaac, 2026-12-06).
    private static func place(_ lots: [Entered], of symbol: String, reading: LotsReading?, in merged: inout ImportExtract) -> LotsPlaced {
        let placed = importPlaceLots(extract: merged, key: symbol,
                                     lots: lots.map { LotGiven(bought: $0.bought, quantity: $0.quantity, cost: $0.cost) },
                                     reading: reading)
        if placed.fit == .placed { merged = placed.extract }
        return placed
    }

    private func settleChanges() {
        guard var merged = base else { return }
        // How much is held, where the user said; then lots typed for a holding, then those of files.
        for (key, quantity) in heldNow.sorted(by: { $0.key < $1.key }) {
            merged = importHeldNow(extract: merged, key: key, quantity: quantity)
        }
        for (symbol, lots) in entered.sorted(by: { $0.key < $1.key }) {
            // Typed for what has no date: only what was missing.
            let placed = Self.place(lots, of: symbol, reading: .onlyMissing, in: &merged)
            draftNote[symbol] = placed.fit == .placed ? nil : placed.note
        }
        for index in attached.indices {
            attached[index].used = false
            attached[index].asks = []
            let rows = attached[index].rows
            guard !rows.isEmpty else { continue }
            // A lot details file may be of one holding, or name several in a column: holding by holding.
            var notes: [String] = []
            for symbol in Set(rows.map(\.symbol)).sorted() {
                let lots = rows.filter { $0.symbol == symbol }.compactMap { row -> Entered? in
                    guard let bought = row.bought, let quantity = row.quantity else { return nil }
                    return Entered(bought: bought, quantity: quantity, cost: row.cost)
                }
                let placed = Self.place(lots, of: symbol, reading: lotsSaid[symbol], in: &merged)
                notes.append(placed.note)
                if placed.fit == .placed { attached[index].used = true }
                if placed.fit == .ask { attached[index].asks.append(symbol) }
            }
            attached[index].note = notes.joined(separator: ". ")
        }
        extract = merged
        proposals = importReconcile(view: view, account: accountName, extract: merged, statement: statement)
        incomeSeen = merged.payments.isEmpty ? nil : importIncome(view: view, account: accountName, extract: merged)
        // Ticked to start with: what adds. What takes away, or what the app has later news of, waits to be asked.
        ticked = Set(proposals.indices.filter { !proposals[$0].confirm && proposals[$0].change != .same })
        choosingKind = Self.kindShown
        askAboutSymbols()
    }

    /// Money on the import's screens, to the cent (Isaac, 2026-12-08: "do not round numbers in the changes section"):
    /// what is about to be written is checked against a statement, which says cents.
    static func cents(_ amount: Double) -> String {
        amount.formatted(.number.precision(.fractionLength(2)))
    }

    static func plain(_ number: Double) -> String {
        number.formatted(.number.precision(.fractionLength(0...6)))
    }

    /// Whether to ask for lot details on the list of changes: a file of positions some of which still have no lots.
    private var wantsLots: Bool {
        // Not asked for any more (Isaac, 2026-12-05: lot details are "clunky and rarely found"); the transactions
        // give the lots.
        false
    }

    /// True while some holding of the file has no lot to its name: a row with a quantity and no day it was bought, or
    /// no cost. A file each of whose lines has both gave its lots already, and is asked for nothing more (Isaac,
    /// 2026-12-05). Rows that are amounts (cash) have no lots to give. Counted after any lot details were put in.
    private var lotsMissing: Bool {
(extract ?? base).map { importLotsMissing(extract: $0, said: kindsSaid) } ?? false
    }

    /// Reads lot details files as they come, with no screen of columns: what the headings say, or a setup kept before.
    private func attach(_ urls: [URL]) {
        for url in urls.sorted(by: { $0.lastPathComponent < $1.lastPathComponent }) {
            attached.removeAll { $0.name == url.lastPathComponent }
            attached.append(read(url, as: nil))
        }
        settleChanges()
    }

    /// One lot details file read. `symbol` says which holding it is of, when the user has; else its title or name does.
    private func read(_ url: URL, as symbol: String?) -> Attached {
        let name = url.lastPathComponent
        guard let data = try? Data(contentsOf: url), data.count < 20_000_000 else {
            return Attached(name: name, url: url, rows: [], note: "could not be opened")
        }
        let table = importRead(bytes: data)
        let preview = table.rows.filter { !$0.isEmpty }.prefix(4).map { $0.joined(separator: "   ") }
        var mapping = importSetupFor(kept: view.importSetups, account: accountName, table: table) ?? importSuggest(table: table)
        let named = mapping.columns.contains { $0.field == .symbol || $0.field == .name }
        if !named {
            // Said by the user; else a symbol of the positions found in the file's title lines or its name; else
            // what the title or the name begins with.
            mapping.subject = symbol ?? position(namedIn: table, url) ?? mapping.subject ?? self.symbol(in: url)
        }
        // Dates that read two ways, and none in the file that says which is the month (one lot bought on
        // 03/07/2025): the user is asked, once for all the files, and until then the file waits (Isaac, 2026-12-04:
        // asked, not guessed and not left out).
        // Where the account's own files have said which way round their dates are (by a date that settles it, or
        // by the user's answer for them), a lot details file of the same account follows them and is not asked
        // about again (Isaac, 2026-12-06).
        let doubt = Self.doubtfulDate(table, mapping)
        if doubt != nil {
            guard let saidDayFirst = saidDayFirst ?? self.mapping?.dayFirst ?? otherActivity.compactMap(\.mapping.dayFirst).first else {
                return Attached(name: name, url: url, preview: preview, rows: [], note: "its dates can be read two ways", doubt: doubt)
            }
            mapping.dayFirst = saidDayFirst
        }
        let found = importExtract(table: table, mapping: mapping)
        if let trouble = found.problems.first {
            return Attached(name: name, url: url, preview: preview, rows: [],
                            note: !named && mapping.subject == nil ? "does not say which holding it is of" : trouble)
        }
        if found.positions.contains(where: { $0.bought == nil }) {
            return Attached(name: name, url: url, preview: preview, rows: [], note: "has no dates of purchase, so it is not lot details")
        }
        return Attached(name: name, url: url, preview: preview, rows: found.positions, doubt: doubt)
    }

    /// A date from the file's column of purchase dates that could be either way round, when no date there settles
    /// it. `nil` when one does, or when the dates are not written as figures with a mark between.
    static func doubtfulDate(_ table: ImportTable, _ mapping: ImportMapping) -> String? {
        importDoubtfulDate(table: table, mapping: mapping)
    }

    /// The words the transactions use for what a row did, from the table shown and those read beside it: the
    /// ones the app does not know, and the ones the user has said (Isaac, 2026-12-05: asked, and kept, in place
    /// of the app guessing at "Exchange Out").
    private var wordsFound: [ActionFound] {
        var tables: [(ImportTable, ImportMapping)] = otherActivity.map { ($0.table, $0.mapping) }
        if let table, let mapping, mapping.kind == .activity { tables.insert((table, mapping), at: 0) }
        var out: [ActionFound] = []
        for (table, mapping) in tables {
            for found in importActions(table: table, mapping: mapping) where found.means == nil || found.said {
                if let at = out.firstIndex(where: { $0.word == found.word }) { out[at].rows += found.rows } else { out.append(found) }
            }
        }
        return out
    }

    private static let meanings: [(ImportAction, String)] = [
        (.buy, "A purchase"), (.sell, "A sale"), (.movedIn, "Shares moved in"), (.movedOut, "Shares moved out"),
        (.income, "Income"), (.ignore, "Nothing to keep"),
    ]

    @ViewBuilder
    private var wordsAsked: some View {
        let words = wordsFound
        if !words.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                // Said plainly and without alarm (Isaac, 2026-12-05: "what are the questions in red"): which file it
                // is about, one of the rows to know the word by, and that leaving it is allowed.
                label("In the transactions, a word the app does not know")
                Text("Its rows are left out unless you say what it is. That is fine for anything that is not a purchase, a sale or income.")
                    .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true).frame(maxWidth: 620, alignment: .leading)
                ForEach(words, id: \.word) { found in
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            Text("\(found.shown), \(found.rows) row\(found.rows == 1 ? "" : "s")")
                                .font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text)
                            if !found.example.isEmpty {
                                Text("as in: " + found.example).font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
                            }
                        }
                        Flow(spacing: 5) {
                            ForEach(Self.meanings, id: \.0) { means, title in
                                Chip(title: title, selected: found.means == means) { say(found.word, means) }
                            }
                        }
                    }
                }
            }
        }
    }

    /// What a word means, for every table of the import.
    private func say(_ word: String, _ means: ImportAction) {
        func set(_ mapping: inout ImportMapping) {
            mapping.actions.removeAll { $0.word == word }
            mapping.actions.append(ActionSaid(word: word, means: means))
        }
        if var own = mapping, own.kind == .activity {
            set(&own)
            mapping = own
        }
        for index in otherActivity.indices { set(&otherActivity[index].mapping) }
        remembered = false
    }

    /// What the files name and give no symbol for (Isaac, 2026-12-05: marked, to be filled in once for every
    /// row of that name). It goes by its name unless a symbol is given.
    @ViewBuilder
    private func namesAsked(_ found: ImportExtract) -> some View {
        let given = mapping?.aliases ?? []
        // Cash has no symbol to give ("US DOLLAR"): nothing is said of it.
        let names = Array(Set(found.positions.filter { $0.symbol.isEmpty && !$0.name.isEmpty && !isCash($0) }.map(\.name))).sorted().prefix(12)
        if !names.isEmpty || !given.isEmpty {
            // Nothing to answer: a fund has no symbol and goes by its name (Isaac, 2026-12-05: "that should not
            // block"). Said in a quiet line, with the field only for whoever asks for it.
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(names), id: \.self) { name in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("\(name) has no symbol, so it goes by its name.").font(.body13).foregroundStyle(Ink.muted).lineLimit(1)
                        if aliasText[name] == nil {
                            Button("Give it a symbol") { aliasText[name] = "" }.buttonStyle(QuietButtonStyle())
                        } else {
                            Field(label: "", text: Binding(get: { aliasText[name] ?? "" }, set: { aliasText[name] = $0 }),
                                  prompt: "Symbol", uppercase: true, onSubmit: { giveSymbol(name) })
                                .frame(width: 150)
                            Button("Use") { giveSymbol(name) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                                .disabled((aliasText[name] ?? "").trimmingCharacters(in: .whitespaces).isEmpty)
                            Button("Leave it") { aliasText[name] = nil }.buttonStyle(QuietButtonStyle())
                        }
                    }
                }
                ForEach(given, id: \.from) { alias in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("\(alias.from) goes by \(alias.to)").font(.ui(size: 13)).foregroundStyle(Ink.muted).lineLimit(1)
                        Button("Undo") { dropSymbol(alias.from) }.buttonStyle(QuietButtonStyle())
                    }
                }
            }
        }
    }

    /// A symbol for everything the files call by this name, in every table of the import.
    private func giveSymbol(_ name: String) {
        let symbol = (aliasText[name] ?? "").trimmingCharacters(in: .whitespaces).uppercased()
        guard !symbol.isEmpty else { return }
        mapping?.aliases.removeAll { $0.from.caseInsensitiveCompare(name) == .orderedSame }
        mapping?.aliases.append(Alias(from: name, to: symbol))
        for index in otherActivity.indices {
            otherActivity[index].mapping.aliases.removeAll { $0.from.caseInsensitiveCompare(name) == .orderedSame }
            otherActivity[index].mapping.aliases.append(Alias(from: name, to: symbol))
        }
        aliasText[name] = nil
        remembered = false
    }

    private func dropSymbol(_ name: String) {
        mapping?.aliases.removeAll { $0.from == name }
        for index in otherActivity.indices { otherActivity[index].mapping.aliases.removeAll { $0.from == name } }
        remembered = false
    }

    /// A date of the files on the columns screen that reads two ways with nothing said yet of which: in the table
    /// shown, or in a table of transactions read beside it (Isaac, 2026-12-05: asked, as for lot details, not
    /// guessed: a lot of 1/2/2025 had come in as the first of February).
    private var dateDoubt: String? {
        guard let table, let mapping else { return nil }
        if mapping.dayFirst == nil, let doubt = Self.doubtfulDate(table, mapping) { return doubt }
        for other in otherActivity where other.mapping.dayFirst == nil {
            if let doubt = Self.doubtfulDate(other.table, other.mapping) { return doubt }
        }
        return nil
    }

    /// The answer, for every table of the import whose dates were in doubt.
    private func settleDates(dayFirst: Bool) {
        if mapping?.dayFirst == nil { mapping?.dayFirst = dayFirst }
        for index in otherActivity.indices where otherActivity[index].mapping.dayFirst == nil {
            otherActivity[index].mapping.dayFirst = dayFirst
        }
        saidDayFirst = dayFirst
        remembered = false
    }

    /// A doubtful date written out the one way or the other: "9 May 2025".
    static func spelled(_ date: String, dayFirst: Bool) -> String {
        let parts = date.split(whereSeparator: { "/-.".contains($0) }).prefix(3).compactMap { Int($0.prefix(while: \.isNumber)) }
        guard parts.count == 3 else { return date }
        var pieces = DateComponents()
        pieces.day = dayFirst ? parts[0] : parts[1]
        pieces.month = dayFirst ? parts[1] : parts[0]
        pieces.year = parts[2] < 100 ? 2000 + parts[2] : parts[2]
        guard let day = Calendar(identifier: .gregorian).date(from: pieces) else { return date }
        return day.formatted(.dateTime.day().month(.wide).year())
    }

    /// The user says which way round the doubtful dates are: every lot details file is read again that way.
    private func sayDayFirst(_ dayFirst: Bool) {
        saidDayFirst = dayFirst
        for index in attached.indices where attached[index].doubt != nil {
            if let url = attached[index].url { attached[index] = read(url, as: nil) }
        }
        settleChanges()
    }

    /// The one position whose symbol stands, as a word of its own, in the lines above the file's headings or in its
    /// name ("Lot Details for VTI", "lots-vti-2026.csv"). None when no symbol is there, or more than one is.
    private func position(namedIn table: ImportTable, _ url: URL) -> String? {
        let above = table.rows.prefix(Int(table.header ?? 0)).map { $0.joined(separator: " ") }
        let text = (above + [url.deletingPathExtension().lastPathComponent]).joined(separator: " ").uppercased()
        let words = Set(text.split(whereSeparator: { !($0.isLetter || $0.isNumber || $0 == ".") }).map(String.init))
        let found = Set((base?.positions ?? []).map(\.symbol).filter { symbol in
            // A symbol kept with its exchange (NASDAQ:AAPL) is looked for without it.
            let bare = symbol.split(separator: ":").last.map(String.init) ?? symbol
            return bare.count >= 2 && words.contains(bare)
        })
        return found.count == 1 ? found.first : nil
    }

    /// The user says which holding a file is the lots of.
    private func assign(_ index: Int, to symbol: String) {
        guard attached.indices.contains(index), let url = attached[index].url else { return }
        attached[index] = read(url, as: symbol)
        settleChanges()
    }

    /// The positions that have no lot details yet: what a file not placed could be the lots of.
    private var unplaced: [String] { undated.map(\.symbol) }

    /// The holdings some of which came in without a day of purchase, and how much of each.
    private var undated: [ImportUndated] {
        // Only of what the import changes (Isaac, 2026-12-08): a holding the app already has as the files have it is not asked about.
        extract.map { importUndated(extract: $0, said: kindsSaid, proposals: proposals) } ?? []
    }

    /// The kinds the user chose for rows of the file, as the core takes them.
    private var kindsSaid: [KindSaid] { presets.map { KindSaid(key: $0.key, preset: $0.value) } }

    /// Cash has no lots to ask for (Isaac, 2026-12-05: it earns no return on its price, so when it came makes no
    /// difference): a bank account, a deposit, a money market fund, or anything whose asset type is cash.
    private func isCash(_ row: FileRow) -> Bool {
        importIsCash(row: row, said: kindsSaid)
    }

    /// One ask for every holding that came in without its days (Isaac, 2026-12-05), before the changes are taken:
    /// type the lots, give lot details files, or leave it for later.
    @ViewBuilder
    private var undatedBox: some View {
        if !undated.isEmpty || !attached.isEmpty || !entered.isEmpty {
            VStack(alignment: .leading, spacing: 12) {
                label("Without a date of purchase")
                Text("These come in as one lot with no date, and stay out of returns until their lots are known. Type them here, give lot details files, or leave it: lots can be added later from each holding's page.")
                    .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true).frame(maxWidth: 620, alignment: .leading)
                ForEach(undated, id: \.symbol) { holding in
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            Text(holding.symbol + (holding.name.isEmpty ? "" : " · " + holding.name))
                                .font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                            Text("\(Self.plain(holding.quantity)) without a date").font(.ui(size: 12)).foregroundStyle(Ink.alert)
                            if drafts[holding.symbol] == nil {
                                Button("Type its lots") { drafts[holding.symbol] = [Draft()] }
                                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                            }
                        }
                        if let rows = drafts[holding.symbol] {
                            ForEach(rows.indices, id: \.self) { at in
                                HStack(spacing: 6) {
                                    Field(label: "", text: draft(holding.symbol, at, \.date), prompt: "Bought, as " + Dates.show("2021-03-15"))
                                        .frame(maxWidth: 190)
                                    Field(label: "", text: draft(holding.symbol, at, \.quantity), prompt: "Quantity").frame(maxWidth: 120)
                                    Field(label: "", text: draft(holding.symbol, at, \.cost), prompt: "Cost in all", onSubmit: { useDrafts(holding.symbol) })
                                        .frame(maxWidth: 140)
                                }
                            }
                            HStack(spacing: 4) {
                                Button("Another lot") { drafts[holding.symbol]?.append(Draft()) }.buttonStyle(QuietButtonStyle())
                                Button("Use these") { useDrafts(holding.symbol) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                                Button("Leave it") { drafts[holding.symbol] = nil; draftNote[holding.symbol] = nil }.buttonStyle(QuietButtonStyle())
                            }
                            .padding(.leading, -10)
                        }
                        if let note = draftNote[holding.symbol] {
                            Text(note).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
                lotsBox
            }
        }
    }

    private func draft(_ symbol: String, _ at: Int, _ part: WritableKeyPath<Draft, String>) -> Binding<String> {
        Binding(get: { drafts[symbol].flatMap { $0.indices.contains(at) ? $0[at][keyPath: part] : nil } ?? "" },
                set: { typed in
                    guard drafts[symbol]?.indices.contains(at) == true else { return }
                    drafts[symbol]?[at][keyPath: part] = typed
                })
    }

    /// Takes the lots typed for a holding, added to any typed for it before.
    private func useDrafts(_ symbol: String) {
        // The checking is the core's (import.rs typed_lots); the day is read here, in the format chosen in the app.
        let typed = (drafts[symbol] ?? []).map {
            LotTyped(date: $0.date, bought: Dates.normal($0.date), quantity: $0.quantity, cost: $0.cost)
        }
        let open = undated.first { $0.symbol == symbol }?.quantity ?? 0
        switch importTypedLots(rows: typed, open: open, example: Dates.show("2021-03-15")) {
        case .refused(let reason):
            draftNote[symbol] = reason
        case .lots(let lots):
            guard !lots.isEmpty else { return }
            entered[symbol, default: []] += lots.map { Entered(bought: $0.bought, quantity: $0.quantity, cost: $0.cost) }
            drafts[symbol] = nil
            draftNote[symbol] = nil
            settleChanges()
        }
    }

    /// On the list of changes, under it: where to give lot details, and what each file given came to.
    private var lotsBox: some View {
        VStack(alignment: .leading, spacing: 10) {
            Button {
                FileAsk.ask(through: $fileAsk) { attach($0) }
            } label: {
                Text(Device.touch ? "Or choose lot details files" : "Or choose lot details files, or drop them here")
                    .font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text)
                    .frame(maxWidth: 620, minHeight: 56)
                    .background(RoundedRectangle(cornerRadius: 10).fill(droppingLots ? Ink.surface : .clear))
                    .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Ink.line, style: StrokeStyle(lineWidth: 1, dash: [5, 4])))
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onDrop(of: [.fileURL], isTargeted: $droppingLots) { providers in
                let group = DispatchGroup()
                let found = Dropped()
                for provider in providers {
                    group.enter()
                    _ = provider.loadObject(ofClass: URL.self) { url, _ in
                        if let url { found.add(url) }
                        group.leave()
                    }
                }
                group.notify(queue: .main) { attach(found.urls) }
                return true
            }
            ForEach(attached.indices, id: \.self) { index in
                let file = attached[index]
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(file.name).font(.ui(size: 12, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                        Text(file.note).font(.ui(size: 12)).foregroundStyle(file.used ? Ink.muted : file.asks.isEmpty ? Ink.alert : Ink.text)
                            .fixedSize(horizontal: false, vertical: true)
                        // A file given by mistake is taken back out without starting over (Isaac, 2026-12-06).
                        Button("Remove") {
                            attached.remove(at: index)
                            settleChanges()
                        }
                        .buttonStyle(QuietButtonStyle()).padding(.vertical, -8)
                    }
                    // Lots that could be ones the transactions already gave, or more bought the same day: asked, not
                    // guessed (Isaac, 2026-12-06).
                    ForEach(file.asks, id: \.self) { symbol in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("Are those").font(.ui(size: 12)).foregroundStyle(Ink.text)
                            Chip(title: "The same lots: skip them", selected: false) { lotsSaid[symbol] = .withKnown; settleChanges() }
                            Chip(title: "More lots: add them all", selected: false) { lotsSaid[symbol] = .onlyMissing; settleChanges() }
                        }
                    }
                    if let doubt = file.doubt {
                        // Asked once: the answer goes for every file given here.
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("\(doubt) is").font(.ui(size: 12)).foregroundStyle(saidDayFirst == nil ? Ink.text : Ink.muted)
                            Chip(title: Self.spelled(doubt, dayFirst: false), selected: saidDayFirst == false) { sayDayFirst(false) }
                            Chip(title: Self.spelled(doubt, dayFirst: true), selected: saidDayFirst == true) { sayDayFirst(true) }
                        }
                    }
                    if !file.used, file.asks.isEmpty, file.doubt == nil || saidDayFirst != nil, file.url != nil, !file.preview.isEmpty {
                        // Not placed: its first lines to know it by, and the holdings it could be the lots of.
                        VStack(alignment: .leading, spacing: 2) {
                            ForEach(Array(file.preview.enumerated()), id: \.offset) { _, line in
                                Text(line).font(.ui(size: 11, design: .monospaced)).foregroundStyle(Ink.faint).lineLimit(1)
                            }
                        }
                        .padding(.vertical, 2)
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("It is the lots of").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                            Flow(spacing: 5) {
                                ForEach(unplaced, id: \.self) { symbol in
                                    Chip(title: symbol, selected: false) { assign(index, to: symbol) }
                                }
                            }
                        }
                    }
                }
                .padding(.top, 2)
            }
        }
    }

    /// Asks Google about each new symbol, one after another (Isaac, 2026-12-04: which of the two a new holding
    /// starts on should be what Google can do). One it has no price for starts on the file's price.
    private func askAboutSymbols() {
        round += 1
        let this = round
        priced = [:]
        waiting = []
        guard let extract else { return }
        let wanted: [(Int, String)] = proposals.indices.compactMap { index in
            guard proposals[index].change == .add, let at = proposals[index].position,
                  extract.positions.indices.contains(Int(at)) else { return nil }
            let row = extract.positions[Int(at)]
            // Only what reads as followed by its symbol: a bond or a money market fund is not Google's to price.
            return Self.followed(importPreset(row: row)) ? (index, row.symbol) : nil
        }
        // Where the file says which exchange a new holding is listed on, the symbol Google most likely has for it
        // is asked about first; one Google prices takes the place of the file's, as if typed under the row.
        let likely = wanted.compactMap { index, symbol -> (String, String)? in
            guard let at = proposals[index].position, let google = extract.positions[Int(at)].google,
                  google != symbol, answered[google] == nil, answered[symbol] != true else { return nil }
            return (symbol, google)
        }
        if let (symbol, google) = likely.first {
            asking = 1
            waiting = Set(wanted.filter { answered[$0.1] == nil }.map(\.0))
            Task {
                let found = try? await model.checkSymbol(google)
                guard this == round else { return }
                asking = 0
                answered[google] = found?.price != nil
                if let found, found.price != nil, var read = base {
                    let known = found.symbol.isEmpty ? google : found.symbol
                    answered[known] = true
                    for at in read.positions.indices where read.positions[at].symbol == symbol {
                        read.positions[at].symbol = known
                        read.positions[at].label = known
                    }
                    base = read
                    presets[known] = Self.followedKind(read.positions.first { $0.symbol == known })
                }
                await turn()
                guard this == round else { return }
                settleChanges()
            }
            return
        }
        // What was answered before stands.
        for (index, symbol) in wanted {
            if let known = answered[symbol] { priced[index] = known }
        }
        let toAsk = wanted.filter { answered[$0.1] == nil }
        asking = toAsk.count
        waiting = Set(toAsk.map(\.0))
        guard !toAsk.isEmpty else { return }
        Task {
            for (index, symbol) in toAsk {
                // No answer (no connection, say) leaves it to be followed, as before: the user can still change it.
                // One at a time and unhurried: each asking is several requests of Google's sixty a minute.
                if symbol != toAsk.first?.1 { await turn() }
                guard this == round else { return }
                var found = try? await model.checkSymbol(symbol)
                if found == nil {
                    // Most likely asked too often in a minute: once more after the minute is over.
                    try? await Task.sleep(for: .seconds(65))
                    guard this == round else { return }
                    found = try? await model.checkSymbol(symbol)
                }
                guard this == round else { return }
                if let found {
                    answered[symbol] = found.price != nil
                    priced[index] = found.price != nil
                }
                asking -= 1
                waiting.remove(index)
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
                 : "This is what taking the file would change in \(accountName). Untick what you do not want. Anything that would remove or reduce a holding starts unticked.")
                .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            if !waiting.isEmpty {
                // Said where the list is, and each holding joins the list as Google answers for it.
                Text("Checking symbols with Google: \(waiting.count) to go. Each holding appears here once it is checked.")
                    .font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
            }
            VStack(alignment: .leading, spacing: 0) {
                Hairline()
                ForEach(changes.filter { !waiting.contains($0) }, id: \.self) { index in
                    row(index)
                    Hairline()
                }
            }
            if same > 0 {
                Text("\(same) the same in both.").font(.body13).foregroundStyle(Ink.muted)
            }
            // What is asked about the whole list waits until the list is whole.
            if !forLots, waiting.isEmpty { undatedBox }
            if waiting.isEmpty { notes(extract?.notes ?? []) }
            if waiting.isEmpty { incomeBox }
            leftOut(extract?.skipped ?? [])
            HStack(spacing: 8) {
                Button("Back") { stage = .columns }.buttonStyle(QuietButtonStyle())
                let paying = withIncome ? incomeNew.count : 0
                Button(asking > 0 ? "Checking symbols"
                       : !ticked.isEmpty ? "Take \(ticked.count) change\(ticked.count == 1 ? "" : "s")"
                       : paying > 0 ? "Record the income" : "Nothing to take") { take() }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled((ticked.isEmpty && paying == 0) || asking > 0)
                if changes.isEmpty {
                    Button("Keep this setup and finish") { finish() }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                }
            }
        }
    }

    /// The holdings in the account that are kept at a value typed by hand: what a balance could be the balance of.
    private var balanceHoldings: [HoldingView] {
        view.holdings.filter { holding in
            holding.priceSource == "manual" && holding.lots.contains { $0.account.caseInsensitiveCompare(accountName) == .orderedSame }
        }
    }

    /// For a bank's balance: which holding it is the balance of.
    private var balanceTarget: some View {
        let own = balanceHoldings
        return VStack(alignment: .leading, spacing: 10) {
            label("The balance is of")
            Flow(spacing: 5) {
                ForEach(own, id: \.id) { holding in
                    Chip(title: holding.name.isEmpty ? holding.key : holding.name, selected: balanceOf == holding.key) {
                        balanceOf = holding.key
                        newBalanceName = ""
                        if let table, let mapping { review(reading(table, mapping)) }
                    }
                }
            }
            HStack(spacing: 8) {
                Field(label: "", text: $newBalanceName, prompt: own.isEmpty ? "A name for it, such as Chase checking" : "Or a new one's name")
                    .frame(maxWidth: 300)
                Button("Use this name") {
                    balanceOf = ""
                    if let table, let mapping { review(reading(table, mapping)) }
                }
                .buttonStyle(QuietButtonStyle())
                .disabled(newBalanceName.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            if balanceOf.isEmpty {
                HStack(spacing: 5) {
                    ForEach(["Checking", "Savings"], id: \.self) { kind in
                        Chip(title: kind, selected: bankKind == kind) {
                            bankKind = kind
                            if let table, let mapping { review(reading(table, mapping)) }
                        }
                    }
                }
            }
        }
    }

    private func row(_ index: Int) -> some View {
        let proposal = proposals[index]
        let on = ticked.contains(index)
        let rowOfFile = proposal.position.flatMap { at in extract?.positions.indices.contains(Int(at)) == true ? extract?.positions[Int(at)] : nil }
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
                // The lots, where the file (or lot details given beside it) has them: each can be checked before it is taken.
                ForEach(Array(lots(of: proposal).enumerated()), id: \.offset) { _, lot in
                    Text(lot).font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                }
                if !proposal.caution.isEmpty {
                    // In red only what waits to be agreed to; the rest is said plainly.
                    Text(proposal.caution).font(.ui(size: 12)).foregroundStyle(proposal.confirm ? Ink.alert : Ink.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if proposal.change == .add, let rowOfFile, positionsTable == nil, mapping?.kind == .activity, rowOfFile.quantity != nil {
                    // Transactions alone do not say how much is held now: what they come to, for the user to put right.
                    let key = Self.key(rowOfFile)
                    let sum = (extract?.positions ?? []).filter { Self.key($0) == key }.compactMap(\.quantity).reduce(0, +)
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("Held now").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                        Field(label: "", text: Binding(get: { heldText[key] ?? Self.plain(sum) }, set: { heldText[key] = $0 }),
                              prompt: Self.plain(sum), onSubmit: { sayHeld(key) })
                            .frame(width: 130)
                        if let typed = heldText[key], Double(typed.replacingOccurrences(of: ",", with: "")) != sum {
                            Button("Use") { sayHeld(key) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                        } else if let hint = hints[key.uppercased()], hint.quantity == sum {
                            Text("as the file says").font(.ui(size: 12)).foregroundStyle(Ink.faint)
                        }
                    }
                }
                let chosen = kind(of: proposal)
                if proposal.change == .add, let rowOfFile, let chosen {
                    // What kind of holding it comes in as: the app's guess, to be changed with a click.
                    VStack(alignment: .leading, spacing: 6) {
                        Button { choosingKind = choosingKind == index ? nil : index } label: {
                            HStack(spacing: 8) {
                                Text("Comes in as").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                                HStack(spacing: 6) {
                                    Text(Self.name(chosen)).font(.ui(size: 12, weight: .medium)).foregroundStyle(Ink.text)
                                    Image(systemName: choosingKind == index ? "chevron.up" : "chevron.down")
                                        .font(.ui(size: 8, weight: .bold)).foregroundStyle(Ink.muted)
                                }
                                .padding(.horizontal, 10).padding(.vertical, 5)
                                .background(Capsule().fill(Ink.surface))
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        if choosingKind == index {
                            Flow(spacing: 5) {
                                ForEach(Self.kinds(for: rowOfFile), id: \.self) { kind in
                                    Chip(title: Self.name(kind), selected: kind == chosen) {
                                        presets[Self.key(rowOfFile)] = kind
                                        choosingKind = nil
                                        // Followed by its symbol, and Google not yet asked about it: asked now.
                                        if Self.followed(kind), !rowOfFile.symbol.isEmpty, answered[rowOfFile.symbol] == nil { ask(rowOfFile.symbol) }
                                    }
                                }
                            }
                            // What it is: the asset types in use and the common ones, to pick with a click (Isaac,
                            // 2026-12-05: stocks, bonds, gold and the rest beside the plain values), or free text.
                            Flow(spacing: 5) {
                                ForEach(assetTypeChoices, id: \.self) { type in
                                    Chip(title: type, selected: (assetTypes[Self.key(rowOfFile)] ?? "").caseInsensitiveCompare(type) == .orderedSame) {
                                        assetTypes[Self.key(rowOfFile)] = type
                                    }
                                }
                            }
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Text("Asset type").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                                Field(label: "", text: Binding(get: { assetTypes[Self.key(rowOfFile)] ?? "" },
                                                               set: { assetTypes[Self.key(rowOfFile)] = $0 }),
                                      prompt: "As its kind gives, or your own word")
                                    .frame(maxWidth: 260)
                            }
                        } else if let typed = assetTypes[Self.key(rowOfFile)], !typed.trimmingCharacters(in: .whitespaces).isEmpty {
                            Text("Asset type: \(typed)").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                        }
                    }
                    .padding(.top, 2)
                }
                // A bond's or a deposit's terms: for a new one of that kind, and for one the app has that the file knows better.
                if let rowOfFile, proposal.change != .gone,
                   proposal.change == .add ? (chosen == .bond || chosen == .deposit) : rowOfFile.bond {
                    bondLine(rowOfFile)
                }
                if proposal.change == .add, let rowOfFile, rowOfFile.symbol.isEmpty, Self.followed(presets[Self.key(rowOfFile)]) {
                    // To be followed by a symbol the file does not give: asked for here.
                    symbolFix(rowOfFile)
                }
                if proposal.change == .add, let rowOfFile, !rowOfFile.symbol.isEmpty {
                    let known = answered[rowOfFile.symbol]
                    if Self.followed(chosen), known == nil, asking > 0 {
                        Text("Asking Google whether it has a price for this").font(.ui(size: 12)).foregroundStyle(Ink.faint)
                    } else if known == false, chosen == .plain || Self.followed(presets[Self.key(rowOfFile)]) {
                        // Not Google's symbol for it: the user may know the right one (Isaac, 2026-12-05).
                        symbolFix(rowOfFile)
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 12)
    }

    /// Asks Google about one symbol, when the user chooses to follow a row that was not asked about.
    private func ask(_ symbol: String) {
        asking += 1
        Task {
            let found = try? await model.checkSymbol(symbol)
            if let found { answered[symbol] = found.price != nil }
            asking -= 1
        }
    }

    /// For a row whose symbol Google has no price for: why, and a place to type the one Google knows it by.
    private func symbolFix(_ row: FileRow) -> some View {
        let key = Self.key(row)
        return VStack(alignment: .leading, spacing: 6) {
            Text(row.symbol.isEmpty
                 ? "The file gives no symbol for it. With its symbol on Google Finance its price is followed; until then it comes in as a plain value at the file's price."
                 : "Google Finance has no price for \(row.symbol), so it comes in as a plain value at the file's price. If it trades outside the US, Google wants its exchange first, as in LON:VOD.")
                .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Field(label: "", text: Binding(get: { symbolText[key] ?? "" }, set: { symbolText[key] = $0 }),
                      prompt: "Its symbol on Google Finance", uppercase: true, onSubmit: { lookUp(row) })
                    .frame(maxWidth: 240)
                Button("Look up") { lookUp(row) }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    .disabled((symbolText[key] ?? "").trimmingCharacters(in: .whitespaces).isEmpty || asking > 0)
            }
            if let note = symbolNote[key] {
                Text(note).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.top, 2)
    }

    /// Looks the typed symbol up. Found, the row takes it and is followed by it; not found, the row says so and stays
    /// a plain value.
    private func lookUp(_ row: FileRow) {
        let key = Self.key(row)
        let typed = (symbolText[key] ?? "").trimmingCharacters(in: .whitespaces).uppercased()
        guard !typed.isEmpty, asking == 0 else { return }
        symbolNote[key] = nil
        asking += 1
        Task {
            let found = try? await model.checkSymbol(typed)
            asking -= 1
            guard let found else {
                symbolNote[key] = "Google could not be asked just now. Try again in a moment."
                return
            }
            guard found.price != nil else {
                answered[typed] = false
                symbolNote[key] = "Google Finance has no price for \(typed) either."
                return
            }
            // As Google spells it (it may put the exchange the other way round), for every row of this holding.
            let symbol = found.symbol.isEmpty ? typed : found.symbol
            answered[symbol] = true
            guard var read = base else { return }
            // Every row of this holding: by its symbol, or by its name where the file gave no symbol.
            for index in read.positions.indices where Self.key(read.positions[index]) == key {
                read.positions[index].symbol = symbol
                read.positions[index].label = symbol
            }
            base = read
            presets[symbol] = Self.followedKind(read.positions.first { $0.symbol == symbol })
            if let typedType = assetTypes[key] { assetTypes[symbol] = typedType }
            symbolText[key] = nil
            settleChanges()
        }
    }

    /// How much of a holding is held, as typed: more than the transactions come to leaves the rest as a lot without
    /// a day; fewer takes the oldest away.
    private func sayHeld(_ key: String) {
        guard let typed = heldText[key], let quantity = Double(typed.replacingOccurrences(of: ",", with: "").trimmingCharacters(in: .whitespaces)),
              quantity > 0 else { return }
        heldNow[key] = quantity
        heldText[key] = nil
        settleChanges()
    }

    /// What a row of the file is known by in `presets`.
    static func key(_ row: FileRow) -> String {
        row.symbol.isEmpty ? row.name : row.symbol
    }

    /// The kind a proposal's new holding comes in as: what the user said, else what the row reads as; and one read
    /// as followed by its symbol that Google has no price for is a plain value.
    private func kind(of proposal: ImportProposal) -> ImportPreset? {
        guard let extract, let at = proposal.position, extract.positions.indices.contains(Int(at)) else { return nil }
        let row = extract.positions[Int(at)]
        let unknown = answered[row.symbol] == false
        // Followed by a symbol Google has no price for is not possible, whoever asked for it: a plain value, and
        // the row asks for the right symbol.
        // Nor by no symbol at all: a plain value until one is given.
        if let said = presets[Self.key(row)] { return Self.followed(said) && (unknown || row.symbol.isEmpty) ? .plain : said }
        let read = importPreset(row: row)
        return Self.followed(read) && unknown ? .plain : read
    }

    /// The asset type typed for a proposal's new holding, if any.
    private func typedAssetType(of proposal: ImportProposal) -> String? {
        guard let extract, let at = proposal.position, extract.positions.indices.contains(Int(at)) else { return nil }
        let typed = assetTypes[Self.key(extract.positions[Int(at)])]?.trimmingCharacters(in: .whitespaces) ?? ""
        return typed.isEmpty ? nil : typed
    }

    /// Asset types to pick from: the common ones, and whatever the portfolio already uses.
    private var assetTypeChoices: [String] {
        var out = ["Stocks", "Funds", "Bonds", "Crypto", "Gold", "Cash", "Real estate", "Private equity"]
        for type in view.holdings.map(\.assetType) where !type.isEmpty && !out.contains(where: { $0.caseInsensitiveCompare(type) == .orderedSame }) {
            out.append(type)
        }
        return out
    }

    /// The kinds a row can come in as: every preset the editor has that a file's row can be. Followed by a symbol
    /// only with one; an amount with no quantity is money held or money owed.
    static func kinds(for row: FileRow) -> [ImportPreset] {
        if row.quantity == nil { return [.bank, .debt, .mortgage, .realEstate, .personal, .privateFund] }
        // Followed by a symbol also where the file gives none (Isaac, 2026-12-05: not only the plain values): the
        // row then asks for the symbol.
        return [.market, .bondFund, .plain, .bond, .moneyMarket, .deposit, .bank, .realEstate, .privateFund, .personal, .debt, .mortgage]
    }

    /// As the editor names its presets.
    /// The kinds whose price is Google's, by the symbol: a share, or a fund of bonds (Isaac, 2026-12-06).
    static func followed(_ preset: ImportPreset?) -> Bool { preset == .market || preset == .bondFund }

    /// What a row is followed as once its symbol is known to Google: a fund of bonds stays one.
    static func followedKind(_ row: FileRow?) -> ImportPreset {
        row.map { importPreset(row: $0) } == .bondFund ? .bondFund : .market
    }

    static func name(_ preset: ImportPreset) -> String {
        switch preset {
        case .market: "Market price, by its symbol"
        case .bondFund: "Bond fund or ETF, by its symbol"
        case .plain: "Plain value"
        case .bond: "Bond or bill"
        case .moneyMarket: "Money market fund"
        case .bank: "Bank account"
        case .deposit: "Deposit or CD"
        case .realEstate: "Real estate"
        case .privateFund: "Private fund"
        case .personal: "Personal item"
        case .debt: "Debt"
        case .mortgage: "Mortgage"
        }
    }

    /// A bond's terms on its row: what its description gave, to be corrected or filled in. With a day it matures
    /// the holding comes in as a bond; without, as a plain value to be completed later.
    private func bondLine(_ row: FileRow) -> some View {
        let key = row.symbol.isEmpty ? row.name : row.symbol
        let typed = bondText[key] ?? BondText(maturity: row.maturity.map(Dates.show) ?? "",
                                              coupon: row.coupon.map { $0.formatted(.number.precision(.fractionLength(0...4))) } ?? "")
        let maturity = Binding(get: { typed.maturity }, set: { bondText[key] = BondText(maturity: $0, coupon: typed.coupon) })
        let coupon = Binding(get: { typed.coupon }, set: { bondText[key] = BondText(maturity: typed.maturity, coupon: $0) })
        return HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text("Bond. Matures").font(.ui(size: 12)).foregroundStyle(Ink.muted)
            Field(label: "", text: maturity, prompt: Dates.show("2030-05-15"), monospaced: true, onSubmit: { sayTerms(key) }).frame(width: 120)
            Text("coupon").font(.ui(size: 12)).foregroundStyle(Ink.muted)
            Field(label: "", text: coupon, prompt: "none", monospaced: true, onSubmit: { sayTerms(key) }).frame(width: 70)
            Text("% a year").font(.ui(size: 12)).foregroundStyle(Ink.muted)
            if bondText[key] != nil {
                Button("Use") { sayTerms(key) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
            }
            if row.maturity == nil, bondText[key] == nil {
                Text("Without a date it comes in as a plain value.").font(.ui(size: 12)).foregroundStyle(Ink.faint)
            }
        }
        .padding(.top, 2)
    }

    /// Takes what was typed for a bond into the file as read, and works the changes out again.
    private func sayTerms(_ key: String) {
        guard let typed = bondText[key], var read = base else { return }
        let maturity = typed.maturity.trimmingCharacters(in: .whitespaces)
        let day = maturity.isEmpty ? nil : Dates.normal(maturity)
        if !maturity.isEmpty, day == nil {
            problem = "\(maturity) is not a date. Write it like \(Dates.show("2030-05-15"))."
            return
        }
        problem = nil
        let coupon = Double(typed.coupon.replacingOccurrences(of: "%", with: "").trimmingCharacters(in: .whitespaces))
        for index in read.positions.indices where (read.positions[index].symbol.isEmpty ? read.positions[index].name : read.positions[index].symbol) == key {
            read.positions[index].maturity = day
            read.positions[index].coupon = coupon
        }
        base = read
        bondText[key] = nil
        settleChanges()
    }

    /// A proposal's lots as lines: "10 bought 2020-01-02 for 1,000". None when its rows have no days.
    private func lots(of proposal: ImportProposal) -> [String] {
        guard let extract, let at = proposal.position, extract.positions.indices.contains(Int(at)) else { return [] }
        let first = extract.positions[Int(at)]
        return extract.positions
            .filter { $0.symbol == first.symbol && $0.name == first.name && $0.bought != nil }
            .sorted { ($0.bought ?? "") < ($1.bought ?? "") }
            .map { row in
                let cost = row.cost.map { " for " + Self.cents($0) } ?? ""
                return "\(Self.plain(row.quantity ?? 0)) bought \(Dates.show(row.bought ?? ""))\(cost)"
            }
    }

    static func words(_ proposal: ImportProposal) -> String {
        let figure: (Double?) -> String = { $0.map { $0.formatted(.number.precision(.fractionLength(0...6))) } ?? "–" }
        switch proposal.change {
        case .add: return "New in the app" + (proposal.to.map { ": \(figure($0))" } ?? "")
        case .addHere: return "In the app, and not yet in this account: \(figure(proposal.to))"
        case .more: return "\(figure(proposal.from)) in the app, \(figure(proposal.to)) in the file: a lot for the difference"
        case .less: return "\(figure(proposal.from)) in the app, \(figure(proposal.to)) in the file"
        case .gone: return "\(figure(proposal.from)) in the app, none in the file"
        case .setValue:
            let money: (Double?) -> String = { $0.map { Self.cents($0) } ?? "–" }
            return "Worth \(money(proposal.from)) in the app, \(money(proposal.to)) in the file: its price is brought up to date"
        case .bond: return "\(figure(proposal.to)) in both: recorded as a bond"
        case .lots: return "\(figure(proposal.from)) in the app, \(figure(proposal.to)) in the file, lot by lot"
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
        headway = 0
        Task {
            do {
                // One reading of the history at the end, not one after every change.
                try await model.together {
                    // A new account has to be there before a lot can be put in it.
                    if !view.accounts.contains(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) {
                        try await patiently("Adding the account \(name)") { _ in
                            if model.view?.accounts.contains(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) != true {
                                try await model.addAccount(name: name, owner: "", taxTreatment: "")
                            }
                        }
                    }
                    for (done, index) in chosen.enumerated() {
                        let proposal = proposals[index]
                        try await patiently("\(done + 1) of \(chosen.count): \(proposal.title)") { again in
                            // After a pause the change may have been written with its answer lost: look before doing it twice.
                            if again { try await model.reread() }
                            // Against the portfolio as it is now: each change is written before the next is worked out.
                            guard let now = model.view else { return }
                            let steps = importSteps(view: now, account: name, extract: extract, proposal: proposal,
                                                    preset: kind(of: proposal), assetType: typedAssetType(of: proposal),
                                                    statement: statement)
                            try await carryOut(steps)
                        }
                        taken += 1
                        headway = Double(done + 1) / Double(max(chosen.count, 1)) * (withIncome && !extract.payments.isEmpty ? 0.7 : 1)
                        // Google allows a user about sixty requests a minute and each change is three or four: `turn`
                        // keeps to twelve changes in any minute, which stays inside.
                        if done + 1 < chosen.count {
                            await turn()
                        }
                    }
                    // The income, against the portfolio as the changes left it.
                    if withIncome, !extract.payments.isEmpty {
                        try await model.reread()
                        if let now = model.view {
                            let found = importIncome(view: now, account: name, extract: extract)
                            recorded.leftOut = Int(found.leftOut)
                            for (done, income) in found.holdings.enumerated() {
                                await turn()
                                try await patiently("Income, \(done + 1) of \(found.holdings.count): \(income.title)") { _ in
                                    // The whole list of the holding's payments is written: doing it twice changes nothing.
                                    try await model.saveDistributions(holdingId: income.holdingId, payments: income.payments)
                                    if let dividend = income.dividend {
                                        var changes = HoldingChanges()
                                        changes.dividend = dividend
                                        changes.payMonths = income.payMonths
                                        try await model.saveHolding(id: income.holdingId, changes: changes, lotEdits: [], newLots: [], deleted: [])
                                    }
                                    // Cash that pays every month: a yearly rate from its latest month (Isaac, 2026-12-06).
                                    if let rate = income.yieldPct {
                                        var changes = HoldingChanges()
                                        changes.yieldPct = rate
                                        try await model.saveHolding(id: income.holdingId, changes: changes, lotEdits: [], newLots: [], deleted: [])
                                    }
                                }
                                recorded.payments += Int(income.added)
                                headway = 0.7 + 0.3 * Double(done + 1) / Double(max(found.holdings.count, 1))
                                recorded.holdings += 1
                            }
                        }
                    }
                    try await patiently("Keeping this setup for next time") { _ in try await keepSetup() }
                }
                stage = .done
            } catch {
                problem = "It stopped after \(taken) change\(taken == 1 ? "" : "s"): \(plainWords(error)) Nothing is lost: import the same file again and only what is left will be offered."
                stage = .done
            }
        }
    }

    /// How many changes, or symbols asked about, go to Google in any one minute, and the least seconds between two.
    /// It was a fixed wait between every two (six seconds at first, then 3.6); Isaac asked whether that was "too
    /// conservative" (2026-12-06). Google counts by the minute, so a short import need not wait at all: the first
    /// twelve go a second apart, and only a longer one waits for the minute to move on. The count per minute is
    /// what it was.
    private static let perMinute = 12
    private static let leastGap = 1.0

    /// Waits until the next change may go, and counts it.
    private func turn() async {
        let now = Date()
        paced.removeAll { now.timeIntervalSince($0) >= 60 }
        var wait = paced.last.map { max(0, Self.leastGap - now.timeIntervalSince($0)) } ?? 0
        if paced.count >= Self.perMinute {
            wait = max(wait, 60.5 - now.timeIntervalSince(paced[paced.count - Self.perMinute]))
        }
        if wait > 0 { try? await Task.sleep(for: .seconds(wait)) }
        paced.append(Date())
    }

    /// Does a piece of the work, and when Google says it has been asked too often in a minute, waits a full minute
    /// (the limit is counted by the minute) and does it again, up to five times. `again` is true on every go after the first.
    private func patiently(_ what: String, _ work: (_ again: Bool) async throws -> Void) async throws {
        var goes = 0
        while true {
            progress = what
            do {
                return try await work(goes > 0)
            } catch CoffeeCanError.RateLimited where goes < 5 {
                goes += 1
                for left in stride(from: 65, to: 0, by: -5) {
                    progress = "\(what). Google allows only so many requests a minute: going on in \(left) seconds"
                    try await Task.sleep(for: .seconds(5))
                }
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
                // Not twice: it may be there from a go whose answer was lost.
                if model.view?.holdings.contains(where: { $0.key.caseInsensitiveCompare(new.key) == .orderedSame }) != true {
                    try await model.addHolding(new, lots: lots)
                }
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
            case .makeBond(let id, let terms, let price):
                // A plain value becomes a bond: its terms, its kind, and its price for a hundred of face.
                holding = id
                valued = id
                changes.bond = terms
                changes.assetType = "Bonds"
                if let price { changes.price = .manual(price) }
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
        try await model.saveImportSetup(ImportSetup(account: accountName, mapping: mapping))
        // The tables of transactions read beside it, where the user said something of them that the headings
        // alone would not give back: what a word means, a symbol, which way round the dates are.
        for other in otherActivity where !other.mapping.actions.isEmpty || !other.mapping.aliases.isEmpty || other.mapping.dayFirst != nil {
            var kept = other.mapping
            kept.headings = importHeadings(table: other.table, header: kept.header)
            await turn()
            try await model.saveImportSetup(ImportSetup(account: accountName, mapping: kept))
        }
    }

    private func finish() {
        stage = .working
        Task {
            do { try await keepSetup() } catch { problem = plainWords(error) }
            stage = .done
        }
    }

    /// While the changes are written: the coin into the can, over and over, with what is being done under it.
    private var workingStep: some View {
        // Room between the can, the heading, the bar and the words (Isaac, 2026-12-08: they stood too close).
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            CoinDrop(size: Device.phone ? 170 : 180)
            Text("Importing into \(accountName)").font(.ui(size: 20, weight: .semibold)).foregroundStyle(Ink.text)
                .multilineTextAlignment(.center)
                .padding(.top, 34).padding(.bottom, 26)
            GeometryReader { room in
                ZStack(alignment: .leading) {
                    Capsule().fill(Ink.line)
                    Capsule().fill(Ink.accent).frame(width: max(6, room.size.width * headway))
                }
            }
            .frame(width: 220, height: 5)
            .animation(.easeOut(duration: 0.4), value: headway)
            .padding(.bottom, 20)
            Text(progress).font(.body14).foregroundStyle(Ink.muted).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true).frame(minHeight: 38, alignment: .top)
            // A little more under than over: the can sits just above the middle.
            Spacer(minLength: 0)
            Spacer(minLength: 0).frame(maxHeight: 60)
        }
        .frame(maxWidth: .infinity)
    }

    private var doneStep: some View {
        VStack(alignment: .leading, spacing: 14) {
            BrandMark(size: Device.phone ? 72 : 84)
            // One line for what was done: the changes, the payments, or both (Isaac, 2026-12-05: it said nothing
            // was changed beside 59 payments, and what was left out need not be said).
            let changes = taken == 0 ? nil : "\(taken) change\(taken == 1 ? "" : "s") made"
            let payments = recorded.payments == 0 ? nil : "\(recorded.payments) payment\(recorded.payments == 1 ? "" : "s") of income recorded"
            Text([changes, payments].compactMap { $0 }.joined(separator: " and ").isEmpty
                 ? "Nothing was changed."
                 : [changes, payments].compactMap { $0 }.joined(separator: " and ") + " in \(accountName).")
                .font(.ui(size: 17, weight: .medium)).foregroundStyle(Ink.text)
            Text("The next file with the same columns for this account will be read the same way.")
                .font(.body13).foregroundStyle(Ink.muted)
            if mapping?.kind == .holdings, mapping?.columns.contains(where: { $0.field == .symbol || $0.field == .name }) == true,
               lotsMissing, activity.isEmpty {
                // After positions that came without their days: a second step, for those who want it.
                VStack(alignment: .leading, spacing: 8) {
                    Text("Next, if you want it: the transactions").font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                    Text("Some holdings came in without a date of purchase. Import the account again with its transactions beside the positions, and each holding gets the dates and costs of its purchases: returns then count from the day each lot was bought.")
                        .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true).frame(maxWidth: 620, alignment: .leading)
                    Button("Import with transactions") { again(lots: false) }.buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10)
                }
                .padding(.top, 10)
            }
            // Another account's files, or more of this one's, without going back through the top bar (Isaac,
            // 2026-12-05). The first screen comes up with this account picked, to be changed there.
            HStack(spacing: 14) {
                Button("Done", action: close).buttonStyle(PrimaryButtonStyle())
                Button("Import more files") { again(lots: false) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
            }
        }
    }

    /// Back to the start for more files of the same account.
    private func again(lots: Bool) {
        forLots = lots
        positionsTable = nil
        positionsName = ""
        shownActivity = nil
        bankInTransactions = false
        activity = []
        activityNames = []
        instruments = []
        otherActivity = []
        statement = ""
        bondText = [:]
        saidDayFirst = nil
        attached = []
        lotsSaid = [:]
        drafts = [:]
        entered = [:]
        draftNote = [:]
        base = nil
        table = nil
        mapping = nil
        more = []
        fileName = ""
        proposals = []
        extract = nil
        ticked = []
        presets = [:]
        symbolText = [:]
        symbolNote = [:]
        assetTypes = [:]
        taken = 0
        aliasText = [:]
        hints = [:]
        accountsFound = []
        allAccounts = nil
        pickedAccount = nil
        heldNow = [:]
        heldText = [:]
        withIncome = true
        recorded = (0, 0, 0)
        problem = nil
        givenFiles = []
        report = nil
        reportNote = ""
        stage = .file
    }

    private func label(_ text: String) -> some View {
        Text(text).font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text)
    }

    // MARK: A file the import does not read

    /// A file's copy with every name, symbol, account and figure replaced (core scrub.rs).
    struct Scrubbed {
        let name: String
        let lines: [String]
        /// How the file was stored, which the copy cannot show.
        let about: String
        let url: URL?
    }

    /// The most lines of a file that go into its copy: the layout is what is wanted, not ten years of rows.
    private static let reportLines = 3000

    /// Makes the copies and shows them. They are written to a folder of the app's own, emptied each time, so that
    /// there is something to attach; nothing leaves the Mac unless the user sends it.
    private func makeReport() {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Import report", isDirectory: true)
        try? FileManager.default.removeItem(at: folder)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // The same seed for every file, so that a symbol in one is the same symbol in another.
        let seed = UInt64.random(in: UInt64.min...UInt64.max)
        // Columns the user has said hold what each row did: their words stand, as the reader goes by them.
        var words: [String] = []
        for (table, mapping) in [(table, mapping)] + activity.map({ (Optional($0.table), Optional($0.mapping)) }) {
            guard let table, let mapping, let header = mapping.header, Int(header) < table.rows.count else { continue }
            for used in mapping.columns where used.field == .action || used.field == .assetType {
                let row = table.rows[Int(header)]
                if Int(used.column) < row.count { words.append(row[Int(used.column)]) }
            }
        }
        report = givenFiles.map { file in
            let text = importScrub(bytes: file.bytes, seed: seed, wordsIn: words)
            var lines = text.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).map(String.init)
            if lines.last == "" { lines.removeLast() }
            var about = importScrubAbout(bytes: file.bytes)
            if lines.count > Self.reportLines {
                lines = Array(lines.prefix(Self.reportLines))
                about += ", the first \(Self.reportLines) here"
            }
            let stem = (file.name as NSString).deletingPathExtension
            let url = folder.appendingPathComponent("\(stem)-scrubbed.csv")
            let written = (try? lines.joined(separator: "\n").write(to: url, atomically: true, encoding: .utf8)) != nil
            return Scrubbed(name: file.name, lines: lines, about: about, url: written ? url : nil)
        }
        reportNote = ""
    }

    /// What goes in the message beside the copies: how the app read the file, and nothing the file held.
    private var reportWords: String {
        var lines = ["The import did not read this as it should.", "", "What went wrong, in a line or two:", "", ""]
        let bundle = Bundle.main
        let version = bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "development"
        let build = bundle.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "-"
        lines.append("Coffee Can \(version) (\(build)), macOS \(ProcessInfo.processInfo.operatingSystemVersionString)")
        for file in report ?? [] { lines.append("\(file.name): \(file.about)") }
        if let table, let mapping {
            let header = mapping.header.map { Int($0) }.flatMap { $0 < table.rows.count ? table.rows[$0] : nil } ?? []
            let columns = mapping.columns.map { used in
                let heading = Int(used.column) < header.count ? header[Int(used.column)] : "column \(used.column + 1)"
                return "\(Self.name(used.field)) = \(heading)"
            }
            lines.append("Read as \(mapping.kind): " + (columns.isEmpty ? "no columns found" : columns.joined(separator: "; ")))
        }
        if let problem { lines.append("The app said: \(problem)") }
        return lines.joined(separator: "\n")
    }

    private func reportStep(_ files: [Scrubbed]) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            Text("Send us how the file is laid out").font(.ui(size: 17, weight: .medium)).foregroundStyle(Ink.text)
            Text("These are copies with every name, symbol, account and figure replaced. Headings, dates and the words for what each row did are as they were. Look through them: nothing leaves this \(Device.name) unless you send it.")
                .font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true).frame(maxWidth: 620, alignment: .leading)
            ForEach(Array(files.enumerated()), id: \.offset) { _, file in
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        label(file.name)
                        Text(file.about).font(.ui(size: 12)).foregroundStyle(Ink.faint)
                    }
                    ScrollView([.vertical, .horizontal]) {
                        LazyVStack(alignment: .leading, spacing: 2) {
                            ForEach(Array(file.lines.enumerated()), id: \.offset) { _, line in
                                Text(line.isEmpty ? " " : line)
                                    .font(.ui(size: 11, design: .monospaced)).foregroundStyle(Ink.text)
                                    .lineLimit(1).fixedSize(horizontal: true, vertical: false)
                            }
                        }
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .scrollIndicators(.visible)
                    .frame(height: min(CGFloat(file.lines.count) * 16 + 24, files.count > 1 ? 170 : 300))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Ink.line, lineWidth: 1))
                }
            }
            if !reportNote.isEmpty {
                Text(reportNote).font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                Button("Write the email") { mailReport(files) }.buttonStyle(PrimaryButtonStyle())
                    .disabled(files.allSatisfy { $0.url == nil })
                #if os(macOS)
                Button("Show the copies in Finder") { revealReport(files) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                    .disabled(files.allSatisfy { $0.url == nil })
                #endif
                Button("Back") { report = nil }.buttonStyle(QuietButtonStyle())
            }
        }
    }

    /// Opens a message to support in the user's mail program with the copies attached. Sending it is theirs to do.
    private func mailReport(_ files: [Scrubbed]) {
        let attached = files.compactMap(\.url)
        #if !os(macOS)
        // The system's sheet, from which Mail takes the copies; the address is said beside it.
        sharing = SharedFiles(files: attached)
        reportNote = "Choose Mail, address it to support@getcoffeecan.com and say what went wrong. Send it when you are ready."
        #else
        guard let service = NSSharingService(named: .composeEmail) else {
            revealReport(files)
            return
        }
        service.recipients = ["support@getcoffeecan.com"]
        service.subject = "A file the import does not read"
        let items: [Any] = [reportWords] + attached
        guard service.canPerform(withItems: items) else {
            revealReport(files)
            return
        }
        service.perform(withItems: items)
        reportNote = "A message is open in your mail program with the copies attached. Say what went wrong, and send it when you are ready."
        #endif
    }

    #if os(macOS)
    private func revealReport(_ files: [Scrubbed]) {
        NSWorkspace.shared.activateFileViewerSelecting(files.compactMap(\.url))
        reportNote = "The copies are in Finder. Attach them to an email to support@getcoffeecan.com and say what went wrong."
    }
    #endif

    /// Opened from a holding's editor with its lot details file already chosen: straight to the columns, the holding
    /// named, its account picked where its lots are all in one.
    private func startFromEditor() {
        guard table == nil, let request = model.lotsRequest else { return }
        model.lotsRequest = nil
        if let known = request.account {
            account = known
            forLots = true
        }
        load(request.files)
        guard table != nil else { return }
        // Its rows are this holding's, whatever the file's title says, unless the file names its holdings itself.
        if mapping?.columns.contains(where: { $0.field == .symbol || $0.field == .name }) == false {
            mapping?.subject = request.holding
        }
        if !accountName.isEmpty { stage = .columns }
    }

    /// A development run can open on a file and a stage, for a look at the screens:
    /// COFFEECAN_IMPORT_FILE=path, COFFEECAN_IMPORT_ACCOUNT=name, COFFEECAN_IMPORT_STAGE=columns|review|take|working|lots|done.
    private func startForDevelopment() {
        let environment = ProcessInfo.processInfo.environment
        guard table == nil else { return }
        newAccount = environment["COFFEECAN_IMPORT_ACCOUNT"] ?? ""
        if view.accounts.contains(where: { $0.name == newAccount }) {
            account = newAccount
            newAccount = ""
        }
        // COFFEECAN_IMPORT_STAGE=lots or done: the second step's first screen, or the last screen that offers it.
        if environment["COFFEECAN_IMPORT_STAGE"] == "lots" { forLots = true }
        // COFFEECAN_IMPORT_REPORT=1 opens the copies of the files given, as "Not reading your file right?" would.
        defer { if environment["COFFEECAN_IMPORT_REPORT"] != nil, !givenFiles.isEmpty { makeReport() } }
        // COFFEECAN_IMPORT_STAGE=working: the screen that stands while the changes are written, with nothing written.
        if environment["COFFEECAN_IMPORT_STAGE"] == "working" {
            progress = "3 of 8: Example Total Market Fund"
            headway = 0.35
            stage = .working
        }
        if environment["COFFEECAN_IMPORT_STAGE"] == "done" {
            mapping = ImportMapping(kind: .holdings, header: 0, columns: [ColumnUse(column: 0, field: .symbol), ColumnUse(column: 1, field: .quantity)],
                                    dayFirst: nil, decimalComma: nil, currency: nil, headings: [])
            taken = 4
            stage = .done
        }
        // COFFEECAN_IMPORT_TX=paths gives files in the Transactions box; COFFEECAN_IMPORT_FILE in the Positions box.
        if let given = environment["COFFEECAN_IMPORT_TX"] {
            give(given.split(separator: ":").map { URL(fileURLWithPath: String($0)) }, asTransactions: true)
        }
        if let path = environment["COFFEECAN_IMPORT_FILE"] {
            // Several paths, with colons between them, are several files given together.
            load(path.split(separator: ":").map { URL(fileURLWithPath: String($0)) })
        } else if environment["COFFEECAN_IMPORT_TX"] == nil {
            return
        }
        guard let table, let mapping else { return }
        column = 0
        switch environment["COFFEECAN_IMPORT_STAGE"] {
        case "columns": stage = .columns
        case "review":
            review(reading(table, mapping))
            // COFFEECAN_IMPORT_LOTS=paths gives lot details beside the positions, as if dropped on the list of changes.
            if let lots = environment["COFFEECAN_IMPORT_LOTS"] {
                attach(lots.split(separator: ":").map { URL(fileURLWithPath: String($0)) })
            }
        // Takes what is ticked without being asked (the dev sheet only: a development run is never the user's own).
        case "take":
            review(reading(table, mapping))
            take()
        default: break
        }
    }
}

/// The files of one drop, gathered as each says where it is.
private final class Dropped: @unchecked Sendable {
    private let lock = NSLock()
    private var found: [URL] = []

    func add(_ url: URL) {
        lock.lock()
        found.append(url)
        lock.unlock()
    }

    var urls: [URL] {
        lock.lock()
        defer { lock.unlock() }
        return found
    }
}

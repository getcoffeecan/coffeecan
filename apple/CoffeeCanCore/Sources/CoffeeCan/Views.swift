import AppKit
import Charts
import CoffeeCanCore
import SwiftUI

// MARK: Root

struct RootView: View {
    @StateObject private var model = AppModel()
    @StateObject private var lock = AppLock()

    var body: some View {
        ZStack {
            Ink.background.ignoresSafeArea()
            // Kept in place while locked, so nothing typed is lost; only
            // hidden and out of reach.
            Group {
            switch model.stage {
            case .signedOut, .signingIn:
                SignInView()
            case .finding:
                Centered { Text("Looking for your spreadsheet").font(.body14).foregroundStyle(Ink.muted) }
            case .needsSpreadsheet:
                CreateSpreadsheetView()
            case .choosing(let sheets):
                ChooseSpreadsheetView(sheets: sheets)
            case .ready:
                PortfolioScreen()
            }
            }
            .opacity(lock.locked ? 0 : 1)
            .disabled(lock.locked)
            if lock.locked { LockView() }
        }
        .environmentObject(model)
        .environmentObject(lock)
        .frame(minWidth: 1000, minHeight: 620)
        .preferredColorScheme(nil)
        .onAppear { model.start() }
    }
}

/// A narrow column in the middle of the window, for sign-in and setup.
struct Centered<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 22) { content }
            .frame(maxWidth: 420)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .padding(40)
    }
}

// MARK: Sign-in and setup

struct SignInView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Centered {
            Text("Coffee Can")
                .font(.system(size: 40, weight: .semibold))
                .tracking(-1)
                .foregroundStyle(Ink.text)
            Text("A private net worth tracker. Everything you enter lives in a spreadsheet in your own Google Drive. There is no Coffee Can server, and nobody but you can see what you own.")
                .font(.system(size: 15))
                .lineSpacing(3)
                .multilineTextAlignment(.center)
                .foregroundStyle(Ink.muted)
            Button(model.stage == .signingIn ? "Waiting for your browser" : "Sign in with Google") { model.signIn() }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(model.stage == .signingIn)
                .padding(.top, 4)
            Text("One permission is requested: to use the spreadsheet Coffee Can creates. It cannot see anything else in your Drive.")
                .font(.system(size: 12))
                .lineSpacing(2)
                .multilineTextAlignment(.center)
                .foregroundStyle(Ink.faint)
            if let problem = model.problem {
                Text(problem).font(.body13).multilineTextAlignment(.center).foregroundStyle(Ink.alert)
            }
        }
    }
}

let commonCurrencies = ["USD", "EUR", "GBP", "CAD", "AUD", "CHF", "JPY", "AED", "SGD", "INR"]

/// Every currency code offered when one is typed.
let allCurrencies = [
    "AED", "AFN", "ALL", "AMD", "ANG", "AOA", "ARS", "AUD", "AWG", "AZN", "BAM", "BBD", "BDT", "BGN", "BHD", "BIF",
    "BMD", "BND", "BOB", "BRL", "BSD", "BTN", "BWP", "BYN", "BZD", "CAD", "CDF", "CHF", "CLP", "CNY", "COP", "CRC",
    "CUP", "CVE", "CZK", "DJF", "DKK", "DOP", "DZD", "EGP", "ERN", "ETB", "EUR", "FJD", "FKP", "GBP", "GEL", "GHS",
    "GIP", "GMD", "GNF", "GTQ", "GYD", "HKD", "HNL", "HTG", "HUF", "IDR", "ILS", "INR", "IQD", "IRR", "ISK", "JMD",
    "JOD", "JPY", "KES", "KGS", "KHR", "KMF", "KRW", "KWD", "KYD", "KZT", "LAK", "LBP", "LKR", "LRD", "LSL", "LYD",
    "MAD", "MDL", "MGA", "MKD", "MMK", "MNT", "MOP", "MRU", "MUR", "MVR", "MWK", "MXN", "MYR", "MZN", "NAD", "NGN",
    "NIO", "NOK", "NPR", "NZD", "OMR", "PAB", "PEN", "PGK", "PHP", "PKR", "PLN", "PYG", "QAR", "RON", "RSD", "RUB",
    "RWF", "SAR", "SBD", "SCR", "SDG", "SEK", "SGD", "SHP", "SLE", "SOS", "SRD", "SSP", "STN", "SYP", "SZL", "THB",
    "TJS", "TMT", "TND", "TOP", "TRY", "TTD", "TWD", "TZS", "UAH", "UGX", "USD", "UYU", "UZS", "VES", "VND", "VUV",
    "WST", "XAF", "XCD", "XOF", "XPF", "YER", "ZAR", "ZMW", "ZWL",
]

struct CreateSpreadsheetView: View {
    @EnvironmentObject private var model: AppModel
    @State private var currency = Locale.current.currency?.identifier ?? "USD"
    @State private var name = "Coffee Can"

    private var choices: [String] {
        commonCurrencies.contains(currency) ? commonCurrencies : [currency] + commonCurrencies
    }

    var body: some View {
        Centered {
            Text(model.canGoBack ? "New spreadsheet" : "Create your spreadsheet")
                .font(.system(size: 30, weight: .semibold))
                .tracking(-0.6)
                .foregroundStyle(Ink.text)
            Text(model.canGoBack
                ? "Coffee Can will add another spreadsheet to your Google Drive and open it. The one you have now stays as it is, and you can switch back to it at any time."
                : "Coffee Can will add a spreadsheet to your Google Drive and keep everything there. You can open and edit it in Google Sheets whenever you like.")
                .font(.system(size: 15))
                .lineSpacing(3)
                .multilineTextAlignment(.center)
                .foregroundStyle(Ink.muted)
            Field(label: "Name", text: $name, prompt: "Coffee Can")
                .frame(maxWidth: 330)
            VStack(spacing: 10) {
                Eyebrow("Show amounts in")
                Flow(spacing: 6) {
                    ForEach(choices, id: \.self) { code in
                        Chip(title: code, selected: code == currency) { currency = code }
                    }
                }
                .frame(maxWidth: 330)
            }
            Button(model.working ? "Creating" : "Create spreadsheet") {
                model.createSpreadsheet(title: name, currency: currency)
            }
            .buttonStyle(PrimaryButtonStyle())
            .disabled(model.working)
            if let problem = model.problem {
                Text(problem).font(.body13).multilineTextAlignment(.center).foregroundStyle(Ink.alert)
            }
            if model.canGoBack {
                Button("Back") { model.backToPortfolio() }
                    .buttonStyle(QuietButtonStyle())
                    .disabled(model.working)
            } else {
                AccountLine()
            }
        }
    }
}

struct ChooseSpreadsheetView: View {
    @EnvironmentObject private var model: AppModel
    let sheets: [SpreadsheetRef]

    var body: some View {
        Centered {
            Text("Which spreadsheet?")
                .font(.system(size: 30, weight: .semibold))
                .tracking(-0.6)
                .foregroundStyle(Ink.text)
            Text(sheets.count == 1
                ? "This is the only Coffee Can spreadsheet in your Drive."
                : "These are the Coffee Can spreadsheets in your Drive. The most recently changed is first.")
                .font(.system(size: 15))
                .multilineTextAlignment(.center)
                .foregroundStyle(Ink.muted)
            VStack(spacing: 4) {
                ForEach(sheets, id: \.id) { sheet in
                    let current = sheet.id == model.spreadsheet?.id
                    Button((sheet.name.isEmpty ? sheet.id : sheet.name) + (current ? "  ·  open now" : "")) {
                        model.open(sheet)
                    }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                }
            }
            Button("New spreadsheet") { model.startNewSpreadsheet() }
                .buttonStyle(QuietButtonStyle())
            if model.canGoBack {
                Button("Back") { model.backToPortfolio() }.buttonStyle(QuietButtonStyle())
            } else {
                AccountLine()
            }
        }
    }
}

struct AccountLine: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: 2) {
            Text(model.account ?? "Signed in").font(.system(size: 12)).foregroundStyle(Ink.faint)
            Button("Sign out") { model.signOut() }.buttonStyle(QuietButtonStyle())
        }
    }
}

// MARK: Portfolio

enum Grouping: String, CaseIterable, Identifiable {
    case type = "Asset type"
    case subtype = "Subtype"
    case theme = "Theme"
    case account = "Account"
    case owner = "Owner"
    case tax = "Tax"

    var id: String { rawValue }

    func lines(in view: PortfolioView) -> [Line] {
        switch self {
        case .type: view.byType
        case .subtype: view.bySubtype
        case .theme: view.byTheme
        case .account: view.byAccount
        case .owner: view.byOwner
        case .tax: view.byTax
        }
    }

    /// True for the groupings that split a holding across lines: Apple held
    /// at two brokers appears under each with its share.
    var splitsHoldings: Bool {
        switch self {
        case .account, .owner, .tax: true
        default: false
        }
    }

    func label(of holding: HoldingView) -> String {
        switch self {
        case .type: holding.assetType
        case .subtype: holding.subtype
        default: holding.theme
        }
    }

    func label(of position: Position) -> String {
        switch self {
        case .account: position.account
        case .owner: position.owner
        default: position.taxTreatment
        }
    }

    /// What to call the line for things that have no label.
    var unlabelled: String {
        switch self {
        case .account, .tax: "Not in an account"
        case .owner: "No owner set"
        default: "Unlabelled"
        }
    }
}

/// Widths of the three figure columns, shared by header and rows.
private enum Column {
    static let value: CGFloat = 120
    static let gain: CGFloat = 160
    static let today: CGFloat = 180
}

struct PortfolioScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var grouping = Grouping.type
    @State private var expanded: Set<String> = []
    @State private var editing: EditorTarget?
    @State private var showingAccount = false
    @State private var showingNotices = false
    @State private var range = ChartRange.year
    /// The owner the whole screen is narrowed to, or nil for everyone.
    @State private var owner: String?
    @State private var showingAccounts = false
    @State private var section = AppSection.overview
    /// Counts clicks beside the holding editor, which asks before it closes.
    @State private var closeRequests = 0

    var body: some View {
        ZStack(alignment: .trailing) {
            HStack(spacing: 0) {
                Sidebar(section: $section, owner: $owner, showingAccount: $showingAccount) {
                    showingAccount = false
                    showingAccounts = true
                }
                .zIndex(2)
                Rectangle().fill(Ink.line).frame(width: 1).ignoresSafeArea()
                page
            }

            if let target = editing {
                Ink.text.opacity(0.12)
                    .ignoresSafeArea()
                    .onTapGesture { closeRequests += 1 }
                    .transition(.opacity)
                HoldingEditor(target: target, closeRequests: closeRequests) { editing = nil }
                    .id(target.id)
                    .transition(.move(edge: .trailing))
            }
            if showingAccounts {
                Ink.text.opacity(0.12)
                    .ignoresSafeArea()
                    .onTapGesture { showingAccounts = false }
                    .transition(.opacity)
                AccountsEditor { showingAccounts = false }
                    .transition(.move(edge: .trailing))
            }
        }
        .animation(.snappy(duration: 0.22), value: editing?.id)
        .animation(.snappy(duration: 0.22), value: showingAccounts)
        .onChange(of: model.view?.owners ?? []) { _, owners in
            // The owner being shown may have been renamed or emptied.
            if let owner, !owners.contains(owner) { self.owner = nil }
        }
        .onAppear {
            switch ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] {
            case "add", "bank", "deposit", "fund": editing = .new
            case "edit": editing = model.view?.holdings.first.map(EditorTarget.existing)
            case "property": editing = model.view?.holdings.first { $0.assetType == "Real estate" }.map(EditorTarget.existing)
            case "debt": editing = model.view?.holdings.first { $0.debt }.map(EditorTarget.existing)
            case "plaindebt": editing = model.view?.holdings.first { $0.debt && $0.securedBy == nil && $0.subtype != "Mortgage" }.map(EditorTarget.existing)
            case "bond": editing = model.view?.holdings.first { $0.bond != nil }.map(EditorTarget.existing)
            case "gold": editing = model.view?.holdings.first { $0.key == goldSymbol }.map(EditorTarget.existing)
            case "account": showingAccount = true
            case "accounts": showingAccounts = true
            case "owner": owner = model.view?.owners.first
            case "byaccount": grouping = .account
            case "composition", "nested", "targets", "targetsedit": section = .composition
            case "performance", "performanceopen", "performancelots": section = .performance
            case "income": section = .income
            case "taxes": section = .taxes
            case "closed": section = .closed
            case "private": section = .privateFunds
            case "privatefund": editing = model.view?.holdings.first { $0.commitment != nil }.map(EditorTarget.existing)
            case "review": section = .review
            case "settings": section = .settings
            case "stock": editing = model.view?.holdings.first { $0.priceSource == "ticker" && $0.key != goldSymbol && $0.assetType == "Stocks" }.map(EditorTarget.existing)
            case "new": model.startNewSpreadsheet()
            case "switch": model.findSpreadsheet(alwaysChoose: true)
            default: break
            }
        }
        // Development only: start with every group open, to check the rows.
        .onChange(of: model.view == nil, initial: true) {
            let show = ProcessInfo.processInfo.environment["COFFEECAN_SHOW"]
            if show == "open" {
                expanded = Set((model.view?.byType ?? []).map { "\(Grouping.type.rawValue)/\($0.label)" })
            }
            if show == "byaccount" {
                expanded = Set((model.view?.byAccount ?? []).map { "\(Grouping.account.rawValue)/\($0.label)" })
            }
            if show == "owner", owner == nil {
                owner = model.view?.owners.first
            }
        }
    }

    /// The part of the window to the right of the sidebar.
    private var page: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                TopBar(add: { editing = .new })
                if let whole = model.view {
                    // Everything below shows one owner's part when one is picked.
                    let view = owner.map { scopeToOwner(view: whole, owner: $0) } ?? whole
                    switch section {
                    // Redrawn when balances are hidden or shown.
                    case .overview: Group { content(view) }.id("\(model.hideBalances) \(model.usDates)")
                    case .composition: CompositionView(view: view, whole: whole) { edit($0) }.padding(.top, 34)
                    case .performance: PerformanceView(view: view) { edit($0) }.padding(.top, 34)
                    case .income: IncomeView(view: view) { edit($0) }.padding(.top, 34)
                    case .taxes: TaxesView(view: view, saved: whole.taxInputs) { edit($0) }.padding(.top, 34)
                    case .closed: ClosedView(view: whole, owner: owner).padding(.top, 34)
                    case .privateFunds: PrivateFundsView(view: view) { edit($0) }.padding(.top, 34)
                    case .review: ReviewView(view: whole) { edit($0) }.padding(.top, 34)
                    case .settings:
                        SettingsView {
                            showingAccount = false
                            showingAccounts = true
                        }
                        .padding(.top, 34)
                    }
                } else {
                    Text(model.problem ?? "Reading your spreadsheet")
                        .font(.body14)
                        .foregroundStyle(model.problem == nil ? Ink.muted : Ink.alert)
                        .frame(maxWidth: .infinity, minHeight: 420)
                }
            }
            .frame(maxWidth: 900)
            .padding(.horizontal, 48)
            .padding(.bottom, 48)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        // A click anywhere else closes the account panel.
        .simultaneousGesture(TapGesture().onEnded { if showingAccount { showingAccount = false } }, including: showingAccount ? .all : .subviews)
    }

    /// Opens the editor on the whole holding, whatever part of it was clicked.
    private func edit(_ holdingID: String) {
        if let holding = model.view?.holdings.first(where: { $0.id == holdingID }) {
            editing = .existing(holding)
        }
    }

    @ViewBuilder
    private func content(_ view: PortfolioView) -> some View {
        Hero(view: view).padding(.top, 34)

        let compact = ["open", "byaccount"].contains(ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] ?? "")
        if let whole = model.history, whole.dates.count > 1, !compact {
            let history = owner.map { historyForOwner(history: whole, owner: $0) } ?? whole
            if history.dates.count > 1 {
                HistoryChart(history: history, range: $range).padding(.top, 30)
                RecapStrip(recap: history.recap).padding(.top, 22)
                ChangeSourcesStrip(view: view, history: history, range: range).padding(.top, 22)
            } else if let owner {
                Text("History for \(owner) starts today. It builds from the day an owner is first recorded.")
                    .font(.body13)
                    .foregroundStyle(Ink.muted)
                    .padding(.top, 26)
            }
        }

        HStack {
            Tabs(options: Grouping.allCases.map { ($0, $0.rawValue) }, selection: $grouping)
            Spacer()
        }
        .padding(.top, 40)
        .padding(.leading, -11)

        if view.holdings.isEmpty {
            VStack(spacing: 14) {
                Text("Nothing here yet").font(.system(size: 17, weight: .medium)).foregroundStyle(Ink.text)
                Text("Add what you own and what you owe: stocks, funds, crypto, property, cash, loans.")
                    .font(.body14).foregroundStyle(Ink.muted)
                Button("Add your first holding") { editing = .new }.buttonStyle(PrimaryButtonStyle())
            }
            .frame(maxWidth: .infinity, minHeight: 240)
        } else {
            groups(view).padding(.top, 14)
        }

        let unvalued = view.holdings.filter { $0.value == nil }
        if !unvalued.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                Eyebrow("Not in the totals").padding(.bottom, 8)
                ForEach(unvalued, id: \.id) { holding in
                    HoldingRow(holding: holding, among: view, indent: 0) { edit(holding.id) }
                }
            }
            .padding(.top, 34)
        }

        Footer(showingNotices: $showingNotices).padding(.top, 30)
    }

    private func groups(_ view: PortfolioView) -> some View {
        let lines = grouping.lines(in: view)
        let largest = lines.map { abs($0.value) }.max() ?? 1
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Eyebrow(grouping == .tax ? "Tax treatment" : grouping.rawValue)
                Spacer()
                Eyebrow("Value").frame(width: Column.value, alignment: .trailing)
                Eyebrow("Gain").frame(width: Column.gain, alignment: .trailing)
                Eyebrow("Today").frame(width: Column.today, alignment: .trailing)
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 8)
            Hairline()
            ForEach(lines, id: \.label) { line in
                let key = "\(grouping.rawValue)/\(line.label)"
                let isOpen = expanded.contains(key)
                GroupRow(line: line, name: line.label.isEmpty ? grouping.unlabelled : line.label,
                         share: abs(line.value) / max(largest, 1), isOpen: isOpen) {
                    if isOpen { expanded.remove(key) } else { expanded.insert(key) }
                }
                if isOpen, grouping.splitsHoldings {
                    // The part of each holding that sits under this line.
                    let parts = view.positions.filter {
                        $0.value != nil && grouping.label(of: $0).trimmingCharacters(in: .whitespaces) == line.label
                    }
                    ForEach(Array(parts.enumerated()), id: \.offset) { _, part in
                        if let holding = view.holdings.first(where: { $0.id == part.holdingId }) {
                            HoldingRow(holding: holding, part: part, indent: 26) { edit(holding.id) }
                        }
                    }
                } else if isOpen {
                    let members = view.holdings.filter {
                        $0.value != nil && grouping.label(of: $0).trimmingCharacters(in: .whitespaces) == line.label
                    }
                    ForEach(members, id: \.id) { holding in
                        HoldingRow(holding: holding, among: view, indent: 26) { edit(holding.id) }
                    }
                }
                Hairline()
            }
        }
        .animation(.snappy(duration: 0.18), value: expanded)
    }
}

struct TopBar: View {
    @EnvironmentObject private var model: AppModel
    let add: () -> Void

    var body: some View {
        HStack(spacing: 6) {
            if model.working {
                Text(model.status).font(.system(size: 12)).foregroundStyle(Ink.faint)
            } else if let problem = model.problem {
                Text(problem).font(.system(size: 12)).foregroundStyle(Ink.alert).lineLimit(1)
            }
            Spacer()
            Button {
                model.refresh(force: true)
            } label: {
                Image(systemName: "arrow.clockwise").font(.system(size: 12, weight: .semibold))
            }
            .buttonStyle(QuietButtonStyle())
            .disabled(model.working)
            .help("Get fresh prices")

            Button {
                model.hideBalances.toggle()
            } label: {
                Image(systemName: model.hideBalances ? "eye.slash" : "eye").font(.system(size: 12, weight: .semibold))
                    .frame(width: 18)
            }
            .buttonStyle(QuietButtonStyle(tint: model.hideBalances ? Ink.text : Ink.muted))
            .help(model.hideBalances ? "Show balances" : "Hide balances")

            Button("Add", action: add)
                .buttonStyle(PrimaryButtonStyle())
                .disabled(model.view == nil)
        }
        .frame(height: 32)
        .padding(.top, 34)
    }
}

/// The views of the app, listed in the sidebar.
enum AppSection: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case review = "Review"
    case composition = "Composition"
    case performance = "Performance"
    case income = "Income"
    case taxes = "Taxes"
    case privateFunds = "Private funds"
    case closed = "Closed"
    case settings = "Settings"

    var id: String { rawValue }
}

/// The flat column on the left: the views, the owner filter and the account.
struct Sidebar: View {
    @EnvironmentObject private var model: AppModel
    @Binding var section: AppSection
    @Binding var owner: String?
    @Binding var showingAccount: Bool
    let manageAccounts: () -> Void

    var body: some View {
        let owners = model.view?.owners ?? []
        VStack(alignment: .leading, spacing: 0) {
            Text("Coffee Can").font(.system(size: 13, weight: .semibold)).foregroundStyle(Ink.text)
                .padding(.leading, 10)
            VStack(spacing: 2) {
                // Settings is reached by the cog below, not from this list.
                // Private funds has an entry once there is one.
                let hasFunds = model.view?.holdings.contains { $0.commitment != nil } ?? false
                ForEach(AppSection.allCases.filter { $0 != .settings && ($0 != .privateFunds || hasFunds || section == .privateFunds) }) { item in
                    // Review carries a quiet count of what is due.
                    let due = item == .review ? model.view.map { Int(review(view: $0).due) + model.duePayments(in: $0).count } ?? 0 : 0
                    SidebarItem(title: item.rawValue, selected: section == item, count: due) { section = item }
                }
            }
            .padding(.top, 26)
            if owners.count > 1 {
                Eyebrow("Show").padding(.leading, 10).padding(.top, 30).padding(.bottom, 8)
                VStack(spacing: 2) {
                    SidebarItem(title: "Everyone", selected: owner == nil) { owner = nil }
                    ForEach(owners, id: \.self) { name in
                        SidebarItem(title: name, selected: owner == name) { owner = name }
                    }
                }
            }
            Spacer(minLength: 20)
            HStack(spacing: 4) {
                Button {
                    showingAccount.toggle()
                } label: {
                    HStack(spacing: 8) {
                        ProfileTile(sheet: model.spreadsheet, size: 28)
                        Text(model.spreadsheet?.name ?? "Profile")
                            .font(.system(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .padding(.leading, 6)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Switch profile")
                Button {
                    showingAccount = false
                    section = .settings
                } label: {
                    Image(systemName: "gearshape").font(.system(size: 13, weight: .medium))
                        .foregroundStyle(section == .settings ? Ink.text : Ink.muted)
                        .frame(width: 28, height: 28)
                        .background(Circle().fill(section == .settings ? Ink.surface : .clear))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Settings")
            }
            .overlay(alignment: .bottomLeading) {
                if showingAccount {
                    ProfileMenu(manage: {
                        showingAccount = false
                        section = .settings
                    }) { showingAccount = false }
                        .offset(y: -38)
                        .transition(.opacity)
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 40)
        .padding(.bottom, 16)
        .frame(width: 190, alignment: .leading)
        .animation(.snappy(duration: 0.15), value: showingAccount)
    }
}

struct SidebarItem: View {
    let title: String
    let selected: Bool
    /// A small number after the title; nothing is shown for zero.
    var count = 0
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Text(title)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(selected || hovering ? Ink.text : Ink.muted)
                    .lineLimit(1)
                if count > 0 {
                    Text("\(count)").font(.system(size: 11, weight: .medium)).monospacedDigit()
                        .foregroundStyle(Ink.muted)
                        .padding(.horizontal, 6).padding(.vertical, 1)
                        .background(Capsule().fill(selected ? Ink.background : Ink.surface))
                }
            }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(RoundedRectangle(cornerRadius: 8).fill(selected ? Ink.surface : .clear))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

/// A profile's mark: a coloured square with the first letter of its name.
/// The colour comes from the spreadsheet's id, so it never changes.
struct ProfileTile: View {
    let sheet: SpreadsheetRef?
    let size: CGFloat

    private var hue: Color {
        guard let id = sheet?.id, !id.isEmpty else { return Hues.other }
        // A plain sum of the characters: the same on every launch.
        let sum = id.unicodeScalars.reduce(0) { ($0 &+ Int($1.value)) % 9973 }
        return Hues.order[sum % Hues.order.count]
    }

    var body: some View {
        let name = sheet?.name.trimmingCharacters(in: .whitespaces) ?? ""
        Text(String(name.isEmpty ? "?" : name.prefix(1)).uppercased())
            .font(.system(size: size * 0.42, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(RoundedRectangle(cornerRadius: size * 0.24).fill(hue))
    }
}

/// The panel over the profile button: the profiles, to switch between, and
/// nothing else. Everything that used to be here is in Settings.
struct ProfileMenu: View {
    @EnvironmentObject private var model: AppModel
    let manage: () -> Void
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Eyebrow("Profiles")
            Flow(spacing: 12) {
                ForEach(model.profiles, id: \.id) { sheet in
                    ProfileChoice(sheet: sheet, current: sheet.id == model.spreadsheet?.id) {
                        close()
                        if sheet.id != model.spreadsheet?.id { model.open(sheet) }
                    }
                }
            }
            Hairline()
            Button("Manage profiles", action: manage)
                .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
        }
        .padding(16)
        .frame(width: 286, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 12).fill(Ink.background))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Ink.line, lineWidth: 1))
    }
}

/// One profile in the menu: its tile with its name underneath.
private struct ProfileChoice: View {
    let sheet: SpreadsheetRef
    let current: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            VStack(spacing: 7) {
                ProfileTile(sheet: sheet, size: 56)
                    .padding(3)
                    .overlay(RoundedRectangle(cornerRadius: 17).strokeBorder(current ? Ink.text : (hovering ? Ink.line : .clear), lineWidth: 1.5))
                Text(sheet.name.isEmpty ? "Untitled" : sheet.name)
                    .font(.system(size: 11, weight: current ? .semibold : .regular))
                    .foregroundStyle(current || hovering ? Ink.text : Ink.muted)
                    .lineLimit(2).multilineTextAlignment(.center)
                    .frame(width: 74)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(current ? "Open now" : "Switch to \(sheet.name)")
    }
}

/// Settings, as a page: how things are shown, the lock, the profiles, the
/// accounts and owners, and the Google account with sign-out at the end.
struct SettingsView: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var lock: AppLock
    let manageAccounts: () -> Void
    @State private var confirmingSignOut = false

    var body: some View {
        VStack(alignment: .leading, spacing: 34) {
            Eyebrow("Settings")
            part("Display") {
                VStack(alignment: .leading, spacing: 8) {
                    label("Show amounts in")
                    Flow(spacing: 5) {
                        ForEach(commonCurrencies, id: \.self) { code in
                            Chip(title: code, selected: code == model.view?.viewCurrency) { model.setViewCurrency(code) }
                        }
                    }
                }
                VStack(alignment: .leading, spacing: 8) {
                    label("Dates in the app")
                    HStack(spacing: 5) {
                        Chip(title: "2019-10-16", selected: !model.usDates) { model.usDates = false }
                        Chip(title: "10/16/2019", selected: model.usDates) { model.usDates = true }
                    }
                }
            }
            part("Privacy") {
                VStack(alignment: .leading, spacing: 8) {
                    label("Lock the app")
                    HStack(spacing: 5) {
                        Chip(title: "Off", selected: !lock.enabled) { lock.setEnabled(false) }
                        Chip(title: "Touch ID or password", selected: lock.enabled) { lock.setEnabled(true) }
                        if lock.enabled {
                            Button("Lock now") { lock.lock() }.buttonStyle(QuietButtonStyle())
                        }
                    }
                    Text("Asked for when the app opens, after five minutes in the background, and when the Mac sleeps.")
                        .font(.system(size: 12)).foregroundStyle(Ink.muted)
                    if let problem = lock.problem {
                        Text(problem).font(.system(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            part("Review") {
                VStack(alignment: .leading, spacing: 8) {
                    label("Ask me to record payments as they fall due")
                    HStack(spacing: 5) {
                        Chip(title: "On", selected: model.paymentPrompts) { model.paymentPrompts = true }
                        Chip(title: "Off", selected: !model.paymentPrompts) { model.paymentPrompts = false }
                    }
                    Text("When a dividend, interest or rent is due by how a holding pays, the Review page asks what actually arrived. The rest of the Review page is not affected.")
                        .font(.system(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                }
            }
            part("Profiles") {
                Text("Each profile is its own spreadsheet in your Google Drive, with its own holdings and history.")
                    .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                VStack(alignment: .leading, spacing: 0) {
                    Hairline()
                    ForEach(model.profiles, id: \.id) { sheet in
                        let current = sheet.id == model.spreadsheet?.id
                        HStack(spacing: 12) {
                            ProfileTile(sheet: sheet, size: 32)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(sheet.name.isEmpty ? "Untitled" : sheet.name).font(.system(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                                if current { Text("Open now").font(.system(size: 12)).foregroundStyle(Ink.muted) }
                            }
                            Spacer(minLength: 12)
                            if let url = URL(string: sheet.url), !sheet.url.isEmpty {
                                Button("Open in Google Sheets") { NSWorkspace.shared.open(url) }.buttonStyle(QuietButtonStyle())
                            }
                            if !current {
                                Button("Remove") { model.removeProfile(sheet) }.buttonStyle(QuietButtonStyle())
                                    .help("Takes it off this list and the menu. The spreadsheet stays in your Google Drive.")
                                Button("Switch to it") { model.open(sheet) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                            }
                        }
                        .padding(.vertical, 10)
                        Hairline()
                    }
                }
                HStack(spacing: 4) {
                    Button("New profile") { model.startNewSpreadsheet() }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                    Button("Look in your Drive for others") { model.refreshProfiles() }.buttonStyle(QuietButtonStyle())
                }
                .padding(.leading, -10)
                if !model.removedProfiles.isEmpty {
                    let count = model.removedProfiles.count
                    HStack(spacing: 2) {
                        Text("\(count) profile\(count == 1 ? "" : "s") removed from this app. The spreadsheet\(count == 1 ? " is" : "s are") still in your Drive.")
                            .font(.system(size: 12)).foregroundStyle(Ink.muted)
                        Button("Show again") { model.restoreRemovedProfiles() }.buttonStyle(QuietButtonStyle())
                    }
                }
            }
            part("Accounts and owners") {
                Text("Where things are held, who owns them and how they are taxed.")
                    .font(.body13).foregroundStyle(Ink.muted)
                Button("Manage accounts and owners", action: manageAccounts)
                    .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10)
            }
            part("Google account") {
                Text("Signed in as \(model.account ?? "your Google account").").font(.body13).foregroundStyle(Ink.muted)
                if confirmingSignOut {
                    HStack(spacing: 6) {
                        Text("Sign out on this Mac? Your spreadsheets stay as they are.").font(.body13).foregroundStyle(Ink.text)
                        Button("Sign out") { model.signOut() }.buttonStyle(QuietButtonStyle(tint: Ink.alert))
                        Button("Stay signed in") { confirmingSignOut = false }.buttonStyle(QuietButtonStyle())
                    }
                } else {
                    Button("Sign out") { confirmingSignOut = true }
                        .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
                }
            }
        }
        .frame(maxWidth: 640, alignment: .leading)
    }

    private func label(_ text: String) -> some View {
        Text(text).font(.body13).foregroundStyle(Ink.text)
    }

    /// One part of the page: its name, a rule, and what is in it.
    private func part<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(title).font(.system(size: 20, weight: .semibold)).tracking(-0.3).foregroundStyle(Ink.text)
            content()
        }
    }
}

struct Hero: View {
    let view: PortfolioView

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Eyebrow("Net worth")
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(Format.money(view.total.value))
                    .font(.system(size: 68, weight: .semibold))
                    .tracking(-2.2)
                    .monospacedDigit()
                    .foregroundStyle(Ink.text)
                Text(view.viewCurrency)
                    .font(.system(size: 18, weight: .medium))
                    .foregroundStyle(Ink.faint)
            }
            HStack(alignment: .top, spacing: 34) {
                stat(view.total.dayChangePartial ? "Today, in part" : "Today",
                     Format.signedMoney(view.total.dayChange), Format.percent(view.total.dayChangePct),
                     Ink.change(view.total.dayChange))
                stat("Total gain", Format.signedMoney(view.total.gain), Format.percent(view.total.gainPct),
                     Ink.change(view.total.gain))
                stat("Assets", Format.money(view.assets), "", Ink.text)
                stat("Debts", Format.money(view.debts), "", Ink.text)
            }
            .padding(.top, 8)
        }
    }

    private func stat(_ label: String, _ value: String, _ detail: String, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Eyebrow(label)
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(value).font(.system(size: 16, weight: .medium)).monospacedDigit().foregroundStyle(color)
                if !detail.isEmpty {
                    Text(detail).font(.system(size: 13)).monospacedDigit().foregroundStyle(Ink.muted)
                }
            }
        }
    }
}

enum ChartRange: String, CaseIterable, Identifiable {
    case month = "1M"
    case quarter = "3M"
    case year = "1Y"
    case all = "All"

    var id: String { rawValue }

    /// The earliest date shown, counting back from the last one.
    func start(from last: Date) -> Date? {
        let calendar = Calendar(identifier: .gregorian)
        switch self {
        case .month: return calendar.date(byAdding: .month, value: -1, to: last)
        case .quarter: return calendar.date(byAdding: .month, value: -3, to: last)
        case .year: return calendar.date(byAdding: .year, value: -1, to: last)
        case .all: return nil
        }
    }
}

/// Net worth over time: one flat line, no axes, no fill.
struct HistoryChart: View {
    let history: History
    @Binding var range: ChartRange
    @State private var hover: Point?

    struct Point: Identifiable, Equatable {
        let date: Date
        let value: Double
        let estimated: Bool
        var id: Date { date }
    }

    private var points: [Point] {
        let all: [Point] = zip(history.dates.indices, history.dates).compactMap { index, text in
            Dates.parse(text).map { Point(date: $0, value: history.netWorth[index], estimated: history.estimated[index]) }
        }
        guard let last = all.last?.date, let start = range.start(from: last) else { return all }
        return all.filter { $0.date >= start }
    }

    var body: some View {
        let shown = points
        let low = shown.map(\.value).min() ?? 0
        let high = shown.map(\.value).max() ?? 1
        let pad = max((high - low) * 0.12, 1)
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                if let point = hover ?? shown.last {
                    Text(Format.money(point.value)).font(.system(size: 13, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
                    Text(point.date.formatted(.dateTime.day().month(.abbreviated).year()) + (point.estimated ? " · estimated" : ""))
                        .font(.system(size: 12)).foregroundStyle(Ink.muted)
                }
                Spacer()
                Tabs(options: ChartRange.allCases.map { ($0, $0.rawValue) }, selection: $range)
            }
            Chart {
                ForEach(shown) { point in
                    LineMark(x: .value("Date", point.date), y: .value("Net worth", point.value))
                        .interpolationMethod(.linear)
                        .lineStyle(StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))
                        .foregroundStyle(Ink.text)
                }
                if let hover {
                    RuleMark(x: .value("Date", hover.date)).lineStyle(StrokeStyle(lineWidth: 1)).foregroundStyle(Ink.line)
                    PointMark(x: .value("Date", hover.date), y: .value("Net worth", hover.value))
                        .symbolSize(36)
                        .foregroundStyle(Ink.text)
                }
            }
            .chartXAxis(.hidden)
            .chartYAxis(.hidden)
            .chartLegend(.hidden)
            .chartYScale(domain: (low - pad)...(high + pad))
            .chartOverlay { proxy in
                GeometryReader { geometry in
                    Rectangle().fill(.clear).contentShape(Rectangle())
                        .onContinuousHover { phase in
                            switch phase {
                            case .active(let location):
                                let origin = geometry[proxy.plotAreaFrame].origin.x
                                if let date: Date = proxy.value(atX: location.x - origin) {
                                    hover = shown.min { abs($0.date.timeIntervalSince(date)) < abs($1.date.timeIntervalSince(date)) }
                                }
                            case .ended:
                                hover = nil
                            }
                        }
                }
            }
            .frame(height: 170)
        }
    }
}

struct RecapStrip: View {
    let recap: Recap

    var body: some View {
        VStack(spacing: 0) {
            Hairline()
            HStack(spacing: 0) {
                cell("1 week", recap.week)
                cell("1 month", recap.month)
                cell("This year", recap.yearToDate)
                cell("1 year", recap.year)
            }
            .padding(.vertical, 16)
            Hairline()
        }
    }

    private func cell(_ label: String, _ change: Change?) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Eyebrow(label)
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(Format.signedMoney(change?.amount))
                    .font(.system(size: 15, weight: .medium)).monospacedDigit()
                    .foregroundStyle(change == nil ? Ink.faint : Ink.change(change?.amount))
                Text(Format.percent(change?.pct)).font(.system(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Where the change in net worth over the chart's period came from: what
/// was saved, what prices did, and what was paid out as income.
struct ChangeSourcesStrip: View {
    let view: PortfolioView
    let history: History
    let range: ChartRange

    var body: some View {
        let last = history.dates.last.flatMap(Dates.parse) ?? Date()
        let from = range.start(from: last).map(Dates.iso)
        let found = changeSources(view: view, history: history, from: from)
        let parts: [(String, Double, Color)] = [
            ("Saved", found.saved, Hues.blue), ("Growth", found.growth, Hues.green), ("Income", found.income, Hues.aqua),
        ]
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Eyebrow("Where the change came from")
                Text(since(found)).font(.system(size: 12)).foregroundStyle(Ink.faint)
            }
            HStack(spacing: 0) {
                cell("Change", found.change, nil)
                ForEach(parts, id: \.0) { label, amount, hue in
                    cell(label, amount, hue)
                }
            }
            // A bar only says something when every part pulls the same way.
            if parts.allSatisfy({ $0.1 >= 0 }), found.change > 0 {
                GeometryReader { geometry in
                    HStack(spacing: 2) {
                        ForEach(parts.filter { $0.1 > 0 }, id: \.0) { _, amount, hue in
                            RoundedRectangle(cornerRadius: 2).fill(hue)
                                .frame(width: max(2, (geometry.size.width - 4) * amount / found.change))
                        }
                    }
                }
                .frame(height: 6)
            }
            Text(note(found)).font(.system(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            Hairline()
        }
    }

    private func since(_ found: ChangeSources) -> String {
        guard let day = found.since.flatMap(Dates.parse) else { return "since the start" }
        return "since \(day.formatted(.dateTime.day().month(.abbreviated).year()))"
    }

    private func note(_ found: ChangeSources) -> String {
        var text = "Saved is money you added, less money you took out: purchases with new money, balances that grew, debts paid down. Growth is what prices did. Income is what you recorded as received."
        if found.unknownCost > 0 {
            text += " \(found.unknownCost) purchase\(found.unknownCost == 1 ? "" : "s") in this period \(found.unknownCost == 1 ? "has" : "have") no cost, so \(found.unknownCost == 1 ? "its" : "their") value counts as saved."
        }
        return text
    }

    private func cell(_ label: String, _ amount: Double, _ hue: Color?) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 6) {
                if let hue { RoundedRectangle(cornerRadius: 2).fill(hue).frame(width: 8, height: 8) }
                Eyebrow(label)
            }
            Text(Format.signedMoney(amount))
                .font(.system(size: 15, weight: .medium)).monospacedDigit()
                .foregroundStyle(hue == nil ? Ink.change(amount) : Ink.text)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Value, gain and today's change, right-aligned in fixed columns.
private struct Figures: View {
    let value: Double?
    let gain: Double?
    let gainPct: Double?
    let day: Double?
    let dayPct: Double?
    var partial = false
    var strong = false

    var body: some View {
        HStack(spacing: 0) {
            Text(Format.money(value))
                .font(.system(size: 14, weight: strong ? .medium : .regular)).monospacedDigit()
                .foregroundStyle(Ink.text)
                .frame(width: Column.value, alignment: .trailing)
            pair(gain, gainPct).frame(width: Column.gain, alignment: .trailing)
            pair(day, dayPct, note: partial ? "in part" : nil).frame(width: Column.today, alignment: .trailing)
        }
    }

    @ViewBuilder
    private func pair(_ amount: Double?, _ pct: Double?, note: String? = nil) -> some View {
        if let amount {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if let note { Text(note).font(.system(size: 11)).foregroundStyle(Ink.faint) }
                Text(Format.signedMoney(amount)).font(.figure).foregroundStyle(Ink.change(amount))
                Text(Format.percent(pct)).font(.system(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                    .frame(minWidth: 46, alignment: .trailing)
            }
            // Figures are never broken over two lines.
            .lineLimit(1)
            .fixedSize()
        } else {
            Text("–").font(.figure).foregroundStyle(Ink.faint)
        }
    }
}

struct GroupRow: View {
    let line: Line
    let name: String
    /// This group's size against the largest, 0 to 1.
    let share: Double
    let isOpen: Bool
    let toggle: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: toggle) {
            HStack(spacing: 0) {
                Image(systemName: "chevron.right")
                    .font(.system(size: 9, weight: .bold))
                    .foregroundStyle(Ink.faint)
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: 26, alignment: .leading)
                VStack(alignment: .leading, spacing: 7) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(name)
                            .font(.system(size: 15, weight: .medium)).foregroundStyle(Ink.text)
                        Text("\(line.holdings)").font(.system(size: 12)).monospacedDigit().foregroundStyle(Ink.faint)
                    }
                    // A flat bar: how big this group is next to the largest.
                    Capsule()
                        .fill(line.value < 0 ? Ink.down : Ink.text)
                        .frame(width: max(3, 180 * share), height: 3)
                }
                Spacer(minLength: 12)
                Figures(value: line.value, gain: line.gain, gainPct: line.gainPct, day: line.dayChange,
                        dayPct: line.dayChangePct, partial: line.dayChangePartial, strong: true)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 15)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

struct HoldingRow: View {
    let holding: HoldingView
    /// When set, the row shows this part of the holding, not all of it.
    var part: Position?
    /// The portfolio on screen, to find a property's loans and a debt's property.
    var among: PortfolioView?
    let indent: CGFloat
    let edit: () -> Void
    @State private var hovering = false
    @EnvironmentObject private var model: AppModel

    /// The holding is in another currency than the amounts on screen.
    private var foreign: Bool {
        holding.price != nil && holding.priceCurrency != (model.view?.viewCurrency ?? holding.priceCurrency)
    }

    /// Entered with the real estate preset: its quantity is a share owned.
    private var isProperty: Bool {
        holding.priceSource == "manual" && !holding.debt
            && holding.assetType.caseInsensitiveCompare("Real estate") == .orderedSame
    }

    /// Entered with the bank account preset: a balance and nothing else.
    private var isBank: Bool {
        holding.priceSource == "manual" && !holding.debt && holding.quantity == 1 && holding.lots.count == 1
            && holding.assetType.caseInsensitiveCompare("Cash") == .orderedSame
    }

    private var detail: String {
        var parts: [String] = []
        if holding.name != holding.key, !holding.key.isEmpty { parts.append(holding.key) }
        // A price the user set gives the balance away; a quoted one does not.
        let ownPrice = Format.hidden ? Format.dots : Format.price(holding.price, holding.priceCurrency)
        if let bond = holding.bond {
            // A bond: face amount, price per 100, and when it pays out.
            let quantity = part?.quantity ?? holding.quantity
            if holding.priceSource == "estimated", bond.couponPct == nil, holding.lots.count == 1, let yearly = holding.yieldPct {
                // A deposit: its rate says more than a face amount and a price.
                parts.append("\(yearly.formatted(.number.precision(.fractionLength(0...3))))% a year, estimated")
            } else if let price = holding.price {
                let per100 = (price * 100).formatted(.number.precision(.fractionLength(2)))
                parts.append("\(Format.quantity(quantity)) face at \(per100)\(holding.priceSource == "estimated" ? ", estimated" : "")")
            }
            if let maturity = bond.maturityDate { parts.append("matures \(Dates.show(maturity))") }
        } else if let committed = holding.commitment, holding.priceSource == "manual", !holding.debt {
            // A private fund: what has been called of what was committed.
            let called = holding.lots.compactMap(\.costBasis).reduce(0, +)
            parts.append("called \(Format.money(called)) of \(Format.money(committed)) \(holding.currency)")
            if committed > called { parts.append("\(Format.money(committed - called)) still to be called") }
            if called > 0, let price = holding.price {
                let paidBack = holding.distributions.reduce(0) { $0 + $1.amount }
                parts.append("\(((price + paidBack) / called).formatted(.number.precision(.fractionLength(2))))x")
            }
        } else if isProperty {
            // A property: the share owned when it is not all of it, and its income.
            // In an owner's view, that owner's share.
            let owned = part?.quantity ?? holding.quantity
            if owned != 1 {
                let percent = (owned * 100).formatted(.number.precision(.fractionLength(0...2)))
                parts.append("\(percent)% of \(ownPrice)")
            } else if foreign {
                // Entered in another currency than the one on screen: show it as entered.
                parts.append(ownPrice)
            }
            if let income = holding.incomeMonthly {
                parts.append("\(Format.money(income)) \(holding.currency) a month")
            }
            // Loans secured by it, and what is left: shown for the whole
            // holding only, in the amounts on screen.
            let loans = (among?.holdings ?? []).filter { $0.debt && $0.securedBy == holding.id }.compactMap(\.value)
            if part == nil, !loans.isEmpty, let value = holding.value {
                let owed = loans.reduce(0, +)
                parts.append("loan \(Format.money(owed))")
                parts.append("equity \(Format.money(value - owed))")
                if value > 0 {
                    parts.append("\((owed / value * 100).formatted(.number.precision(.fractionLength(0))))% loan to value")
                }
            }
        } else if holding.priceSource == "manual", !holding.debt, holding.price == 1,
                  holding.subtype.caseInsensitiveCompare("Money market") == .orderedSame {
            // A money market fund: shares worth 1 each, so only the yield says anything.
            if let rate = holding.yieldPct {
                parts.append("\(rate.formatted(.number.precision(.fractionLength(0...3))))% yield")
            }
        } else if isBank {
            // A bank account is its balance.
            if foreign { parts.append(ownPrice) }
            if let rate = holding.yieldPct {
                parts.append("\(rate.formatted(.number.precision(.fractionLength(0...3))))% interest")
            }
        } else if holding.debt, holding.priceSource == "manual" {
            // A debt is its balance; the quantity is the share of it owed.
            let owed = part?.quantity ?? holding.quantity
            if owed != 1 {
                let percent = (owed * 100).formatted(.number.precision(.fractionLength(0...2)))
                parts.append("\(percent)% of \(ownPrice)")
            } else if foreign {
                parts.append(ownPrice)
            }
            if let security = (among?.holdings ?? []).first(where: { $0.id == holding.securedBy }) {
                parts.append("on \(security.name.isEmpty ? security.key : security.name)")
            }
            if let rate = holding.yieldPct {
                parts.append("\(rate.formatted(.number.precision(.fractionLength(0...3))))% interest")
            }
        } else if holding.price != nil {
            let quantity = part?.quantity ?? holding.quantity
            // Physical gold is counted in troy ounces of pure gold.
            let gold = holding.key.caseInsensitiveCompare(goldSymbol) == .orderedSame
            let amount = gold && !Format.hidden
                ? "\(quantity.formatted(.number.precision(.fractionLength(0...3)))) oz pure gold"
                : Format.quantity(quantity)
            parts.append("\(amount) × \(holding.priceSource == "ticker" ? Format.price(holding.price, holding.priceCurrency) : ownPrice)")
        }
        if let part, part.quantity != holding.quantity, !isProperty, !(holding.debt && holding.priceSource == "manual") {
            parts.append("of \(Format.quantity(holding.quantity)) in all")
        }
        return parts.joined(separator: "  ·  ")
    }

    private var warning: String? {
        if let date = holding.priceDate { return "Last known price, from \(date)" }
        return holding.problem
    }

    var body: some View {
        Button(action: edit) {
            HStack(spacing: 0) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(holding.name).font(.body14).foregroundStyle(Ink.text).lineLimit(1)
                    if !detail.isEmpty {
                        Text(detail).font(.system(size: 12)).monospacedDigit().foregroundStyle(Ink.muted).lineLimit(1)
                    }
                    if let warning {
                        Text(warning).font(.system(size: 12)).foregroundStyle(Ink.down).lineLimit(1)
                    }
                }
                .padding(.leading, indent)
                Spacer(minLength: 12)
                let sign: Double = holding.debt ? -1 : 1
                if let part {
                    Figures(value: part.value.map { $0 * sign }, gain: part.gain, gainPct: part.gainPct,
                            day: part.dayChange.map { $0 * sign }, dayPct: part.dayChangePct)
                } else {
                    Figures(value: holding.value.map { $0 * sign }, gain: holding.gain, gainPct: holding.gainPct,
                            day: holding.dayChange.map { $0 * sign }, dayPct: holding.dayChangePct)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help("Edit \(holding.name)")
    }
}

struct Footer: View {
    @EnvironmentObject private var model: AppModel
    @Binding var showingNotices: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !model.notices.isEmpty {
                Button("\(model.notices.count) thing\(model.notices.count == 1 ? "" : "s") to check in your spreadsheet") {
                    showingNotices.toggle()
                }
                .buttonStyle(QuietButtonStyle(tint: Ink.down))
                .padding(.leading, -10)
            }
            if showingNotices {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(model.notices, id: \.self) { Text($0).font(.body13).foregroundStyle(Ink.text) }
                    if !model.repairs.isEmpty {
                        Eyebrow("Fixed automatically").padding(.top, 8)
                        ForEach(model.repairs, id: \.self) { Text($0).font(.body13).foregroundStyle(Ink.muted) }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

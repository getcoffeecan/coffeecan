import Charts
import CoffeeCanCore
import SwiftUI

// MARK: Root

struct RootView: View {
    @StateObject private var model = AppModel()
    @StateObject private var lock = AppLock()
    @ObservedObject private var license = License.shared

    var body: some View {
        #if os(iOS)
        // The layout follows the window: wide where there is room (an iPad,
        // a phone unfolded and turned), narrow otherwise. A change of layout
        // draws everything again.
        GeometryReader { window in
            let wide = window.size.width >= Device.wideAtLeast.width && window.size.height >= Device.wideAtLeast.height
            let _ = (Device.wide = wide)
            screen.id("\(wide) \(model.look.rawValue)")
        }
        #else
        screen.id(model.look)
        #endif
    }

    private var screen: some View {
        ZStack {
            Ink.background.ignoresSafeArea()
            // Kept in place while locked, so nothing typed is lost; only
            // hidden and out of reach.
            Group {
            switch model.stage {
            case .signedOut, .signingIn:
                SignInView()
            case .finding:
                if Device.touch { Loading(text: "Looking for your spreadsheet") }
                else { Centered { Loading(text: "Looking for your spreadsheet") } }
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
            if license.offering, !lock.locked {
                Ink.text.opacity(Device.phone ? 0 : 0.14).ignoresSafeArea()
                    .onTapGesture { license.offering = false }
                PurchaseView()
                    .frame(maxWidth: .infinity, maxHeight: Device.phone ? .infinity : nil, alignment: .top)
                    .background(Device.phone ? Ink.background : .clear)
                    .transition(.opacity)
            }
            // COFFEECAN_SHOW=lock shows the screen in a development run, which never locks.
            if lock.locked || ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] == "lock" { LockView() }
        }
        .animation(.snappy(duration: 0.18), value: license.offering)
        .environmentObject(model)
        .environmentObject(lock)
        #if os(macOS)
        // An assistant's questions are answered from what these two hold (Assistant.swift).
        .onAppear {
            AssistantLink.shared.model = model
            AssistantLink.shared.lock = lock
        }
        #endif
        .frame(minWidth: Device.touch ? nil : 1000, minHeight: Device.touch ? nil : 620)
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

/// What is shown while the app waits for the spreadsheet. On an iPhone and an
/// iPad it is the launch screen carried on: the mark in the very middle of
/// the screen, at the same size, with the words under it, so one runs into
/// the other without a jump.
struct Loading: View {
    let text: String
    /// The mark's size on the launch screen (scripts/make-brand.py).
    static let mark: CGFloat = 200

    var body: some View {
        if Device.touch {
            ZStack {
                Ink.background
                BrandMark(size: Self.mark)
                Text(text).font(.body14).foregroundStyle(Ink.muted).offset(y: Self.mark / 2 + 26)
            }
            .ignoresSafeArea()
        } else {
            Text(text).font(.body14).foregroundStyle(Ink.muted)
        }
    }
}

// MARK: Sign-in and setup

struct SignInView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Centered {
            BrandMark(size: 96)
            Text("Coffee Can")
                .font(.ui(size: 40, weight: .semibold))
                .tracking(-1)
                .foregroundStyle(Ink.text)
            Text("A private net worth tracker. Everything you enter lives in a spreadsheet in your own Google Drive. There is no Coffee Can server, and we can't see what you own.")
                .font(.ui(size: 15))
                .lineSpacing(3)
                .multilineTextAlignment(.center)
                .foregroundStyle(Ink.muted)
            GoogleButton(waiting: model.stage == .signingIn) { model.signIn() }
                .padding(.top, 4)
            BrowserWait()
            if model.stage == .signedOut {
                // A look at the app before giving Google's permission: a made-up portfolio carried in the app.
                Button("Look around with sample data") { model.openSample() }.buttonStyle(QuietButtonStyle(tint: Ink.text))
            }
            Text("One permission is requested: to use the spreadsheet Coffee Can creates. It cannot see anything else in your Drive.")
                .font(.ui(size: 12))
                .lineSpacing(2)
                .multilineTextAlignment(.center)
                .foregroundStyle(Ink.faint)
            if let problem = model.problem {
                Text(problem).font(.body13).multilineTextAlignment(.center).foregroundStyle(Ink.alert)
            }
        }
    }
}

/// While the app waits for Google's page in the user's browser: a way to open the page somewhere else, and
/// a way to stop waiting. Nothing when it is not waiting, or when the system's own sign-in sheet is used.
struct BrowserWait: View {
    @EnvironmentObject private var model: AppModel
    var centered = true
    @State private var copied = false

    var body: some View {
        if let link = model.browserLink {
            VStack(alignment: centered ? .center : .leading, spacing: 2) {
                Text("Google's page is open in your browser. Wrong browser or profile, or closed it? Copy the link and open it where you want.")
                    .font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    .multilineTextAlignment(centered ? .center : .leading).fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 2) {
                    Button(copied ? "Copied" : "Copy the link") {
                        #if os(macOS)
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(link.absoluteString, forType: .string)
                        #else
                        UIPasteboard.general.string = link.absoluteString
                        #endif
                        copied = true
                        Task {
                            try? await Task.sleep(for: .seconds(2))
                            copied = false
                        }
                    }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    Button("Open it again") { openInBrowser(link) }.buttonStyle(QuietButtonStyle())
                    Button("Cancel") { model.stopWaitingForBrowser() }.buttonStyle(QuietButtonStyle())
                }
                .padding(.leading, centered ? 0 : -10)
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
                .font(.ui(size: 30, weight: .semibold))
                .tracking(-0.6)
                .foregroundStyle(Ink.text)
            Text(model.canGoBack
                ? "Coffee Can will add another spreadsheet to your Google Drive and open it. The one you have now stays as it is, and you can switch back to it at any time."
                : "Coffee Can will add a spreadsheet to your Google Drive and keep everything there. You can open and edit it in Google Sheets whenever you like.")
                .font(.ui(size: 15))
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
                // Somebody joining a household has a spreadsheet already, in another person's Drive: making an
                // empty one first would only be in the way.
                Button("Open one shared with you") { model.openShared() }
                    .buttonStyle(QuietButtonStyle())
                    .disabled(model.working)
                    .help("A Coffee Can spreadsheet somebody shared with you in Google Sheets. Google asks you to choose it, which lets this app open it.")
                BrowserWait()
                if let problem = model.sharingProblem {
                    Text(problem).font(.body13).multilineTextAlignment(.center).foregroundStyle(Ink.alert)
                }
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
                .font(.ui(size: 30, weight: .semibold))
                .tracking(-0.6)
                .foregroundStyle(Ink.text)
            Text(sheets.count == 1
                ? "This is the only Coffee Can spreadsheet in your Drive."
                : "These are the Coffee Can spreadsheets in your Drive. The most recently changed is first.")
                .font(.ui(size: 15))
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
            Text(model.account ?? "Signed in").font(.ui(size: 12)).foregroundStyle(Ink.faint)
            Button("Sign out") { model.signOut() }.buttonStyle(QuietButtonStyle())
        }
    }
}

// MARK: Portfolio

/// What the Overview's rows are ordered by.
enum OverviewSort: String, CaseIterable, Identifiable {
    case value = "Value"
    case gain = "Gain"
    case today = "Today"
    /// By what heads each row, A to Z (Isaac, 2026-12-06: a click on the first heading, as on the others).
    case name = "Name"

    var id: String { rawValue }

    /// The columns of figures, in the order they stand.
    static let figures: [OverviewSort] = [.value, .gain, .today]

    /// Rows in order: by what heads them where that is the order asked for, else by the figure.
    func ordered<Row>(_ rows: [Row], ascending: Bool, name: (Row) -> String, _ figure: (Row) -> Double?) -> [Row] {
        guard self == .name else { return ordered(rows, ascending: ascending, figure) }
        return rows.enumerated().sorted { a, b in
            let order = name(a.element).localizedCaseInsensitiveCompare(name(b.element))
            return order == .orderedSame ? a.offset < b.offset : (order == .orderedAscending) == ascending
        }.map(\.element)
    }

    /// Rows in order by this figure. Rows without the figure come last
    /// whichever way the rest run; ties keep the order they came in.
    func ordered<Row>(_ rows: [Row], ascending: Bool, _ figure: (Row) -> Double?) -> [Row] {
        let known = rows.enumerated().filter { figure($0.element) != nil }
        let unknown = rows.filter { figure($0) == nil }
        let sorted = known.sorted { a, b in
            let (x, y) = (figure(a.element)!, figure(b.element)!)
            return x == y ? a.offset < b.offset : (ascending ? x < y : x > y)
        }
        return sorted.map(\.element) + unknown
    }
}

enum Grouping: String, CaseIterable, Identifiable {
    case type = "Asset type"
    case subtype = "Subtype"
    case theme = "Theme"
    case account = "Account"
    case owner = "Owner"
    case tax = "Tax"
    /// No groups: one row per holding, largest first.
    case holding = "Holding"

    var id: String { rawValue }

    func lines(in view: PortfolioView) -> [Line] {
        switch self {
        case .holding: []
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
        case .type: "No asset type"
        case .subtype: "No subtype"
        case .theme: "No theme"
        case .account, .tax: "Not in an account"
        case .owner: "No owner set"
        case .holding: "Unnamed"
        }
    }
}

/// Widths of the three figure columns, shared by header and rows.
private enum Column {
    static let value: CGFloat = 120
    static let gain: CGFloat = 160
    static let today: CGFloat = 180
    /// Space between a row's content and its edge.
    static var edge: CGFloat { Device.phone ? 2 : 12 }
}

struct PortfolioScreen: View {
    @EnvironmentObject private var model: AppModel
    /// Remembered between launches.
    @AppStorage("overviewGrouping") private var grouping = Grouping.type
    /// What is typed to find holdings by. While there is something, the holdings that match are listed, ungrouped.
    @State private var search = ProcessInfo.processInfo.environment["COFFEECAN_SEARCH"] ?? ""
    @State private var expanded: Set<String> = []
    @State private var editing: EditorTarget?
    @State private var showingAccount = false
    @State private var showingNotices = false
    /// Development only: COFFEECAN_RANGE=All starts the chart on that range.
    @State private var range = ChartRange(rawValue: ProcessInfo.processInfo.environment["COFFEECAN_RANGE"] ?? "") ?? .year
    /// The owner the whole screen is narrowed to, or nil for everyone.
    @State private var owner: String?
    @State private var showingAccounts = false
    @State private var section = AppSection.overview
    /// Counts clicks beside the holding editor, which asks before it closes.
    @State private var closeRequests = 0

    /// The holding whose page is open, by id. A click on a holding opens its
    /// page to read; the editor is a button on it.
    @State private var detail: String?
    /// The phone's menu: the sidebar, slid in from the left.
    @State private var showingMenu = false
    /// On a phone one figure sits under each value: the gain, or today's change.
    @AppStorage("showToday") private var showToday = false
    /// What the Overview's rows are ordered by, and which way.
    @AppStorage("overviewSort") private var sort = OverviewSort.value
    @AppStorage("overviewAscending") private var ascending = false
    /// On a phone: whether the figures to sort by are offered.
    @State private var choosingSort = false

    var body: some View {
        Group {
            if Device.phone { phone } else { desk }
        }
        // On a touch screen the first read of the spreadsheet is waited out
        // under the mark, over the whole screen, as the launch screen was.
        .overlay {
            if Device.touch, model.view == nil, model.problem == nil {
                Loading(text: "Reading your spreadsheet")
            }
        }
        .modifier(Shared(screen: self))
        // The import opens in the page under a holding's: the holding's page gives way to it (Isaac, 2026-12-05:
        // from a holding, Import vanished and nothing opened until Back). Here, for the Mac's layout as for the
        // phone's: the first try sat on the phone's alone.
        .onChange(of: model.importing) { if model.importing { detail = nil } }
    }

    /// A phone: the page under a fixed bar, the sidebar as a menu, and the
    /// editors over the whole screen.
    private var phone: some View {
        ZStack(alignment: .leading) {
            VStack(spacing: 0) {
                TopBar(title: section.rawValue, menu: { showingMenu = true }, add: add)
                page
            }
            if showingMenu {
                Ink.text.opacity(0.18)
                    .ignoresSafeArea()
                    .onTapGesture { showingMenu = false }
                    .transition(.opacity)
                // Picking a view, even the one already open, leaves a holding's page.
                Sidebar(section: Binding(get: { section }, set: { section = $0; detail = nil; showingMenu = false }),
                        owner: $owner, showingAccount: $showingAccount) {
                    showingAccount = false
                    showingMenu = false
                    showingAccounts = true
                }
                .transition(.move(edge: .leading))
                .zIndex(2)
            }
            if let target = editing {
                HoldingEditor(target: target, closeRequests: closeRequests) { editing = nil }
                    .id(target.id)
                    .geometryGroup()
                    .transition(.move(edge: .bottom))
                    .zIndex(3)
            }
            if showingAccounts {
                AccountsEditor { showingAccounts = false }
                    .transition(.move(edge: .bottom))
                    .zIndex(3)
            }
        }
        .animation(.snappy(duration: 0.22), value: showingMenu)
        .onChange(of: section) { showingMenu = false }
        .onChange(of: owner) { showingMenu = false }
        .onChange(of: model.spreadsheet?.id) { showingMenu = false }
        .onChange(of: model.overviewAsked) { section = .overview }
        // Going to another page leaves the import of a file.
        .onChange(of: section) { model.importing = false }
    }

    private var desk: some View {
        ZStack(alignment: .trailing) {
            HStack(spacing: 0) {
                // Picking a view, even the one already open, leaves a holding's page.
                Sidebar(section: Binding(get: { section }, set: { section = $0; detail = nil }),
                        owner: $owner, showingAccount: $showingAccount) {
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
                    .geometryGroup()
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
    }

    /// What both layouts do when the portfolio changes or the app opens.
    private struct Shared: ViewModifier {
        let screen: PortfolioScreen
        func body(content: Content) -> some View { screen.shared(content) }
    }

    private func shared(_ content: some View) -> some View {
        content
        .animation(.snappy(duration: 0.22), value: editing?.id)
        .animation(.snappy(duration: 0.22), value: showingAccounts)
        .onChange(of: model.view?.owners ?? []) { _, owners in
            // The owner being shown may have been renamed or emptied.
            if let owner, !owners.contains(owner) { self.owner = nil }
        }
        .onAppear {
            if Device.development {
                grouping = .type
                // Development only: COFFEECAN_SORT=Gain orders the Overview by a column.
                sort = OverviewSort(rawValue: ProcessInfo.processInfo.environment["COFFEECAN_SORT"] ?? "") ?? .value
                ascending = false
            }
            // Development only: COFFEECAN_OWNER=name narrows the app to one owner.
            if let name = ProcessInfo.processInfo.environment["COFFEECAN_OWNER"] { owner = name }
            #if os(macOS)
            // Development only: COFFEECAN_FORMS=folder writes a picture of every form there and quits.
            if Device.development, let folder = ProcessInfo.processInfo.environment["COFFEECAN_FORMS"] {
                FormPictures.write(to: folder, model: model)
            }
            #endif
            switch ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] {
            case "add", "bank", "deposit", "fund", "construction", "personal", "home": editing = .new
            case "holding":
                // Development only: COFFEECAN_HOLDING=name picks which; a stock otherwise.
                let wanted = ProcessInfo.processInfo.environment["COFFEECAN_HOLDING"]?.lowercased()
                // COFFEECAN_FROM=Income opens it as if from that view.
                if let from = ProcessInfo.processInfo.environment["COFFEECAN_FROM"].flatMap(AppSection.init(rawValue:)) { section = from }
                detail = model.view?.holdings.first { holding in
                    wanted.map { holding.name.lowercased().contains($0) || holding.key.lowercased().contains($0) }
                        ?? (holding.priceSource == "ticker" && holding.assetType == "Stocks")
                }?.id
            case "offplan": editing = model.view?.holdings.first { $0.offPlan != nil }.map(EditorTarget.existing)
            case "edit":
                // Development only: COFFEECAN_HOLDING=name picks which; the first otherwise.
                let wanted = ProcessInfo.processInfo.environment["COFFEECAN_HOLDING"]?.lowercased()
                editing = (wanted.flatMap { name in model.view?.holdings.first { $0.name.lowercased() == name || $0.key.lowercased() == name } }
                           ?? model.view?.holdings.first).map(EditorTarget.existing)
            case "property": editing = model.view?.holdings.first { $0.assetType == "Real estate" }.map(EditorTarget.existing)
            case "debt": editing = model.view?.holdings.first { $0.debt }.map(EditorTarget.existing)
            case "plaindebt": editing = model.view?.holdings.first { $0.debt && $0.securedBy == nil && $0.subtype != "Mortgage" }.map(EditorTarget.existing)
            case "bond": editing = model.view?.holdings.first { $0.bond != nil }.map(EditorTarget.existing)
            case "gold": editing = model.view?.holdings.first { $0.key == goldSymbol }.map(EditorTarget.existing)
            case "account": showingAccount = true; showingMenu = true
            case "menu": showingMenu = true
            case "accounts": showingAccounts = true
            case "owner": owner = model.view?.owners.first
            case "byaccount": grouping = .account
            case "byholding": grouping = .holding
            case "byowner": grouping = .owner
            case "composition", "allocation", "nested", "targets", "targetsedit", "rebalance": section = .composition
            case "performance", "performanceopen", "performancelots": section = .performance
            case "income": section = .income
            case "taxes": section = .taxes
            case "closed": section = .closed
            case "private": section = .privateFunds
            case "privatefund": editing = model.view?.holdings.first { $0.commitment != nil }.map(EditorTarget.existing)
            case "review": section = .review
            case "settings": section = .settings
            case "import": model.importing = true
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

    /// Space above a page's first line.
    private var pageTop: CGFloat { Device.phone ? 14 : 34 }

    /// The part of the window to the right of the sidebar: the view picked,
    /// and over it the page of a holding when one is open. The view stays
    /// underneath as it was, to come back to.
    private var page: some View {
        let shown: (holding: HoldingView, view: PortfolioView)? = detail.flatMap { id in
            guard let whole = model.view else { return nil }
            let view = owner.map { scopeToOwner(view: whole, owner: $0) } ?? whole
            return (view.holdings.first { $0.id == id } ?? whole.holdings.first { $0.id == id }).map { ($0, view) }
        }
        return ZStack {
            sectionPage
                .opacity(shown == nil ? 1 : 0)
                .allowsHitTesting(shown == nil)
            if let shown {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        // A phone has its bar fixed above the page.
                        if !Device.phone { TopBar(add: add) }
                        HoldingPage(holding: shown.holding, view: shown.view, from: section.rawValue,
                                    back: { detail = nil }, edit: { change(shown.holding.id) }, open: { detail = $0 })
                            .padding(.top, Device.phone ? 6 : 14)
                    }
                    .frame(maxWidth: 900)
                    .padding(.horizontal, Device.margin)
                    .padding(.bottom, 48)
                    .frame(maxWidth: .infinity)
                }
                .scrollIndicators(.never)
                .defaultScrollAnchor(Device.scrollStart)
                .modifier(PullsFresh())
                .background(Ink.background)
                .id(shown.holding.id)
            }
        }
    }

    /// The import of a file, which has the page while it is open (the Mac only).
    @ViewBuilder
    private func importPage(_ whole: PortfolioView) -> some View {
        ImportView(view: whole) { model.importing = false }
    }

    private var sectionPage: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if !Device.phone { TopBar(add: add) }
                LicenseLine().padding(.top, Device.phone ? 10 : 14).padding(.leading, 0)
                if let whole = model.view {
                    // Everything below shows one owner's part when one is picked.
                    let view = owner.map { scopeToOwner(view: whole, owner: $0) } ?? whole
                    if model.importing {
                        importPage(whole).padding(.top, pageTop)
                    } else {
                    switch section {
                    // Redrawn when balances are hidden or shown.
                    case .overview: Group { content(view) }.id("\(model.hideBalances) \(model.dateStyle.rawValue)")
                    case .composition: CompositionView(view: view, whole: whole) { edit($0) }.padding(.top, pageTop)
                    case .performance: PerformanceView(view: view) { edit($0) }.padding(.top, pageTop)
                    case .income: IncomeView(view: view) { edit($0) }.padding(.top, pageTop)
                    case .taxes: TaxesView(view: view, saved: whole.taxInputs, owner: owner) { edit($0) }.padding(.top, pageTop)
                    case .closed: ClosedView(view: whole, owner: owner).padding(.top, pageTop)
                    case .privateFunds: PrivateFundsView(view: view) { edit($0) }.padding(.top, pageTop)
                    // What Review lists is there to be changed: it opens the editor.
                    case .review: ReviewView(view: whole) { change($0) }.padding(.top, pageTop)
                    case .settings:
                        SettingsView {
                            showingAccount = false
                            showingAccounts = true
                        }
                        .padding(.top, pageTop)
                    }
                    }
                } else {
                    Group {
                        if let problem = model.problem {
                            Text(problem).font(.body14).foregroundStyle(Ink.alert)
                        } else {
                            Loading(text: "Reading your spreadsheet")
                        }
                    }
                    .frame(maxWidth: .infinity, minHeight: 420)
                }
            }
            .frame(maxWidth: 900)
            .padding(.horizontal, Device.margin)
            .padding(.bottom, 48)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        .scrollDismissesKeyboard(.interactively)
        .defaultScrollAnchor(Device.scrollStart)
        .modifier(PullsFresh())
        // A click anywhere else closes the account panel.
        .simultaneousGesture(TapGesture().onEnded { if showingAccount { showingAccount = false } }, including: showingAccount ? .all : .subviews)
    }

    /// Opens the form for a new holding, or the purchase screen once the free
    /// trial is over and the app is read-only.
    private func add() {
        guard !model.viewOnly else { return }
        if License.shared.readOnly { License.shared.offering = true } else { editing = .new }
    }

    /// Opens a holding's page, to read. The editor is a button on it.
    private func edit(_ holdingID: String) {
        if model.view?.holdings.contains(where: { $0.id == holdingID }) == true {
            detail = holdingID
        }
    }

    /// Opens the editor on the whole holding, whatever part of it was clicked.
    private func change(_ holdingID: String) {
        // Only to view: the holding's page, never the form.
        if model.viewOnly { return edit(holdingID) }
        if let holding = model.view?.holdings.first(where: { $0.id == holdingID }) {
            editing = .existing(holding)
        }
    }

    @ViewBuilder
    private func content(_ view: PortfolioView) -> some View {
        Hero(view: view).padding(.top, pageTop)

        let compact = ["open", "byaccount", "byholding"].contains(ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] ?? "")
        if model.history == nil, !compact {
            // Still being read: the chart's place is kept, so that the page does not jump when it arrives.
            HistoryChart(history: nil, now: nil, range: $range).padding(.top, 30)
            RecapStrip(recap: Recap(week: nil, month: nil, yearToDate: nil, year: nil)).padding(.top, 22)
        } else if let whole = model.history, whole.dates.count > 1, !compact {
            let history = owner.map { historyForOwner(history: whole, owner: $0) } ?? whole
            if history.dates.count > 1 {
                HistoryChart(history: history, now: view.total.value, range: $range).padding(.top, 30)
                // What the assets gained, not how far net worth moved: money put in is no gain. Past prices
                // are the same whoever owns the holding, so they come from the whole history.
                RecapStrip(recap: gains(view: view, history: whole)).padding(.top, 22)
            } else if let owner {
                Text("History for \(owner) starts today. It builds from the day an owner is first recorded.")
                    .font(.body13)
                    .foregroundStyle(Ink.muted)
                    .padding(.top, 26)
            }
        }

        if Device.phone {
            FindOrGroup(text: $search) {
                GroupBy(options: Grouping.allCases.map { ($0, $0.rawValue) }, selection: $grouping)
            }
            .padding(.top, 30)
        } else {
            HStack(alignment: .top) {
                GroupBy(options: Grouping.allCases.map { ($0, $0.rawValue) }, selection: $grouping)
                Spacer()
                SearchBox(text: $search)
            }
            .padding(.top, 40)
        }

        if view.holdings.isEmpty {
            VStack(spacing: 14) {
                Text("Nothing here yet").font(.ui(size: 17, weight: .medium)).foregroundStyle(Ink.text)
                // A file first (Isaac, 2026-12-05: quicker and more exact than typing, so it is what is offered
                // first), and by hand beside it.
                Text("Import an account from the file your bank or broker lets you download: every holding at once, with its dates and costs. Or add what you own and owe by hand.")
                    .font(.body14).foregroundStyle(Ink.muted).multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true).frame(maxWidth: 520)
                // A spreadsheet shared to look at takes neither.
                if !model.viewOnly {
                    let buttons = Group {
                        Button("Import from a file") { model.importing = true }.buttonStyle(PrimaryButtonStyle())
                        Button("Add a holding by hand", action: add).buttonStyle(QuietButtonStyle(tint: Ink.text))
                    }
                    if Device.phone { VStack(spacing: 10) { buttons } } else { HStack(spacing: 10) { buttons } }
                }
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
                    HoldingRow(holding: holding, among: view, indent: 0, today: showToday) { edit(holding.id) }
                }
            }
            .padding(.top, 34)
        }

        Footer(showingNotices: $showingNotices).padding(.top, 30)
    }

    /// Orders by a column, or turns the order round when it is already the one.
    private func sortBy(_ column: OverviewSort) {
        // Figures start largest first, names A to Z.
        if sort == column { ascending.toggle() } else { sort = column; ascending = column == .name }
        // On a phone the figure sorted by is the one shown under the value.
        if column == .today { showToday = true } else if column == .gain { showToday = false }
    }

    private func groups(_ view: PortfolioView) -> some View {
        // A group's size is what it comes to either way, as its bar shows:
        // a debt of 300,000 sits beside assets of 300,000.
        let lines = sort.ordered(grouping.lines(in: view), ascending: ascending, name: { $0.label.isEmpty ? grouping.unlabelled : $0.label }) { line in
            switch sort {
            case .value: abs(line.value)
            case .gain: line.gain
            case .today: line.dayChange
            case .name: nil
            }
        }
        let title: (String) -> String = { id in view.holdings.first { $0.id == id }?.rowTitle ?? "" }
        let holdingFigure: (HoldingView) -> Double? = { holding in
            switch sort {
            // Debts, being negative, come after the assets.
            case .value: holding.value.map { $0 * (holding.debt ? -1 : 1) }
            case .gain: holding.gain
            case .today: holding.dayChange.map { $0 * (holding.debt ? -1 : 1) }
            case .name: nil
            }
        }
        let partFigure: (Position) -> Double? = { part in
            switch sort {
            case .value: part.value.map { $0 * (part.debt ? -1 : 1) }
            case .gain: part.gain
            case .today: part.dayChange.map { $0 * (part.debt ? -1 : 1) }
            case .name: nil
            }
        }
        let largest = lines.map { abs($0.value) }.max() ?? 1
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                // A click on the first heading orders by name; another turns the order round.
                Button { sortBy(.name) } label: {
                    HStack(spacing: 3) {
                        Eyebrow(grouping == .tax ? "Tax treatment" : grouping.rawValue)
                        if sort == .name, !Device.phone {
                            Image(systemName: ascending ? "arrow.up" : "arrow.down")
                                .font(.ui(size: 8, weight: .bold)).foregroundStyle(Ink.muted)
                        }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Sort by name")
                Spacer()
                if Device.phone {
                    // One figure fits under the value: a tap changes which.
                    Button { showToday.toggle() } label: {
                        HStack(spacing: 5) {
                            Eyebrow(showToday ? "Value · Today" : "Value · Gain")
                            Image(systemName: "arrow.left.arrow.right").font(.ui(size: 8, weight: .bold)).foregroundStyle(Ink.faint)
                        }
                        .padding(.vertical, 8).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .padding(.vertical, -8)
                    // And one button for the order, which opens the choices.
                    Button { choosingSort.toggle() } label: {
                        HStack(spacing: 4) {
                            Eyebrow("By \(sort.rawValue)")
                            Image(systemName: ascending ? "arrow.up" : "arrow.down")
                                .font(.ui(size: 8, weight: .bold)).foregroundStyle(Ink.muted)
                        }
                        .padding(.vertical, 8).padding(.leading, 14).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .padding(.vertical, -8)
                } else {
                    // A click on a heading orders by it; another turns the order round.
                    ForEach(OverviewSort.figures) { column in
                        Button { sortBy(column) } label: {
                            HStack(spacing: 3) {
                                if sort == column {
                                    Image(systemName: ascending ? "arrow.up" : "arrow.down")
                                        .font(.ui(size: 8, weight: .bold)).foregroundStyle(Ink.muted)
                                }
                                Eyebrow(column.rawValue)
                            }
                            .frame(width: column == .value ? Column.value : column == .gain ? Column.gain : Column.today, alignment: .trailing)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .help("Sort by \(column == .today ? "today's change" : column.rawValue.lowercased())")
                    }
                }
            }
            .padding(.horizontal, Column.edge)
            .padding(.bottom, 8)
            if Device.phone, choosingSort {
                Flow(spacing: 5) {
                    ForEach(OverviewSort.allCases) { column in
                        Chip(title: column.rawValue + (sort == column ? (ascending ? " ↑" : " ↓") : ""), selected: sort == column) {
                            sortBy(column)
                        }
                    }
                }
                .padding(.bottom, 10)
            }
            Hairline()
            let searching = !search.trimmingCharacters(in: .whitespaces).isEmpty
            if grouping == .holding || searching {
                // Everything on its own row, in the order picked; while searching, what matches.
                let all = sort.ordered(view.holdings.filter { $0.value != nil && $0.matches(search) }.sorted { $0.name < $1.name },
                                       ascending: ascending, name: \.rowTitle, holdingFigure)
                ForEach(all, id: \.id) { holding in
                    HoldingRow(holding: holding, among: view, indent: 0, today: showToday) { edit(holding.id) }
                    Hairline()
                }
                if all.isEmpty, searching {
                    Text("Nothing matches \(search.trimmingCharacters(in: .whitespaces)).").font(.body13).foregroundStyle(Ink.muted)
                        .padding(.vertical, 14).padding(.horizontal, Column.edge)
                }
            }
            ForEach(searching ? [] : lines, id: \.label) { line in
                let key = "\(grouping.rawValue)/\(line.label)"
                let isOpen = expanded.contains(key)
                GroupRow(line: line, name: line.label.isEmpty ? grouping.unlabelled : line.label,
                         share: abs(line.value) / max(largest, 1), isOpen: isOpen, today: showToday) {
                    if isOpen { expanded.remove(key) } else { expanded.insert(key) }
                }
                if isOpen, grouping.splitsHoldings {
                    // The part of each holding that sits under this line.
                    let parts = sort.ordered(view.positions.filter {
                        $0.value != nil && grouping.label(of: $0).trimmingCharacters(in: .whitespaces) == line.label
                    }, ascending: ascending, name: { title($0.holdingId) }, partFigure)
                    ForEach(Array(parts.enumerated()), id: \.offset) { _, part in
                        if let holding = view.holdings.first(where: { $0.id == part.holdingId }) {
                            HoldingRow(holding: holding, part: part, indent: 26, today: showToday) { edit(holding.id) }
                        }
                    }
                } else if isOpen {
                    let members = sort.ordered(view.holdings.filter {
                        $0.value != nil && grouping.label(of: $0).trimmingCharacters(in: .whitespaces) == line.label
                    }, ascending: ascending, name: \.rowTitle, holdingFigure)
                    ForEach(members, id: \.id) { holding in
                        HoldingRow(holding: holding, among: view, indent: 26, today: showToday) { edit(holding.id) }
                    }
                }
                Hairline()
            }
        }
        .animation(.snappy(duration: 0.18), value: expanded)
        // The order by name is remembered between launches; which way round is not, and names start A to Z.
        .onAppear { if sort == .name { ascending = true } }
    }
}

struct TopBar: View {
    @EnvironmentObject private var model: AppModel
    /// The page's name, on a phone, where the bar stays put above it.
    var title = ""
    /// Opens the menu, on a phone.
    var menu: (() -> Void)?
    let add: () -> Void

    private var statusLine: some View {
        Group {
            if model.working {
                Text(model.status).font(.ui(size: 12)).foregroundStyle(Ink.faint)
            } else if let problem = model.problem {
                Text(problem).font(.ui(size: 12)).foregroundStyle(Ink.alert).lineLimit(Device.phone ? 3 : 1)
            }
        }
    }

    var body: some View {
        if let menu {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 2) {
                    Button(action: menu) {
                        HStack(spacing: 10) {
                            Image(systemName: "line.3.horizontal").font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.muted)
                            Text(title).font(.ui(size: 16, weight: .semibold)).foregroundStyle(Ink.text).lineLimit(1)
                        }
                        .frame(height: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    Spacer(minLength: 8)
                    buttons
                }
                .padding(.horizontal, Device.gutter)
                if model.working || model.problem != nil {
                    statusLine.padding(.horizontal, Device.gutter).padding(.bottom, 8)
                }
                Hairline()
            }
        } else {
            HStack(spacing: 6) {
                statusLine
                Spacer()
                buttons
            }
            .frame(height: 32)
            .padding(.top, 34)
        }
    }

    @ViewBuilder
    private var buttons: some View {
        Button {
            model.refresh(force: true)
        } label: {
            Image(systemName: "arrow.clockwise").font(.ui(size: 12, weight: .semibold))
        }
        .buttonStyle(QuietButtonStyle())
        .disabled(model.working)
        .help("Get fresh prices")

        Button {
            model.hideBalances.toggle()
        } label: {
            Image(systemName: model.hideBalances ? "eye.slash" : "eye").font(.ui(size: 12, weight: .semibold))
                .frame(width: 18)
        }
        .buttonStyle(QuietButtonStyle(tint: model.hideBalances ? Ink.text : Ink.muted))
        .help(model.hideBalances ? "Show balances" : "Hide balances")

        if model.sample {
            // In place of Add: the way from the sample to one's own.
            Button(Device.phone ? "Start yours" : "Sample data · Start yours") { model.leaveSample() }
                .buttonStyle(PrimaryButtonStyle())
                .help("This is a made-up portfolio. Sign in with Google to start your own.")
        } else if model.viewOnly {
            // In place of Add: what the user may do with this profile.
            Text("View only").font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.muted)
                .padding(.horizontal, 12).padding(.vertical, 7)
                .overlay(Capsule().strokeBorder(Ink.line, lineWidth: 1))
                .help("This spreadsheet is shared with you to view. Its owner can make you an editor in Google Sheets.")
        } else {
            // Beside Add (Isaac, 2026-12-04: it should be where it is seen): a whole account at a time, from a file.
            // A phone's bar has no room for it: there it is in Settings and on an empty portfolio.
            if !Device.phone, !model.importing {
                Button("Import") { model.importing = true }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    .disabled(model.view == nil)
                    .help("Bring an account up to date from a file your bank or broker lets you download")
            }
            Button("Add", action: add)
                .buttonStyle(PrimaryButtonStyle())
                .disabled(model.view == nil)
        }
    }
}

/// The views of the app, listed in the sidebar.
enum AppSection: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case review = "Review"
    case composition = "Allocation"
    case performance = "Performance"
    case income = "Income"
    case taxes = "Taxes"
    case privateFunds = "Private funds"
    case closed = "Sold"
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
            HStack(spacing: 7) {
                BrandMark(size: Device.phone ? 26 : 22)
                Text("Coffee Can").font(.ui(size: 13, weight: .semibold)).foregroundStyle(Ink.text)
            }
            .padding(.leading, 8)
            VStack(spacing: 2) {
                // Settings is reached by the cog below, not from this list.
                // Private funds has an entry once there is one.
                let hasFunds = model.view?.holdings.contains { $0.commitment != nil } ?? false
                // Review is a list of things to update: nothing for somebody who may only look.
                ForEach(AppSection.allCases.filter { $0 != .settings && ($0 != .privateFunds || hasFunds || section == .privateFunds) && !($0 == .review && model.viewOnly && !model.sample) }) { item in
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
                            .font(.ui(size: 12)).foregroundStyle(Ink.muted).lineLimit(1)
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
                    Image(systemName: "gearshape").font(.ui(size: 13, weight: .medium))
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
        .padding(.top, Device.phone ? 18 : 40)
        .padding(.bottom, 16)
        .frame(width: Device.phone ? 280 : 190, alignment: .leading)
        // On a phone it lies over the page, so it needs its own ground and edge.
        .background(Device.phone ? Ink.background.ignoresSafeArea() : nil)
        .overlay(alignment: .trailing) {
            if Device.phone { Rectangle().fill(Ink.line).frame(width: 1).ignoresSafeArea() }
        }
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
                    .font(.ui(size: 13, weight: .medium))
                    .foregroundStyle(selected || hovering ? Ink.text : Ink.muted)
                    .lineLimit(1)
                if count > 0 {
                    Text("\(count)").font(.ui(size: 11, weight: .medium)).monospacedDigit()
                        .foregroundStyle(Ink.muted)
                        .padding(.horizontal, 6).padding(.vertical, 1)
                        .background(Capsule().fill(selected ? Ink.background : Ink.surface))
                }
            }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 10)
                .padding(.vertical, Device.phone ? 11 : 7)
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
            .font(.ui(size: size * 0.42, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(RoundedRectangle(cornerRadius: size * 0.24).fill(hue))
    }
}

/// The panel over the profile button: the profiles, to switch between, and
/// where to get help. Everything else that used to be here is in Settings.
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
            if model.sample {
                Button("Sign in to start your own") { close(); model.leaveSample() }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10)
            } else {
                Button("Manage profiles", action: manage)
                    .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
            }
            // Opens the support page in the browser, which says where bugs and
            // requests go; nothing from the spreadsheet goes with it.
            Button("Help and support") { visit("https://getcoffeecan.com/support") }
                .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
        }
        .padding(16)
        .frame(width: 286, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 12).fill(Ink.background))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Ink.line, lineWidth: 1))
    }
}

private extension ProfileMenu {
    func visit(_ address: String) {
        close()
        if let url = URL(string: address) { openInBrowser(url) }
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
                    .font(.ui(size: 11, weight: current ? .semibold : .regular))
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
    @ObservedObject private var license = License.shared
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var lock: AppLock
    let manageAccounts: () -> Void
    @State private var confirmingSignOut = false
    @State private var appearance = Appearance.saved
    /// The danger zone: the open profile's name as typed, and how the deleting went.
    @State private var deleteTyped = ""
    @State private var deleting = false
    @State private var deleteProblem: String?

    /// The groups the page is in (Isaac, 2026-12-06: thirteen sections on one scroll were "very unruly"; "it might
    /// need own side bar and grouping"). What belongs to the open profile stands apart from what belongs to the app.
    enum Group: String, CaseIterable {
        case profiles = "Profiles", thisProfile = "This profile", data = "Import and export"
        case display = "Display and privacy", assistant = "AI assistant", account = "Account", help = "Help"
    }
    /// What a group is called on the page. The open profile's group goes by the profile's own name (Isaac,
    /// 2026-12-06: "This profile" did not say which).
    private func title(_ group: Group) -> String {
        guard group == .thisProfile, let name = model.spreadsheet?.name, !name.isEmpty else { return group.rawValue }
        return name
    }
    /// The group shown. On a phone none to begin with: the page is then the list of groups.
    /// Development only: COFFEECAN_SETTINGS="This profile" opens a group, on a phone too.
    @State private var group: Group? = Group.allCases.first { $0.rawValue.caseInsensitiveCompare(ProcessInfo.processInfo.environment["COFFEECAN_SETTINGS"] ?? "") == .orderedSame }
        ?? (Device.phone ? nil : .profiles)

    /// The groups there is something in, here and now.
    private var groups: [Group] {
        Group.allCases.filter { group in
            switch group {
            // In the sample too, so that sharing and the assistant can be tried and shown.
            case .thisProfile: model.spreadsheet != nil
            case .assistant:
                #if os(macOS)
                true
                #else
                false
                #endif
            case .data:
                #if os(macOS)
                true
                #else
                model.view != nil
                #endif
            default: true
            }
        }
    }

    private func shows(_ wanted: Group) -> Bool { group == wanted }

    var body: some View {
        VStack(alignment: .leading, spacing: 34) {
            if Device.phone {
                if let group {
                    // A group's page, with the way back to the list.
                    Button { self.group = nil } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "chevron.left").font(.system(size: 12, weight: .semibold))
                            Text("Settings").font(.ui(size: 14, weight: .medium))
                        }
                        .foregroundStyle(Ink.muted).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    Text(title(group)).font(.ui(size: 24, weight: .semibold)).lineLimit(1).tracking(-0.4).foregroundStyle(Ink.text)
                        .padding(.top, -16)
                    sections
                } else {
                    Eyebrow("Settings")
                    VStack(alignment: .leading, spacing: 0) {
                        Hairline()
                        ForEach(groups, id: \.self) { entry in
                            Button { group = entry } label: {
                                HStack {
                                    Text(title(entry)).font(.ui(size: 16, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                                    Spacer()
                                    Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Ink.faint)
                                }
                                .padding(.vertical, 16).contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            Hairline()
                        }
                    }
                }
            } else {
                Eyebrow("Settings")
                HStack(alignment: .top, spacing: 44) {
                    VStack(alignment: .leading, spacing: 2) {
                        ForEach(groups, id: \.self) { entry in
                            let selected = group == entry
                            Button { group = entry } label: {
                                Text(title(entry)).font(.ui(size: 14, weight: selected ? .medium : .regular)).lineLimit(1)
                                    .foregroundStyle(selected ? Ink.text : Ink.muted)
                                    .padding(.horizontal, 12).padding(.vertical, 8)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .background(RoundedRectangle(cornerRadius: 8).fill(selected ? Ink.surface : .clear))
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .frame(width: 190).padding(.leading, -12)
                    sections.frame(maxWidth: 640, alignment: .leading)
                }
            }
        }
        .frame(maxWidth: Device.phone ? 640 : 900, alignment: .leading)
        .onChange(of: model.sample) { _, _ in if let group, !groups.contains(group) { self.group = Device.phone ? nil : .profiles } }
    }

    /// The parts of the group shown. They stand in the file in the order of what is changed most often (Isaac,
    /// 2026-12-05); each is shown only in its group.
    @ViewBuilder private var sections: some View {
        VStack(alignment: .leading, spacing: 34) {
            if shows(.profiles) {
            if model.sample {
                part("Sample data") {
                    Text("This is a made-up portfolio that comes with the app, so that you can look around before signing in. Nothing in it can be changed, and nothing is sent anywhere.")
                        .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    Button("Sign in with Google to start your own") { model.leaveSample() }
                        .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10)
                }
            }
            if !model.sample {
            part("Profiles") {
                Text("Each profile is its own spreadsheet in your Google Drive, with its own holdings and history.")
                    .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                VStack(alignment: .leading, spacing: 0) {
                    Hairline()
                    ForEach(model.profiles, id: \.id) { sheet in
                        let current = sheet.id == model.spreadsheet?.id
                        Row(inset: 34) {
                            ProfileTile(sheet: sheet, size: 32)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(sheet.name.isEmpty ? "Untitled" : sheet.name).font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text)
                                if current { Text(model.viewOnly ? "Open now · view only" : "Open now").font(.ui(size: 12)).foregroundStyle(Ink.muted) }
                            }
                        } controls: {
                            // Only for the one that is open (Isaac, 2026-12-06: the rows had too many links).
                            if current, let url = URL(string: sheet.url), !sheet.url.isEmpty {
                                Button("Open in Google Sheets") { openInBrowser(url) }.buttonStyle(QuietButtonStyle())
                            }
                            if !current {
                                // "Hide", not "Remove" (Isaac, 2026-12-06): nothing is removed but a line here.
                                Button("Hide") { model.removeProfile(sheet) }.buttonStyle(QuietButtonStyle())
                                    .help("Takes it off this list and the menu. The spreadsheet stays in your Google Drive.")
                                Button("Switch to it") { model.open(sheet) }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                            }
                        }
                        .padding(.vertical, 10)
                        Hairline()
                    }
                }
                Flow(spacing: 4) {
                    Button("New profile") { model.startNewSpreadsheet() }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                    Button("Look in your Drive for others") { model.refreshProfiles() }.buttonStyle(QuietButtonStyle())
                    Button("Open one shared with you") { model.openShared() }.buttonStyle(QuietButtonStyle())
                        .help("A Coffee Can spreadsheet somebody shared with you in Google Sheets. Google asks you to choose it, which lets this app open it.")
                }
                .padding(.leading, -10)
                BrowserWait(centered: false)
                if let problem = model.sharingProblem {
                    Text(problem).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                }
                if !model.removedProfiles.isEmpty {
                    let count = model.removedProfiles.count
                    Row(spacing: 2) {
                        Text("\(count) profile\(count == 1 ? "" : "s") hidden in this app. The spreadsheet\(count == 1 ? " is" : "s are") still in your Drive.")
                            .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    } controls: {
                        Button("Show again") { model.restoreRemovedProfiles() }.buttonStyle(QuietButtonStyle())
                    }
                }
            }
            }
            }
            if shows(.thisProfile) {
            if model.spreadsheet != nil {
                part("Sharing") { SharingSettings(profile: model.spreadsheet.map { $0.name.isEmpty ? "this profile" : $0.name } ?? "this profile") }
            }
            if !model.viewOnly {
                part("Accounts and owners") {
                    Text("Where things are held, who owns them and how they are taxed.")
                        .font(.body13).foregroundStyle(Ink.muted)
                    Button("Manage accounts and owners", action: manageAccounts)
                        .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10)
                }
            }
            }
            if shows(.data) {
            if !model.viewOnly {
                part("Import") {
                    Text("Bring an account up to date from a file your bank or broker lets you download. You say once which column is what; every change is shown before it is made.")
                        .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    Button("Import from a CSV file") { model.importing = true }
                        .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10)
                }
            }
            // A copy out of the app, for anyone who can see it: a viewer's too. On every device.
            if let whole = model.view {
                part("Export") { ExportSettings(view: whole, profile: model.spreadsheet?.name ?? "Coffee Can") }
            }
            }
            if shows(.display) {
            part("Display") {
                VStack(alignment: .leading, spacing: 8) {
                    label("Appearance")
                    HStack(spacing: 5) {
                        ForEach(Appearance.allCases, id: \.self) { choice in
                            Chip(title: choice.title, selected: appearance == choice) {
                                appearance = choice
                                UserDefaults.standard.set(choice.rawValue, forKey: Appearance.key)
                                Appearance.apply(choice)
                            }
                        }
                    }
                }
                // Kept in the spreadsheet, so not a viewer's to choose.
                if !model.viewOnly {
                    VStack(alignment: .leading, spacing: 8) {
                        label("Show amounts in")
                        Flow(spacing: 5) {
                            ForEach(commonCurrencies, id: \.self) { code in
                                Chip(title: code, selected: code == model.view?.viewCurrency) { model.setViewCurrency(code) }
                            }
                        }
                    }
                }
                VStack(alignment: .leading, spacing: 8) {
                    label("Look")
                    // A small picture of each, so that it is seen before it is chosen (Isaac, 2026-12-06).
                    Flow(spacing: 12) {
                        ForEach(Look.allCases, id: \.self) { choice in
                            LookPreview(look: choice, selected: model.look == choice) { model.look = choice }
                        }
                    }
                }
                VStack(alignment: .leading, spacing: 8) {
                    label("Dates in the app")
                    Flow(spacing: 5) {
                        ForEach(Dates.Style.allCases, id: \.self) { style in
                            Chip(title: style.example, selected: model.dateStyle == style) { model.dateStyle = style }
                        }
                    }
                }
            }
            part("Privacy") {
                VStack(alignment: .leading, spacing: 8) {
                    label("Lock the app")
                    HStack(spacing: 5) {
                        Chip(title: "Off", selected: !lock.enabled) { lock.setEnabled(false) }
                        Chip(title: Device.phone ? "Face ID or passcode" : "Touch ID or password", selected: lock.enabled) { lock.setEnabled(true) }
                        if lock.enabled {
                            Button("Lock now") { lock.lock() }.buttonStyle(QuietButtonStyle())
                        }
                    }
                    Text(Device.phone
                         ? "Asked for when the app opens and after five minutes in the background."
                         : "Asked for when the app opens, after five minutes in the background, and when the Mac sleeps.")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    if let problem = lock.problem {
                        Text(problem).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            part("Review") {
                VStack(alignment: .leading, spacing: 8) {
                    label("Ask me about payments I have not recorded")
                    HStack(spacing: 5) {
                        Chip(title: "On", selected: model.paymentPrompts) { model.paymentPrompts = true }
                        Chip(title: "Off", selected: !model.paymentPrompts) { model.paymentPrompts = false }
                    }
                    Text("The Review page asks what arrived of the dividends, interest and rent that were due. Where a holding's earlier payments come at a regular pace, it asks the day after the next one was due; otherwise once the month is over. The rest of the Review page is not affected.")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                }
            }
            }
            #if os(macOS)
            if shows(.assistant) { part("Connect an AI assistant") { AssistantSettings() } }
            #endif
            if shows(.account) {
            if license.state != .unlocked, license.state != .loading {
                part("Purchase") {
                    Text(license.readOnly
                         ? "Your free trial has ended. The app is read-only until it is unlocked with a one-time purchase."
                         : "You are on the free trial. A one-time purchase unlocks the app for good, on the iPhone, the iPad and the Mac.")
                        .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    Flow(spacing: 2) {
                        Button("Unlock Coffee Can") { license.offering = true }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                        Button("Restore purchase") { Task { await license.restore() } }.buttonStyle(QuietButtonStyle())
                        Button("Redeem a code") { license.redeemCode() }.buttonStyle(QuietButtonStyle())
                    }
                    .padding(.leading, -10)
                    if let problem = license.problem, !license.offering {
                        Text(problem).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            if !model.sample {
            part("Google account") {
                Text("Signed in as \(model.account ?? "your Google account").").font(.body13).foregroundStyle(Ink.muted)
                if confirmingSignOut {
                    Row(spacing: 6) {
                        Text("Sign out on this \(Device.name)? Your spreadsheets stay as they are.")
                            .font(.body13).foregroundStyle(Ink.text).fixedSize(horizontal: false, vertical: true)
                    } controls: {
                        Button("Sign out") { model.signOut() }.buttonStyle(QuietButtonStyle(tint: Ink.alert))
                        Button("Stay signed in") { confirmingSignOut = false }.buttonStyle(QuietButtonStyle())
                    }
                } else {
                    Button("Sign out") { confirmingSignOut = true }
                        .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
                }
                // Coffee Can keeps no account of its own: what can be withdrawn is its access to the Google
                // account, and that is done at Google (Isaac, 2026-12-10, for Apple's review).
                Text("Coffee Can has no account of its own. To take away its access to your Google account, on every device, remove it at Google. Your spreadsheets stay in your Drive.")
                    .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                Button("Remove Coffee Can's access at Google") { open("https://myaccount.google.com/permissions") }
                    .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
            }
            }
            }
            if shows(.thisProfile), !model.sample, !model.viewOnly, let sheet = model.spreadsheet {
                // Deleting a profile for good (Isaac, 2026-12-06): its name typed first, so that it is meant.
                let name = sheet.name.isEmpty ? "Untitled" : sheet.name
                part("Danger zone", danger: true) {
                    // The name in bold: it is what has to be typed (Isaac, 2026-12-06).
                    (Text("Delete ") + Text(name).font(.ui(size: 13, weight: .bold)).foregroundColor(Ink.text)
                        + Text(": its spreadsheet, with every holding and all its history, goes to the trash of your Google Drive, for everybody it is shared with too. Google keeps it there for 30 days."))
                        .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                    Row {
                        Field(label: "", text: $deleteTyped, prompt: "Type \(name) to delete it").frame(maxWidth: 300)
                    } controls: {
                        Button(deleting ? "Deleting" : "Delete this profile") {
                            deleting = true
                            deleteProblem = nil
                            Task {
                                do {
                                    try await model.deleteOpenProfile()
                                    deleteTyped = ""
                                } catch {
                                    deleteProblem = plainWords(error)
                                }
                                deleting = false
                            }
                        }
                        .buttonStyle(QuietButtonStyle(tint: Ink.alert))
                        .disabled(deleting || deleteTyped.trimmingCharacters(in: .whitespaces) != name)
                    }
                    if let deleteProblem {
                        Text(deleteProblem).font(.ui(size: 12)).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            if shows(.help) {
            part("Help") {
                Text("Found something wrong, or missing something? The support page says where to report a bug, ask for a feature or write to us. It opens in your browser; nothing from your spreadsheet is sent.")
                    .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                Flow(spacing: 2) {
                    Button("Help and support") { open("https://getcoffeecan.com/support") }
                        .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    Button("Privacy policy") { open("https://getcoffeecan.com/privacy") }.buttonStyle(QuietButtonStyle())
                    Button("Terms") { open("https://getcoffeecan.com/terms") }.buttonStyle(QuietButtonStyle())
                }
                .padding(.leading, -10)
            }
            }
        }
    }

    private func label(_ text: String) -> some View {
        Text(text).font(.body13).foregroundStyle(Ink.text)
    }

    private func open(_ address: String) {
        if let url = URL(string: address) { openInBrowser(url) }
    }

    /// One part of the page: its name, a rule, and what is in it.
    @ViewBuilder
    private func part<Content: View>(_ title: String, danger: Bool = false, @ViewBuilder content: () -> Content) -> some View {
        if danger {
            // Set apart by a light red border (Isaac, 2026-12-06), so that it is never taken for one more section.
            VStack(alignment: .leading, spacing: 14) {
                Text(title).font(.ui(size: 20, weight: .semibold)).tracking(-0.3).foregroundStyle(Ink.text)
                content()
            }
            .padding(20)
            .frame(maxWidth: .infinity, alignment: .leading)
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Ink.alert.opacity(0.4), lineWidth: 1))
        } else {
            plainPart(title, content: content)
        }
    }

    private func plainPart<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        // A line above each section (Isaac, 2026-12-05: the page was "too white" and a click could land in the
        // wrong section).
        VStack(alignment: .leading, spacing: 14) {
            Hairline().padding(.bottom, 14)
            Text(title).font(.ui(size: 20, weight: .semibold)).tracking(-0.3).foregroundStyle(Ink.text)
            content()
        }
    }
}

struct Hero: View {
    @EnvironmentObject private var model: AppModel
    let view: PortfolioView

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Eyebrow("Net worth")
                // How old the figures are: the last time the spreadsheet was read.
                if let updated = model.updatedText {
                    Text(updated).font(.ui(size: 12)).foregroundStyle(Ink.faint)
                }
            }
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(Format.money(view.total.value))
                    .font(.ui(size: Device.phone ? 48 : 68, weight: .semibold))
                    .tracking(Device.phone ? -1.6 : -2.2)
                    .monospacedDigit()
                    .foregroundStyle(Ink.text)
                    .lineLimit(1)
                    .minimumScaleFactor(0.5)
                Text(view.viewCurrency)
                    .font(.ui(size: 18, weight: .medium))
                    .foregroundStyle(Ink.faint)
            }
            let today = stat(view.total.dayChangePartial ? "Today, priced holdings" : "Today",
                             Format.signedMoney(view.total.dayChange), Format.percent(view.total.dayChangePct),
                             Ink.change(view.total.dayChange))
            let gain = stat("Total gain", Format.signedMoney(view.total.gain), Format.percent(view.total.gainPct),
                            Ink.change(view.total.gain))
            let assets = stat("Assets", Format.money(view.assets), "", Ink.text)
            let debts = stat("Debts", Format.money(view.debts), "", Ink.text)
            if Device.phone {
                // Two by two: four across is wider than a phone.
                Grid(alignment: .leading, horizontalSpacing: 20, verticalSpacing: 16) {
                    GridRow { today; gain }
                    GridRow { assets; debts }
                }
                .padding(.top, 8)
            } else {
                HStack(alignment: .top, spacing: 34) { today; gain; assets; debts }
                    .padding(.top, 8)
            }
        }
    }

    private func stat(_ label: String, _ value: String, _ detail: String, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Eyebrow(label)
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(value).font(.ui(size: 16, weight: .medium)).monospacedDigit().foregroundStyle(color)
                if !detail.isEmpty {
                    Text(detail).font(.ui(size: 13)).monospacedDigit().foregroundStyle(Ink.muted)
                }
            }
            .lineLimit(1)
        }
        .frame(maxWidth: Device.phone ? .infinity : nil, alignment: .leading)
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

/// Net worth over time: one flat line, no fill, and a quiet scale at the side (Isaac, 2026-12-04).
/// Without a history it keeps its place, empty, while the history is read.
struct HistoryChart: View {
    let history: History?
    /// The figure in the headline. The line ends at it: today's logged value
    /// is from the first look of the day.
    var now: Double?
    @Binding var range: ChartRange
    @State private var hover: Point?

    struct Point: Identifiable, Equatable {
        let date: Date
        let value: Double
        let estimated: Bool
        var id: Date { date }
    }

    private var points: [Point] {
        guard let history else { return [] }
        var all: [Point] = zip(history.dates.indices, history.dates).compactMap { index, text in
            Dates.parse(text).map { Point(date: $0, value: history.netWorth[index], estimated: history.estimated[index]) }
        }
        if let now, let today = Dates.parse(Dates.iso(Date())) {
            all.removeAll { $0.date >= today }
            all.append(Point(date: today, value: now, estimated: false))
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
                    Text(Format.money(point.value)).font(.ui(size: 13, weight: .medium)).monospacedDigit().foregroundStyle(Ink.text)
                    Text(point.date.formatted(.dateTime.day().month(.abbreviated).year()) + (point.estimated ? " · estimated" : ""))
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted)
                }
                if history == nil {
                    Text("Reading the history").font(.ui(size: 12)).foregroundStyle(Ink.muted)
                }
                Spacer()
                if !Device.phone {
                    Tabs(options: ChartRange.allCases.map { ($0, $0.rawValue) }, selection: $range)
                }
            }
            .lineLimit(1)
            .frame(minHeight: 18)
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
            .dateAxis(from: shown.first?.date, to: shown.last?.date)
            // A quiet scale, as on the income charts. No figures while balances are hidden.
            .chartYAxis {
                AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { value in
                    AxisGridLine(stroke: StrokeStyle(lineWidth: 1)).foregroundStyle(Ink.line)
                    AxisValueLabel {
                        if let amount = value.as(Double.self), history != nil {
                            Text(Format.scale(amount)).font(.ui(size: 10)).monospacedDigit().foregroundStyle(Ink.faint)
                        }
                    }
                }
            }
            .chartLegend(.hidden)
            .chartYScale(domain: (low - pad)...(high + pad))
            .chartOverlay { proxy in
                GeometryReader { geometry in
                    let pick: (CGFloat) -> Void = { x in
                        let origin = proxy.plotFrame.map { geometry[$0].origin.x } ?? 0
                        if let date: Date = proxy.value(atX: x - origin) {
                            hover = shown.min { abs($0.date.timeIntervalSince(date)) < abs($1.date.timeIntervalSince(date)) }
                        }
                    }
                    Scrub(pick: pick) { hover = nil }
                }
            }
            .frame(height: 170)
            if Device.phone {
                Tabs(options: ChartRange.allCases.map { ($0, $0.rawValue) }, selection: $range)
                    .frame(maxWidth: .infinity)
            }
        }
    }
}

struct RecapStrip: View {
    let recap: Recap

    var body: some View {
        VStack(spacing: 0) {
            Hairline()
            if Device.phone {
                Grid(alignment: .leading, horizontalSpacing: 20, verticalSpacing: 16) {
                    GridRow { cell("Gain, 1 week", recap.week); cell("Gain, 1 month", recap.month) }
                    GridRow { cell("Gain, this year", recap.yearToDate); cell("Gain, 1 year", recap.year) }
                }
                .padding(.vertical, 16)
            } else {
                HStack(spacing: 0) {
                    cell("Gain, 1 week", recap.week)
                    cell("Gain, 1 month", recap.month)
                    cell("Gain, this year", recap.yearToDate)
                    cell("Gain, 1 year", recap.year)
                }
                .padding(.vertical, 16)
            }
            Hairline()
        }
    }

    private func cell(_ label: String, _ change: Change?) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Eyebrow(label)
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(Format.signedMoney(change?.amount))
                    .font(.ui(size: 15, weight: .medium)).monospacedDigit()
                    .foregroundStyle(change == nil ? Ink.faint : Ink.change(change?.amount))
                Text(Format.percent(change?.pct)).font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
            }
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
    /// On a phone: whether today's change, not the gain, sits under the value.
    var today = false

    var body: some View {
        if Device.phone {
            VStack(alignment: .trailing, spacing: 3) {
                Text(Format.money(value))
                    .font(.ui(size: 14, weight: strong ? .medium : .regular)).monospacedDigit()
                    .foregroundStyle(Ink.text).lineLimit(1)
                if today {
                    pair(day, dayPct, note: partial ? "in part" : nil, small: true)
                } else {
                    pair(gain, gainPct, small: true)
                }
            }
        } else {
            wide
        }
    }

    private var wide: some View {
        HStack(spacing: 0) {
            Text(Format.money(value))
                .font(.ui(size: 14, weight: strong ? .medium : .regular)).monospacedDigit()
                .foregroundStyle(Ink.text)
                .frame(width: Column.value, alignment: .trailing)
            pair(gain, gainPct).frame(width: Column.gain, alignment: .trailing)
            pair(day, dayPct, note: partial ? "in part" : nil).frame(width: Column.today, alignment: .trailing)
        }
    }

    @ViewBuilder
    private func pair(_ amount: Double?, _ pct: Double?, note: String? = nil, small: Bool = false) -> some View {
        if let amount {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if let note { Text(note).font(.ui(size: 11)).foregroundStyle(Ink.faint) }
                Text(Format.signedMoney(amount)).font(small ? .ui(size: 12).monospacedDigit() : .figure).foregroundStyle(Ink.change(amount))
                Text(Format.percent(pct)).font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                    .frame(minWidth: small ? nil : 46, alignment: .trailing)
            }
            // Figures are never broken over two lines.
            .lineLimit(1)
            .fixedSize()
        } else {
            Text("–").font(small ? .ui(size: 12) : .figure).foregroundStyle(Ink.faint)
        }
    }
}

struct GroupRow: View {
    let line: Line
    let name: String
    /// This group's size against the largest, 0 to 1.
    let share: Double
    let isOpen: Bool
    var today = false
    let toggle: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: toggle) {
            HStack(spacing: 0) {
                Image(systemName: "chevron.right")
                    .font(.ui(size: 9, weight: .bold))
                    .foregroundStyle(Ink.faint)
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: 26, alignment: .leading)
                VStack(alignment: .leading, spacing: 7) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(name)
                            .font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                        Text("\(line.holdings)").font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.faint)
                    }
                    // A flat bar: how big this group is next to the largest.
                    Capsule()
                        .fill(line.value < 0 ? Ink.down : Ink.text)
                        .frame(width: max(3, (Device.phone ? 120 : 180) * share), height: 3)
                }
                Spacer(minLength: 12)
                Figures(value: line.value, gain: line.gain, gainPct: line.gainPct, day: line.dayChange,
                        dayPct: line.dayChangePct, partial: line.dayChangePartial, strong: true, today: today)
            }
            .padding(.horizontal, Column.edge)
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
    var today = false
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
        if !holding.symbolLeads, holding.name != holding.key, !holding.key.isEmpty { parts.append(holding.key) }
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
        } else if let plan = holding.offPlan {
            // A property under construction: how far the payments have got,
            // and the next one. In an owner's view, that owner's part.
            let share = part.map { holding.quantity > 0 ? $0.quantity / holding.quantity : 0 } ?? 1
            if plan.contractPrice > 0 {
                let paid = (plan.paid / plan.contractPrice * 100).formatted(.number.precision(.fractionLength(0...1)))
                parts.append("paid \(paid)% of \(Format.money(plan.contractPrice * share)) \(holding.currency)")
            }
            if plan.unpaid > 0.5 { parts.append("\(Format.money(plan.unpaid * share)) still to pay") }
            if let next = holding.scheduled.first, let day = next.purchaseDate {
                let due = holding.scheduled.filter { $0.purchaseDate == day }.compactMap(\.costBasis).reduce(0, +)
                parts.append("next \(Format.money(due * share)) on \(Dates.show(day))")
            }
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
        // Why, too: the last known price alone left the user to wonder what was wrong (Isaac, 2026-12-05).
        if let date = holding.priceDate { return "Last known price, from \(date)." + (holding.problem.map { " " + $0 } ?? "") }
        return holding.problem
    }

    var body: some View {
        Button(action: edit) {
            HStack(spacing: 0) {
                HoldingTile(holding: holding, size: 30).padding(.leading, indent).padding(.trailing, 10 - indent)
                VStack(alignment: .leading, spacing: 3) {
                    Text(holding.rowTitle).font(.body14).foregroundStyle(Ink.text).lineLimit(1)
                    Under(name: holding.rowUnder, rest: detail, lines: Device.phone ? 3 : 1)
                    if let warning {
                        Text(warning).font(.ui(size: 12)).foregroundStyle(Ink.down).lineLimit(Device.phone ? 2 : 1)
                            .multilineTextAlignment(.leading)
                    }
                }
                .padding(.leading, indent)
                Spacer(minLength: 12)
                let sign: Double = holding.debt ? -1 : 1
                if let part {
                    Figures(value: part.value.map { $0 * sign }, gain: part.gain, gainPct: part.gainPct,
                            day: part.dayChange.map { $0 * sign }, dayPct: part.dayChangePct, today: today)
                } else {
                    Figures(value: holding.value.map { $0 * sign }, gain: holding.gain, gainPct: holding.gainPct,
                            day: holding.dayChange.map { $0 * sign }, dayPct: holding.dayChangePct, today: today)
                }
            }
            .padding(.horizontal, Column.edge)
            .padding(.vertical, 10)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovering ? Ink.surface : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .help(Device.phone ? "Edit \(holding.name)" : "Open \(holding.name)")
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

/// On an iPhone or an iPad, a page pulled down from its top reads fresh prices, as the button in the bar does.
/// The Mac has no such gesture.
private struct PullsFresh: ViewModifier {
    @EnvironmentObject private var model: AppModel

    func body(content: Content) -> some View {
        #if os(iOS)
        content.refreshable { await model.refreshAndWait() }
        #else
        content
        #endif
    }
}

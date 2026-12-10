import CoffeeCanCore
import SwiftUI

/// What the editor sheet is open on.
enum EditorTarget: Identifiable {
    case new
    case existing(HoldingView)

    var id: String {
        switch self {
        case .new: "new"
        case .existing(let holding): holding.id
        }
    }
}

/// How a holding gets its price.
enum PriceKind: String, CaseIterable, Identifiable {
    case market = "Market price"
    case manual = "My own value"
    case formula = "Formula"

    var id: String { rawValue }

    init(source: String?) {
        switch source {
        case "ticker": self = .market
        case "formula": self = .formula
        default: self = .manual
        }
    }
}

enum Dates {
    private static let formatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.dateFormat = "yyyy-MM-dd"
        return formatter
    }()

    /// How dates are typed and shown (Isaac, 2026-12-06: day first and spelled months too, and a start that follows
    /// the device's region). The spreadsheet always holds year-month-day. Set through `AppModel.dateStyle`.
    enum Style: String, CaseIterable {
        case iso, us, dayFirst, words

        /// The same day in each, for the chips in Settings.
        var example: String {
            switch self {
            case .iso: "2019-10-16"
            case .us: "10/16/2019"
            case .dayFirst: "16/10/2019"
            case .words: "16 Oct 2019"
            }
        }

        /// Where nothing was chosen: as the device's region writes dates.
        static var regional: Style { monthFirstRegion ? .us : yearFirstRegion ? .iso : .dayFirst }
    }

    nonisolated(unsafe) static var style = Style.iso

    private static var region: String { Locale.current.region?.identifier ?? "" }
    private static var monthFirstRegion: Bool { ["US", "PH", "PR", "GU", "VI", "AS", "MP", "UM", "FM", "PW", "MH"].contains(region) }
    private static var yearFirstRegion: Bool { ["CN", "JP", "KR", "KP", "TW", "HU", "LT", "SE", "MN", "CA"].contains(region) }

    private static let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    static func iso(_ date: Date) -> String { formatter.string(from: date) }

    /// Reads a date as typed. Year-month-day is always understood, and so is a month written as a word
    /// (16 Oct 2019, October 16, 2019). Figures with strokes or dots are read in the order of the chosen format,
    /// since 3/4 means two things; where that format spells the month, in the order of the device's region.
    static func parse(_ text: String) -> Date? {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if let date = formatter.date(from: text) { return date }
        let words = text.split(whereSeparator: { " ,./-".contains($0) }).map(String.init)
        guard words.count == 3 else { return nil }
        func month(_ word: String) -> Int? {
            guard word.count >= 3 else { return nil }
            return months.firstIndex { word.lowercased().hasPrefix($0.lowercased()) }.map { $0 + 1 }
        }
        var day: Int?, monthNumber: Int?
        if let named = month(words[1]) {
            (day, monthNumber) = (Int(words[0]), named)
        } else if let named = month(words[0]) {
            (day, monthNumber) = (Int(words[1]), named)
        } else {
            guard style != .iso, !text.contains(" ") else { return nil }
            let monthFirst = style == .us || (style == .words && monthFirstRegion)
            (day, monthNumber) = monthFirst ? (Int(words[1]), Int(words[0])) : (Int(words[0]), Int(words[1]))
        }
        guard let day, let monthNumber, var year = Int(words[2]),
              (1...12).contains(monthNumber), (1...31).contains(day) else { return nil }
        // Two digits: 69 and under is this century.
        if year < 100 { year += year < 70 ? 2000 : 1900 }
        guard (1000...9999).contains(year) else { return nil }
        let written = String(format: "%04d-%02d-%02d", year, monthNumber, day)
        // Refuses the 31st of a short month, which would roll over.
        guard let date = formatter.date(from: written), formatter.string(from: date) == written else { return nil }
        return date
    }

    /// A date as typed, as the spreadsheet holds it: year-month-day.
    static func normal(_ text: String) -> String? { parse(text).map(iso) }

    /// A year-month-day date in the chosen format, for fields, examples and rows.
    static func show(_ text: String) -> String {
        guard style != .iso, let date = formatter.date(from: text) else { return text }
        let parts = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: date)
        let (year, month, day) = (parts.year ?? 0, parts.month ?? 1, parts.day ?? 0)
        switch style {
        case .iso: return text
        case .us: return "\(month)/\(day)/\(year)"
        case .dayFirst: return "\(day)/\(month)/\(year)"
        case .words: return "\(day) \(months[max(0, min(11, month - 1))]) \(year)"
        }
    }

    /// How to write a date, for a message: the format's name and an example.
    static func hint(_ example: String) -> String {
        let name = switch style {
        case .iso: "year-month-day"
        case .us: "month/day/year"
        case .dayFirst: "day/month/year"
        case .words: "day, month and year"
        }
        return "\(name), like \(show(example))"
    }
}

/// A payment received, while it is being typed.
struct PaymentDraft: Identifiable, Equatable {
    let id = UUID()
    var date = ""
    var amount = ""
    var note = ""
    /// Kept from the spreadsheet; a new payment gets the holding's usual kind.
    var kind = ""

    init() {}

    init(_ paid: Distribution) {
        date = Dates.show(paid.date)
        amount = plain(paid.amount)
        note = paid.note
        kind = paid.kind
    }
}

/// A number typed by the user. Accepts thousands separators.
func parseNumber(_ text: String) -> Double? {
    let cleaned = text.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: "")
    return cleaned.isEmpty ? nil : Double(cleaned)
}

/// A number as a field shows it: thousands grouped as everywhere else in the
/// app, as many decimals as it has. `parseNumber` reads it back.
func plain(_ value: Double) -> String {
    value.formatted(.number.grouping(.automatic).precision(.fractionLength(0...8)).locale(Locale(identifier: "en_US")))
}

/// What an own-value holding is, which decides what the form asks for.
enum ValuePreset {
    case plain
    /// A bond, bill, note or CD: it pays its face value on a set date.
    case bond
    /// Money owed: a loan, a credit line, a card.
    case debt
    /// A debt on a property, which it can be linked to.
    case mortgage
    /// A property owned outright or in part.
    case property
    /// Something used and not invested in: a watch, a car, jewellery, art.
    /// Entered like a property, and left out of target plans.
    case personal
    /// A bank account: a balance, and perhaps an interest rate.
    case bank
    /// A CD or term deposit: an amount locked up at a rate until a date.
    case deposit
    /// A money market fund: every share is worth 1.
    case fund
    /// A private fund: a commitment, called over time and paid back.
    case privateFund
    /// A property bought before it is built, paid for in instalments.
    case offPlan
}

/// What a lot's fields mean for the holding it belongs to.
enum LotStyle {
    /// A purchase: quantity, date, total cost.
    case units
    /// A bond: the quantity is a face amount.
    case face
    /// A debt: when it started and what it was for; there is no quantity.
    case debt
    /// A property: when it was bought and for how much.
    case property
    /// A bank account: only whose it is.
    case bank
    /// Physical gold: pieces of a weight and karat.
    case gold
    /// A money market fund: only how many shares, and where.
    case fund
    /// A capital call on a private fund: when, and how much was paid.
    case call
    /// An instalment on a property under construction: a share of its price, and when it is due.
    case instalment
    /// A tax or fee paid on top of that price.
    case fee
}

/// The symbol physical gold is priced with: gold per troy ounce.
let goldSymbol = "COMEX:GCW00"

/// Weights gold is entered in, and the grams in one of each.
let goldUnits: [(name: String, grams: Double)] = [("g", 1), ("oz", 31.1034768), ("tola", 11.6638038), ("kg", 1000)]

/// One lot as the form holds it.
struct LotDraft: Identifiable {
    let id = UUID()
    /// Set for lots that already exist in the sheet.
    var original: LotView?
    var quantity = ""
    /// `YYYY-MM-DD`, or empty for no date.
    var date = ""
    var cost = ""
    /// The account's name, or empty when the lot is held outside any account.
    var account = ""
    /// Who owns it. Only used when there is no account.
    var owner = ""
    /// Properties only: this owner's share of the whole property, in percent.
    var share = ""
    /// What the lot is, in the user's words.
    var note = ""
    /// Physical gold: how many pieces, what one weighs, in what, and how pure.
    var count = ""
    var weight = ""
    var unit = "g"
    var karat = ""
    /// Set while the holding is physical gold.
    var gold = false
    /// Set for a payment that can be entered ahead of its date: a capital
    /// call, or an instalment on a property under construction.
    var plansAhead = false
    /// A schedule row read from the sheet that is still to be confirmed, and
    /// its date and amount as they were then: once either is changed, the
    /// row says what was actually paid.
    var planned = false
    var plannedAs = ""

    /// Whether the row, as typed, is still a plan: dated ahead, or dated
    /// in the past, never confirmed and left as it was.
    func staysPlanned(date day: String?, amount: Double?) -> Bool {
        guard plansAhead, let day else { return false }
        if day > Dates.iso(Date()) { return true }
        return planned && plannedAs == "\(day)|\(amount.map(plain) ?? "")"
    }

    /// Entered by weight: a gold lot, unless it came from the sheet as a
    /// plain quantity.
    var weighed: Bool { gold && (original == nil || original?.pieces != nil) }

    /// The pieces as typed. Throws a sentence the form can show.
    func pieces() throws -> Pieces? {
        guard weighed else { return nil }
        let typedCount = count.trimmingCharacters(in: .whitespaces)
        guard let number = typedCount.isEmpty ? 1 : parseNumber(typedCount), number > 0 else {
            throw FormError("“\(count)” is not a number of pieces.")
        }
        guard let each = parseNumber(weight), each > 0 else { throw FormError("Enter what one piece weighs.") }
        let typedKarat = karat.lowercased().replacingOccurrences(of: "k", with: "")
        guard let purity = parseNumber(typedKarat), purity > 0, purity <= 24 else {
            throw FormError("Enter the karat, a number up to 24.")
        }
        return Pieces(count: number, weight: each, unit: unit, karat: purity)
    }

    /// The pure gold in troy ounces, when enough is typed to tell.
    var fineOunces: Double? {
        guard let pieces = try? pieces(), let grams = goldUnits.first(where: { $0.name == pieces.unit })?.grams else { return nil }
        return pieces.count * pieces.weight * grams * pieces.karat / 24 / 31.1034768
    }

    /// One line saying what the lot is, for a gold lot that is folded away.
    var goldSummary: String {
        var parts: [String] = []
        if !note.trimmingCharacters(in: .whitespaces).isEmpty { parts.append(note.trimmingCharacters(in: .whitespaces)) }
        if let pieces = try? pieces() {
            parts.append("\(plain(pieces.count)) × \(plain(pieces.weight)) \(pieces.unit), \(plain(pieces.karat))k")
        }
        if !weighed, let ounces = parseNumber(quantity) { parts.append("\(plain(ounces)) oz of pure gold") }
        return parts.isEmpty ? "New item" : parts.joined(separator: "  ·  ")
    }

    init() {}

    /// A new lot that starts where the previous one is held.
    init(like previous: LotDraft?) {
        account = previous?.account ?? ""
        owner = previous?.owner ?? ""
    }

    init(_ lot: LotView) {
        original = lot
        quantity = lot.quantity.map(plain) ?? ""
        cost = lot.costBasis.map(plain) ?? ""
        date = lot.purchaseDate.map(Dates.show) ?? ""
        account = lot.account
        // In an account the owner is the account's, not the lot's.
        owner = lot.account.isEmpty ? lot.owner : ""
        note = lot.note
        planned = lot.planned
        plannedAs = "\(lot.purchaseDate ?? "")|\(lot.costBasis.map(plain) ?? "")"
        if let pieces = lot.pieces {
            count = plain(pieces.count)
            weight = plain(pieces.weight)
            unit = goldUnits.first { $0.name == pieces.unit.lowercased() }?.name ?? pieces.unit
            karat = plain(pieces.karat)
        }
    }

    /// Nothing has been typed into it.
    var isEmpty: Bool {
        [quantity, date, cost, weight, note].allSatisfy { $0.trimmingCharacters(in: .whitespaces).isEmpty }
    }

    private var ownOwner: String { account.isEmpty ? owner.trimmingCharacters(in: .whitespaces) : "" }

    /// The lot as a new row. Throws a sentence the form can show.
    func asNew() throws -> NewLot {
        let pieces = try pieces()
        // By weight, the quantity is the pure gold in troy ounces.
        guard let quantity = pieces == nil ? parseNumber(quantity) : fineOunces else { throw FormError("Each lot needs a quantity.") }
        if !cost.trimmingCharacters(in: .whitespaces).isEmpty, parseNumber(cost) == nil {
            throw FormError("“\(cost)” is not a number.")
        }
        let day = date.trimmingCharacters(in: .whitespaces)
        if !day.isEmpty, Dates.parse(day) == nil {
            throw FormError("Write the purchase date as \(Dates.hint("2024-03-15")).")
        }
        let label = note.trimmingCharacters(in: .whitespaces)
        let dated = day.isEmpty ? nil : Dates.normal(day)
        return NewLot(quantity: quantity, purchaseDate: dated, costBasis: parseNumber(cost),
                      account: account.isEmpty ? nil : account, owner: ownOwner.isEmpty ? nil : ownOwner,
                      pieces: pieces, note: label.isEmpty ? nil : label,
                      planned: staysPlanned(date: dated, amount: parseNumber(cost)))
    }

    /// What changed against the lot in the sheet, if anything.
    func changes() throws -> LotChanges? {
        guard let original else { return nil }
        let new = try asNew()
        var changes = LotChanges()
        var changed = false
        if new.pieces != original.pieces {
            changes.pieces = new.pieces
            changes.clearPieces = new.pieces == nil
            changed = true
        } else if new.pieces == nil, new.quantity != original.quantity {
            changes.quantity = new.quantity
            changed = true
        }
        if (new.note ?? "") != original.note {
            changes.note = new.note ?? ""
            changed = true
        }
        if new.planned != original.planned {
            changes.planned = new.planned
            changed = true
        }
        if new.purchaseDate != original.purchaseDate {
            changes.purchaseDate = new.purchaseDate
            changes.clearPurchaseDate = new.purchaseDate == nil
            changed = true
        }
        if new.costBasis != original.costBasis {
            changes.costBasis = new.costBasis
            changes.clearCostBasis = new.costBasis == nil
            changed = true
        }
        if account != original.account {
            changes.account = account
            changed = true
        }
        let before = original.account.isEmpty ? original.owner : ""
        if ownOwner != before || (account.isEmpty && !original.account.isEmpty) {
            changes.owner = ownOwner
            changed = true
        }
        return changed ? changes : nil
    }
}

struct FormError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

/// The holding editor: a flat panel that slides in from the right.
struct HoldingEditor: View {
    @EnvironmentObject private var model: AppModel
    let target: EditorTarget
    /// Goes up each time something outside asks the editor to close.
    var closeRequests = 0
    /// Development only: what a new form starts as ("bank", "bond", "formula"...), in place of COFFEECAN_SHOW.
    var starting: String?
    /// Development only: the form at its full height with nothing scrolled away, for a picture of all of it.
    var unrolled = false
    let close: () -> Void

    /// The form as it was when it opened, to tell whether anything was typed.
    @State private var opening: String?
    /// The Files picker for a lot details file, on a touch device.
    @State private var fileAsk: FileAsk?
    @State private var confirmingClose = false
    @State private var kind = PriceKind.market
    @State private var symbol = ""
    @State private var name = ""
    @State private var value = ""
    /// Save was refused over the value: its box is outlined until a number stands in it.
    @State private var valueRefused = false
    private var valueWrong: Bool { valueRefused && parseNumber(value) == nil }
    @State private var formula = ""
    @State private var currency = "USD"
    @State private var assetType = ""
    @State private var subtype = ""
    @State private var theme = ""
    @State private var debt = false
    @State private var lots: [LotDraft] = []
    @State private var preset = ValuePreset.plain
    @State private var principal = ""
    @State private var opened = ""
    /// Debts: the key of the property that secures it, or empty.
    @State private var securedBy = ""
    @State private var maturity = ""
    @State private var coupon = ""
    @State private var frequency = ""
    @State private var identifier = ""
    @State private var rate = ""
    @State private var choosingCurrency = false
    @State private var propertyDate = ""
    @State private var propertyPaid = ""
    @State private var income = ""
    /// What the holding pays: a yearly yield, or a yearly dividend per share, and
    /// the months it pays in (none means every month).
    @State private var payYield = ""
    @State private var payDividend = ""
    @State private var payMonths: Set<UInt32> = []
    /// The holding pays no income: kept as a yield of zero, which stops the
    /// Income view asking about it.
    @State private var paysNothing = false
    /// How the income is taxed: empty leaves it to the app.
    @State private var taxKind = ""
    /// Left out of target plans: something used, not invested in.
    @State private var notInvestable = false
    /// What a fund that spans several kinds of asset is made of, as typed:
    /// "US stocks 55%; Developed markets stocks 30%".
    @State private var countsAs = ""
    /// The field whose suggestions are showing: one at a time, the one last clicked into.
    @State private var choosing = ""
    /// "More options" is open: what few holdings need, folded away until asked for.
    @State private var moreOpen = false
    /// A private fund's commitment, as typed.
    @State private var commitment = ""
    /// A property under construction: the agreed price of the whole of it, as
    /// typed, and who owns it. Its `lots` are then the payment schedule.
    @State private var contract = ""
    @State private var planOwners: [LotDraft] = [LotDraft()]
    /// What is paid on top of the price: taxes, registration and closing fees.
    @State private var fees: [LotDraft] = []
    /// Income received from the holding, as typed.
    @State private var payments: [PaymentDraft] = []
    // Recording a sale. The form is shown when `selling` is on.
    @State private var selling = false
    @State private var saleDate = ""
    @State private var salePrice = ""
    @State private var saleTotal = ""
    @State private var saleNote = ""
    /// How much of each lot is sold, as typed, by lot id.
    @State private var saleQuantities: [String: String] = [:]

    @State private var check: SymbolCheck?
    @State private var checking = false
    @State private var saving = false
    @State private var problem: String?
    /// COFFEECAN_CONFIRM_DELETE=1 opens the form on the question, for a look at it.
    @State private var confirmingDelete = ProcessInfo.processInfo.environment["COFFEECAN_CONFIRM_DELETE"] == "1"
    /// Whether deleting also takes the holding out of the history. Kept unless asked for.
    @State private var deleteHistory = false
    /// While the holding is being deleted: the buttons give way to a line that says so, so that it is not pressed
    /// again (Isaac, 2026-12-06: the button stayed as it was, "as if it did not work").
    @State private var deleting = false

    private let catalog = CoffeeCanCore.catalog()

    /// A holding picked from the matches while adding: the form turned into
    /// an edit of it.
    @State private var adopted: HoldingView?

    private var existing: HoldingView? {
        if let adopted { return adopted }
        if case .existing(let holding) = target { return holding }
        return nil
    }

    private func dismiss() { close() }

    /// Asks for the lot details file, then hands it to the import with this holding named, and closes the form.
    private func importLots(of holding: HoldingView) {
        FileAsk.ask(many: false, through: $fileAsk) { urls in
            guard let url = urls.first else { return }
            let accounts = Set(holding.lots.map(\.account).filter { !$0.isEmpty })
            model.lotsRequest = AppModel.LotsRequest(holding: holding.key, account: accounts.count == 1 ? accounts.first : nil, files: [url])
            model.importing = true
            close()
        }
    }

    /// Everything typed into the form, as one string to compare.
    private var typed: String {
        let fields = [kind.rawValue, "\(preset)", symbol, name, value, formula, currency, assetType, subtype, theme,
                      "\(debt)", principal, opened, maturity, coupon, frequency, identifier, rate, propertyDate, commitment, contract,
                      propertyPaid, income, securedBy, payYield, payDividend,
                      payMonths.sorted().map(String.init).joined(separator: ","), "\(paysNothing)", taxKind, "\(notInvestable)", countsAs]
        let entries = (lots + (isOffPlan ? planOwners + fees : [])).map {
            [$0.quantity, $0.date, $0.cost, $0.account, $0.owner, $0.share, $0.note, $0.count, $0.weight, $0.unit, $0.karat]
                .joined(separator: "\u{1F}")
        }
        let paid = payments.map { [$0.date, $0.amount, $0.note].joined(separator: "\u{1F}") }
        return (fields + entries + paid).joined(separator: "\u{1E}")
    }

    /// Whether anything was written into a new holding's form. Picking a
    /// preset, a type or a currency is not writing: those are a click to redo.
    private var hasText: Bool {
        let fields = [symbol, name, value, formula, theme, principal, opened, maturity, coupon, frequency, identifier,
                      rate, propertyDate, propertyPaid, income, payYield, payDividend, countsAs, commitment, contract]
        let entries = lots.flatMap { [$0.quantity, $0.date, $0.cost, $0.share, $0.note, $0.count, $0.weight, $0.karat, $0.owner] }
        return (fields + entries).contains { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
    }

    /// Closes the form, unless that would throw away something typed: then
    /// it asks first. Escape never discards; asked again, it keeps editing.
    private func attemptClose() {
        if saving { return }
        if confirmingClose {
            confirmingClose = false
        } else if existing == nil ? hasText : (opening.map { typed != $0 } ?? false) {
            confirmingClose = true
        } else {
            close()
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(existing?.name ?? "Add a holding")
                    .font(.ui(size: 20, weight: .semibold)).tracking(-0.3)
                    .foregroundStyle(Ink.text).lineLimit(1)
                Spacer()
                Button(action: attemptClose) {
                    Image(systemName: "xmark").font(.ui(size: 11, weight: .bold))
                }
                .buttonStyle(QuietButtonStyle())
                .keyboardShortcut(.cancelAction)
                .disabled(saving)
            }
            .padding(.horizontal, Device.gutter)
            .padding(.top, Device.panelTop)
            .padding(.bottom, 18)

            if unrolled {
                sections
            } else {
                ScrollView { sections }
                    .scrollIndicators(.never)
                    .scrollDismissesKeyboard(.interactively)
                    .defaultScrollAnchor(Device.scrollStart)
            }

            Hairline()
            bottomBar
        }
        .frame(width: Device.panelWidth)
        .frame(maxWidth: Device.phone ? .infinity : nil, maxHeight: unrolled ? nil : .infinity)
        .background(Ink.background)
        .overlay(alignment: .leading) { Rectangle().fill(Ink.line).frame(width: 1) }
        .onAppear {
            load()
            // Once the fields have taken their starting values.
            DispatchQueue.main.async { opening = typed }
            // Development only: COFFEECAN_TRY_SAVE fills in or changes a property
            // under construction and saves it, to check the form's way to the
            // sheet without a hand on the keyboard. Only ever on the dev sheet.
            if Device.development, let trial = ProcessInfo.processInfo.environment["COFFEECAN_TRY_SAVE"], isOffPlan {
                DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                    if existing == nil {
                        name = trial
                        contract = "2,000,000"
                        currency = "USD"
                        lots = ["200,000|2026-03-01|Deposit", "800,000|2027-09-01|", "1,000,000|2029-01-15|Handover"].map { text in
                            let parts = text.split(separator: "|", omittingEmptySubsequences: false).map(String.init)
                            var entry = LotDraft()
                            (entry.cost, entry.date, entry.note) = (parts[0], Dates.show(parts[1]), parts[2])
                            return entry
                        }
                    } else if lots.count > 1 {
                        lots[1].date = Dates.show(trial)
                    }
                    save()
                }
            }
        }
        .onChange(of: closeRequests) { attemptClose() }
    }

    // MARK: Sections

    private var sections: some View {
        VStack(alignment: .leading, spacing: 30) {
            // Development only: COFFEECAN_ONLY_LOTS shows the lots alone.
            let whole = ProcessInfo.processInfo.environment["COFFEECAN_ONLY_LOTS"] == nil
            if whole { priceSection }
            // What it is, then how much of it: the two things every holding needs. Its labels come after,
            // and what few holdings need is folded away under them.
            lotsSection
            if whole { groupingSection }
            if whole, paysIncome { incomeSection }
            if !debt, !isDebt { paymentsSection }
            if let holding = existing, !holding.debt, !holding.lots.isEmpty { saleSection(holding) }
        }
        .padding(.horizontal, Device.gutter)
        .padding(.bottom, 28)
    }

    private var priceSection: some View {
        VStack(alignment: .leading, spacing: 14) {
            Tabs(options: PriceKind.allCases.map { ($0, $0.rawValue) }, selection: $kind)
                .padding(.leading, -11)
            switch kind {
            case .market:
                HStack(alignment: .bottom, spacing: 8) {
                    Field(label: "Symbol", text: $symbol, prompt: "AAPL, LON:VOD, BTCUSD", onSubmit: lookUp)
                        .onChange(of: symbol) {
                            // Symbols are upper case; the result stays while it is for this symbol.
                            let upper = symbol.uppercased()
                            if symbol != upper { symbol = upper }
                            if check?.symbol.uppercased() != upper { check = nil }
                        }
                    Button(checking ? "Checking" : "Look up", action: lookUp)
                        .buttonStyle(QuietButtonStyle(tint: Ink.text))
                        .disabled(checking || symbol.trimmingCharacters(in: .whitespaces).isEmpty)
                        .padding(.bottom, 3)
                }
                alreadyHeld(matching: symbol)
                // A fund or an ETF of bonds (Isaac, 2026-12-06): followed by its symbol like a share, and of asset
                // type Bonds, with a yield under Income and no day it matures. Picked by itself where Google's name
                // for the symbol says so.
                // It stands on the line of the suggestions, not on one of its own (Isaac, 2026-12-06).
                let bondFund = assetType == "Bonds" && subtype == "Funds"
                let bondChip = Chip(title: "Bond fund or ETF", selected: bondFund) {
                    if bondFund {
                        assetType = ""
                        subtype = ""
                    } else {
                        assetType = "Bonds"
                        subtype = "Funds"
                    }
                }
                if let check {
                    if existing == nil { bondChip }
                    checkResult(check)
                } else {
                    Flow(spacing: 6) {
                        if existing == nil { bondChip }
                        ForEach(catalog.symbols, id: \.symbol) { item in
                            Chip(title: item.label) {
                                symbol = item.symbol
                                if assetType.isEmpty { assetType = item.assetType }
                                if subtype.isEmpty { subtype = item.subtype }
                                lookUp()
                            }
                        }
                    }
                    hint("Prices come from Google Finance. Look the symbol up to see what Google has for it.")
                }
            case .manual:
                Flow(spacing: 6) {
                    Chip(title: "Plain value", selected: preset == .plain) { choose(.plain) }
                    Chip(title: "Bank account", selected: preset == .bank) { choose(.bank) }
                    Chip(title: "Deposit or CD", selected: preset == .deposit) { choose(.deposit) }
                    Chip(title: "Money market fund", selected: preset == .fund) { choose(.fund) }
                    Chip(title: "Bond or bill", selected: preset == .bond) { choose(.bond) }
                    Chip(title: "Real estate", selected: preset == .property) { choose(.property) }
                    Chip(title: "Property under construction", selected: preset == .offPlan) { choose(.offPlan) }
                    Chip(title: "Personal item", selected: preset == .personal) { choose(.personal) }
                    Chip(title: "Private fund", selected: preset == .privateFund) { choose(.privateFund) }
                    Chip(title: "Mortgage", selected: preset == .mortgage) { choose(.mortgage) }
                    Chip(title: "Debt", selected: preset == .debt) { choose(.debt) }
                }
                if preset == .fund {
                    Field(label: "Name", text: $name, prompt: "SNSXX, SWVXX, Vanguard Federal Money Market")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Yield %", text: $rate, kind: .number, prompt: "Optional")
                        currencyField
                    }
                    currencyChoices
                    hint("Every share is worth 1, so the number of shares is the balance. Enter the shares under Details below: one entry is enough for a balance, or add one for each purchase and each account, with its own date. The yield is optional and is used for the income figures. An entry needs its date to count in Performance: without it there is nothing to measure its interest against.")
                } else if preset == .deposit {
                    Field(label: "Name", text: $name, prompt: "Marcus 12-month CD, fixed deposit 2027")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Amount deposited", text: $principal, kind: .number, prompt: "25,000")
                        Field(label: "Interest %", text: $rate, kind: .number, prompt: "4.5").frame(width: 110)
                        currencyField
                    }
                    currencyChoices
                    HStack(spacing: 10) {
                        Field(label: "Opened", text: $opened, kind: .date, prompt: Dates.show("2026-05-20"))
                        Field(label: "Matures", text: $maturity, kind: .date, prompt: Dates.show("2027-05-20"))
                    }
                    hint("The value is estimated: it grows in a straight line from what you deposited to what it pays at maturity, with the yearly rate compounded once a year. If the interest is paid out to you as it is earned, use Bank account instead, so the value stays at the deposit.")
                } else if preset == .bank {
                    Field(label: "Name", text: $name, prompt: "Chase checking, Ally savings, Acme LLC checking")
                    alreadyHeld(matching: name)
                    Flow(spacing: 6) {
                        ForEach(bankKinds, id: \.self) { kind in
                            Chip(title: kind, selected: subtype.caseInsensitiveCompare(kind) == .orderedSame) { subtype = kind }
                        }
                    }
                    HStack(spacing: 10) {
                        Field(label: "Balance", text: $value, kind: .number, prompt: "12,000", wrong: valueWrong)
                        Field(label: "Interest %", text: $rate, kind: .number, prompt: "Optional").frame(width: 110)
                        currencyField
                    }
                    currencyChoices
                    hint(subtype.caseInsensitiveCompare("Business checking") == .orderedSame
                        ? "Enter today's balance and update it here, or in the spreadsheet, when you check in. If you also list the business itself with a value, leave this cash out of that value, or it is counted twice."
                        : "Enter today's balance and update it here, or in the spreadsheet, when you check in. The interest rate is optional.")
                } else if preset == .privateFund {
                    Field(label: "Name", text: $name, prompt: "Buyout fund IV, venture fund, real estate syndication")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Committed", text: $commitment, kind: .number, prompt: "500,000")
                        Field(label: "Value now", text: $value, kind: .number, prompt: "From the last statement", wrong: valueWrong)
                        currencyField
                    }
                    currencyChoices
                    hint("What you committed in all, and what your stake is worth by the fund's latest statement. Each capital call goes under Capital calls below, with its date and what you paid; what is left of the commitment is still to be called. Once the fund is saved, record what it pays back under Distributions received. From these the app works out the multiple and the yearly return.")
                } else if preset == .offPlan {
                    Field(label: "Name", text: $name, prompt: "Marina tower flat, off-plan villa")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Contract price", text: $contract, kind: .number, prompt: "1,000,000")
                        Field(label: "Worth now", text: $value, kind: .number, prompt: "Same as the price", wrong: valueWrong)
                        currencyField
                    }
                    currencyChoices
                    hint("The price agreed for the whole property, and what the whole of it would be worth today; leave that empty to use the price. Enter the payments under Payment schedule below, the ones still to come included. The app counts the property at what it is worth less what is still to pay, and each payment is counted from its date on. A loan on it is added separately as a mortgage.")
                } else if preset == .property {
                    Field(label: "Name", text: $name, prompt: "Family home, 12 Elm Street rental")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Property value", text: $value, kind: .number, prompt: "650,000", wrong: valueWrong)
                        currencyField
                    }
                    currencyChoices
                    HStack(spacing: 5) {
                        Chip(title: "Investment or rental", selected: !livedIn) { setLivedIn(false) }
                        Chip(title: "Home you live in", selected: livedIn) { setLivedIn(true) }
                    }
                    if !livedIn {
                        if !paysNothing {
                            Field(label: "Net monthly income", text: $income, kind: .number, prompt: "Optional, for rentals")
                        }
                        Chip(title: "Pays no income", selected: paysNothing) { paysNothing.toggle() }
                    }
                    hint(livedIn
                        ? "The value of the whole property today, which you keep up to date yourself. Who owns it, and how much of it, is set under Details. A home you live in counts in your net worth and is left out of target plans. A mortgage on it is added separately as a debt."
                        : "The value of the whole property today, which you keep up to date yourself. Who owns it, and how much of it, is set under Details. The income is for the part you own, after costs; for land or a flip, pick “Pays no income” and the Income view will not ask about it. A mortgage on it is added separately as a debt.")
                } else if preset == .personal {
                    Field(label: "Name", text: $name, prompt: "Watch, car, jewellery, art")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Value", text: $value, kind: .number, prompt: "12,000", wrong: valueWrong)
                        currencyField
                    }
                    currencyChoices
                    hint("What it would sell for today, which you keep up to date yourself. It counts in your net worth and is left out of target plans.")
                } else if preset == .debt || preset == .mortgage {
                    Field(label: "Name", text: $name, prompt: preset == .mortgage ? "Mortgage on 12 Elm Street" : "Pledged asset line, car loan, credit card")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Balance owed", text: $value, kind: .number, prompt: "300,000", wrong: valueWrong)
                        Field(label: "Interest %", text: $rate, kind: .number, prompt: "Optional").frame(width: 110)
                        currencyField
                    }
                    currencyChoices
                    if preset == .mortgage, !properties.isEmpty {
                        VStack(alignment: .leading, spacing: 7) {
                            Eyebrow("Secured by")
                            Flow(spacing: 5) {
                                ForEach(properties, id: \.id) { property in
                                    let on = property.key.caseInsensitiveCompare(securedBy) == .orderedSame
                                    Chip(title: property.name.isEmpty ? property.key : property.name, selected: on) {
                                        securedBy = on ? "" : property.key
                                    }
                                }
                            }
                        }
                    }
                    hint("Enter what you owe today as a positive number. It counts against your net worth. Update the balance here, or in the spreadsheet, when it changes."
                         + (preset != .mortgage ? " For a loan against a brokerage account, pick that account under Details."
                            : properties.isEmpty ? " Add the property as Real estate first, and you can pick it here to see its equity."
                            : " Pick the property it is on: the property then shows the loan and what is left as equity."))
                } else if preset == .bond {
                    Field(label: "Name", text: $name, prompt: "T-bill May 2027, City 4% 2034")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Matures", text: $maturity, kind: .date, prompt: Dates.show("2027-05-20"))
                        Field(label: "Coupon %", text: $coupon, kind: .number, prompt: "None")
                        Field(label: "Per year", text: $frequency, kind: .number, prompt: "2").frame(width: 84)
                    }
                    HStack(spacing: 10) {
                        Field(label: "Price per 100", text: $value, kind: .number, prompt: "Estimated if empty", wrong: valueWrong)
                        currencyField
                    }
                    currencyChoices
                    Field(label: "CUSIP or ISIN", text: $identifier, prompt: "Optional")
                    hint("Enter each purchase below as a lot: the face amount, the date and what you paid. With no price, the value is estimated: each lot moves in a straight line from what it cost to its face value at maturity. Type a price from your statement to use that instead.")
                } else {
                    Field(label: "Name", text: $name, prompt: "Mutual fund, private company shares")
                    alreadyHeld(matching: name)
                    HStack(spacing: 10) {
                        Field(label: "Value per unit", text: $value, kind: .number, prompt: "650,000", wrong: valueWrong)
                        currencyField
                    }
                    currencyChoices
                    hint("You keep this value up to date yourself, here or in the spreadsheet.")
                }
            case .formula:
                Field(label: "Name", text: $name)
                alreadyHeld(matching: name)
                Field(label: "Formula", text: $formula,
                      prompt: existing == nil ? "=IMPORTXML(…)" : "Leave empty to keep the current formula", monospaced: true)
                currencyField
                currencyChoices
                hint("Any Google Sheets formula that returns a price. One that fetches from a website needs a one-time approval in Google Sheets.")
            }
        }
    }

    /// The symbol without its exchange: `NASDAQ:IBIT` and `ibit` are the same.
    private func bare(_ key: String) -> String {
        (key.split(separator: ":").last.map(String.init) ?? key).trimmingCharacters(in: .whitespaces).lowercased()
    }

    /// The holding that already has this symbol or name, if any.
    private func holding(named text: String) -> HoldingView? {
        let typed = text.trimmingCharacters(in: .whitespaces).lowercased()
        guard !typed.isEmpty else { return nil }
        return holdings.first { held in
            let key = held.key.lowercased()
            if key == typed { return true }
            // Two different exchanges are two different listings.
            if key.contains(":") && typed.contains(":") { return false }
            return bare(key) == bare(typed)
        }
    }

    /// Holdings already in the portfolio that match what is being typed.
    private func matches(_ text: String) -> [HoldingView] {
        let typed = text.trimmingCharacters(in: .whitespaces).lowercased()
        guard existing == nil, !typed.isEmpty else { return [] }
        if let exact = holding(named: typed) { return [exact] }
        guard typed.count >= 2 else { return [] }
        return Array(holdings.filter {
            $0.key.lowercased().hasPrefix(typed) || bare($0.key).hasPrefix(typed) || $0.name.lowercased().contains(typed)
        }.prefix(4))
    }

    /// While adding: offers the holdings that match, so a second purchase
    /// goes into the holding that is already there.
    @ViewBuilder
    private func alreadyHeld(matching text: String) -> some View {
        let found = matches(text)
        if !found.isEmpty {
            VStack(alignment: .leading, spacing: 2) {
                Eyebrow("Already in your portfolio")
                ForEach(found, id: \.id) { holding in
                    Button {
                        adopt(holding)
                    } label: {
                        HStack(spacing: 8) {
                            Text(holding.key).foregroundStyle(Ink.text)
                            if holding.name != holding.key {
                                Text(holding.name).foregroundStyle(Ink.muted).lineLimit(1)
                            }
                            Spacer(minLength: 8)
                            Text("Add a lot to it").foregroundStyle(Ink.muted)
                        }
                        .font(.body13)
                    }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    .padding(.leading, -10)
                }
            }
        }
    }

    private var currencyField: some View {
        Field(label: "Currency", text: $currency, prompt: "USD", uppercase: true, limit: 3, onFocus: { focused in
            if focused {
                choosingCurrency = true
            } else {
                // Stay long enough for a click on a suggestion to land.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { choosingCurrency = false }
            }
        })
        .frame(width: 96)
    }

    /// Codes that start with what is typed: the ones already in use first,
    /// then the common ones, then the rest.
    private var currencyMatches: [String] {
        let typed = currency.trimmingCharacters(in: .whitespaces).uppercased()
        var ordered: [String] = []
        let used = [model.view?.viewCurrency ?? ""] + holdings.map(\.currency)
        for code in used + commonCurrencies + allCurrencies where !code.isEmpty && !ordered.contains(code) {
            ordered.append(code)
        }
        let known = ordered.contains(typed)
        // A complete code offers the usual choices; a partial one, what it could become.
        let found = typed.isEmpty || known ? ordered.filter { $0 != typed } : ordered.filter { $0.hasPrefix(typed) }
        return Array(found.prefix(8))
    }

    /// Suggestions under the currency field while it is being edited.
    @ViewBuilder
    private var currencyChoices: some View {
        let typed = currency.trimmingCharacters(in: .whitespaces)
        if choosingCurrency || ProcessInfo.processInfo.environment["COFFEECAN_SHOW_CURRENCY"] != nil {
            if currencyMatches.isEmpty {
                hint("“\(typed)” is not a currency code Coffee Can knows. Use the three-letter code, like USD or EUR.")
            } else {
                Flow(spacing: 5) {
                    ForEach(currencyMatches, id: \.self) { code in
                        Chip(title: code) {
                            currency = code
                            choosingCurrency = false
                        }
                    }
                }
            }
        }
    }

    private func hint(_ text: String) -> some View {
        Text(text).font(.ui(size: 12)).lineSpacing(2).foregroundStyle(Ink.muted)
            .fixedSize(horizontal: false, vertical: true)
    }

    private func checkResult(_ check: SymbolCheck) -> some View {
        let (text, color): (String, Color) = switch check.status {
        case .priced:
            ("\(check.name ?? check.symbol)  ·  \(Format.price(check.price, check.currency ?? ""))", Ink.up)
        case .knownButUnpriced:
            ("Google knows \(check.symbol) but is not giving a price right now. You can still add it.", Ink.down)
        case .unsupportedExchange:
            ("Google has no prices for this exchange. Use “My own value” instead.", Ink.alert)
        case .notFound:
            ("Google has no price for “\(check.symbol)”. Check the spelling. If it is right, Google does not cover it: this is common for money market funds and some mutual funds. Use “My own value” instead, which has a preset for money market funds.", Ink.alert)
        }
        return Text(text).font(.body13).foregroundStyle(color).fixedSize(horizontal: false, vertical: true)
    }

    private var groupingSection: some View {
        VStack(alignment: .leading, spacing: 16) {
            suggesting("Asset type", $assetType, typeSuggestions)
                .onChange(of: assetType) {
                    // A new holding of a debt type is a debt unless the user says otherwise.
                    if existing == nil, let known = catalog.assetTypes.first(where: { $0.name.caseInsensitiveCompare(assetType) == .orderedSame }) {
                        debt = known.debt
                    }
                }
            suggesting("Subtype", $subtype, subtypeSuggestions)
            suggesting("Theme", $theme, themeSuggestions, prompt: "Optional, for example AI or Rental")
            if hasMore {
                Button {
                    moreOpen.toggle()
                } label: {
                    HStack(spacing: 6) {
                        Text("More options").font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.muted)
                        if !moreOpen, !moreSet.isEmpty {
                            Text(moreSet).font(.ui(size: 12)).foregroundStyle(Ink.faint).lineLimit(1)
                        }
                        Image(systemName: moreOpen ? "chevron.up" : "chevron.down").font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.muted)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                if moreOpen || unrolled { moreOptions }
            }
        }
    }

    /// Whether this kind of holding has anything under "More options".
    private var hasMore: Bool { !(debt || isDebt) || (!isDebt && !isProperty && !isBank && !isDeposit && !isFund) }

    /// What is set under "More options", said beside it while it is folded, so that nothing set is out of sight.
    private var moreSet: String {
        var said: [String] = []
        if debt, !isDebt, !isProperty, !isBank, !isDeposit, !isFund { said.append("counts as a debt") }
        if notInvestable, !debt, !isDebt { said.append("left out of target plans") }
        if !countsAs.trimmingCharacters(in: .whitespaces).isEmpty { said.append("counts as several types") }
        if !taxKind.isEmpty { said.append("taxed its own way") }
        return said.joined(separator: ", ")
    }

    private var moreOptions: some View {
        VStack(alignment: .leading, spacing: 16) {
            // The debt preset says so already, and a property is never one.
            if !isDebt && !isProperty && !isBank && !isDeposit && !isFund {
                Chip(title: debt ? "Counts as a debt" : "Count as a debt", selected: debt) { debt.toggle() }
            }
            if !debt && !isDebt {
                Chip(title: notInvestable ? "Left out of target plans" : "Leave out of target plans", selected: notInvestable) { notInvestable.toggle() }
                    .help("For what you use and do not invest in: a home you live in, a car, personal items")
            }
            if !debt && !isDebt && !isGold {
                VStack(alignment: .leading, spacing: 6) {
                    Field(label: "Counts as, in target plans", text: $countsAs, prompt: "Optional: US stocks 55%; Developed markets stocks 30%")
                    hint("For a fund that holds several kinds of asset, such as a global fund. Name each part by a subtype or an asset type with its share, separated by semicolons. Each part is placed in your target plans as if it were held on its own; whatever is left over counts as the subtype above.")
                }
            }
            // For the tax estimate. A debt and gold pay nothing to tax.
            if !debt && !isDebt && !isGold {
                VStack(alignment: .leading, spacing: 7) {
                    Eyebrow("Income is taxed as")
                    Flow(spacing: 5) {
                        Chip(title: "Usual for its type", selected: taxKind.isEmpty) { taxKind = "" }
                        Chip(title: "Qualified dividends", selected: taxKind == "qualified") { taxKind = "qualified" }
                        Chip(title: "Ordinary income", selected: taxKind == "ordinary") { taxKind = "ordinary" }
                        Chip(title: "Tax-exempt", selected: taxKind == "exempt") { taxKind = "exempt" }
                    }
                }
            }
        }
    }

    /// Holdings that can pay a dividend or a yield: anything priced by a
    /// symbol or a formula, and a plain value. The presets say what they pay
    /// in their own fields, gold pays nothing, and a debt is not income.
    private var paysIncome: Bool {
        if debt || isGold { return false }
        return kind != .manual || preset == .plain || preset == .privateFund
    }

    private static let monthNames = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    private var incomeSection: some View {
        let cycles: [(String, Set<UInt32>)] = [
            ("Every month", []), ("Mar Jun Sep Dec", [3, 6, 9, 12]), ("Jan Apr Jul Oct", [1, 4, 7, 10]), ("Feb May Aug Nov", [2, 5, 8, 11]),
        ]
        return VStack(alignment: .leading, spacing: 14) {
            Eyebrow("Income")
            Chip(title: "Pays no income", selected: paysNothing) { paysNothing.toggle() }
            if paysNothing {
                hint("Nothing is expected from it from here on. Payments it has already made are kept below and still count.")
            } else {
            HStack(spacing: 10) {
                Field(label: "Yield %", text: $payYield, kind: .number, prompt: "Optional, a year").frame(width: 150)
                Field(label: costCurrency.isEmpty ? "Or yearly dividend per share" : "Or yearly dividend per share, \(costCurrency)",
                      text: $payDividend, kind: .number, prompt: "Optional, a year")
            }
            VStack(alignment: .leading, spacing: 7) {
                Eyebrow("Paid in")
                Flow(spacing: 5) {
                    ForEach(cycles, id: \.0) { title, months in
                        Chip(title: title, selected: payMonths == months) { payMonths = months }
                    }
                }
                Flow(spacing: 5) {
                    ForEach(1...12, id: \.self) { month in
                        let number = UInt32(month)
                        Chip(title: Self.monthNames[month - 1], selected: payMonths.contains(number)) {
                            payMonths.formSymmetricDifference([number])
                        }
                    }
                }
            }
            hint("For the Income view. The simple way is the yield: look it up now and then, and the year's income is spread over the months paid. A dividend per share, also for the whole year, is more exact and is used instead when both are filled in.")
            }
        }
    }

    /// What the Income section says: a holding that pays nothing has a yield
    /// of zero and nothing else.
    private func paid() throws -> (yield: Double?, dividend: Double?, months: [UInt32]) {
        if paysNothing { return (0, nil, []) }
        return (try payNumber(payYield, "yield"), try payNumber(payDividend, "dividend"), payMonths.sorted())
    }

    /// The parts as text, for the field.
    private static func countsText(_ parts: [CountsAs]) -> String {
        parts.map { "\($0.label) \(plain($0.pct))%" }.joined(separator: "; ")
    }

    /// What the holding counts as, as typed. Empty for a debt or gold.
    private func countedParts() throws -> [CountsAs] {
        let typed = countsAs.trimmingCharacters(in: .whitespacesAndNewlines)
        if typed.isEmpty || debt || isDebt || isGold { return [] }
        let parts = parseCounts(text: typed)
        // Every piece typed must have been understood.
        let pieces = typed.split(whereSeparator: { ";,\n".contains($0) })
            .filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        guard !parts.isEmpty, parts.count == pieces.count else {
            throw FormError("Write what it counts as like this: US stocks 55%; Developed markets stocks 30%.")
        }
        if parts.reduce(0, { $0 + $1.pct }) > 100.0001 {
            throw FormError("The parts it counts as add up to more than 100%.")
        }
        return parts
    }

    /// A number typed in one of the income fields, or nil when it is empty.
    private func payNumber(_ text: String, _ what: String) throws -> Double? {
        if text.trimmingCharacters(in: .whitespaces).isEmpty { return nil }
        guard let number = parseNumber(text), number >= 0 else { throw FormError("“\(text)” is not a number for the \(what).") }
        return number
    }

    /// A field with the values already in use offered underneath.
    private func suggesting(_ label: String, _ text: Binding<String>, _ suggestions: [String], prompt: String = "") -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Field(label: label, text: text, prompt: prompt, onFocus: { if $0 { choosing = label } })
            // Suggestions show for one field at a time: the one clicked into, or the asset type while it is empty,
            // since every holding needs one. They stay until a choice is made or another field is clicked into.
            let offered = suggestions.filter { $0.caseInsensitiveCompare(text.wrappedValue) != .orderedSame }
            let asked = choosing == label || (choosing.isEmpty && label == "Asset type" && text.wrappedValue.trimmingCharacters(in: .whitespaces).isEmpty)
            if asked, !offered.isEmpty {
                Flow(spacing: 5) {
                    ForEach(offered, id: \.self) { suggestion in
                        Chip(title: suggestion) { text.wrappedValue = suggestion; choosing = "" }
                    }
                }
            }
        }
    }

    private var lotsSection: some View {
        VStack(alignment: .leading, spacing: 14) {
            Eyebrow(simpleEntry ? "Details" : isGold ? "Items" : isFund ? "Details" : isPrivate ? "Capital calls" : isOffPlan ? "Payment schedule" : "Lots")
            if simpleProperty {
                HStack(spacing: 8) {
                    Field(label: "Purchased", text: $propertyDate, kind: .date, prompt: Dates.show("2019-06-01")).frame(width: Device.phone ? 130 : 154)
                    Field(label: costCurrency.isEmpty ? "What you paid" : "What you paid, \(costCurrency)", text: $propertyPaid, kind: .number, prompt: "In total, for the part you own")
                }
            } else if simpleDebt {
                HStack(spacing: 8) {
                    Field(label: "Started", text: $propertyDate, kind: .date, prompt: Dates.show("2021-06-01")).frame(width: Device.phone ? 130 : 154)
                    Field(label: costCurrency.isEmpty ? "Original amount" : "Original amount, \(costCurrency)", text: $propertyPaid, kind: .number, prompt: "Optional")
                }
            }
            ForEach($lots) { $lot in
                LotEditor(lot: $lot, style: simpleBank || simpleDeposit ? .bank : simpleProperty || simpleDebt ? .property : isBond ? .face : isGold ? .gold : isFund ? .fund : isPrivate ? .call : isOffPlan ? .instalment : .units,
                          currency: costCurrency, removable: lots.count > 1) {
                    lots.removeAll { $0.id == lot.id }
                }
            }
            if simpleProperty || simpleDebt {
                Button("Split with another owner", action: addOwner)
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    .padding(.leading, -10)
            }
            if !simpleEntry {
                Button(isGold ? "Add another item" : isFund ? "Add another purchase" : isPrivate ? "Add a capital call" : isOffPlan ? "Add a payment" : "Add a lot") { lots.append(LotDraft(like: lots.last)) }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    .padding(.leading, -10)
            }
            if let holding = existing, !simpleEntry, !isGold, !isPrivate, !isOffPlan, !isDebt, !model.viewOnly {
                // The lots as the broker has them, in place of typing each (Isaac, 2026-12-04): the import, opened on this holding.
                Button("Import its lots from a file") { importLots(of: holding) }
                    .buttonStyle(QuietButtonStyle())
                    .padding(.leading, -10)
                    .help("A file of this holding's lot details, as your broker lets you download it")
                    .asksForFiles($fileAsk)
            }
            if isOffPlan {
                Text(scheduleSummary).font(.body13).monospacedDigit().foregroundStyle(scheduleTooMuch ? Ink.alert : Ink.muted)
                    .fixedSize(horizontal: false, vertical: true)
                Eyebrow("Fees and taxes").padding(.top, 10)
                ForEach($fees) { $fee in
                    LotEditor(lot: $fee, style: .fee, currency: costCurrency, removable: true) {
                        fees.removeAll { $0.id == fee.id }
                    }
                }
                Button("Add a fee or tax") { fees.append(LotDraft()) }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text))
                    .padding(.leading, -10)
                hint("What is paid on top of the price: a transfer or city tax, registration, an agent's or closing fee. It counts as money put in, so the gain and the return carry it, and it pays off none of the price. One dated ahead waits for its day like a payment.")
                Eyebrow("Owners").padding(.top, 10)
                ForEach($planOwners) { $owner in
                    LotEditor(lot: $owner, style: .property, currency: costCurrency, removable: planOwners.count > 1) {
                        planOwners.removeAll { $0.id == owner.id }
                    }
                }
                Button("Split with another owner") {
                    var next = LotDraft()
                    if planOwners.count == 1, planOwners[0].share.trimmingCharacters(in: .whitespaces).isEmpty {
                        planOwners[0].share = "50"
                        next.share = "50"
                    }
                    planOwners.append(next)
                }
                .buttonStyle(QuietButtonStyle(tint: Ink.text))
                .padding(.leading, -10)
            }
            hint(isOffPlan
                ? "One entry for each payment: the amount, and the day it was paid or is due. A payment dated ahead waits for its day; the Review page brings it up as it nears, and afterwards asks what was actually paid and when. Until you answer it counts as paid as planned. You can also change an amount or a date here at any time. Each owner's share is a percent of the whole property; an empty share is all of it."
                : simpleProperty
                ? "When it was bought and what was paid for the part you own, which gives the gain and draws its past on the chart. Each owner's share is a percent of the whole\(isPersonal ? "" : " property"); an empty share is all of it."
                : simpleDeposit
                ? "Optional: the account it is held in, or whose it is."
                : simpleBank
                ? "Optional: whose account it is. For a business account, the business can be the owner."
                : simpleDebt
                ? "Optional: when the debt started and how much it was for, which draws its past on the chart. Pick who owes it. For a debt shared between owners, each one's share is a percent of the whole; an empty share is all of it."
                : isFund
                ? "The number of shares in each account, as your statement shows it. Update it here, or in the spreadsheet, when you check in."
                : isPrivate
                ? "One entry for each capital call: the day you paid and how much. The fund's value is shared between the calls by what each one paid in. A call you know is coming can be entered with its date ahead: it waits for its day, the Review page brings it up as it nears, and afterwards asks what was actually paid."
                : isGold
                ? "Each entry is one kind of item: how many, what one weighs, and its karat. It is valued as the pure gold in it at today's gold price, so jewellery counts for its gold only. For a coin sold by its gold content, such as a 1 oz Krugerrand or Eagle, enter 1 oz at 24k."
                : isBond
                ? "Each lot is one purchase: the face amount (what it pays at maturity), when you bought it, what you paid in total, and where it is held."
                : "Each lot is one purchase: how many, when, what it cost in total, and where it is held. For a house or an account balance, use a quantity of 1.")
        }
    }

    private var bottomBar: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let problem {
                Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
            if confirmingClose {
                HStack(spacing: 4) {
                    Text("Close without saving what you typed?").font(.body13).foregroundStyle(Ink.text)
                    Spacer()
                    Button("Discard") { close() }.buttonStyle(QuietButtonStyle(tint: Ink.alert))
                    Button("Keep editing") { confirmingClose = false }.buttonStyle(PrimaryButtonStyle())
                }
            }
            if !confirmingClose {
            if confirmingDelete, let holding = existing, !deleting {
                // Asked as a question, with its own two answers, so that the first press on Delete is seen to have
                // done something (Isaac, 2026-12-06: the button seemed to stay and want a second click).
                Text("Delete \(holding.name.isEmpty ? holding.key : holding.name)? Its lots go with it.")
                    .font(.ui(size: 14, weight: .medium)).foregroundStyle(Ink.text).fixedSize(horizontal: false, vertical: true)
                // Something really held stays in the chart after it is gone; something entered by mistake should not.
                HStack(spacing: 8) {
                    Text("Its past in the chart").font(.body13).foregroundStyle(Ink.text)
                    Chip(title: "Keep", selected: !deleteHistory) { deleteHistory = false }
                    Chip(title: "Remove too", selected: deleteHistory) { deleteHistory = true }
                    Spacer()
                }
            }
            HStack(spacing: 4) {
                if deleting {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text(deleteHistory ? "Deleting it and its past from your spreadsheet" : "Deleting it from your spreadsheet")
                            .font(.body13).foregroundStyle(Ink.muted)
                    }
                    .padding(.leading, 10).padding(.vertical, 6)
                } else if existing != nil {
                    if confirmingDelete {
                        Button("Cancel") { confirmingDelete = false; deleteHistory = false }.buttonStyle(QuietButtonStyle(tint: Ink.text))
                            .keyboardShortcut(.cancelAction)
                    } else {
                        Button("Delete") {
                            confirmingDelete = true
                            // Entered today and deleted today: most likely a mistake, so its past goes too unless kept.
                            deleteHistory = existing.map { model.enteredToday($0.id) } ?? false
                        }
                        .buttonStyle(QuietButtonStyle()).disabled(saving)
                    }
                }
                Spacer()
                if saving, !deleting {
                    Text("Saving to your spreadsheet").font(.ui(size: 12)).foregroundStyle(Ink.muted).padding(.trailing, 6)
                }
                if confirmingDelete, existing != nil {
                    // The one filled button while the question stands: red, and it says what it does.
                    if !deleting {
                        Button { delete() } label: {
                            Text("Delete").font(.ui(size: 13, weight: .medium)).foregroundStyle(.white)
                                .padding(.horizontal, 16).padding(.vertical, 8)
                                .background(Capsule().fill(Ink.alert)).contentShape(Capsule())
                        }
                        .buttonStyle(.plain)
                    }
                } else {
                    Button(existing == nil ? "Add" : "Save", action: save)
                        .buttonStyle(PrimaryButtonStyle())
                        .keyboardShortcut(.defaultAction)
                        .disabled(saving || checking)
                }
            }
            .padding(.leading, existing == nil ? 0 : -10)
            }
        }
        .padding(.horizontal, Device.gutter)
        .padding(.vertical, 16)
    }

    /// The currency costs are entered in: the holding's own. For a symbol
    /// that is the one Google quotes it in, known once it is looked up.
    private var costCurrency: String {
        if kind == .market {
            if let existing, existing.key.caseInsensitiveCompare(symbol) == .orderedSame { return existing.currency }
            if let check, check.symbol.caseInsensitiveCompare(symbol) == .orderedSame, let quoted = check.currency { return quoted }
            // Gold is quoted in dollars, looked up or not.
            return isGold ? "USD" : ""
        }
        return currency.trimmingCharacters(in: .whitespaces).uppercased()
    }

    private var isBond: Bool { kind == .manual && preset == .bond }
    private var isGold: Bool {
        kind == .market && symbol.trimmingCharacters(in: .whitespaces).caseInsensitiveCompare(goldSymbol) == .orderedSame
    }
    private var isDeposit: Bool { kind == .manual && preset == .deposit }
    /// A deposit is kept as a bond with one purchase.
    private var simpleDeposit: Bool { isDeposit && lots.count == 1 }

    /// What a deposit pays at maturity, with the amount put in and the day
    /// it was opened.
    private func depositTerms() throws -> (face: Double, paid: Double, opened: String) {
        guard let paid = parseNumber(principal), paid > 0 else { throw FormError("Enter the amount deposited as a number.") }
        guard let yearly = try interest() else { throw FormError("Enter the interest rate, as a percent a year.") }
        let start = opened.trimmingCharacters(in: .whitespaces)
        guard let from = Dates.parse(start) else { throw FormError("Write the day it was opened as \(Dates.hint("2026-05-20")).") }
        guard let to = Dates.parse(maturity.trimmingCharacters(in: .whitespaces)) else {
            throw FormError("Write the maturity date as \(Dates.hint("2027-05-20")).")
        }
        let years = to.timeIntervalSince(from) / (365.25 * 86400)
        guard years > 0 else { throw FormError("The maturity date must be after the day it was opened.") }
        let face = paid * pow(1 + yearly / 100, years)
        return ((face * 100).rounded() / 100, paid, start)
    }
    private var isDebt: Bool { kind == .manual && (preset == .debt || preset == .mortgage) }
    private var isMortgage: Bool { kind == .manual && preset == .mortgage }

    /// A debt entered the usual way: taken out in one go, with one entry per
    /// owner whose quantity is that owner's share of it.
    private var simpleDebt: Bool {
        guard isDebt, !lots.isEmpty else { return false }
        return Set(lots.compactMap { $0.original }.map { $0.purchaseDate ?? "" }).count <= 1
    }

    /// What a mortgage can be on: the properties in the portfolio.
    private var properties: [HoldingView] {
        (model.view?.holdings ?? []).filter {
            !$0.debt && $0.id != existing?.id && $0.assetType.caseInsensitiveCompare("Real estate") == .orderedSame
        }
    }

    /// A property, or a personal item, which is entered and saved the same way.
    private var isProperty: Bool { kind == .manual && (preset == .property || preset == .personal) }
    private var isPersonal: Bool { kind == .manual && preset == .personal }
    /// A property that is a home lived in: left out of target plans, and it pays nothing.
    private var livedIn: Bool { preset == .property && notInvestable && paysNothing }

    private func setLivedIn(_ home: Bool) {
        notInvestable = home
        paysNothing = home
        if home {
            income = ""
            if subtype.isEmpty { subtype = "Primary home" }
        } else if subtype == "Primary home" {
            subtype = ""
        }
    }
    private var isBank: Bool { kind == .manual && preset == .bank }
    private var isFund: Bool { kind == .manual && preset == .fund }
    private var isPrivate: Bool { kind == .manual && preset == .privateFund }
    private var isOffPlan: Bool { kind == .manual && preset == .offPlan }

    /// What the schedule adds up to, in the holding's currency.
    private var scheduleTotal: Double {
        lots.compactMap { parseNumber($0.cost) }.reduce(0, +)
    }

    /// Whether the schedule asks for more than the property costs.
    private var scheduleTooMuch: Bool {
        guard let price = parseNumber(contract), price > 0 else { return false }
        return scheduleTotal > price * 1.000001
    }

    /// One line under the schedule: how much of the price it covers, and how
    /// much of that falls due by today.
    private var scheduleSummary: String {
        let today = Dates.iso(Date())
        let due = lots.filter { (Dates.normal($0.date) ?? "9999") <= today }.compactMap { parseNumber($0.cost) }.reduce(0, +)
        let amount: (Double) -> String = { Format.hidden ? Format.dots : "\(Format.money($0)) \(costCurrency)" }
        guard let price = parseNumber(contract), price > 0 else {
            return "The schedule adds up to \(amount(scheduleTotal))."
        }
        let percent: (Double) -> String = { "\(($0 / price * 100).formatted(.number.precision(.fractionLength(0...1))))%" }
        if scheduleTooMuch { return "The schedule adds up to \(amount(scheduleTotal)), which is more than the price." }
        var text = "The schedule adds up to \(amount(scheduleTotal)), \(percent(scheduleTotal)) of the price"
        text += "; \(amount(due)), \(percent(due)), is dated today or earlier and counts as paid"
        if price - scheduleTotal > 0.5 { text += ". \(amount(price - scheduleTotal)) is not on the schedule yet" }
        let onTop = fees.compactMap { parseNumber($0.cost) }.reduce(0, +)
        if onTop > 0 { text += ". Fees and taxes add \(amount(onTop)) on top" }
        return text + "."
    }

    private func contractPrice() throws -> Double {
        guard let amount = parseNumber(contract), amount > 0 else {
            throw FormError("Enter the contract price of the whole property, as a number.")
        }
        return amount
    }

    /// The rows a property under construction is saved as: one for each
    /// payment and owner. The quantity is that part's share of the price.
    private func instalments() throws -> [NewLot] {
        let price = try contractPrice()
        var owners: [(account: String, owner: String, share: Double)] = []
        for entry in planOwners {
            let typed = entry.share.replacingOccurrences(of: "%", with: "").trimmingCharacters(in: .whitespaces)
            let share: Double
            if typed.isEmpty {
                guard planOwners.count == 1 else { throw FormError("Enter each owner's share of the property.") }
                share = 100
            } else {
                guard let percent = parseNumber(typed), percent > 0, percent <= 100 else {
                    throw FormError("An owner's share is a percent between 0 and 100.")
                }
                share = percent
            }
            owners.append((entry.account, entry.account.isEmpty ? entry.owner.trimmingCharacters(in: .whitespaces) : "", share))
        }
        let owned = owners.map(\.share).reduce(0, +)
        guard planOwners.count == 1 || abs(owned - 100) < 0.01 else {
            throw FormError("The owners' shares add up to \(plain(owned))%, not 100%. For a part you own with someone outside, enter your part of the price as the contract price.")
        }
        var rows: [NewLot] = []
        // A fee left wholly empty is dropped.
        let extra = fees.filter { !($0.cost + $0.date + $0.note).trimmingCharacters(in: .whitespaces).isEmpty }
        for (index, payment) in (lots + extra).enumerated() {
            let fee = index >= lots.count
            let what = fee ? "Fee \(index - lots.count + 1)" : "Payment \(index + 1)"
            guard let amount = parseNumber(payment.cost), amount > 0 else {
                throw FormError("\(what): enter its amount as a number.")
            }
            guard let day = Dates.normal(payment.date) else {
                throw FormError("\(what): write its date as \(Dates.hint("2027-06-01")).")
            }
            let label = payment.note.trimmingCharacters(in: .whitespaces)
            var entry = payment
            entry.plansAhead = true
            let planned = entry.staysPlanned(date: day, amount: amount)
            for owner in owners {
                let part = (amount * owner.share / owned * 100).rounded() / 100
                // A fee pays off none of the price: it holds no share of it.
                rows.append(NewLot(quantity: fee ? 0 : (part / price * 1e10).rounded() / 1e10, purchaseDate: day, costBasis: part,
                                   account: owner.account.isEmpty ? nil : owner.account,
                                   owner: owner.owner.isEmpty ? nil : owner.owner,
                                   pieces: nil, note: label.isEmpty ? nil : label, planned: planned, fee: fee))
            }
        }
        guard !scheduleTooMuch else { throw FormError("The payments add up to more than the contract price.") }
        return rows
    }

    /// Whether the rows in the sheet already say what the form says.
    private func sameInstalments(_ rows: [NewLot], as held: [LotView]) -> Bool {
        // The share of the price follows from the amount, so it is not compared.
        let wanted = rows.map { "\($0.purchaseDate ?? "")|\(plain($0.costBasis ?? 0))|\($0.account ?? "")|\($0.owner ?? "")|\($0.note ?? "")|\($0.planned)|\($0.fee)" }.sorted()
        let found = held.map { "\($0.purchaseDate ?? "")|\(plain($0.costBasis ?? 0))|\($0.account)|\($0.account.isEmpty ? $0.owner : "")|\($0.note)|\($0.planned)|\($0.fee)" }.sorted()
        return wanted == found
    }

    /// Reads the rows of a property under construction back into a schedule
    /// and its owners.
    private func fillSchedule(from holding: HoldingView, plan: OffPlanView) {
        let everything = holding.lots + holding.scheduled
        let rows = everything.filter { !$0.fee && ($0.quantity ?? 0) > 0 }
        let whole = rows.compactMap(\.quantity).reduce(0, +)
        // Owners, in the order they first appear, each with their part of the whole.
        var owners: [LotDraft] = []
        for row in rows {
            let owner = row.account.isEmpty ? row.owner : ""
            if let index = owners.firstIndex(where: { $0.account == row.account && $0.owner == owner }) {
                owners[index].quantity = plain((parseNumber(owners[index].quantity) ?? 0) + (row.quantity ?? 0))
            } else {
                var entry = LotDraft()
                entry.account = row.account
                entry.owner = owner
                entry.quantity = plain(row.quantity ?? 0)
                owners.append(entry)
            }
        }
        for index in owners.indices {
            let part = (parseNumber(owners[index].quantity) ?? 0) / max(whole, 1e-12)
            owners[index].share = owners.count == 1 ? "" : plain((part * 100 * 1e4).rounded() / 1e4)
            owners[index].quantity = ""
        }
        planOwners = owners.isEmpty ? [LotDraft()] : owners
        lots = drafts(of: rows, price: plan.contractPrice)
        if lots.isEmpty { lots = [LotDraft()] }
        fees = drafts(of: everything.filter(\.fee), price: plan.contractPrice)
        contract = plain(plan.contractPrice)
        value = plan.fullValue.map(plain) ?? ""
    }

    /// Rows gathered by day and what they are for, each with its amount: a
    /// payment split between owners is one payment.
    private func drafts(of rows: [LotView], price: Double) -> [LotDraft] {
        var payments: [LotDraft] = []
        var sums: [Double] = []
        for row in rows.sorted(by: { ($0.purchaseDate ?? "") < ($1.purchaseDate ?? "") }) {
            let day = row.purchaseDate.map(Dates.show) ?? ""
            let amount = row.costBasis ?? (row.quantity ?? 0) * price
            if let index = payments.firstIndex(where: { $0.date == day && $0.note == row.note }) {
                sums[index] += amount
                payments[index].planned = payments[index].planned || row.planned
            } else {
                var entry = LotDraft()
                entry.date = day
                entry.note = row.note
                entry.planned = row.planned
                payments.append(entry)
                sums.append(amount)
            }
        }
        for index in payments.indices {
            let amount = (sums[index] * 100).rounded() / 100
            payments[index].cost = plain(amount)
            payments[index].plannedAs = "\(Dates.normal(payments[index].date) ?? "")|\(plain(amount))"
        }
        return payments
    }
    private let bankKinds = ["Checking", "Savings", "Business checking"]

    /// A bank account entered the usual way: one entry, a balance, no quantity.
    private var simpleBank: Bool {
        guard isBank, lots.count == 1 else { return false }
        let quantity = lots[0].quantity.trimmingCharacters(in: .whitespaces)
        return quantity.isEmpty || parseNumber(quantity) == 1
    }

    /// A property entered the usual way: one purchase, whose quantity is the
    /// share owned.
    private var simpleProperty: Bool {
        guard isProperty, !lots.isEmpty else { return false }
        // Bought in one go. Purchases on different dates are shown as lots.
        return Set(lots.compactMap { $0.original }.map { $0.purchaseDate ?? "" }).count <= 1
    }

    /// Adds an owner to a property. The first split is half and half.
    private func addOwner() {
        var next = LotDraft()
        if lots.count == 1, lots[0].share.trimmingCharacters(in: .whitespaces).isEmpty {
            lots[0].share = "50"
            next.share = "50"
        }
        lots.append(next)
    }
    private var simpleEntry: Bool { simpleDebt || simpleProperty || simpleBank || simpleDeposit }

    private func choose(_ next: ValuePreset) {
        let before = preset
        preset = next
        let owed = { (preset: ValuePreset) in preset == .debt || preset == .mortgage }
        if owed(before), !owed(next) {
            debt = false
            if assetType == "Debt" { assetType = "" }
        }
        if before == .mortgage, next != .mortgage {
            securedBy = ""
            if subtype == "Mortgage" { subtype = "" }
        }
        if before == .property, next != .property, next != .offPlan, assetType == "Real estate" { assetType = "" }
        if before == .property, next != .property, subtype == "Primary home" {
            subtype = ""
            notInvestable = false
            paysNothing = false
        }
        if before == .personal, next != .personal {
            if assetType == "Personal" { assetType = "" }
            notInvestable = false
            paysNothing = false
        }
        if before == .offPlan, next != .offPlan {
            if assetType == "Real estate", next != .property { assetType = "" }
            if subtype == "Under construction" { subtype = "" }
        }
        if before == .bank, next != .bank {
            if assetType == "Cash" { assetType = "" }
            if bankKinds.contains(subtype) { subtype = "" }
        }
        if before == .fund, next != .fund {
            if assetType == "Cash" { assetType = "" }
            if subtype == "Money market" { subtype = "" }
        }
        if before == .deposit, next != .deposit {
            if assetType == "Cash" { assetType = "" }
            if subtype == "CDs" { subtype = "" }
        }
        switch next {
        case .deposit:
            if assetType.isEmpty { assetType = "Cash" }
            if subtype.isEmpty { subtype = "CDs" }
        case .fund:
            if assetType.isEmpty { assetType = "Cash" }
            if subtype.isEmpty { subtype = "Money market" }
        case .bank:
            if assetType.isEmpty { assetType = "Cash" }
        case .debt, .mortgage:
            debt = true
            if assetType.isEmpty { assetType = "Debt" }
            if next == .mortgage, subtype.isEmpty { subtype = "Mortgage" }
        case .property:
            if assetType.isEmpty { assetType = "Real estate" }
        case .personal:
            if assetType.isEmpty { assetType = "Personal" }
            notInvestable = true
            paysNothing = true
        case .privateFund:
            if assetType.isEmpty { assetType = "Private equity" }
            if subtype.isEmpty { subtype = "Funds" }
        case .offPlan:
            if assetType.isEmpty { assetType = "Real estate" }
            if subtype.isEmpty { subtype = "Under construction" }
        default:
            break
        }
        if lots.isEmpty { lots = [LotDraft()] }
    }

    /// Each owner's share of the property as a fraction. A single owner with
    /// nothing typed owns all of it.
    private func ownedShares() throws -> [Double] {
        let shares: [Double] = try lots.map { lot in
            let typed = lot.share.replacingOccurrences(of: "%", with: "").trimmingCharacters(in: .whitespaces)
            if typed.isEmpty {
                if lots.count == 1 { return 1 }
                throw FormError("Enter each owner's share.")
            }
            guard let percent = parseNumber(typed), percent > 0, percent <= 100 else {
                throw FormError("A share is a percent between 0 and 100.")
            }
            return percent / 100
        }
        if shares.reduce(0, +) > 1.000001 { throw FormError("The shares add up to more than 100%.") }
        return shares
    }

    /// The monthly income as typed, or nil when the field is empty.
    private func monthlyIncome() throws -> Double? {
        // A property that pays nothing is kept as an income of zero.
        if paysNothing { return 0 }
        if income.trimmingCharacters(in: .whitespaces).isEmpty { return nil }
        guard let number = parseNumber(income) else { throw FormError("“\(income)” is not a number for the monthly income.") }
        return number
    }

    /// The interest rate as typed, or nil when the field is empty.
    private func interest() throws -> Double? {
        if rate.trimmingCharacters(in: .whitespaces).isEmpty { return nil }
        guard let number = parseNumber(rate) else { throw FormError("“\(rate)” is not a number for the interest rate.") }
        return number
    }

    /// Lots as they are saved. A debt's single entry has a quantity of 1. A
    /// property has one entry per owner: the quantity is that owner's share,
    /// and the purchase price is divided between the owners by share.
    private func savedLots() throws -> [LotDraft] {
        if isPrivate {
            // The fund is one thing worth its latest value; each call owns
            // the part of it that it paid for.
            let paid = lots.map { parseNumber($0.cost) ?? 0 }
            let total = paid.reduce(0, +)
            guard total > 0, paid.allSatisfy({ $0 > 0 }) else {
                throw FormError("Enter what was paid for each capital call. A fund with nothing called yet can wait until its first call.")
            }
            return zip(lots, paid).map { lot, amount in
                var entry = lot
                entry.quantity = plain(amount / total)
                // A call dated ahead is a plan until it is confirmed.
                entry.plansAhead = true
                return entry
            }
        }
        if isFund {
            // A share of a money market fund costs 1, so what was put in
            // is the number of shares. With a date, that gives the fund a
            // return to measure.
            return lots.map { lot in
                var entry = lot
                entry.cost = parseNumber(lot.quantity).map(plain) ?? ""
                return entry
            }
        }
        if simpleDeposit {
            let terms = try depositTerms()
            var entry = lots[0]
            entry.quantity = plain(terms.face)
            entry.date = terms.opened
            entry.cost = plain(terms.paid)
            return [entry]
        }
        if simpleBank {
            var entry = lots[0]
            entry.quantity = "1"
            return [entry]
        }
        if isGold {
            return lots.map { lot in
                var entry = lot
                entry.gold = true
                return entry
            }
        }
        guard simpleProperty || simpleDebt else { return lots }
        let shares = try ownedShares()
        let total = shares.reduce(0, +)
        var paid: Double?
        if !propertyPaid.trimmingCharacters(in: .whitespaces).isEmpty {
            guard let number = parseNumber(propertyPaid) else { throw FormError("“\(propertyPaid)” is not a number for what you paid.") }
            paid = number
        }
        return zip(lots, shares).map { lot, share in
            var entry = lot
            entry.quantity = plain(share)
            entry.date = propertyDate.trimmingCharacters(in: .whitespaces)
            entry.cost = paid.map { plain(($0 * share / total * 100).rounded() / 100) } ?? ""
            return entry
        }
    }

    /// The bond terms as typed. Throws a sentence the form can show.
    private func bondTerms() throws -> BondTerms {
        // Kept as year-month-day, however it was typed.
        guard let day = Dates.normal(maturity) else {
            throw FormError("Write the maturity date as \(Dates.hint("2027-05-20")).")
        }
        func optional(_ text: String, _ what: String) throws -> Double? {
            if text.trimmingCharacters(in: .whitespaces).isEmpty { return nil }
            guard let number = parseNumber(text) else { throw FormError("“\(text)” is not a number for \(what).") }
            return number
        }
        if isDeposit { return BondTerms(maturityDate: day, couponPct: nil, couponFrequency: nil, identifier: "") }
        return BondTerms(
            maturityDate: day,
            couponPct: try optional(coupon, "the coupon"),
            couponFrequency: try optional(frequency, "coupons per year"),
            identifier: identifier.trimmingCharacters(in: .whitespaces)
        )
    }

    // MARK: Suggestions

    private var holdings: [HoldingView] { model.view?.holdings ?? [] }

    private func merged(_ shipped: [String], _ used: [String]) -> [String] {
        var out = shipped
        for value in used.sorted() where !value.isEmpty && !out.contains(where: { $0.caseInsensitiveCompare(value) == .orderedSame }) {
            out.append(value)
        }
        return out
    }

    private var typeSuggestions: [String] {
        merged(catalog.assetTypes.map(\.name), holdings.map(\.assetType))
    }

    private var subtypeSuggestions: [String] {
        let same: (String) -> Bool = { $0.caseInsensitiveCompare(assetType) == .orderedSame }
        let shipped = catalog.assetTypes.first { same($0.name) }?.subtypes ?? []
        return merged(shipped, holdings.filter { same($0.assetType) }.map(\.subtype))
    }

    private var themeSuggestions: [String] {
        merged([], holdings.map(\.theme))
    }

    // MARK: Actions

    private func load() {
        currency = model.view?.viewCurrency ?? "USD"
        guard let holding = existing else {
            lots = [LotDraft()]
            // Development only: start with something typed.
            symbol = ProcessInfo.processInfo.environment["COFFEECAN_TYPE"] ?? ""
            // Development only: a date that cannot be read, to check how it is marked.
            if let bad = ProcessInfo.processInfo.environment["COFFEECAN_BAD_DATE"] { lots[0].date = bad }
            // Development only: the kind of thing the form starts on.
            let presets: [String: ValuePreset] = ["plain": .plain, "bank": .bank, "deposit": .deposit, "fund": .fund, "personal": .personal,
                                                  "home": .property, "construction": .offPlan, "newbond": .bond, "newproperty": .property,
                                                  "newdebt": .debt, "mortgage": .mortgage, "newprivate": .privateFund]
            let show = starting ?? ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] ?? ""
            if let preset = presets[show] {
                kind = .manual
                choose(preset)
                if show == "home" { setLivedIn(true) }
            }
            if show == "formula" { kind = .formula }
            if show == "newgold" { symbol = goldSymbol }
            return
        }
        fill(from: holding)
    }

    /// Turns the add form into an edit of a holding that is already there.
    /// Lots typed so far are kept as new lots after the ones it has.
    private func adopt(_ holding: HoldingView) {
        let typed = lots.filter { $0.original == nil && !$0.isEmpty }
        adopted = holding
        check = nil
        problem = nil
        formula = ""
        fill(from: holding)
        lots += typed.isEmpty ? [LotDraft(like: lots.last)] : typed
    }

    private func fill(from holding: HoldingView) {
        kind = PriceKind(source: holding.priceSource)
        symbol = holding.key
        name = holding.key
        value = holding.price.map(plain) ?? ""
        if let bond = holding.bond {
            preset = .bond
            maturity = bond.maturityDate.map(Dates.show) ?? ""
            coupon = bond.couponPct.map(plain) ?? ""
            frequency = bond.couponFrequency.map(plain) ?? ""
            identifier = bond.identifier
            // A bond's price is per 1 of face inside the app and per 100 on
            // screen. An estimated price is shown as an empty field.
            value = holding.priceSource == "estimated" ? "" : holding.price.map { plain(($0 * 100 * 1e6).rounded() / 1e6) } ?? ""
            // A deposit: one purchase, a yearly rate and no coupon.
            if holding.priceSource == "estimated", bond.couponPct == nil, holding.lots.count == 1,
               let yearly = holding.yieldPct, let paid = holding.lots[0].costBasis, let start = holding.lots[0].purchaseDate {
                preset = .deposit
                rate = plain(yearly)
                principal = plain(paid)
                opened = Dates.show(start)
            }
        } else if holding.priceSource == "manual", !holding.debt, holding.offPlan != nil {
            preset = .offPlan
        } else if holding.priceSource == "manual", !holding.debt, let committed = holding.commitment {
            preset = .privateFund
            commitment = plain(committed)
        } else if holding.debt, holding.priceSource == "manual" {
            let onProperty = holding.securedBy != nil || holding.subtype.caseInsensitiveCompare("Mortgage") == .orderedSame
            preset = onProperty ? .mortgage : .debt
            rate = holding.yieldPct.map(plain) ?? ""
            securedBy = model.view?.holdings.first { $0.id == holding.securedBy }?.key ?? ""
            propertyDate = holding.lots.first?.purchaseDate.map(Dates.show) ?? ""
            let costs = holding.lots.compactMap(\.costBasis)
            propertyPaid = !costs.isEmpty && costs.count == holding.lots.count ? plain(costs.reduce(0, +)) : ""
        } else if holding.priceSource == "manual", !holding.debt, holding.price == 1,
                  holding.subtype.caseInsensitiveCompare("Money market") == .orderedSame {
            preset = .fund
            rate = holding.yieldPct.map(plain) ?? ""
        } else if holding.priceSource == "manual", !holding.debt, holding.assetType.caseInsensitiveCompare("Cash") == .orderedSame,
                  holding.lots.count == 1, holding.lots[0].quantity == 1 {
            preset = .bank
            rate = holding.yieldPct.map(plain) ?? ""
        } else if holding.priceSource == "manual", holding.assetType.caseInsensitiveCompare("Real estate") == .orderedSame {
            preset = .property
            paysNothing = holding.incomeMonthly == 0
            income = paysNothing ? "" : holding.incomeMonthly.map(plain) ?? ""
            propertyDate = holding.lots.first?.purchaseDate.map(Dates.show) ?? ""
            let costs = holding.lots.compactMap(\.costBasis)
            propertyPaid = !costs.isEmpty && costs.count == holding.lots.count ? plain(costs.reduce(0, +)) : ""
        } else if holding.priceSource == "manual", !holding.debt, holding.assetType.caseInsensitiveCompare("Personal") == .orderedSame {
            preset = .personal
            paysNothing = true
            propertyDate = holding.lots.first?.purchaseDate.map(Dates.show) ?? ""
            let costs = holding.lots.compactMap(\.costBasis)
            propertyPaid = !costs.isEmpty && costs.count == holding.lots.count ? plain(costs.reduce(0, +)) : ""
        } else {
            preset = .plain
        }
        currency = holding.currency
        assetType = holding.assetType
        subtype = holding.subtype
        theme = holding.theme
        debt = holding.debt
        taxKind = holding.taxKind
        notInvestable = holding.notInvestable
        countsAs = Self.countsText(holding.countsAs)
        payments = holding.distributions.map(PaymentDraft.init)
        if preset == .plain || preset == .privateFund {
            paysNothing = holding.yieldPct == 0 && holding.dividend == nil
            payYield = paysNothing ? "" : holding.yieldPct.map(plain) ?? ""
            payDividend = holding.dividend.map(plain) ?? ""
            payMonths = Set(holding.payMonths)
        }
        // With them, for a private fund, the calls entered ahead of their date.
        lots = (holding.lots + holding.scheduled).map(LotDraft.init)
        if let plan = holding.offPlan, preset == .offPlan { fillSchedule(from: holding, plan: plan) }
        if preset == .property || preset == .personal || preset == .debt || preset == .mortgage {
            // Each entry is an owner; its quantity is the share owned.
            let alone = holding.lots.count == 1 && holding.lots[0].quantity == 1
            for index in lots.indices where !alone {
                lots[index].share = holding.lots[index].quantity.map { plain(($0 * 100 * 1e6).rounded() / 1e6) } ?? ""
            }
        }
    }

    private func lookUp() {
        let typed = symbol
        checking = true
        problem = nil
        Task {
            do {
                let result = try await model.checkSymbol(typed)
                // Ignore the answer if the field changed while Google was asked.
                if typed.uppercased() == symbol.uppercased() {
                    check = result
                    if result.status == .priced || result.status == .knownButUnpriced {
                        symbol = result.symbol
                        check = result
                        // What Google calls it says it is a fund of bonds: it starts as one.
                        if existing == nil, assetType.isEmpty, let known = result.name, isBondFund(name: known) {
                            assetType = "Bonds"
                            if subtype.isEmpty { subtype = "Funds" }
                        }
                    }
                }
            } catch {
                problem = plainWords(error)
            }
            checking = false
        }
    }

    /// The price input for the current form, or nil when it is unchanged.
    private func priceInput() throws -> PriceInput? {
        switch kind {
        case .market:
            return existing?.priceSource == "ticker" ? nil : .ticker
        case .manual:
            // Turning a holding into a bond or back changes what the price
            // cell means, so it is always written then.
            let wasBond = existing?.bond != nil
            if preset == .deposit {
                return wasBond && existing?.priceSource == "estimated" ? nil : .estimated
            }
            if preset == .bond {
                if value.trimmingCharacters(in: .whitespaces).isEmpty {
                    return wasBond && existing?.priceSource == "estimated" ? nil : .estimated
                }
                guard let number = parseNumber(value) else { valueRefused = true; throw FormError("Enter the price per 100 as a number, or leave it empty.") }
                if wasBond, existing?.priceSource == "manual",
                   let price = existing?.price, abs(price * 100 - number) < 1e-6 { return nil }
                return .manual(number)
            }
            if preset == .offPlan {
                // What the whole property is worth: its price, unless a better figure is typed.
                let typed = value.trimmingCharacters(in: .whitespaces)
                guard let number = typed.isEmpty ? try contractPrice() : parseNumber(typed) else {
                    valueRefused = true
                    throw FormError("Enter what the property is worth now as a number, or leave it empty.")
                }
                if existing?.offPlan?.fullValue == number { return nil }
                return .manual(number)
            }
            // A money market fund share is always worth 1.
            guard let number = preset == .fund ? 1 : parseNumber(value) else { valueRefused = true; throw FormError("Enter a number in the box outlined in red.") }
            if !wasBond, existing?.priceSource == "manual", existing?.price == number { return nil }
            return .manual(number)
        case .formula:
            let text = formula.trimmingCharacters(in: .whitespaces)
            if text.isEmpty {
                if existing?.priceSource == "formula" { return nil }
                throw FormError("Enter the formula, starting with =.")
            }
            return .formula(text)
        }
    }

    private func save() {
        problem = nil
        saving = true
        Task {
            do {
                if kind == .market { try await confirmSymbol() }
                if let holding = existing {
                    try await update(holding)
                } else if let held = holding(named: key) {
                    // Caught here so it is not refused after everything was typed.
                    adopt(held)
                    problem = "\(held.key) is already in your portfolio, so this is now a change to it. Your lot is below the ones it already has. Check it and press Save."
                    saving = false
                    return
                } else {
                    try await add()
                }
                dismiss()
            } catch CoffeeCanError.InvalidInput(let message) {
                problem = message.prefix(1).uppercased() + message.dropFirst() + "."
            } catch {
                problem = plainWords(error)
            }
            saving = false
        }
    }

    /// Makes sure Google knows the symbol before it is written to the sheet.
    private func confirmSymbol() async throws {
        // An existing ticker whose symbol is unchanged was checked when added.
        if let holding = existing, holding.priceSource == "ticker", holding.key == symbol { return }
        let result: SymbolCheck
        if let check {
            result = check
        } else {
            result = try await model.checkSymbol(symbol)
        }
        check = result
        switch result.status {
        case .priced, .knownButUnpriced:
            symbol = result.symbol
        case .unsupportedExchange:
            throw FormError("Google has no prices for this exchange. Use “My own value” instead.")
        case .notFound:
            throw FormError("Google has no price for “\(result.symbol)”. Use “My own value” instead.")
        }
    }

    private var key: String {
        (kind == .market ? symbol : name).trimmingCharacters(in: .whitespaces)
    }

    /// Runs a check on one entry and, when there are several, says which one
    /// a problem is in: the fields at fault are outlined in red as well.
    private func numbered<T>(_ index: Int, of count: Int, _ body: () throws -> T) throws -> T {
        do {
            return try body()
        } catch let error as FormError where count > 1 {
            throw FormError("\(isGold ? "Item" : simpleEntry ? "Owner" : "Lot") \(index + 1): \(error.message)")
        }
    }

    private func add() async throws {
        guard let price = try priceInput() else { return }
        let holding = NewHolding(
            key: key,
            name: nil,
            assetType: assetType,
            subtype: subtype,
            theme: theme,
            debt: debt || isDebt,
            // A ticker takes the currency Google quotes it in.
            currency: kind == .market ? nil : currency,
            price: price,
            yieldPct: isDebt || isBank || isDeposit || isFund ? try interest() : paysIncome ? try paid().yield : nil,
            // Nothing is rented out while it is being built: the Income view need not ask.
            incomeMonthly: isProperty ? try monthlyIncome() : isOffPlan ? 0 : nil,
            dividend: paysIncome ? try paid().dividend : nil,
            payMonths: paysIncome ? try paid().months : [],
            taxKind: taxKind.isEmpty ? nil : taxKind,
            notInvestable: notInvestable && !debt && !isDebt,
            commitment: isPrivate ? try committed() : nil,
            contractPrice: isOffPlan ? try contractPrice() : nil,
            countsAs: try countedParts(),
            bond: isBond || isDeposit ? try bondTerms() : nil,
            securedBy: isMortgage && !securedBy.isEmpty ? securedBy : nil
        )
        // Read before anything is saved, so a slip here stops the whole save.
        let received = debt || isDebt ? [] : try recordedPayments()
        if isOffPlan {
            try await model.addHolding(holding, lots: try instalments())
        } else {
            let entries = try savedLots()
            try await model.addHolding(holding, lots: try entries.indices.map { index in
                try numbered(index, of: entries.count) { try entries[index].asNew() }
            })
        }
        // Payments typed on the way in go to the holding just made: they need its id, which it has only now.
        if !received.isEmpty,
           let made = model.view?.holdings.first(where: { $0.key.caseInsensitiveCompare(key) == .orderedSame }) {
            try await model.saveDistributions(holdingId: made.id, payments: received)
        }
    }

    private func update(_ holding: HoldingView) async throws {
        var changes = HoldingChanges()
        if key != holding.key { changes.key = key }
        if assetType != holding.assetType { changes.assetType = assetType }
        if subtype != holding.subtype { changes.subtype = subtype }
        if theme != holding.theme { changes.theme = theme }
        if (debt || isDebt) != holding.debt { changes.debt = debt || isDebt }
        if taxKind != holding.taxKind { changes.taxKind = taxKind }
        if notInvestable != holding.notInvestable { changes.notInvestable = notInvestable }
        let pledged = isPrivate ? try committed() : nil
        if pledged != holding.commitment {
            changes.commitment = pledged
            changes.clearCommitment = pledged == nil
        }
        let agreed = isOffPlan ? try contractPrice() : nil
        if agreed != holding.offPlan?.contractPrice {
            changes.contractPrice = agreed
            changes.clearContractPrice = agreed == nil
        }
        let parts = try countedParts()
        if parts != holding.countsAs { changes.countsAs = parts }
        if kind != .market, currency.uppercased() != holding.currency { changes.currency = currency }
        changes.price = try priceInput()
        if isBond || isDeposit {
            let terms = try bondTerms()
            let before = holding.bond
            if before == nil || before?.maturityDate != terms.maturityDate || before?.couponPct != terms.couponPct
                || before?.couponFrequency != terms.couponFrequency || before?.identifier != terms.identifier {
                changes.bond = terms
            }
        } else if holding.bond != nil {
            changes.clearBond = true
        }
        // Only a mortgage is secured by a property.
        let securedBefore = model.view?.holdings.first { $0.id == holding.securedBy }?.key ?? ""
        let securedNow = isMortgage ? securedBy : ""
        if securedNow.caseInsensitiveCompare(securedBefore) != .orderedSame { changes.securedBy = securedNow }
        if isProperty {
            let typed = try monthlyIncome()
            if typed != holding.incomeMonthly {
                changes.incomeMonthly = typed
                changes.clearIncome = typed == nil
            }
        }
        if isDebt || isBank || isDeposit || isFund {
            let typed = try interest()
            if typed != holding.yieldPct {
                changes.yieldPct = typed
                changes.clearYield = typed == nil
            }
        }

        if paysIncome {
            let (typed, each, months) = try paid()
            if typed != holding.yieldPct {
                changes.yieldPct = typed
                changes.clearYield = typed == nil
            }
            if each != holding.dividend {
                changes.dividend = each
                changes.clearDividend = each == nil
            }
            if months != holding.payMonths { changes.payMonths = months }
        }

        var edits: [LotEdit] = []
        var added: [NewLot] = []
        let held = holding.lots + holding.scheduled
        if isOffPlan {
            // The schedule is written as a whole: when it differs from the
            // rows in the sheet, they are replaced.
            let rows = try instalments()
            let same = sameInstalments(rows, as: held)
            let received = try recordedPayments()
            try await model.saveHolding(id: holding.id, changes: changes, lotEdits: [], newLots: same ? [] : rows,
                                        deleted: same ? [] : held.map(\.id))
            if received != holding.distributions {
                try await model.saveDistributions(holdingId: holding.id, payments: received)
            }
            return
        }
        let entries = try savedLots()
        for (index, lot) in entries.enumerated() {
            try numbered(index, of: entries.count) {
                if let original = lot.original {
                    if let changed = try lot.changes() {
                        edits.append(LotEdit(lotId: original.id, changes: changed))
                    }
                } else {
                    added.append(try lot.asNew())
                }
            }
        }
        let kept = Set(lots.compactMap { $0.original?.id })
        let deleted = held.map(\.id).filter { !kept.contains($0) }
        // Read before anything is saved, so a slip here stops the whole save.
        let received = try recordedPayments()
        try await model.saveHolding(id: holding.id, changes: changes, lotEdits: edits, newLots: added, deleted: deleted)
        if received != holding.distributions {
            try await model.saveDistributions(holdingId: holding.id, payments: received)
        }
    }

    // MARK: Selling

    /// Lots whose quantity is a number of units, which can be sold in part.
    /// The presets keep shares and balances there, so they are sold whole.
    private var sellsByUnit: Bool { kind == .market && !isGold }

    private func saleSection(_ holding: HoldingView) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Eyebrow("Sold it?")
            if !selling {
                Button("Record a sale") {
                    selling = true
                    if saleDate.isEmpty { saleDate = Dates.show(Dates.iso(Date())) }
                    for lot in holding.lots where saleQuantities[lot.id] == nil {
                        saleQuantities[lot.id] = lot.quantity.map(plain) ?? ""
                    }
                }
                .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
            } else {
                HStack(spacing: 10) {
                    Field(label: "Sale date", text: $saleDate, kind: .date, prompt: Dates.show("2026-11-20")).frame(width: Device.phone ? 130 : 154)
                    if sellsByUnit {
                        Field(label: costCurrency.isEmpty ? "Price per unit" : "Price per unit, \(costCurrency)", text: $salePrice, kind: .number, prompt: "This, or the total")
                    }
                    Field(label: costCurrency.isEmpty ? "Total proceeds" : "Total proceeds, \(costCurrency)", text: $saleTotal, kind: .number,
                          prompt: sellsByUnit ? "This, or the price" : "What it fetched")
                }
                if sellsByUnit {
                    ForEach(holding.lots, id: \.id) { lot in
                        HStack(alignment: .bottom, spacing: 10) {
                            Field(label: lot.id == holding.lots.first?.id ? "Quantity sold" : "",
                                  text: Binding(get: { saleQuantities[lot.id] ?? "" }, set: { saleQuantities[lot.id] = $0 }),
                                  kind: .number, prompt: "0 to keep it")
                                .frame(width: 130)
                            Text("of \(Format.quantity(lot.quantity ?? 0))\(lot.purchaseDate.map { ", bought \(Dates.show($0))" } ?? "")\(lot.account.isEmpty ? "" : ", \(lot.account)")")
                                .font(.body13).foregroundStyle(Ink.muted).lineLimit(1).padding(.bottom, 8)
                        }
                    }
                } else {
                    hint("This records the sale of all of it.")
                }
                Field(label: "Note", text: $saleNote, prompt: "Optional: why you sold, for later")
                hint("What is sold moves to Sold with its cost, the sale and its share of every payment recorded above, and leaves your portfolio. Payments typed above are saved with it; other changes on this page are not.")
                HStack(spacing: 6) {
                    Button(saving ? "Saving" : "Record the sale") { sell(holding) }
                        .buttonStyle(PrimaryButtonStyle()).disabled(saving)
                    Button("Cancel") { selling = false }.buttonStyle(QuietButtonStyle()).disabled(saving)
                }
            }
        }
    }

    /// The lots being sold, with how much of each and what each fetched.
    private func sales(_ holding: HoldingView) throws -> [Sale] {
        var parts: [(id: String, quantity: Double)] = []
        for lot in holding.lots {
            let whole = lot.quantity ?? 0
            guard sellsByUnit else {
                parts.append((lot.id, whole))
                continue
            }
            let typed = (saleQuantities[lot.id] ?? "").trimmingCharacters(in: .whitespaces)
            if typed.isEmpty { continue }
            guard let quantity = parseNumber(typed), quantity >= 0 else { throw FormError("“\(typed)” is not a number for the quantity sold.") }
            if quantity > whole * 1.000000001 { throw FormError("A lot holds \(Format.quantity(whole)); \(Format.quantity(quantity)) is more than that.") }
            if quantity > 0 { parts.append((lot.id, quantity)) }
        }
        let sold = parts.reduce(0) { $0 + $1.quantity }
        guard sold > 0 else { throw FormError("Enter how much was sold.") }
        // The total wins when both are typed.
        let total: Double
        if let typed = parseNumber(saleTotal) {
            total = typed
        } else if sellsByUnit, let price = parseNumber(salePrice) {
            total = price * sold
        } else {
            throw FormError(sellsByUnit ? "Enter the price per unit or the total proceeds." : "Enter what the sale fetched in total.")
        }
        guard total >= 0 else { throw FormError("The proceeds cannot be below zero.") }
        return parts.map { Sale(lotId: $0.id, quantity: $0.quantity, proceeds: total * $0.quantity / sold) }
    }

    private func sell(_ holding: HoldingView) {
        problem = nil
        do {
            guard let date = Dates.normal(saleDate) else { throw FormError("Write the sale date as \(Dates.hint("2026-11-20")).") }
            let parts = try sales(holding)
            // Payments typed on this page and not yet saved go in first: the sale takes its share of them with it
            // (Isaac, 2026-12-07: he typed them, recorded the sale, and the sold lot had no income).
            let received = try recordedPayments()
            saving = true
            Task {
                do {
                    if received != holding.distributions {
                        try await model.saveDistributions(holdingId: holding.id, payments: received)
                    }
                    try await model.closeLots(holdingId: holding.id, date: date, sales: parts, note: saleNote)
                    dismiss()
                } catch CoffeeCanError.InvalidInput(let message) {
                    problem = message.prefix(1).uppercased() + message.dropFirst() + "."
                } catch {
                    problem = plainWords(error)
                }
                saving = false
            }
        } catch let error as FormError {
            problem = error.message
        } catch {
            problem = plainWords(error)
        }
    }

    // MARK: Payments received

    /// What a payment from this holding is called when the user has not said.
    /// A private fund's commitment as typed.
    private func committed() throws -> Double {
        guard let amount = parseNumber(commitment), amount > 0 else {
            throw FormError("Enter what you committed to the fund in all, as a number.")
        }
        return amount
    }

    private var paymentKind: String {
        if isPrivate { return "distribution" }
        if isBond || isDeposit || isBank || isFund { return "interest" }
        if isProperty { return "rent" }
        return "dividend"
    }

    private var paymentsSection: some View {
        VStack(alignment: .leading, spacing: 14) {
            Eyebrow(isPrivate ? "Distributions received" : "Payments received")
            ForEach($payments) { $payment in
                HStack(alignment: .bottom, spacing: 8) {
                    Field(label: payment.id == payments.first?.id ? "Date" : "", text: $payment.date, kind: .date, prompt: Dates.show("2026-09-15"))
                        .frame(width: 120)
                    Field(label: payment.id == payments.first?.id ? (costCurrency.isEmpty ? "Amount" : "Amount, \(costCurrency)") : "",
                          text: $payment.amount, kind: .number, prompt: "In total")
                        .frame(width: 110)
                    Field(label: payment.id == payments.first?.id ? "Note" : "", text: $payment.note, prompt: "Optional")
                    Button {
                        payments.removeAll { $0.id == payment.id }
                    } label: {
                        Image(systemName: "minus").font(.ui(size: 11, weight: .semibold)).foregroundStyle(Ink.muted)
                            .frame(width: 26, height: 30).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help("Remove this payment")
                }
            }
            Button("Add a payment") { payments.append(PaymentDraft()) }
                .buttonStyle(QuietButtonStyle()).padding(.leading, -10)
            hint("What it actually paid you: dividends, interest, rent, distributions. Enter the whole amount received on each date. Once a holding has payments here, its return uses them and no longer estimates its income from the yield.")
        }
    }

    /// The payments as typed, oldest first. A row left wholly empty is dropped.
    private func recordedPayments() throws -> [Distribution] {
        var result: [Distribution] = []
        let filled = payments.filter { !($0.date + $0.amount + $0.note).trimmingCharacters(in: .whitespaces).isEmpty }
        for (index, payment) in filled.enumerated() {
            let label = filled.count > 1 ? "Payment \(index + 1): " : ""
            guard let date = Dates.normal(payment.date) else {
                throw FormError("\(label)write the date it was paid as \(Dates.hint("2026-09-15")).")
            }
            guard let amount = parseNumber(payment.amount), amount != 0 else {
                throw FormError("\(label)enter the amount received as a number.")
            }
            result.append(Distribution(date: date, amount: amount,
                                       kind: payment.kind.isEmpty ? paymentKind : payment.kind,
                                       note: payment.note.trimmingCharacters(in: .whitespaces)))
        }
        return result.sorted { $0.date < $1.date }
    }

    private func delete() {
        guard let holding = existing, !deleting else { return }
        saving = true
        deleting = true
        Task {
            do {
                try await model.deleteHolding(id: holding.id, withHistory: deleteHistory)
                dismiss()
            } catch {
                // Already gone: an earlier press deleted it and its answer was lost on the way (Isaac was shown
                // "no holding with id" for pressing again). That is what was asked for: read again and close.
                if plainWords(error).contains("no holding with id") {
                    model.refresh()
                    dismiss()
                } else {
                    problem = plainWords(error)
                }
            }
            saving = false
            deleting = false
        }
    }
}

/// One lot in the holding editor: its figures, and where it is held.
struct LotEditor: View {
    @EnvironmentObject private var model: AppModel
    @Binding var lot: LotDraft
    var style = LotStyle.units
    /// The currency the cost is entered in; empty when not known yet.
    var currency = ""
    /// Whether the entry can be taken away (the last owner of a property cannot).
    var removable = true
    let remove: () -> Void
    @State private var choosing = false
    @State private var creating = false

    private var accounts: [AccountView] { model.view?.accounts ?? [] }
    private var owners: [String] { model.view?.owners ?? [] }

    private var held: String {
        if let account = accounts.first(where: { $0.name == lot.account }) {
            return account.owner.isEmpty ? account.name : "\(account.name)  ·  \(account.owner)"
        }
        if !lot.account.isEmpty { return lot.account }
        if style == .bank { return lot.owner.isEmpty ? "Owner not set" : lot.owner }
        return lot.owner.isEmpty ? "Not in an account" : "Not in an account  ·  \(lot.owner)"
    }

    /// A gold lot is folded to one line until it is clicked. A new one starts open.
    @State private var folded: Bool?

    private var weighed: Bool { style == .gold && (lot.original == nil || lot.original?.pieces != nil) }
    private var isFolded: Bool { folded ?? (lot.original != nil) }

    @ViewBuilder
    private var goldFields: some View {
        HStack(alignment: .bottom, spacing: 8) {
            Field(label: "Description", text: $lot.note, prompt: "Wedding bangles, Krugerrands, 100 g bar")
            Button(action: remove) {
                Image(systemName: "minus").font(.ui(size: 11, weight: .bold)).frame(width: 8, height: 14)
            }
            .buttonStyle(QuietButtonStyle())
            .padding(.bottom, 3)
            .help("Remove this item")
        }
        if weighed {
            HStack(alignment: .bottom, spacing: 8) {
                Field(label: "Count", text: $lot.count, kind: .number, prompt: "1").frame(width: 70)
                Field(label: "Weight each, \(lot.unit)", text: $lot.weight, kind: .number, prompt: "10")
                Field(label: "Karat", text: $lot.karat, kind: .karat, prompt: "22").frame(width: 80)
            }
            Flow(spacing: 5) {
                ForEach(goldUnits, id: \.name) { unit in
                    Chip(title: unit.name, selected: lot.unit == unit.name) { lot.unit = unit.name }
                }
                Color.clear.frame(width: 8, height: 1)
                ForEach(["24", "22", "21", "18", "14"], id: \.self) { karat in
                    Chip(title: "\(karat)k", selected: lot.karat == karat) { lot.karat = karat }
                }
            }
        } else {
            // Entered in the spreadsheet as a plain quantity: keep it that way.
            Field(label: "Troy ounces of pure gold", text: $lot.quantity, kind: .number, prompt: "1")
        }
        HStack(alignment: .bottom, spacing: 8) {
            Field(label: "Bought", text: $lot.date, kind: .date, prompt: Dates.show("2024-03-15")).frame(width: Device.phone ? 120 : 144)
            Field(label: currency.isEmpty ? "Total cost" : "Total cost, \(currency)", text: $lot.cost, kind: .number, prompt: "Optional")
        }
        if weighed, let ounces = goldDraft.fineOunces {
            let grams = ounces * 31.1034768
            Text("\(grams.formatted(.number.precision(.fractionLength(0...2)))) g of pure gold, \(ounces.formatted(.number.precision(.fractionLength(0...4)))) troy oz")
                .font(.body13).foregroundStyle(Ink.muted)
        }
    }

    /// The lot as it will be saved, to work its gold out.
    private var goldDraft: LotDraft {
        var draft = lot
        draft.gold = true
        return draft
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if style == .gold {
                Button {
                    folded = !isFolded
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "chevron.right")
                            .font(.ui(size: 9, weight: .bold))
                            .foregroundStyle(Ink.faint)
                            .rotationEffect(.degrees(isFolded ? 0 : 90))
                        Text(goldDraft.goldSummary).font(.ui(size: 13, weight: .medium)).foregroundStyle(Ink.text).lineLimit(1)
                        Spacer(minLength: 0)
                        if isFolded, let ounces = goldDraft.fineOunces {
                            Text("\((ounces * 31.1034768).formatted(.number.precision(.fractionLength(0...1)))) g pure")
                                .font(.ui(size: 12)).monospacedDigit().foregroundStyle(Ink.muted)
                        }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                if !isFolded { goldFields }
            }
            if style != .gold || !isFolded {
            HStack(alignment: .bottom, spacing: 8) {
                if style == .bank || style == .gold {
                    EmptyView()
                } else if style == .debt {
                    Field(label: "Started", text: $lot.date, kind: .date, prompt: Dates.show("2021-06-01")).frame(width: Device.phone ? 130 : 154)
                    Field(label: currency.isEmpty ? "Original amount" : "Original amount, \(currency)", text: $lot.cost, kind: .number, prompt: "Optional")
                } else if style == .property {
                    Field(label: "Share %", text: $lot.share, kind: .percent, prompt: "100").frame(width: 96)
                    Spacer()
                    if removable {
                        Button(action: remove) {
                            Image(systemName: "minus").font(.ui(size: 11, weight: .bold)).frame(width: 8, height: 14)
                        }
                        .buttonStyle(QuietButtonStyle())
                        .padding(.bottom, 3)
                        .help("Remove this owner")
                    }
                } else if style == .instalment || style == .fee {
                    Field(label: currency.isEmpty ? "Amount" : "Amount, \(currency)", text: $lot.cost, kind: .number, prompt: style == .fee ? "40,000" : "100,000")
                    Field(label: "Date", text: $lot.date, kind: .date, prompt: Dates.show("2027-06-01")).frame(width: Device.phone ? 124 : 148)
                    Field(label: "What for", text: $lot.note, prompt: style == .fee ? "Registration" : "Deposit").frame(width: Device.phone ? 84 : 110)
                    if removable {
                        Button(action: remove) {
                            Image(systemName: "minus").font(.ui(size: 11, weight: .bold)).frame(width: 8, height: 14)
                        }
                        .buttonStyle(QuietButtonStyle())
                        .padding(.bottom, 3)
                        .help(style == .fee ? "Remove this fee" : "Remove this payment")
                    }
                } else if style == .call {
                    Field(label: "Called on", text: $lot.date, kind: .date, prompt: Dates.show("2024-03-15")).frame(width: Device.phone ? 130 : 154)
                    Field(label: currency.isEmpty ? "Amount paid" : "Amount paid, \(currency)", text: $lot.cost, kind: .number, prompt: "100,000")
                    if removable {
                        Button(action: remove) {
                            Image(systemName: "minus").font(.ui(size: 11, weight: .bold)).frame(width: 8, height: 14)
                        }
                        .buttonStyle(QuietButtonStyle())
                        .padding(.bottom, 3)
                        .help("Remove this capital call")
                    }
                } else if style == .fund {
                    Field(label: "Shares", text: $lot.quantity, kind: .number, prompt: "12,000")
                    Field(label: "Held since", text: $lot.date, kind: .date, prompt: "Optional").frame(width: Device.phone ? 130 : 154)
                    if removable {
                        Button(action: remove) {
                            Image(systemName: "minus").font(.ui(size: 11, weight: .bold)).frame(width: 8, height: 14)
                        }
                        .buttonStyle(QuietButtonStyle())
                        .padding(.bottom, 3)
                        .help("Remove this entry")
                    }
                } else {
                    Field(label: style == .face ? "Face amount" : "Quantity", text: $lot.quantity, kind: .number,
                          prompt: style == .face ? "10,000" : "1").frame(width: 96)
                    Field(label: "Bought", text: $lot.date, kind: .date, prompt: Dates.show("2024-03-15")).frame(width: Device.phone ? 120 : 144)
                    Field(label: currency.isEmpty ? "Total cost" : "Total cost, \(currency)", text: $lot.cost, kind: .number, prompt: "Optional")
                    Button(action: remove) {
                        Image(systemName: "minus").font(.ui(size: 11, weight: .bold)).frame(width: 8, height: 14)
                    }
                    .buttonStyle(QuietButtonStyle())
                    .padding(.bottom, 3)
                    .help("Remove this lot")
                }
            }
            // A payment on a schedule has no place of its own: the owners are set beside it.
            if style != .instalment && style != .fee {
            Button {
                choosing.toggle()
                creating = false
            } label: {
                HStack(spacing: 6) {
                    Text(held)
                    Image(systemName: "chevron.down").font(.ui(size: 8, weight: .bold))
                        .rotationEffect(.degrees(choosing ? 180 : 0))
                }
            }
            .buttonStyle(QuietButtonStyle(tint: lot.account.isEmpty && lot.owner.isEmpty ? Ink.muted : Ink.text))
            .padding(.leading, -10)
            }

            if choosing {
                VStack(alignment: .leading, spacing: 10) {
                    Flow(spacing: 5) {
                        ForEach(accounts, id: \.id) { account in
                            Chip(title: account.name, selected: lot.account == account.name) {
                                lot.account = account.name
                                choosing = false
                            }
                        }
                        Chip(title: "Not in an account", selected: lot.account.isEmpty) { lot.account = "" }
                        Chip(title: "New account", selected: creating) { creating.toggle() }
                    }
                    if creating {
                        NewAccountForm { name in
                            lot.account = name
                            creating = false
                            choosing = false
                        }
                    } else if lot.account.isEmpty {
                        // Held directly, like a house: say whose it is.
                        Field(label: "Owner", text: $lot.owner, prompt: "Optional, for example your name or a trust")
                        let offered = owners.filter { $0 != lot.owner }
                        if !offered.isEmpty {
                            Flow(spacing: 5) {
                                ForEach(offered, id: \.self) { name in Chip(title: name) { lot.owner = name } }
                            }
                        }
                    }
                }
                .padding(.bottom, 4)
            }
            }
            Hairline()
        }
    }
}

/// How an account's contents are taxed: three suggestions that exist in most
/// countries, or anything the user types.
struct TaxTreatmentPicker: View {
    @Binding var treatment: String
    private let suggestions = CoffeeCanCore.catalog().taxTreatments

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Eyebrow("Tax treatment")
            Flow(spacing: 5) {
                ForEach(suggestions, id: \.name) { suggestion in
                    Chip(title: suggestion.name, selected: treatment.caseInsensitiveCompare(suggestion.name) == .orderedSame) {
                        treatment = suggestion.name
                    }
                }
            }
            if let known = suggestions.first(where: { $0.name.caseInsensitiveCompare(treatment) == .orderedSame }) {
                Text(known.examples).font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Field(label: "", text: $treatment, prompt: "Or type your own, for example the name your country uses")
        }
    }
}

/// Creates an account in place, from inside a lot.
struct NewAccountForm: View {
    @EnvironmentObject private var model: AppModel
    let created: (String) -> Void
    @State private var name = ""
    @State private var owner = ""
    @State private var treatment = "Taxable"
    @State private var saving = false
    @State private var problem: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Field(label: "Account name", text: $name, prompt: "Schwab brokerage ..123")
            Field(label: "Owner", text: $owner, prompt: "Who owns what is in it")
            let offered = (model.view?.owners ?? []).filter { $0 != owner }
            if !offered.isEmpty {
                Flow(spacing: 5) {
                    ForEach(offered, id: \.self) { existing in Chip(title: existing) { owner = existing } }
                }
            }
            TaxTreatmentPicker(treatment: $treatment)
            if let problem { Text(problem).font(.body13).foregroundStyle(Ink.alert) }
            Button(saving ? "Creating" : "Create account") {
                saving = true
                problem = nil
                let (name, owner, treatment) = (name, owner, treatment)
                Task {
                    do {
                        try await model.addAccount(name: name, owner: owner, taxTreatment: treatment)
                        created(name.trimmingCharacters(in: .whitespaces))
                    } catch CoffeeCanError.InvalidInput(let message) {
                        problem = message.prefix(1).uppercased() + message.dropFirst() + "."
                    } catch {
                        problem = plainWords(error)
                    }
                    saving = false
                }
            }
            .buttonStyle(PrimaryButtonStyle())
            .disabled(saving || name.trimmingCharacters(in: .whitespaces).isEmpty)
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: 10).strokeBorder(Ink.line, lineWidth: 1))
    }
}

/// The accounts panel: every account with its owner and tax treatment.
struct AccountsEditor: View {
    @EnvironmentObject private var model: AppModel
    let close: () -> Void
    @State private var adding = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text("Accounts and owners")
                    .font(.ui(size: 20, weight: .semibold)).tracking(-0.3).foregroundStyle(Ink.text)
                Spacer()
                Button(action: close) { Image(systemName: "xmark").font(.ui(size: 11, weight: .bold)) }
                    .buttonStyle(QuietButtonStyle())
                    .keyboardShortcut(.cancelAction)
            }
            .padding(.horizontal, Device.gutter)
            .padding(.top, Device.panelTop)
            .padding(.bottom, 10)

            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    Text("An account is where things are held, such as a brokerage or a pension. Everything in it belongs to its owner and is taxed the same way. Put a lot in an account from the holding it belongs to.")
                        .font(.ui(size: 12)).lineSpacing(2).foregroundStyle(Ink.muted)
                        .fixedSize(horizontal: false, vertical: true)
                    let accounts = model.view?.accounts ?? []
                    if accounts.isEmpty, !adding {
                        Text("No accounts yet.").font(.body14).foregroundStyle(Ink.muted)
                    }
                    ForEach(accounts, id: \.id) { account in
                        AccountRow(account: account, value: model.view?.byAccount.first { $0.label == account.name }?.value)
                            .id("\(account.id)|\(account.name)|\(account.owner)|\(account.taxTreatment)")
                    }
                    if adding {
                        NewAccountForm { _ in adding = false }
                    } else {
                        Button("Add an account") { adding = true }
                            .buttonStyle(QuietButtonStyle(tint: Ink.text))
                            .padding(.leading, -10)
                    }
                }
                .padding(.horizontal, Device.gutter)
                .padding(.bottom, 28)
            }
            .scrollIndicators(.never)
            .scrollDismissesKeyboard(.interactively)
        }
        .frame(width: Device.panelWidth)
        .frame(maxWidth: Device.phone ? .infinity : nil, maxHeight: .infinity)
        .background(Ink.background)
        .overlay(alignment: .leading) { Rectangle().fill(Ink.line).frame(width: 1) }
    }
}

/// One account: a summary line that opens into its fields.
struct AccountRow: View {
    @EnvironmentObject private var model: AppModel
    let account: AccountView
    let value: Double?
    @State private var open = false
    @State private var name = ""
    @State private var owner = ""
    @State private var treatment = ""
    @State private var saving = false
    @State private var problem: String?
    @State private var confirmingDelete = false

    private var changed: Bool {
        name != account.name || owner != account.owner || treatment != account.taxTreatment
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button {
                open.toggle()
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(account.name).font(.ui(size: 15, weight: .medium)).foregroundStyle(Ink.text)
                        Text([account.owner.isEmpty ? "No owner set" : account.owner, account.taxTreatment].joined(separator: "  ·  "))
                            .font(.ui(size: 12)).foregroundStyle(Ink.muted)
                    }
                    Spacer()
                    Text(Format.money(value)).font(.figure).foregroundStyle(value == nil ? Ink.faint : Ink.text)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            if open {
                Field(label: "Account name", text: $name)
                Field(label: "Owner", text: $owner, prompt: "Who owns what is in it")
                let offered = (model.view?.owners ?? []).filter { $0 != owner }
                if !offered.isEmpty {
                    Flow(spacing: 5) {
                        ForEach(offered, id: \.self) { existing in Chip(title: existing) { owner = existing } }
                    }
                }
                TaxTreatmentPicker(treatment: $treatment)
                if let problem {
                    Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
                }
                HStack(spacing: 4) {
                    if confirmingDelete {
                        Button("Delete this account") { run { try await model.deleteAccount(id: account.id) } }
                            .buttonStyle(QuietButtonStyle(tint: Ink.alert))
                        Button("Keep") { confirmingDelete = false }.buttonStyle(QuietButtonStyle())
                    } else {
                        Button("Delete") { confirmingDelete = true }.buttonStyle(QuietButtonStyle()).disabled(saving)
                    }
                    Spacer()
                    Button(saving ? "Saving" : "Save") {
                        var changes = AccountChanges()
                        if name != account.name { changes.name = name }
                        if owner != account.owner { changes.owner = owner }
                        if treatment != account.taxTreatment { changes.taxTreatment = treatment }
                        run { try await model.updateAccount(id: account.id, changes: changes) }
                    }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(saving || !changed)
                }
                .padding(.leading, -10)
            }
            Hairline()
        }
        .onAppear {
            name = account.name
            owner = account.owner
            treatment = account.taxTreatment
        }
    }

    private func run(_ work: @escaping () async throws -> Void) {
        saving = true
        problem = nil
        Task {
            do {
                try await work()
            } catch CoffeeCanError.InvalidInput(let message) {
                problem = message.prefix(1).uppercased() + message.dropFirst() + "."
            } catch {
                problem = plainWords(error)
            }
            saving = false
            confirmingDelete = false
        }
    }
}

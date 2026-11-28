import CoffeeCanCore
import SwiftUI

// MARK: Formatting

enum Format {
    static func money(_ value: Double?, currency: String? = nil) -> String {
        guard let value else { return "–" }
        let number = value.formatted(.number.precision(.fractionLength(0)))
        return currency.map { "\(number) \($0)" } ?? number
    }

    static func signedMoney(_ value: Double?) -> String {
        guard let value else { return "–" }
        return value.formatted(.number.precision(.fractionLength(0)).sign(strategy: .always(includingZero: false)))
    }

    static func percent(_ value: Double?) -> String {
        guard let value else { return "" }
        return value.formatted(.number.precision(.fractionLength(1)).sign(strategy: .always(includingZero: false))) + "%"
    }

    static func quantity(_ value: Double) -> String {
        value.formatted(.number.precision(.fractionLength(0...6)))
    }

    static func price(_ value: Double?, _ currency: String) -> String {
        guard let value else { return "–" }
        return "\(value.formatted(.number.precision(.fractionLength(2)))) \(currency)"
    }

    static func color(for change: Double?) -> Color {
        guard let change, abs(change) >= 0.5 else { return .secondary }
        return change > 0 ? .green : .red
    }
}

// MARK: Root

struct RootView: View {
    @StateObject private var model = AppModel()

    var body: some View {
        Group {
            switch model.stage {
            case .signedOut, .signingIn:
                SignInView()
            case .finding:
                ProgressView("Looking for your spreadsheet").padding(60)
            case .needsSpreadsheet:
                CreateSpreadsheetView()
            case .choosing(let sheets):
                ChooseSpreadsheetView(sheets: sheets)
            case .ready:
                PortfolioScreen()
            }
        }
        .environmentObject(model)
        .frame(minWidth: 820, minHeight: 600)
        .onAppear { model.start() }
    }
}

// MARK: Sign-in and setup

struct SignInView: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        VStack(spacing: 18) {
            Text("Coffee Can").font(.largeTitle.weight(.semibold))
            Text("A private net worth tracker. Your data lives in a spreadsheet in your own Google Drive. There is no Coffee Can server, and nobody but you can see what you own.")
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
                .frame(maxWidth: 440)
            Button(model.stage == .signingIn ? "Waiting for your browser" : "Sign in with Google") {
                model.signIn()
            }
            .controlSize(.large)
            .buttonStyle(.borderedProminent)
            .disabled(model.stage == .signingIn)
            Text("Coffee Can asks for one permission: to use the spreadsheet it creates. It cannot see anything else in your Drive.")
                .font(.callout)
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
                .frame(maxWidth: 440)
            if let problem = model.problem {
                Text(problem).font(.callout).foregroundStyle(.red).multilineTextAlignment(.center).frame(maxWidth: 440)
            }
        }
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct CreateSpreadsheetView: View {
    @EnvironmentObject private var model: AppModel
    @State private var currency = Locale.current.currency?.identifier ?? "USD"

    private static let common = ["USD", "EUR", "GBP", "CAD", "AUD", "CHF", "JPY", "AED", "SGD", "INR"]

    private var choices: [String] {
        Self.common.contains(currency) ? Self.common : [currency] + Self.common
    }

    var body: some View {
        VStack(spacing: 18) {
            Text("Create your spreadsheet").font(.title.weight(.semibold))
            Text("Coffee Can will create a spreadsheet called “Coffee Can” in your Google Drive and keep everything there. You can open and edit it in Google Sheets at any time.")
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
                .frame(maxWidth: 440)
            Picker("Show amounts in", selection: $currency) {
                ForEach(choices, id: \.self) { Text($0).tag($0) }
            }
            .frame(maxWidth: 240)
            Button("Create spreadsheet") { model.createSpreadsheet(currency: currency) }
                .controlSize(.large)
                .buttonStyle(.borderedProminent)
                .disabled(model.working)
            if model.working { ProgressView(model.status).controlSize(.small) }
            if let problem = model.problem {
                Text(problem).font(.callout).foregroundStyle(.red).frame(maxWidth: 440)
            }
            AccountLine()
        }
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct ChooseSpreadsheetView: View {
    @EnvironmentObject private var model: AppModel
    let sheets: [SpreadsheetRef]

    var body: some View {
        VStack(spacing: 14) {
            Text("Which spreadsheet?").font(.title.weight(.semibold))
            Text("Coffee Can found more than one of its spreadsheets in your Drive, most recently changed first.")
                .foregroundStyle(.secondary)
            ForEach(sheets, id: \.id) { sheet in
                Button(sheet.name.isEmpty ? sheet.id : sheet.name) { model.open(sheet) }
                    .frame(maxWidth: 320)
            }
            AccountLine()
        }
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct AccountLine: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: 6) {
            Text(model.account.map { "Signed in as \($0)" } ?? "Signed in").foregroundStyle(.secondary)
            Button("Sign out") { model.signOut() }.buttonStyle(.link)
        }
        .font(.callout)
        .padding(.top, 8)
    }
}

// MARK: Portfolio

enum Grouping: String, CaseIterable, Identifiable {
    case type = "Asset type"
    case subtype = "Subtype"
    case theme = "Theme"

    var id: String { rawValue }

    func lines(in view: PortfolioView) -> [Line] {
        switch self {
        case .type: view.byType
        case .subtype: view.bySubtype
        case .theme: view.byTheme
        }
    }

    func label(of holding: HoldingView) -> String {
        switch self {
        case .type: holding.assetType
        case .subtype: holding.subtype
        case .theme: holding.theme
        }
    }
}

/// One row of the outline: a group, a holding inside it, or a lot inside that.
struct OutlineRow: Identifiable {
    let id: String
    var name: String
    var detail = ""
    var quantity = ""
    var price = ""
    var value: Double?
    var gain: Double?
    var gainPct: Double?
    var day: Double?
    var dayPct: Double?
    var dayPartial = false
    var warning: String?
    var children: [OutlineRow]?

    static func rows(for view: PortfolioView, grouping: Grouping) -> [OutlineRow] {
        grouping.lines(in: view).map { line in
            let members = view.holdings.filter {
                $0.value != nil && grouping.label(of: $0).trimmingCharacters(in: .whitespaces) == line.label
            }
            return OutlineRow(
                id: "group:\(line.label)",
                name: line.label.isEmpty ? "Unlabelled" : line.label,
                detail: "\(line.holdings) holding\(line.holdings == 1 ? "" : "s")",
                value: line.value,
                gain: line.gain,
                gainPct: line.gainPct,
                day: line.dayChange,
                dayPct: line.dayChangePct,
                dayPartial: line.dayChangePartial,
                children: members.map { holding(row: $0, in: line.label) }
            )
        }
    }

    private static func holding(row holding: HoldingView, in group: String) -> OutlineRow {
        let warning: String? = if let date = holding.priceDate {
            "Last known price, from \(date)"
        } else {
            holding.problem
        }
        return OutlineRow(
            id: "group:\(group)/\(holding.id)",
            name: holding.name,
            detail: holding.name == holding.key ? "" : holding.key,
            quantity: Format.quantity(holding.quantity),
            price: Format.price(holding.price, holding.priceCurrency),
            value: holding.value.map { holding.debt ? -$0 : $0 },
            gain: holding.gain,
            gainPct: holding.gainPct,
            day: holding.dayChange.map { holding.debt ? -$0 : $0 },
            dayPct: holding.dayChangePct,
            warning: warning,
            children: holding.lots.count > 1 ? holding.lots.map { lot in
                OutlineRow(
                    id: "group:\(group)/\(holding.id)/\(lot.id)",
                    name: lot.purchaseDate.map { "Bought \($0)" } ?? "Lot without a date",
                    detail: lot.costBasis.map { "Cost \(Format.money($0, currency: holding.currency))" } ?? "No cost recorded",
                    quantity: lot.quantity.map(Format.quantity) ?? "–"
                )
            } : nil
        )
    }
}

struct PortfolioScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var grouping = Grouping.type
    @State private var showingNotices = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            if let view = model.view {
                Summary(view: view, recap: model.history?.recap)
                Picker("Group by", selection: $grouping) {
                    ForEach(Grouping.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(maxWidth: 320)
                Outline(rows: OutlineRow.rows(for: view, grouping: grouping))
                if view.unvalued > 0 {
                    Unvalued(holdings: view.holdings.filter { $0.value == nil })
                }
            } else {
                ProgressView("Reading your spreadsheet")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            StatusBar(showingNotices: $showingNotices)
        }
        .padding(20)
        .toolbar {
            ToolbarItem {
                Button("Refresh", systemImage: "arrow.clockwise") { model.refresh(force: true) }
                    .disabled(model.working)
                    .help("Get fresh prices")
            }
            ToolbarItem {
                Menu {
                    if let url = model.spreadsheet.flatMap({ URL(string: $0.url) }) {
                        Link("Open the spreadsheet in Google Sheets", destination: url)
                    }
                    Divider()
                    Text(model.account ?? "Signed in to Google")
                    Button("Sign out") { model.signOut() }
                } label: {
                    Label("Account", systemImage: "person.crop.circle")
                }
            }
        }
    }
}

struct Summary: View {
    let view: PortfolioView
    let recap: Recap?

    var body: some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 6) {
                Text("Net worth").font(.subheadline).foregroundStyle(.secondary)
                Text(Format.money(view.total.value, currency: view.viewCurrency))
                    .font(.system(size: 38, weight: .semibold))
                    .monospacedDigit()
                HStack(spacing: 18) {
                    figure("Assets", Format.money(view.assets))
                    figure("Debts", Format.money(view.debts))
                    figure("Gain", "\(Format.signedMoney(view.total.gain)) \(Format.percent(view.total.gainPct))",
                           color: Format.color(for: view.total.gain))
                    figure(view.total.dayChangePartial ? "Today (part)" : "Today",
                           "\(Format.signedMoney(view.total.dayChange)) \(Format.percent(view.total.dayChangePct))",
                           color: Format.color(for: view.total.dayChange))
                }
            }
            Spacer()
            if let recap {
                Grid(alignment: .trailing, horizontalSpacing: 12, verticalSpacing: 3) {
                    recapRow("1 week", recap.week)
                    recapRow("1 month", recap.month)
                    recapRow("This year", recap.yearToDate)
                    recapRow("1 year", recap.year)
                }
                .font(.callout)
                .padding(.top, 4)
            }
        }
    }

    private func figure(_ label: String, _ value: String, color: Color = .primary) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label).font(.caption).foregroundStyle(.secondary)
            Text(value).monospacedDigit().foregroundStyle(color)
        }
    }

    private func recapRow(_ label: String, _ change: Change?) -> some View {
        GridRow {
            Text(label).foregroundStyle(.secondary).gridColumnAlignment(.leading)
            Text(Format.signedMoney(change?.amount)).monospacedDigit().foregroundStyle(Format.color(for: change?.amount))
            Text(Format.percent(change?.pct)).monospacedDigit().foregroundStyle(.secondary)
        }
    }
}

struct Outline: View {
    let rows: [OutlineRow]

    var body: some View {
        Table(rows, children: \.children) {
            TableColumn("Name") { row in
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 6) {
                        Text(row.name)
                        if !row.detail.isEmpty {
                            Text(row.detail).foregroundStyle(.secondary).font(.callout)
                        }
                    }
                    if let warning = row.warning {
                        Text(warning).font(.caption).foregroundStyle(.orange).lineLimit(1)
                    }
                }
            }
            .width(min: 220)
            TableColumn("Quantity") { Text($0.quantity).monospacedDigit() }.width(70)
            TableColumn("Price") { Text($0.price).monospacedDigit() }.width(110)
            TableColumn("Value") { row in
                Text(row.value == nil && row.quantity.isEmpty == false && row.price.isEmpty ? "" : Format.money(row.value))
                    .monospacedDigit()
            }
            .width(90)
            TableColumn("Gain") { row in
                Text(row.gain == nil ? "" : "\(Format.signedMoney(row.gain))  \(Format.percent(row.gainPct))")
                    .monospacedDigit()
                    .foregroundStyle(Format.color(for: row.gain))
            }
            .width(130)
            TableColumn("Today") { row in
                Text(row.day == nil ? "" : "\(Format.signedMoney(row.day))  \(Format.percent(row.dayPct))\(row.dayPartial ? " *" : "")")
                    .monospacedDigit()
                    .foregroundStyle(Format.color(for: row.day))
                    .help(row.dayPartial ? "Only part of this group has a price change for today." : "")
            }
            .width(120)
        }
    }
}

/// Holdings the totals leave out, each with the reason.
struct Unvalued: View {
    let holdings: [HoldingView]

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text("Not included in the totals").font(.callout.weight(.medium))
            ForEach(holdings, id: \.id) { holding in
                Text("\(holding.name): \(holding.problem ?? "no price")")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        }
    }
}

struct StatusBar: View {
    @EnvironmentObject private var model: AppModel
    @Binding var showingNotices: Bool

    var body: some View {
        HStack(spacing: 8) {
            if model.working {
                ProgressView().controlSize(.small)
                Text(model.status).foregroundStyle(.secondary)
            } else if let problem = model.problem {
                Text(problem).foregroundStyle(.red).lineLimit(2)
            } else if !model.status.isEmpty {
                Text(model.status).foregroundStyle(.secondary).lineLimit(2)
            }
            Spacer()
            if !model.notices.isEmpty || !model.repairs.isEmpty {
                Button("\(model.notices.count) to check in the sheet") { showingNotices = true }
                    .buttonStyle(.link)
                    .popover(isPresented: $showingNotices) {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(model.notices, id: \.self) { Text($0) }
                            if !model.repairs.isEmpty {
                                Divider()
                                Text("Fixed automatically").font(.caption).foregroundStyle(.secondary)
                                ForEach(model.repairs, id: \.self) { Text($0).foregroundStyle(.secondary) }
                            }
                        }
                        .font(.callout)
                        .padding(14)
                        .frame(maxWidth: 460, alignment: .leading)
                    }
            }
        }
        .font(.callout)
        .frame(minHeight: 22)
    }
}

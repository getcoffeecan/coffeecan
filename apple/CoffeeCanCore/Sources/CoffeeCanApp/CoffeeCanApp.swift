// A bare window that shows a synced portfolio. It exists to prove the Swift
// to Rust boundary inside a real SwiftUI app; it is not the product's UI.

import AppKit
import CoffeeCanCore
import CoffeeCanDev
import SwiftUI

@MainActor
final class PortfolioModel: ObservableObject {
    @Published var view: PortfolioView?
    @Published var history: History?
    /// Also printed, so a run from the terminal shows what the window is doing.
    @Published var status = "Starting" {
        didSet { print("status: \(status)\(view.map { " | net worth \(money($0.total.value, $0.viewCurrency))" } ?? "")") }
    }
    @Published var notices: [String] = []
    @Published var busy = false

    private let tokens = DevTokens()
    private lazy var core = CoffeeCan(cacheDir: tokens.cacheDirectory, tokens: tokens)

    func load(forceRefresh: Bool = false) {
        guard let sheet = tokens.currentSpreadsheetID() else {
            status = "No spreadsheet yet. Run `coffeecan create` in the terminal."
            return
        }
        guard !busy else { return }
        busy = true
        let core = self.core
        if view == nil, let cached = core.cachedView(spreadsheetId: sheet) {
            view = cached
            status = "Showing the last saved view"
        }
        // The core blocks while it talks to Google, so it runs off the main actor.
        Task.detached {
            do {
                let synced = try core.sync(spreadsheetId: sheet, forceRefresh: forceRefresh)
                await MainActor.run {
                    self.view = synced.view
                    self.notices = synced.notices
                    self.status = "Up to date. Loading history"
                }
                let update = try core.updateHistory(spreadsheetId: sheet)
                await MainActor.run {
                    self.view = update.view
                    self.history = update.history
                    self.status = "Up to date"
                    self.busy = false
                }
            } catch {
                await MainActor.run {
                    self.status = error.localizedDescription
                    self.busy = false
                }
            }
        }
    }
}

enum Grouping: String, CaseIterable, Identifiable {
    case type = "Asset type", subtype = "Subtype", theme = "Theme"
    var id: String { rawValue }
}

func money(_ value: Double?, _ currency: String = "") -> String {
    guard let value else { return "–" }
    let number = value.formatted(.number.precision(.fractionLength(0)))
    return currency.isEmpty ? number : "\(number) \(currency)"
}

func percent(_ value: Double?) -> String {
    guard let value else { return "–" }
    return value.formatted(.number.precision(.fractionLength(2)).sign(strategy: .always())) + "%"
}

struct ContentView: View {
    @StateObject private var model = PortfolioModel()
    @State private var grouping = Grouping.type

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            header
            if let view = model.view {
                Picker("Group by", selection: $grouping) {
                    ForEach(Grouping.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .frame(maxWidth: 360)
                groups(view)
                holdings(view)
            } else {
                Spacer()
            }
            footer
        }
        .padding(20)
        .frame(minWidth: 760, minHeight: 560)
        .onAppear { model.load() }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 4) {
                Text("Net worth").font(.subheadline).foregroundStyle(.secondary)
                Text(money(model.view?.total.value, model.view?.viewCurrency ?? ""))
                    .font(.system(size: 34, weight: .semibold)).monospacedDigit()
                if let view = model.view {
                    Text("Assets \(money(view.assets))   Debts \(money(view.debts))   Gain \(money(view.total.gain)) (\(percent(view.total.gainPct)))")
                        .font(.callout).foregroundStyle(.secondary)
                }
            }
            Spacer()
            if let recap = model.history?.recap {
                Grid(alignment: .trailing, horizontalSpacing: 12, verticalSpacing: 2) {
                    recapRow("1 week", recap.week)
                    recapRow("1 month", recap.month)
                    recapRow("Year to date", recap.yearToDate)
                    recapRow("1 year", recap.year)
                }
                .font(.callout)
            }
        }
    }

    private func recapRow(_ label: String, _ change: Change?) -> some View {
        GridRow {
            Text(label).foregroundStyle(.secondary)
            Text(money(change?.amount)).monospacedDigit()
            Text(percent(change?.pct)).monospacedDigit().foregroundStyle(.secondary)
        }
    }

    private func groups(_ view: PortfolioView) -> some View {
        let lines: [Line] = switch grouping {
        case .type: view.byType
        case .subtype: view.bySubtype
        case .theme: view.byTheme
        }
        return Table(lines) {
            TableColumn(grouping.rawValue) { Text($0.label.isEmpty ? "Unlabelled" : $0.label) }
            TableColumn("Value") { Text(money($0.value)).monospacedDigit() }
            TableColumn("Gain") { Text("\(money($0.gain))  \(percent($0.gainPct))").monospacedDigit() }
            TableColumn("Day") { line in
                Text("\(money(line.dayChange))  \(percent(line.dayChangePct))\(line.dayChangePartial ? " *" : "")")
                    .monospacedDigit()
            }
        }
        .frame(height: 170)
    }

    private func holdings(_ view: PortfolioView) -> some View {
        Table(view.holdings) {
            TableColumn("Holding") { holding in
                VStack(alignment: .leading) {
                    Text(holding.name)
                    if let date = holding.priceDate {
                        Text("Last known price, \(date)").font(.caption).foregroundStyle(.orange)
                    } else if let problem = holding.problem {
                        Text(problem).font(.caption).foregroundStyle(.red).lineLimit(1)
                    }
                }
            }
            TableColumn("Quantity") { Text($0.quantity.formatted()).monospacedDigit() }
            TableColumn("Price") { holding in
                Text(holding.price.map { "\($0.formatted(.number.precision(.fractionLength(2)))) \(holding.priceCurrency)" } ?? "–")
                    .monospacedDigit()
            }
            TableColumn("Value") { holding in
                Text(money(holding.value.map { holding.debt ? -$0 : $0 })).monospacedDigit()
            }
            TableColumn("Gain") { Text(money($0.gain)).monospacedDigit() }
        }
    }

    private var footer: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(model.notices, id: \.self) { Text($0).font(.caption).foregroundStyle(.secondary) }
            HStack {
                if model.busy { ProgressView().controlSize(.small) }
                Text(model.status).font(.caption).foregroundStyle(.secondary)
                if let history = model.history {
                    Text("· \(history.dates.count) days of history").font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                Button("Refresh") { model.load(forceRefresh: true) }.disabled(model.busy)
            }
        }
    }
}

extension Line: Identifiable {
    public var id: String { label }
}

extension HoldingView: Identifiable {}

@main
struct CoffeeCanDemoApp: App {
    init() {
        // Launched from the command line there is no app bundle, so ask to be
        // a regular app with a Dock icon and a key window.
        setlinebuf(stdout)
        NSApplication.shared.setActivationPolicy(.regular)
        NSApplication.shared.activate(ignoringOtherApps: true)
    }

    var body: some Scene {
        WindowGroup("Coffee Can (core demo)") {
            ContentView()
        }
    }
}

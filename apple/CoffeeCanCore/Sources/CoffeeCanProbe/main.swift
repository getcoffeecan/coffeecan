// Headless check that Swift can drive the Rust core end to end: tokens from
// Swift into Rust, a sync, the history, a symbol check and the catalog.
// Uses the development spreadsheet and token of the Rust CLI.

import CoffeeCanCore
import CoffeeCanDev
import Foundation

func money(_ value: Double?) -> String {
    guard let value else { return "-" }
    let formatter = NumberFormatter()
    formatter.numberStyle = .decimal
    formatter.maximumFractionDigits = 0
    return formatter.string(from: NSNumber(value: value)) ?? "\(value)"
}

let tokens = DevTokens()
guard let sheet = tokens.currentSpreadsheetID() else {
    print("No current spreadsheet. Run `coffeecan create` first.")
    exit(1)
}

print("core \(coreVersion()); \(catalog().assetTypes.count) asset types, \(catalog().symbols.count) symbols in the catalog")
let core = CoffeeCan(cacheDir: tokens.cacheDirectory, tokens: tokens)

do {
    if let cached = core.cachedView(spreadsheetId: sheet) {
        print("cached: net worth \(money(cached.total.value)) \(cached.viewCurrency)")
    } else {
        print("cached: nothing yet")
    }

    var started = Date()
    let synced = try core.sync(spreadsheetId: sheet, forceRefresh: false)
    let view = synced.view
    print(String(format: "sync (%.1fs): net worth %@ %@, assets %@, debts %@, %d holdings, %d unvalued",
                 Date().timeIntervalSince(started), money(view.total.value), view.viewCurrency,
                 money(view.assets), money(view.debts), view.holdings.count, view.unvalued))
    for line in view.byType {
        print("  \(line.label.isEmpty ? "(none)" : line.label): \(money(line.value))")
    }
    synced.notices.forEach { print("  notice: \($0)") }
    synced.repairs.forEach { print("  repair: \($0)") }

    started = Date()
    let update = try core.updateHistory(spreadsheetId: sheet)
    let history = update.history
    print(String(format: "history (%.1fs): %d dates from %@ to %@",
                 Date().timeIntervalSince(started), history.dates.count,
                 history.dates.first ?? "-", history.dates.last ?? "-"))
    if let year = history.recap.year {
        print("  1 year: \(money(year.amount)) since \(year.since)")
    }

    let check = try core.checkSymbol(spreadsheetId: sheet, symbol: "vod:lon")
    print("check vod:lon -> \(check.symbol) \(check.status) \(check.name ?? "-") \(check.price.map { String($0) } ?? "-") \(check.currency ?? "")")

    // With --edits: add a holding, change it and its lots in one save, delete it.
    if CommandLine.arguments.contains("--edits") {
        let holding = NewHolding(key: "Probe test", name: nil, assetType: "Other", subtype: "", theme: "", debt: false,
                                 currency: "USD", price: .manual(100), yieldPct: nil, incomeMonthly: nil, dividend: nil, payMonths: [], taxKind: nil, notInvestable: false, commitment: nil, contractPrice: nil, countsAs: [], bond: nil, securedBy: nil)
        let lots = [NewLot(quantity: 1, purchaseDate: "2025-01-15", costBasis: 80, account: nil, owner: "Probe owner", pieces: nil, note: nil),
                    NewLot(quantity: 2, purchaseDate: nil, costBasis: 150, account: nil, owner: nil, pieces: nil, note: nil)]
        let added = try core.addHolding(spreadsheetId: sheet, holding: holding, lots: lots)
        let made = added.result.view.holdings.first { $0.id == added.id }!
        print("added \(made.key): quantity \(made.quantity), value \(money(made.value)), \(made.lots.count) lots")

        let saved = try core.saveHolding(
            spreadsheetId: sheet, holdingId: added.id,
            changes: HoldingChanges(key: "Probe renamed", theme: "Testing", price: .manual(110)),
            lotEdits: [LotEdit(lotId: made.lots[0].id, changes: LotChanges(quantity: 4, clearPurchaseDate: true))],
            newLots: [NewLot(quantity: 5, purchaseDate: "2026-02-01", costBasis: 500, account: nil, owner: nil, pieces: nil, note: nil)],
            deletedLots: [made.lots[1].id])
        let after = saved.view.holdings.first { $0.id == added.id }!
        print("saved \(after.key) [\(after.theme)]: quantity \(after.quantity), value \(money(after.value)), lots: " +
              after.lots.map { "\($0.quantity ?? 0) @ \($0.purchaseDate ?? "no date")" }.joined(separator: ", "))

        let removed = try core.deleteHolding(spreadsheetId: sheet, holdingId: added.id, withHistory: false)
        print("deleted: \(removed.view.holdings.contains { $0.id == added.id } ? "STILL THERE" : "gone"), \(removed.view.holdings.count) holdings left")
    }

    // An error from the core arrives as a Swift error the UI can switch on.
    do {
        _ = try core.deleteHolding(spreadsheetId: sheet, holdingId: "h_nope1", withHistory: false)
        print("expected an error")
    } catch CoffeeCanError.InvalidInput(let message) {
        print("rejected as expected: \(message)")
    }
} catch {
    print("failed: \(error)")
    exit(1)
}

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

    // An error from the core arrives as a Swift error the UI can switch on.
    do {
        _ = try core.deleteHolding(spreadsheetId: sheet, holdingId: "h_nope1")
        print("expected an error")
    } catch CoffeeCanError.InvalidInput(let message) {
        print("rejected as expected: \(message)")
    }
} catch {
    print("failed: \(error)")
    exit(1)
}

// The free trial and the one purchase that unlocks the app.
//
// The App Store builds are free to download and work in full for the trial.
// After it the app still opens and shows everything, and changing anything
// needs the one-time purchase. There is no server: Apple's signed record says
// when the app was first downloaded and whether it has been bought.
//
// A build from source is not limited: the checks are compiled in only where
// the build defines STORE: the publisher's own builds do (apple/Build.xcconfig); a build from source does not.

import StoreKit
import SwiftUI

enum LicenseState: Equatable {
    /// Not yet known: nothing is held back while Apple is being asked.
    case loading
    case unlocked
    case trial(daysLeft: Int)
    /// The trial is over and the app has not been bought: read-only.
    case expired
}

struct LicenseError: LocalizedError {
    var errorDescription: String? { "Your free trial has ended. Unlock Coffee Can to make changes." }
}

@MainActor
final class License: ObservableObject {
    static let shared = License()
    static let productID = "app.coffeecan.unlock"
    static let trialDays = 14

    @Published private(set) var state: LicenseState = .unlocked
    @Published private(set) var product: Product?
    /// A purchase or a restore is under way.
    @Published private(set) var busy = false
    @Published var problem: String?
    /// Whether the purchase screen is up.
    @Published var offering = false

    /// Whether changes are held back.
    var readOnly: Bool { state == .expired }

    /// Called before anything is written. Past the trial it puts up the
    /// purchase screen and refuses.
    func requireUnlocked() throws {
        guard readOnly else { return }
        offering = true
        throw LicenseError()
    }

    private var updates: Task<Void, Never>?

    private init() {
        // Development only: COFFEECAN_LICENSE=trial|expired|unlocked shows a state.
        switch ProcessInfo.processInfo.environment["COFFEECAN_LICENSE"] {
        case "trial": state = .trial(daysLeft: 9)
        case "expired": state = .expired
        case "unlocked": state = .unlocked
        default:
            #if STORE
            // A development run on the dev sheet is not a customer.
            guard ProcessInfo.processInfo.environment["COFFEECAN_DEV"] == nil else { return }
            state = .loading
            updates = Task.detached { [weak self] in
                for await result in StoreKit.Transaction.updates {
                    if case .verified(let transaction) = result {
                        await transaction.finish()
                        await self?.refresh()
                    }
                }
            }
            Task {
                await loadProduct()
                await refresh()
            }
            #endif
            return
        }
        if ProcessInfo.processInfo.environment["COFFEECAN_SHOW"] == "purchase" { offering = true }
        Task { await loadProduct() }
    }

    // MARK: Buying

    func loadProduct() async {
        do {
            product = try await Product.products(for: [Self.productID]).first
        } catch {
            product = nil
        }
    }

    func purchase() async {
        if product == nil { await loadProduct() }
        guard let product else {
            problem = "The App Store could not be reached. Try again in a moment."
            return
        }
        busy = true
        problem = nil
        defer { busy = false }
        do {
            switch try await product.purchase() {
            case .success(let verification):
                if case .verified(let transaction) = verification { await transaction.finish() }
                await refresh()
            case .pending:
                problem = "The purchase is waiting for approval. The app unlocks by itself when it goes through."
            case .userCancelled:
                break
            @unknown default:
                break
            }
        } catch {
            problem = error.localizedDescription
        }
    }

    /// Asks the App Store again what this account has bought.
    func restore() async {
        busy = true
        problem = nil
        defer { busy = false }
        do {
            try await AppStore.sync()
        } catch {
            problem = error.localizedDescription
        }
        await refresh()
        if state != .unlocked, problem == nil {
            problem = "No purchase of Coffee Can was found for this Apple Account."
        }
    }

    /// The app's number in the App Store, for the redeem page.
    static let storeID = "6841485268"

    /// Opens the App Store's own page for redeeming an offer code. There is no
    /// call that takes a code typed here: Apple does the redeeming, and what
    /// it grants arrives as a purchase and unlocks the app like any other.
    func redeemCode() {
        if let url = URL(string: "https://apps.apple.com/redeem?ctx=offercodes&id=\(Self.storeID)") { openInBrowser(url) }
    }

    // MARK: State

    func refresh() async {
        for await result in StoreKit.Transaction.currentEntitlements {
            if case .verified(let transaction) = result, transaction.productID == Self.productID,
               transaction.revocationDate == nil {
                state = .unlocked
                offering = false
                return
            }
        }
        let start = await trialStart()
        let passed = Calendar.current.dateComponents([.day], from: start, to: Date()).day ?? 0
        let left = Self.trialDays - passed
        state = left > 0 ? .trial(daysLeft: left) : .expired
    }

    /// The day the trial began: when this Apple Account first got the app, by
    /// Apple's signed record, which a delete and reinstall does not reset. It
    /// is kept in the keychain so the trial also runs offline.
    private func trialStart() async -> Date {
        if let kept = TrialStart.read() { return kept }
        var start = Date()
        if let result = try? await AppTransaction.shared, case .verified(let app) = result,
           app.environment == .production {
            // Outside production (TestFlight, review) Apple's date is a fixed
            // one long past, so there the trial runs from the first launch.
            start = app.originalPurchaseDate
        }
        // Without an answer the trial starts now: nobody is locked out by a
        // dropped connection.
        TrialStart.write(start)
        return start
    }
}

/// The trial's first day, in the keychain: it outlives the app being deleted.
private enum TrialStart {
    private static var query: [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: "app.coffeecan", kSecAttrAccount: "trial-start"]
    }

    static func read() -> Date? {
        var lookup = query
        lookup[kSecReturnData] = true
        lookup[kSecMatchLimit] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(lookup as CFDictionary, &result) == errSecSuccess, let data = result as? Data,
              let text = String(data: data, encoding: .utf8), let seconds = TimeInterval(text) else { return nil }
        return Date(timeIntervalSince1970: seconds)
    }

    static func write(_ date: Date) {
        SecItemDelete(query as CFDictionary)
        var item = query
        item[kSecValueData] = Data(String(date.timeIntervalSince1970).utf8)
        SecItemAdd(item as CFDictionary, nil)
    }
}

// MARK: Views

/// One quiet line at the top of a page while the app is on trial or past it.
struct LicenseLine: View {
    @ObservedObject private var license = License.shared

    var body: some View {
        switch license.state {
        case .trial(let days):
            line("Free trial: \(days) day\(days == 1 ? "" : "s") left.", tint: Ink.muted)
        case .expired:
            line("Your free trial has ended. Everything is still here to read; changes need the app unlocked.", tint: Ink.text)
        case .loading, .unlocked:
            EmptyView()
        }
    }

    private func line(_ text: String, tint: Color) -> some View {
        Flow(spacing: 2) {
            Text(text).font(.body13).foregroundStyle(tint).fixedSize(horizontal: false, vertical: true)
                .padding(.vertical, 5)
            Button("Unlock Coffee Can") { license.offering = true }
                .buttonStyle(QuietButtonStyle(tint: Ink.text))
        }
    }
}

/// The purchase screen: what is bought, for how much, and a way to restore.
struct PurchaseView: View {
    @ObservedObject private var license = License.shared

    private var heading: String {
        switch license.state {
        case .expired: "Your free trial has ended"
        case .trial(let days): "\(days) day\(days == 1 ? "" : "s") left in your free trial"
        case .loading, .unlocked: "Unlock Coffee Can"
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(alignment: .top) {
                BrandMark(size: 44)
                Spacer()
                Button { license.offering = false } label: {
                    Image(systemName: "xmark").font(.ui(size: 12, weight: .bold)).frame(width: 14, height: 14)
                }
                .buttonStyle(QuietButtonStyle())
                .keyboardShortcut(.cancelAction)
                .help(license.readOnly ? "Keep reading without unlocking" : "Not now")
            }
            Text(heading).font(.ui(size: 24, weight: .semibold)).tracking(-0.4).foregroundStyle(Ink.text)
                .fixedSize(horizontal: false, vertical: true)
            VStack(alignment: .leading, spacing: 8) {
                point("One purchase, yours to keep. No subscription.")
                point("It covers the iPhone, the iPad and the Mac, and Family Sharing.")
                point(license.readOnly
                      ? "Until then the app is read-only: your figures stay up to date, and adding or changing anything waits."
                      : "After the trial the app becomes read-only until it is unlocked.")
                point("Your spreadsheet is yours either way. It stays in your Google Drive.")
            }
            if let problem = license.problem {
                Text(problem).font(.body13).foregroundStyle(Ink.alert).fixedSize(horizontal: false, vertical: true)
            }
            VStack(alignment: .leading, spacing: 6) {
                Button(license.busy ? "Working" : license.product.map { "Unlock for \($0.displayPrice)" } ?? "Unlock Coffee Can") {
                    Task { await license.purchase() }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(license.busy)
                Flow(spacing: 2) {
                    Button("Restore purchase") { Task { await license.restore() } }
                        .buttonStyle(QuietButtonStyle()).disabled(license.busy)
                    Button("Redeem a code") { license.redeemCode() }
                        .buttonStyle(QuietButtonStyle())
                    Button(license.readOnly ? "Keep reading" : "Not now") { license.offering = false }
                        .buttonStyle(QuietButtonStyle())
                }
                .padding(.leading, -10)
            }
            .padding(.top, 4)
        }
        .padding(Device.phone ? 24 : 32)
        .frame(maxWidth: Device.phone ? .infinity : 460, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Device.phone ? 0 : 16).fill(Ink.background))
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Device.phone ? .clear : Ink.line, lineWidth: 1))
    }

    private func point(_ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Circle().fill(Ink.faint).frame(width: 4, height: 4).offset(y: -3)
            Text(text).font(.body14).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
        }
    }
}

import CoffeeCanCore
import CoffeeCanDev
import Foundation

/// Where the app is in getting to a portfolio on screen.
enum Stage: Equatable {
    case signedOut
    case signingIn
    /// Signed in, looking for the user's spreadsheet.
    case finding
    /// Signed in, no spreadsheet yet: offer to create one.
    case needsSpreadsheet
    /// More than one spreadsheet was found: let the user pick.
    case choosing([SpreadsheetRef])
    case ready
}

@MainActor
final class AppModel: ObservableObject {
    @Published var stage: Stage = .signedOut
    @Published var account: String?
    @Published var view: PortfolioView?
    @Published var history: History?
    @Published var notices: [String] = []
    @Published var repairs: [String] = []
    /// One line about what the app is doing or what went wrong.
    @Published var status = ""
    @Published var working = false
    @Published var problem: String?
    /// The look of the app (Theme.swift Look). Remembered between launches; a change draws everything again.
    @Published var look = Look.current {
        didSet {
            Look.current = look
            if ProcessInfo.processInfo.environment["COFFEECAN_LOOK"] == nil { UserDefaults.standard.set(look.rawValue, forKey: Look.key) }
        }
    }

    /// How dates are typed and shown. Remembered between launches; until one is chosen it follows the device's
    /// region. The spreadsheet holds year-month-day either way.
    @Published var dateStyle = AppModel.keptDateStyle() {
        didSet {
            Dates.style = dateStyle
            // A development run that forces it must not change the real setting.
            let environment = ProcessInfo.processInfo.environment
            if environment["COFFEECAN_US_DATES"] == nil, environment["COFFEECAN_DATES"] == nil {
                UserDefaults.standard.set(dateStyle.rawValue, forKey: "dateStyle")
            }
        }
    }

    /// What was chosen: by its own key, else by the older one that only knew two formats, else by the region.
    private static func keptDateStyle() -> Dates.Style {
        let defaults = UserDefaults.standard
        if let kept = defaults.string(forKey: "dateStyle").flatMap(Dates.Style.init(rawValue:)) { return kept }
        if defaults.object(forKey: "usDates") != nil { return defaults.bool(forKey: "usDates") ? .us : .iso }
        return .regional
    }
    /// Whether the Review page asks for payments to be recorded as they
    /// fall due. On unless the user turns it off. Remembered between launches.
    @Published var paymentPrompts = (UserDefaults.standard.object(forKey: "paymentPrompts") as? Bool) ?? true {
        didSet {
            if ProcessInfo.processInfo.environment["COFFEECAN_DEV"] != "1" {
                UserDefaults.standard.set(paymentPrompts, forKey: "paymentPrompts")
            }
        }
    }
    /// Payments the user said were not paid, as "holding id|YYYY-MM".
    @Published private(set) var skippedPayments = Set(UserDefaults.standard.stringArray(forKey: "skippedPayments") ?? [])

    /// The month the prompts start from, `YYYY-MM`: the month they were
    /// first shown in, so that turning the feature on does not ask about
    /// the past. A development run looks one month back and remembers nothing.
    private var promptsSince: String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        let month: (Date) -> String = { date in
            let parts = calendar.dateComponents([.year, .month], from: date)
            return String(format: "%04d-%02d", parts.year ?? 0, parts.month ?? 1)
        }
        if ProcessInfo.processInfo.environment["COFFEECAN_DEV"] == "1" {
            return month(calendar.date(byAdding: .month, value: -1, to: Date()) ?? Date())
        }
        if let saved = UserDefaults.standard.string(forKey: "paymentPromptsSince") { return saved }
        let now = month(Date())
        UserDefaults.standard.set(now, forKey: "paymentPromptsSince")
        return now
    }

    /// Payments due by now that are neither recorded nor skipped. Empty
    /// while the prompts are off.
    func duePayments(in view: PortfolioView) -> [ExpectedPayment] {
        guard paymentPrompts else { return [] }
        return expectedPayments(view: view, since: promptsSince)
            .filter { !skippedPayments.contains($0.key) && !skippedPayments.contains("\($0.holdingId)|\($0.month)") }
    }

    /// The user says this one was not paid: it is not asked about again.
    func skipPayment(_ payment: ExpectedPayment) {
        skippedPayments.insert(payment.key)
        if ProcessInfo.processInfo.environment["COFFEECAN_DEV"] != "1" {
            UserDefaults.standard.set(Array(skippedPayments), forKey: "skippedPayments")
        }
    }

    /// Amounts are written as dots while this is on. Remembered between launches.
    @Published var hideBalances = UserDefaults.standard.bool(forKey: "hideBalances") {
        didSet {
            Format.hidden = hideBalances
            // A development run that forces it must not change the real setting.
            if ProcessInfo.processInfo.environment["COFFEECAN_HIDE"] == nil {
                UserDefaults.standard.set(hideBalances, forKey: "hideBalances")
            }
        }
    }

    private var session: GoogleSession?
    private var core: CoffeeCan?
    private(set) var spreadsheet: SpreadsheetRef?

    /// Running on the CLI's token (`COFFEECAN_DEV=1`): nothing is remembered.
    private var development = false
    /// Whether this run is on the development sheet, with the CLI's sign-in.
    var isDevelopment: Bool { development }
    /// Development only: the portfolio on screen is the one read earlier, and is not read again.
    private var frozen = false

    private let defaults = UserDefaults.standard
    private let spreadsheetKey = "spreadsheet"
    private let profilesKey = "profiles"

    /// The spreadsheets this Mac has opened, to switch between: each one is
    /// a profile. Only the name, id and address are kept, nothing from
    /// inside them.
    @Published private(set) var profiles: [SpreadsheetRef] = []

    /// Ids of spreadsheets taken off the profiles on this Mac. They stay in
    /// the user's Drive; looking there again does not bring them back
    /// until they are asked for.
    @Published private(set) var removedProfiles: [String] = []
    private let removedKey = "removedProfiles"
    /// The spreadsheets opened through Google's picker: somebody else's, shared with the user. A look in the
    /// user's Drive may not list them, so they stay among the profiles whatever it finds.
    private let sharedKey = "sharedProfiles"

    /// Takes a spreadsheet off the profiles. The spreadsheet itself is not
    /// touched. The one that is open cannot be removed.
    func removeProfile(_ sheet: SpreadsheetRef) {
        guard sheet.id != spreadsheet?.id else { return }
        profiles.removeAll { $0.id == sheet.id }
        if !removedProfiles.contains(sheet.id) { removedProfiles.append(sheet.id) }
        saveProfiles()
    }

    /// Deletes the open profile: its spreadsheet goes to the trash of the user's Google Drive (Isaac, 2026-12-06:
    /// a danger zone, the name typed first). The next profile opens, or the screen that makes one.
    func deleteOpenProfile() async throws {
        guard let sheet = spreadsheet, !sample else { return }
        // A development run is on the dev sheet, which is not to be thrown away from a screen.
        if development { throw CoffeeCanError.Other(message: "A development run does not delete its spreadsheet.") }
        try await call { core, id in try core.deleteSpreadsheet(spreadsheetId: id) }
        profiles.removeAll { $0.id == sheet.id }
        removedProfiles.removeAll { $0 == sheet.id }
        defaults.set((defaults.stringArray(forKey: sharedKey) ?? []).filter { $0 != sheet.id }, forKey: sharedKey)
        saveProfiles()
        spreadsheet = nil
        view = nil
        history = nil
        if let next = profiles.first {
            open(next)
        } else {
            defaults.removeObject(forKey: spreadsheetKey)
            stage = .needsSpreadsheet
        }
    }

    /// Forgets which profiles were removed and looks in Drive again.
    func restoreRemovedProfiles() {
        removedProfiles = []
        saveProfiles()
        refreshProfiles()
    }

    private func loadProfiles() {
        removedProfiles = defaults.stringArray(forKey: removedKey) ?? []
        let saved = defaults.array(forKey: profilesKey) as? [[String: String]] ?? []
        profiles = saved.compactMap { entry in
            entry["id"].map { SpreadsheetRef(id: $0, name: entry["name"] ?? "", url: entry["url"] ?? "") }
        }
    }

    private func saveProfiles() {
        guard !development else { return }
        defaults.set(profiles.map { ["id": $0.id, "name": $0.name, "url": $0.url] }, forKey: profilesKey)
        defaults.set(removedProfiles, forKey: removedKey)
    }

    /// Adds a spreadsheet to the profiles, or brings its name up to date.
    private func rememberProfile(_ sheet: SpreadsheetRef) {
        if let index = profiles.firstIndex(where: { $0.id == sheet.id }) {
            if !sheet.name.isEmpty { profiles[index] = sheet }
        } else {
            profiles.append(sheet)
        }
        // Opening one that was removed puts it back.
        removedProfiles.removeAll { $0 == sheet.id }
        saveProfiles()
    }

    /// Asks Google for the Coffee Can spreadsheets in the user's Drive and
    /// makes them the profiles. The one that is open stays in any case.
    func refreshProfiles() {
        // A development run uses another sign-in, and has no business listing.
        guard let core, !development else { return }
        run("Looking for your spreadsheets") {
            try core.findSpreadsheets()
        } then: { found in
            var all = found.filter { !self.removedProfiles.contains($0.id) }
            if let open = self.spreadsheet, !all.contains(where: { $0.id == open.id }) { all.insert(open, at: 0) }
            let shared = self.defaults.stringArray(forKey: self.sharedKey) ?? []
            for kept in self.profiles where shared.contains(kept.id) && !self.removedProfiles.contains(kept.id) && !all.contains(where: { $0.id == kept.id }) {
                all.append(kept)
            }
            self.profiles = all
            self.saveProfiles()
        }
    }

    /// Why a shared spreadsheet could not be opened, for the Profiles part of Settings.
    @Published var sharingProblem: String?
    /// Goes up each time the app should turn to the Overview: a portfolio has just been opened from Settings,
    /// and the user wants to see it, not the list they chose it from.
    @Published private(set) var overviewAsked = 0

    /// Opens a spreadsheet that somebody else shared with the user: Google's picker hands it to the app,
    /// which could not reach it otherwise. The picker comes with a new sign-in, which must be for the
    /// account already signed in with, or the profiles on this device would be another person's.
    func openShared() {
        guard !development, session != nil else { return }
        sharingProblem = nil
        let before = account
        browserWait = Task {
            defer { browserLink = nil }
            do {
                let (fresh, picked) = try await GoogleSession.pick(account: before) { self.browserLink = $0 }
                guard let id = picked.first else {
                    sharingProblem = "No spreadsheet was chosen."
                    return
                }
                if let before, let now = await fresh.accountEmail(), now.caseInsensitiveCompare(before) != .orderedSame {
                    sharingProblem = "That was the account \(now). Choose the one this app is signed in with, \(before), or sign out and in again with the other."
                    return
                }
                fresh.keep()
                session = fresh
                let core = CoffeeCan(cacheDir: cacheDirectory, tokens: fresh)
                self.core = core
                // Not through `run`: a spreadsheet that cannot be opened here must leave the open one as it is.
                let found = await Task.detached { Result { try core.pickedSpreadsheet(spreadsheetId: id) } }.value
                switch found {
                case .success(let sheet):
                    if !development {
                        defaults.set(Array(Set((defaults.stringArray(forKey: sharedKey) ?? []) + [sheet.id])), forKey: sharedKey)
                    }
                    open(sheet)
                    overviewAsked += 1
                case .failure(CoffeeCanError.InvalidInput):
                    sharingProblem = "That is not a Coffee Can spreadsheet. Choose one that Coffee Can made."
                case .failure(let error):
                    sharingProblem = "The spreadsheet could not be opened: \(plainWords(error))"
                }
            } catch SignInError.cancelled {
                // Closed without choosing: nothing to say.
            } catch {
                sharingProblem = plainWords(error)
            }
        }
    }

    private var cacheDirectory: String {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        return base.appendingPathComponent("CoffeeCan/cache").path
    }

    /// True while the import of a file has the page (the Mac only; Import.swift). COFFEECAN_SHOW=import opens on it.
    @Published var importing = false

    /// Lot details files chosen for one holding from its editor: the import opens on them.
    struct LotsRequest {
        /// The holding's key.
        let holding: String
        /// The account the holding's lots are in, when they are all in one.
        let account: String?
        let files: [URL]
    }

    var lotsRequest: LotsRequest?

    // MARK: Launch and sign-in

    func start() {
        if ProcessInfo.processInfo.environment["COFFEECAN_HIDE"] != nil { hideBalances = true }
        Format.hidden = hideBalances
        // COFFEECAN_US_DATES=1 forces month first; COFFEECAN_DATES=iso|us|dayFirst|words any of them.
        if ProcessInfo.processInfo.environment["COFFEECAN_US_DATES"] != nil { dateStyle = .us }
        if let forced = ProcessInfo.processInfo.environment["COFFEECAN_DATES"].flatMap(Dates.Style.init(rawValue:)) { dateStyle = forced }
        Dates.style = dateStyle
        guard stage == .signedOut else { return }
        if startForDevelopment() { return }
        if let restored = GoogleSession.restore() {
            adopt(restored)
        }
    }

    /// Development only. With `COFFEECAN_DEV=1` the app skips sign-in and the
    /// keychain and uses the Rust CLI's token file and current spreadsheet,
    /// so the interface can be worked on without signing in after every
    /// rebuild. `COFFEECAN_STAGE` shows one of the setup screens instead.
    private func startForDevelopment() -> Bool {
        let environment = ProcessInfo.processInfo.environment
        switch environment["COFFEECAN_STAGE"] {
        case "signin":
            return true
        case "sample":
            // As if "Look around with sample data" had been pressed on the sign-in screen.
            openSample()
            return true
        case "setup":
            account = "you@example.com"
            stage = .needsSpreadsheet
            return true
        default:
            break
        }
        guard environment["COFFEECAN_DEV"] == "1" else { return false }
        let tokens = DevTokens()
        guard let id = tokens.currentSpreadsheetID() else { return false }
        // COFFEECAN_FROZEN=<folder> starts from the reading kept in that folder and keeps to it, so that a set of
        // screenshots, on any platform, agrees to the dollar (scripts/store-screenshots.sh).
        if let kept = environment["COFFEECAN_FROZEN"], FileManager.default.fileExists(atPath: kept) {
            let own = cacheDirectory + "-dev"
            try? FileManager.default.removeItem(atPath: own)
            try? FileManager.default.createDirectory(atPath: (own as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
            try? FileManager.default.copyItem(atPath: kept, toPath: own)
            frozen = true
        }
        core = CoffeeCan(cacheDir: cacheDirectory + "-dev", tokens: tokens)
        account = "development"
        development = true
        // COFFEECAN_PROFILE=name gives the profile another name, for a screenshot.
        open(SpreadsheetRef(id: id, name: environment["COFFEECAN_PROFILE"] ?? "Coffee Can (dev)", url: "https://docs.google.com/spreadsheets/d/\(id)/edit"), remember: false)
        return true
    }

    /// The address of Google's page while the app waits for an answer from the user's browser. The page may
    /// have opened in the wrong browser, or the wrong profile of it, or been closed: with this the user can
    /// open it where they mean to, and `stopWaitingForBrowser` gives up the wait.
    @Published var browserLink: URL?
    private var browserWait: Task<Void, Never>?

    func stopWaitingForBrowser() {
        browserWait?.cancel()
    }

    func signIn() {
        stage = .signingIn
        problem = nil
        browserWait = Task {
            defer { browserLink = nil }
            do {
                adopt(try await GoogleSession.signIn { self.browserLink = $0 })
            } catch {
                stage = .signedOut
                // Given up by the user: nothing to report.
                problem = Task.isCancelled ? nil : plainWords(error)
            }
        }
    }

    // MARK: The sample portfolio

    /// True while the sample portfolio is on screen: a made-up household carried in the app, shown before
    /// anybody signs in (Isaac, 2026-12-04, for people who want a look before they give Google's permission).
    /// Nothing is asked of Google for it, nothing is kept, and nothing in it can be changed.
    @Published private(set) var sample = false

    func openSample() {
        guard stage == .signedOut, session == nil else { return }
        problem = nil
        sample = true
        sampleShared = Self.sampleSharedAtFirst
        core = CoffeeCan(cacheDir: cacheDirectory + "-sample", tokens: NoTokens())
        // Development only: COFFEECAN_SAMPLE_NAME names it for a picture.
        let sheet = SpreadsheetRef(id: "sample", name: Device.development ? ProcessInfo.processInfo.environment["COFFEECAN_SAMPLE_NAME"] ?? "Sample portfolio" : "Sample portfolio", url: "")
        // In memory only: it is not one of the user's profiles.
        profiles = [sheet]
        open(sheet, remember: false)
    }

    /// Back to the sign-in screen, where the user's own begins.
    func leaveSample() {
        guard sample else { return }
        sample = false
        core = nil
        spreadsheet = nil
        profiles = []
        viewOnly = false
        view = nil
        history = nil
        notices = []
        problem = nil
        stage = .signedOut
    }

    func signOut() {
        if sample { return leaveSample() }
        // See `handle`: nothing of a development run's is the installed app's to lose.
        guard !development else { return }
        session?.signOut()
        session = nil
        core = nil
        // What was last read from the spreadsheets goes with the sign-in.
        try? FileManager.default.removeItem(atPath: cacheDirectory)
        spreadsheet = nil
        defaults.removeObject(forKey: spreadsheetKey)
        defaults.removeObject(forKey: profilesKey)
        defaults.removeObject(forKey: removedKey)
        defaults.removeObject(forKey: sharedKey)
        defaults.removeObject(forKey: viewOnlyKey)
        viewOnly = false
        profiles = []
        removedProfiles = []
        account = nil
        view = nil
        history = nil
        notices = []
        stage = .signedOut
    }

    private func adopt(_ session: GoogleSession) {
        self.session = session
        loadProfiles()
        core = CoffeeCan(cacheDir: cacheDirectory, tokens: session)
        Task { account = await session.accountEmail() }
        if let saved = defaults.dictionary(forKey: spreadsheetKey) as? [String: String], let id = saved["id"] {
            open(SpreadsheetRef(id: id, name: saved["name"] ?? "", url: saved["url"] ?? ""))
        } else {
            findSpreadsheet()
        }
    }

    // MARK: Finding or creating the spreadsheet

    /// Looks in the user's Drive for Coffee Can spreadsheets. At launch a
    /// single one is opened straight away; with `alwaysChoose` (the user
    /// asked to switch) the list is shown even when it has one entry.
    func findSpreadsheet(alwaysChoose: Bool = false) {
        guard let core else { return }
        stage = .finding
        run("Looking for your spreadsheet") {
            try core.findSpreadsheets()
        } then: { found in
            switch found.count {
            case 0: self.stage = .needsSpreadsheet
            case 1 where !alwaysChoose: self.open(found[0])
            default: self.stage = .choosing(found)
            }
        }
    }

    /// Shows the create screen while a spreadsheet is already open, so a
    /// second one can be started. `backToPortfolio` undoes it.
    func startNewSpreadsheet() {
        problem = nil
        stage = .needsSpreadsheet
    }

    /// True when the setup screens were opened from a portfolio that is
    /// still there to go back to.
    var canGoBack: Bool { spreadsheet != nil }

    func backToPortfolio() {
        guard spreadsheet != nil else { return }
        problem = nil
        stage = .ready
    }

    func createSpreadsheet(title: String, currency: String) {
        guard let core else { return }
        let zone = TimeZone.current.identifier
        let name = title.trimmingCharacters(in: .whitespacesAndNewlines)
        run("Creating your spreadsheet") {
            try core.createSpreadsheet(title: name.isEmpty ? "Coffee Can" : name, viewCurrency: currency, timeZone: zone)
        } then: { created in
            self.open(created)
        }
    }

    func open(_ sheet: SpreadsheetRef, remember: Bool = true) {
        if sheet.id != spreadsheet?.id {
            // From one profile to another: the new one opens on its Overview, not on the page the last was left on
            // (Isaac, 2026-12-04). Not at launch, when nothing was open before.
            if spreadsheet != nil {
                overviewAsked += 1
                importing = false
            }
            // Nothing from the previous spreadsheet may stay on screen.
            history = nil
            notices = []
            repairs = []
        }
        spreadsheet = sheet
        viewOnly = sample || pretendViewOnly || (defaults.stringArray(forKey: viewOnlyKey) ?? []).contains(sheet.id)
        if !sample { rememberProfile(sheet) }
        if remember && !development {
            defaults.set(["id": sheet.id, "name": sheet.name, "url": sheet.url], forKey: spreadsheetKey)
        }
        stage = .ready
        view = core?.cachedView(spreadsheetId: sheet.id)
        refresh()
    }

    // MARK: For an assistant (Assistant.swift)

    #if os(macOS)
    /// The profiles an assistant may read, each with what the app has of it:
    /// the open one as it is on screen, the others as they were last read.
    /// A profile with no level is left out, so the assistant cannot tell it exists.
    func assistantProfiles(levels: [String: String]) -> [McpProfile] {
        profiles.compactMap { profile in
            guard let level = levels[profile.id] else { return nil }
            let open = profile.id == spreadsheet?.id
            return McpProfile(
                id: profile.id,
                name: profile.name.isEmpty ? "Untitled" : profile.name,
                level: level == "full" ? .full : .percentages,
                view: open ? view : core?.cachedView(spreadsheetId: profile.id),
                history: open ? history : nil)
        }
    }
    #endif

    // MARK: The portfolio

    /// When what is on screen was read from the spreadsheet: "Updated 14:02", or with the day when it was not today.
    var updatedText: String? {
        guard let sheet = spreadsheet, let seconds = core?.cachedAt(spreadsheetId: sheet.id) else { return nil }
        let read = Date(timeIntervalSince1970: TimeInterval(seconds))
        let time = read.formatted(date: .omitted, time: .shortened)
        if Calendar.current.isDateInToday(read) { return "Updated \(time)" }
        return "Updated \(read.formatted(.dateTime.day().month(.abbreviated))), \(time)"
    }

    func refresh(force: Bool = false) {
        guard let core, let sheet = spreadsheet else { return }
        // Something is still being read, perhaps for the profile just left: this read waits for it.
        guard !working else { refreshWanted = true; return }
        if frozen, view != nil { return loadHistory() }
        let started = viewNumber
        run("Updating") {
            try core.sync(spreadsheetId: sheet.id, forceRefresh: force)
        } then: { synced in
            // The profile was changed while this was reading: what came back belongs to the one that was left,
            // and must not be put on screen under the new one's name.
            guard sheet.id == self.spreadsheet?.id else { self.refreshWanted = true; return }
            self.noteAccess(synced.viewOnly, of: sheet.id)
            // An edit that landed while this was reading is newer than it.
            if started == self.viewNumber {
                self.viewNumber += 1
                self.view = synced.view
                self.notices = synced.notices
                self.repairs = synced.repairs
            }
            self.loadHistory()
        }
    }

    /// Fresh prices for a page pulled down: comes back once they are read, so that the mark stays until then.
    func refreshAndWait() async {
        refresh(force: true)
        while working { try? await Task.sleep(for: .milliseconds(150)) }
    }

    /// Counts the views put on screen. A history update takes a while, and
    /// the view it brings back was read when it started: if an edit has
    /// landed since, that view is out of date and must not replace it.
    private var viewNumber = 0
    /// A read was asked for while another was under way; it is made when that one ends.
    private var refreshWanted = false
    /// The last edit sent, so that the next one waits for it.
    private var lastEdit: Task<Void, Never>?

    private func loadHistory() {
        guard let core, let sheet = spreadsheet else { return }
        let started = viewNumber
        run("Updating history") {
            try core.updateHistory(spreadsheetId: sheet.id)
        } then: { update in
            guard sheet.id == self.spreadsheet?.id else { self.refreshWanted = true; return }
            if started == self.viewNumber, !(self.frozen && self.view != nil) { self.view = update.view }
            self.history = update.history
            if let problem = update.problem {
                self.status = "History is incomplete: \(problem)"
            }
        }
    }

    // MARK: Editing

    /// Runs one blocking core call off the main actor for an editor sheet.
    /// Errors are thrown to the caller, which shows them beside the form.
    private func call<T: Sendable>(_ work: @escaping @Sendable (CoffeeCan, String) throws -> T) async throws -> T {
        guard let core, let sheet = spreadsheet else { throw CoffeeCanError.Other(message: "No spreadsheet is open.") }
        // One edit at a time, in the order they were asked for: each reads
        // the sheet after writing, so its result holds every edit before it.
        let previous = lastEdit
        let session = development ? nil : session
        let task = Task.detached { () throws -> T in
            await previous?.value
            do {
                return try work(core, sheet.id)
            } catch CoffeeCanError.Auth {
                // As in `run`: a new token, and once more.
                guard let session else { throw CoffeeCanError.Auth(message: "sign-in required") }
                session.forgetAccessToken()
                return try work(core, sheet.id)
            }
        }
        lastEdit = Task { _ = try? await task.value }
        return try await task.value
    }

    /// Takes the portfolio an edit returned and brings the history up to date.
    /// True when the open spreadsheet is shared with the user to view only: it is shown, and nothing in the
    /// app offers to change it. Known from the last reading, and kept for each profile so that the copy on
    /// the device opens the same way before Google has answered.
    @Published private(set) var viewOnly = false
    private let viewOnlyKey = "viewOnlyProfiles"

    /// Development only: COFFEECAN_VIEWONLY=1 shows the app as it is for a spreadsheet that may only be viewed.
    private var pretendViewOnly: Bool { development && ProcessInfo.processInfo.environment["COFFEECAN_VIEWONLY"] != nil }

    private func noteAccess(_ viewOnly: Bool, of id: String) {
        let viewOnly = viewOnly || pretendViewOnly
        var known = Set(defaults.stringArray(forKey: viewOnlyKey) ?? [])
        if viewOnly { known.insert(id) } else { known.remove(id) }
        if !development, !sample { defaults.set(Array(known), forKey: viewOnlyKey) }
        if id == spreadsheet?.id { self.viewOnly = viewOnly }
    }

    /// Before anything that changes the spreadsheet: not one that is only to view, and not past the free trial.
    private func requireWritable() throws {
        if sample { throw CoffeeCanError.Other(message: "This is sample data, which cannot be changed. Sign in with Google to start your own.") }
        if viewOnly { throw CoffeeCanError.ViewOnly }
        try License.shared.requireUnlocked()
    }

    /// While set, edits do not each read the history again: one reading follows the lot of them (`together`).
    private var holdingHistory = false

    /// Runs a run of edits as one: the history is read once at the end, not after each. A whole account brought
    /// in from a file would otherwise ask Google more often in a minute than it allows (Isaac met its limit).
    func together(_ work: () async throws -> Void) async rethrows {
        holdingHistory = true
        defer {
            holdingHistory = false
            loadHistory()
        }
        try await work()
    }

    /// Reads the portfolio again, for an edit whose answer never came.
    func reread() async throws {
        apply(try await call { core, sheet in try core.sync(spreadsheetId: sheet, forceRefresh: false) }, history: false)
    }

    private func apply(_ result: SyncResult, history: Bool = true) {
        viewNumber += 1
        if let id = spreadsheet?.id { noteAccess(result.viewOnly, of: id) }
        view = result.view
        notices = result.notices
        repairs = result.repairs
        // An edit that changes no value or quantity leaves the history as it is.
        if history, !holdingHistory { loadHistory() }
    }

    // What follows changes the spreadsheet. Past the free trial, until the app
    // is unlocked, each of these is refused and the purchase screen comes up.

    func checkSymbol(_ symbol: String) async throws -> SymbolCheck {
        try await call { core, sheet in try core.checkSymbol(spreadsheetId: sheet, symbol: symbol) }
    }

    func addHolding(_ holding: NewHolding, lots: [NewLot]) async throws {
        try requireWritable()
        apply(try await call { core, sheet in
            try core.addHolding(spreadsheetId: sheet, holding: holding, lots: lots).result
        })
    }

    func saveHolding(id: String, changes: HoldingChanges, lotEdits: [LotEdit], newLots: [NewLot], deleted: [String]) async throws {
        try requireWritable()
        apply(try await call { core, sheet in
            try core.saveHolding(spreadsheetId: sheet, holdingId: id, changes: changes,
                                 lotEdits: lotEdits, newLots: newLots, deletedLots: deleted)
        })
    }

    /// Marks holdings as looked at today: their values stand as they are.
    func markReviewed(_ holdingIds: [String]) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.markReviewed(spreadsheetId: sheet, holdingIds: holdingIds) }, history: false)
    }

    /// Records a sale: the lots, or parts of them, move to the Closed tab.
    func closeLots(holdingId: String, date: String, sales: [Sale], note: String) async throws {
        try requireWritable()
        apply(try await call { core, sheet in
            try core.closeLots(spreadsheetId: sheet, holdingId: holdingId, date: date, sales: sales, note: note)
        })
    }

    /// Records something bought and sold before the app knew of it: no holding, no history.
    func addClosed(_ lot: ClosedLot) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.addClosed(spreadsheetId: sheet, lot: lot) }, history: false)
    }

    /// Puts right a sold lot: `was` is the lot as it is shown.
    func updateClosed(_ was: ClosedLot, to now: ClosedEdit) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.updateClosed(spreadsheetId: sheet, was: was, now: now) }, history: false)
    }

    /// Takes the record of a sale out. What was sold is not put back.
    func deleteClosed(_ was: ClosedLot) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.deleteClosed(spreadsheetId: sheet, was: was) }, history: false)
    }

    /// Says how a sold lot's gain or loss is taxed: short, long, exempt, or empty for the app's reading.
    func setClosedTax(_ was: ClosedLot, kind: String) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.setClosedTax(spreadsheetId: sheet, was: was, kind: kind) }, history: false)
    }

    /// Replaces the payments recorded as received from one holding.
    func saveDistributions(holdingId: String, payments: [Distribution]) async throws {
        try requireWritable()
        apply(try await call { core, sheet in
            try core.saveDistributions(spreadsheetId: sheet, holdingId: holdingId, payments: payments)
        }, history: false)
    }

    // MARK: Who the spreadsheet is shared with

    /// Who the open spreadsheet is shared with. Sharing is no change to what is in it, so neither the trial nor
    /// the order of edits matters here; a viewer is told they cannot.
    func sharing() async throws -> Sharing {
        if sample { return Sharing(people: sampleShared, canShare: true) }
        return try await call { core, sheet in try core.sharing(spreadsheetId: sheet) }
    }

    /// Who the sample portfolio is "shared" with: made up, kept only while the sample is open, so that sharing
    /// can be tried and shown (Isaac, 2026-12-09). Nothing is asked of Google and nobody is emailed.
    private var sampleShared = AppModel.sampleSharedAtFirst
    private static let sampleSharedAtFirst = [
        SharedWith(id: "sample-owner", email: "sam@example.com", name: "Sam", role: .owner, me: true, person: true),
        SharedWith(id: "sample-riley", email: "riley@example.com", name: "Riley", role: .editor, me: false, person: true),
    ]

    func share(email: String, role: ShareRole, note: String) async throws -> Sharing {
        if sample {
            guard email.contains("@"), !email.contains(" ") else { throw CoffeeCanError.InvalidInput(message: "\(email) is not an email address.") }
            if let at = sampleShared.firstIndex(where: { $0.email.caseInsensitiveCompare(email) == .orderedSame }) {
                if sampleShared[at].role != .owner { sampleShared[at].role = role }
            } else {
                sampleShared.append(SharedWith(id: "sample-\(email.lowercased())", email: email, name: email, role: role, me: false, person: true))
            }
            return Sharing(people: sampleShared, canShare: true)
        }
        return try await call { core, sheet in try core.share(spreadsheetId: sheet, email: email, role: role, note: note) }
    }

    func setShareRole(entry: String, role: ShareRole) async throws -> Sharing {
        if sample {
            if let at = sampleShared.firstIndex(where: { $0.id == entry }) { sampleShared[at].role = role }
            return Sharing(people: sampleShared, canShare: true)
        }
        return try await call { core, sheet in try core.setShareRole(spreadsheetId: sheet, entryId: entry, role: role) }
    }

    func unshare(entry: String) async throws -> Sharing {
        if sample {
            sampleShared.removeAll { $0.id == entry }
            return Sharing(people: sampleShared, canShare: true)
        }
        return try await call { core, sheet in try core.unshare(spreadsheetId: sheet, entryId: entry) }
    }

    /// Replaces the target plans in the spreadsheet's Targets tab.
    func savePlans(_ plans: [TargetPlan]) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.savePlans(spreadsheetId: sheet, plans: plans) })
    }

    /// Saves what was typed for the tax estimate to the spreadsheet's settings.
    func setTaxInputs(_ inputs: TaxInputs) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.setTaxInputs(spreadsheetId: sheet, inputs: inputs) })
    }

    /// Whether the holding was entered today: the app first logged it on the latest date of the history, or has not
    /// logged it yet. Deleted the same day, it was most likely a mistake, and its past is offered for removal.
    func enteredToday(_ id: String) -> Bool {
        guard let history, let latest = history.dates.last else { return false }
        guard let first = history.firstLogged.first(where: { $0.holdingId == id }) else { return true }
        return first.date == latest
    }

    /// `withHistory` also takes the holding's rows out of the history log: for something entered by mistake.
    func deleteHolding(id: String, withHistory: Bool = false) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.deleteHolding(spreadsheetId: sheet, holdingId: id, withHistory: withHistory) })

    }

    /// Keeps how a file from a bank or broker was read, in the spreadsheet, for the next one (Import.swift).
    func saveImportSetup(_ setup: ImportSetup) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.saveImportSetup(spreadsheetId: sheet, setup: setup) }, history: false)
    }

    func addAccount(name: String, owner: String, taxTreatment: String) async throws {
        try requireWritable()
        let account = NewAccount(name: name, owner: owner, taxTreatment: taxTreatment)
        apply(try await call { core, sheet in try core.addAccount(spreadsheetId: sheet, account: account).result })
    }

    func updateAccount(id: String, changes: AccountChanges) async throws {
        try requireWritable()
        apply(try await call { core, sheet in
            try core.updateAccount(spreadsheetId: sheet, accountId: id, changes: changes)
        })
    }

    func deleteAccount(id: String) async throws {
        try requireWritable()
        apply(try await call { core, sheet in try core.deleteAccount(spreadsheetId: sheet, accountId: id) })
    }

    /// A display currency picked while the app was busy; applied when it is free.
    private var pendingCurrency: String?

    func setViewCurrency(_ code: String) {
        // The currency is kept in the spreadsheet, which a viewer cannot change.
        guard let core, let sheet = spreadsheet, !viewOnly else { return }
        if working {
            // Busy (often with history after an edit): do it next, not never.
            pendingCurrency = code
            status = "Changing currency when the update is done"
            return
        }
        pendingCurrency = nil
        run("Changing currency") {
            try core.setViewCurrency(spreadsheetId: sheet.id, currency: code)
        } then: { result in
            self.apply(result)
        }
    }

    /// Runs a blocking core call off the main actor and hands back its result.
    private func run<T: Sendable>(
        _ label: String,
        _ work: @escaping @Sendable () throws -> T,
        then finish: @escaping @MainActor (T) -> Void
    ) {
        working = true
        status = label
        problem = nil
        let session = development ? nil : session
        Task.detached {
            let first = Result { try work() }
            let result: Result<T, Error>
            // Google turned the token away: get a new one and try once more, before sending the user to sign in.
            if case .failure(CoffeeCanError.Auth) = first, let session {
                session.forgetAccessToken()
                result = Result { try work() }
            } else {
                result = first
            }
            await MainActor.run {
                self.working = false
                self.status = ""
                switch result {
                case .success(let value):
                    finish(value)
                case .failure(let error):
                    self.handle(error)
                }
                // `finish` may have started the next piece of work.
                if !self.working, let code = self.pendingCurrency {
                    self.setViewCurrency(code)
                }
                if !self.working, self.refreshWanted {
                    self.refreshWanted = false
                    self.refresh()
                }
            }
        }
    }

    private func handle(_ error: Error) {
        switch error {
        case CoffeeCanError.Auth where development:
            // A development run borrows the command-line tool's sign-in and owns nothing: signing out here
            // would clear the folder and the settings the installed app keeps.
            problem = "The development sign-in has expired. Run `coffeecan auth`."
        case CoffeeCanError.Auth:
            // The grant is gone: back to the sign-in screen, keeping nothing.
            signOut()
            problem = "Your Google sign-in has expired. Sign in again."
        case CoffeeCanError.SheetGone, CoffeeCanError.AccessLost:
            spreadsheet = nil
            defaults.removeObject(forKey: spreadsheetKey)
            view = nil
            history = nil
            problem = "The spreadsheet can no longer be opened. It may have been deleted."
            findSpreadsheet()
        case CoffeeCanError.Network(let message):
            problem = "\(message) Showing what was last read."
        default:
            problem = plainWords(error)
        }
        if stage == .finding {
            stage = spreadsheet == nil ? .needsSpreadsheet : .ready
        }
    }
}

/// The sample portfolio needs no sign-in: nothing is asked of Google while it is open.
private final class NoTokens: AccessTokens, @unchecked Sendable {
    func accessToken() throws -> String {
        throw CoffeeCanError.Auth(message: "The sample portfolio is not signed in to Google.")
    }
}

/// An error in words for the user. What the core throws would otherwise read as its name in the code
/// ("CoffeeCanCore.CoffeeCanError.RateLimited", as Isaac was shown on 2026-12-04).
func plainWords(_ error: Error) -> String {
    guard let core = error as? CoffeeCanError else { return error.localizedDescription }
    switch core {
    case .Auth(let message), .Network(let message), .AccessLost(let message), .LayoutNeedsDecision(let message),
         .InvalidInput(let message), .Other(let message):
        return message
    case .SheetGone: return "The spreadsheet could not be found."
    case .RateLimited: return "Google allows only so many requests a minute, and that was reached. Wait a minute and try again."
    case .SchemaTooNew: return "This spreadsheet needs a newer version of Coffee Can."
    case .ViewOnly: return "This spreadsheet is shared with you to view. Ask its owner to make you an editor to change it."
    }
}

extension HoldingView {
    /// Followed by a symbol that is not its name: its rows are headed by the symbol, the name going in the
    /// small line under it (Isaac, 2026-12-06: fund names are long; the symbol is what is looked for).
    var symbolLeads: Bool {
        guard !key.isEmpty, !name.isEmpty, name != key, key.caseInsensitiveCompare(goldSymbol) != .orderedSame else { return false }
        if priceSource == "ticker" { return true }
        // Kept at a typed price under what reads as a symbol (a money market fund): the same.
        // Not a bond, whose key is a code nobody knows it by.
        return bond == nil && key.count <= 12 && key.contains(where: \.isLetter)
            && key.allSatisfy { ($0.isLetter && $0.isUppercase) || $0.isNumber || ".:-".contains($0) }
    }
    /// What heads its row.
    var rowTitle: String { symbolLeads ? key : (name.isEmpty ? key : name) }
    /// Its name, where the symbol heads the row.
    /// Shortened and put in ordinary case for the row only: the name kept in the spreadsheet is what a later
    /// import finds the holding by, and is never changed.
    var rowUnder: String? { symbolLeads ? shortName(name: name) : nil }
}

extension PortfolioView {
    /// What heads the row of a holding known by its id, and the name to put under it.
    func heading(_ id: String, _ name: String) -> (title: String, under: String?) {
        guard let holding = holdings.first(where: { $0.id == id }) else { return (name, nil) }
        return (holding.rowTitle, holding.rowUnder)
    }
}

extension HoldingView {
    /// Whether every word typed is somewhere in the holding: its name, symbol, kind, theme, accounts or owners.
    func matches(_ search: String) -> Bool {
        let words = search.lowercased().split(whereSeparator: \.isWhitespace)
        guard !words.isEmpty else { return true }
        let own = ([name, key, assetType, subtype, theme] + lots.flatMap { [$0.account, $0.owner] }).joined(separator: " ").lowercased()
        return words.allSatisfy { own.contains($0) }
    }
}

// An AI assistant on this Mac reads the portfolio through the open app
// (notes/mcp-server.md). Three pieces:
//   AssistantLink   the switch, the level for each profile, and the answers
//   Listener        waits, on this Mac only, for the relay to bring a question
//   Relay           what the assistant starts: the app's own executable with
//                   --mcp, which opens no window and passes messages along
// The questions are answered by the core (mcp.rs), which is handed views and
// can reach nothing else: nothing can be changed this way.

#if os(macOS)
import AppKit
import CoffeeCanCore
import Foundation
import SwiftUI

// MARK: The switch and the levels

@MainActor
final class AssistantLink: ObservableObject {
    static let shared = AssistantLink()

    /// Off until the user turns it on. While off every question is refused.
    @Published var enabled: Bool {
        didSet {
            UserDefaults.standard.set(enabled, forKey: "assistantEnabled")
            if enabled { listener.start() } else { listener.stop() }
        }
    }
    /// What each profile gives, by spreadsheet id: "percentages" or "full".
    /// A profile that is not here is off, which is how every one starts.
    @Published private(set) var levels: [String: String]
    /// Goes in the lines the user pastes into the assistant: without it the
    /// app answers no one.
    @Published private(set) var secret: String
    /// Relays connected just now.
    @Published fileprivate(set) var connected = 0
    /// The last thing an assistant asked for, and when.
    @Published fileprivate(set) var lastAsked: (what: String, at: Date)?

    weak var model: AppModel?
    weak var lock: AppLock?
    private let listener = Listener()

    private init() {
        let defaults = UserDefaults.standard
        // A development run must not answer for the installed app, nor leave a switch on behind it.
        enabled = !Device.development && defaults.bool(forKey: "assistantEnabled")
        levels = defaults.dictionary(forKey: "assistantLevels") as? [String: String] ?? [:]
        if let kept = defaults.string(forKey: "assistantSecret") {
            secret = kept
        } else {
            secret = Self.newSecret()
            defaults.set(secret, forKey: "assistantSecret")
        }
        // Development only: COFFEECAN_ASSISTANT=full or percentages turns it on for the sheet that is open,
        // with the key "dev", to try it without touching any setting.
        if let level = Self.trial {
            enabled = true
            secret = "dev"
            _ = level
        }
        listener.link = self
        if enabled { listener.start() }
    }

    /// Never in a build for the store, and (see `answer`) only for a run that really is on the development
    /// sheet: an environment variable must not be a way to read someone's portfolio.
    #if STORE
    private static let trial: String? = nil
    #else
    private static let trial: String? = Device.development ? ProcessInfo.processInfo.environment["COFFEECAN_ASSISTANT"] : nil
    #endif

    private static func newSecret() -> String {
        (0..<4).map { _ in String(UInt64.random(in: 0...UInt64.max), radix: 36) }.joined()
    }

    /// A new secret: every assistant set up with the old one is shut out.
    func renewSecret() {
        secret = Self.newSecret()
        UserDefaults.standard.set(secret, forKey: "assistantSecret")
        if enabled {
            listener.stop()
            listener.start()
        }
    }

    func level(of id: String) -> String { levels[id] ?? "off" }

    func setLevel(_ level: String, of id: String) {
        if level == "off" { levels[id] = nil } else { levels[id] = level }
        UserDefaults.standard.set(levels, forKey: "assistantLevels")
    }

    /// Where the listener waits. In the app's own temporary folder, which the
    /// relay, being the same app, shares; the path must be short.
    nonisolated static var socketPath: String {
        // A development run has a socket of its own, so as not to take the installed app's.
        (NSTemporaryDirectory() as NSString).appendingPathComponent(Device.development ? "coffeecan-mcp-dev.sock" : "coffeecan-mcp.sock")
    }

    /// The lines to paste into an assistant's settings.
    var setupLines: String {
        let path = Bundle.main.executablePath ?? "/Applications/Coffee Can.app/Contents/MacOS/Coffee Can"
        let lines: [String: Any] = ["mcpServers": ["coffee-can": ["command": path, "args": ["--mcp", secret]]]]
        let data = (try? JSONSerialization.data(withJSONObject: lines, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])) ?? Data()
        return String(decoding: data, as: UTF8.self)
    }

    /// The same in two parts, for an assistant whose settings ask for a command and its arguments: the app's
    /// own executable, and the flag with the key. Apart, because the path has a space in it: on one line it
    /// would have to be quoted, and a form with a box for each takes quotes as part of the name.
    var setupPath: String { Bundle.main.executablePath ?? "/Applications/Coffee Can.app/Contents/MacOS/Coffee Can" }
    var setupArguments: String { "--mcp \(secret)" }

    /// Answers one message. Everything that decides what may be said is read
    /// here, at the moment of asking: the switch, the lock, the levels.
    func answer(_ message: String) -> String? {
        let state: McpState
        if !enabled || (Self.trial != nil && model?.isDevelopment != true) {
            state = .off
        } else if lock?.locked ?? true {
            state = .locked
        } else if License.shared.readOnly {
            state = .unpaid
        } else if model?.stage != .ready {
            state = .signedOut
        } else {
            state = .ready
        }
        var allowed = levels
        if let level = Self.trial, let open = model?.spreadsheet?.id { allowed = [open: level] }
        let profiles = state == .ready ? (model?.assistantProfiles(levels: allowed) ?? []) : []
        if let data = message.data(using: .utf8), let parsed = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           parsed["method"] as? String == "tools/call", let tool = (parsed["params"] as? [String: Any])?["name"] as? String {
            lastAsked = (tool, Date())
        }
        return mcpRespond(message: message, state: state, profiles: profiles, current: model?.spreadsheet?.id)
    }
}

// MARK: The listener

/// Waits on a socket in the app's own folder. Each relay that connects gives
/// the secret first, then one message a line; each answer goes back as a line.
private final class Listener: @unchecked Sendable {
    weak var link: AssistantLink?
    private var descriptor: Int32 = -1
    private let queue = DispatchQueue(label: "app.coffeecan.assistant", attributes: .concurrent)

    func start() {
        guard descriptor < 0 else { return }
        let path = AssistantLink.socketPath
        unlink(path)
        let made = socket(AF_UNIX, SOCK_STREAM, 0)
        guard made >= 0 else { return }
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        let room = MemoryLayout.size(ofValue: address.sun_path)
        guard path.utf8.count < room else { close(made); return }
        withUnsafeMutablePointer(to: &address.sun_path) { pointer in
            pointer.withMemoryRebound(to: CChar.self, capacity: room) { strncpy($0, path, room - 1) }
        }
        let bound = withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(made, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
        }
        // Only this user may connect.
        chmod(path, 0o600)
        guard bound == 0, listen(made, 4) == 0 else { close(made); return }
        descriptor = made
        queue.async { [weak self] in
            while true {
                let client = accept(made, nil, nil)
                guard client >= 0 else { return }
                self?.queue.async { self?.serve(client) }
            }
        }
    }

    func stop() {
        guard descriptor >= 0 else { return }
        // Closing it ends the wait in `accept`.
        shutdown(descriptor, SHUT_RDWR)
        close(descriptor)
        descriptor = -1
        unlink(AssistantLink.socketPath)
    }

    private func serve(_ client: Int32) {
        defer { close(client) }
        var lines = LineReader(descriptor: client)
        // The secret comes first, and the relay is told whether it was taken: a relay without it gets nothing more.
        guard let given = lines.next() else { return }
        let known = DispatchQueue.main.sync { MainActor.assumeIsolated { self.link?.secret } }
        guard let known, given == known else {
            _ = writeLine("no", to: client)
            return
        }
        guard writeLine("yes", to: client) else { return }
        DispatchQueue.main.sync { MainActor.assumeIsolated { self.link?.connected += 1 } }
        defer { DispatchQueue.main.async { MainActor.assumeIsolated { self.link?.connected -= 1 } } }
        while let message = lines.next() {
            let answer = DispatchQueue.main.sync { MainActor.assumeIsolated { self.link?.answer(message) } }
            // A message that takes no answer still gets a line, so the relay need not guess.
            guard writeLine(answer ?? "", to: client) else { return }
        }
    }
}

/// Reads a socket a line at a time.
private struct LineReader {
    let descriptor: Int32
    private var kept = Data()

    init(descriptor: Int32) { self.descriptor = descriptor }

    mutating func next() -> String? {
        while true {
            if let end = kept.firstIndex(of: 0x0A) {
                let line = String(decoding: kept[kept.startIndex..<end], as: UTF8.self)
                kept.removeSubrange(kept.startIndex...end)
                return line
            }
            var buffer = [UInt8](repeating: 0, count: 65536)
            let count = read(descriptor, &buffer, buffer.count)
            guard count > 0 else { return nil }
            kept.append(contentsOf: buffer[0..<count])
        }
    }
}

private func writeLine(_ text: String, to descriptor: Int32) -> Bool {
    var bytes = Array((text + "\n").utf8)
    var sent = 0
    while sent < bytes.count {
        let count = bytes.withUnsafeMutableBytes { write(descriptor, $0.baseAddress! + sent, $0.count - sent) }
        guard count > 0 else { return false }
        sent += count
    }
    return true
}

// MARK: The relay

/// What an assistant starts. It does no work of its own: each message from the
/// assistant goes to the running app and the app's answer comes back. With the
/// app closed it says so, in the assistant's own terms.
enum Relay {
    static func run(secret: String) -> Never {
        // A closed pipe must end a write with an error, not end the relay.
        signal(SIGPIPE, SIG_IGN)
        var app: (descriptor: Int32, lines: LineReader)?
        // The app is there but would not take the key.
        var refused = false
        while let message = readLine(strippingNewline: true) {
            if message.trimmingCharacters(in: .whitespaces).isEmpty { continue }
            var answer: String?
            var passed = false
            // The app may have been opened, or closed, since the last message: try twice.
            for _ in 0..<2 where !passed {
                if app == nil, let descriptor = connect(secret: secret) {
                    var lines = LineReader(descriptor: descriptor)
                    // The app says whether it takes the key before anything is asked.
                    let taken = lines.next()
                    refused = taken == "no"
                    if taken == "yes" {
                        app = (descriptor, lines)
                    } else {
                        close(descriptor)
                    }
                }
                guard var open = app else { break }
                if writeLine(message, to: open.descriptor), let line = open.lines.next() {
                    app = open
                    answer = line.isEmpty ? nil : line
                    passed = true
                } else {
                    close(open.descriptor)
                    app = nil
                }
            }
            if !passed {
                answer = mcpRespond(message: message, state: refused ? .refused : .closed, profiles: [], current: nil)
            }
            if let answer {
                FileHandle.standardOutput.write(Data((answer + "\n").utf8))
            }
        }
        exit(0)
    }

    private static func connect(secret: String) -> Int32? {
        let path = AssistantLink.socketPath
        let made = socket(AF_UNIX, SOCK_STREAM, 0)
        guard made >= 0 else { return nil }
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        let room = MemoryLayout.size(ofValue: address.sun_path)
        guard path.utf8.count < room else { close(made); return nil }
        withUnsafeMutablePointer(to: &address.sun_path) { pointer in
            pointer.withMemoryRebound(to: CChar.self, capacity: room) { strncpy($0, path, room - 1) }
        }
        let joined = withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.connect(made, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
        }
        guard joined == 0, writeLine(secret, to: made) else { close(made); return nil }
        return made
    }
}

// MARK: In Settings

struct AssistantSettings: View {
    @ObservedObject private var link = AssistantLink.shared
    @EnvironmentObject private var model: AppModel
    /// What was copied a moment ago.
    @State private var copied: String?
    /// Whether the steps are shown, and for which assistant. COFFEECAN_VENDOR=Claude opens them on one, in development.
    @State private var open = true
    @State private var vendor: Vendor = (Device.development ? ProcessInfo.processInfo.environment["COFFEECAN_VENDOR"].flatMap(Vendor.init) : nil) ?? .lmStudio

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 5) {
                Text("An assistant on this Mac, such as LM Studio or Claude, can read your portfolio to answer questions about it. It can read only what you allow below, and it can change nothing.")
                Text("Unless the assistant runs its model on this Mac, what it reads is sent to the company that runs it, under their terms. That is between you and them. Coffee Can still sends nothing to us.")
            }
            .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)

            HStack(spacing: 5) {
                Chip(title: "Off", selected: !link.enabled) { link.enabled = false }
                Chip(title: "On", selected: link.enabled) { link.enabled = true }
                if link.enabled {
                    Text(status).font(.ui(size: 12)).foregroundStyle(Ink.muted).padding(.leading, 8)
                }
            }

            if link.enabled {
                VStack(alignment: .leading, spacing: 8) {
                    Text("What each profile gives").font(.body13).foregroundStyle(Ink.text)
                    ForEach(model.profiles, id: \.id) { profile in
                        HStack(spacing: 5) {
                            Text(profile.name.isEmpty ? "Untitled" : profile.name)
                                .font(.ui(size: 13)).foregroundStyle(Ink.text).lineLimit(1)
                                .frame(width: 170, alignment: .leading)
                            Chip(title: "Nothing", selected: link.level(of: profile.id) == "off") { link.setLevel("off", of: profile.id) }
                            Chip(title: "Percentages only", selected: link.level(of: profile.id) == "percentages") { link.setLevel("percentages", of: profile.id) }
                            Chip(title: "Everything", selected: link.level(of: profile.id) == "full") { link.setLevel("full", of: profile.id) }
                        }
                    }
                    Text("Percentages only gives shares, returns and yields, with no amounts and no quantities. If you tell the assistant one real figure, it can work out the rest. Names and notes are given at both levels.")
                        .font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                }

                VStack(alignment: .leading, spacing: 10) {
                    // Closed once an assistant is connected: the steps are for the first time.
                    Button { open.toggle() } label: {
                        HStack(spacing: 8) {
                            Text("Set it up in your assistant").font(.body13).foregroundStyle(Ink.text)
                            Image(systemName: "chevron.right")
                                .font(.ui(size: 9, weight: .bold)).foregroundStyle(Ink.faint)
                                .rotationEffect(.degrees(open ? 90 : 0))
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    if open {
                        Tabs(options: Vendor.allCases.map { ($0, $0.rawValue) }, selection: $vendor).padding(.leading, -11)
                        VStack(alignment: .leading, spacing: 5) {
                            ForEach(Array(vendor.steps.enumerated()), id: \.offset) { index, text in step(index + 1, text) }
                        }
                        if vendor != .claude {
                            copyable("Command", link.setupPath)
                            copyable("Arguments", link.setupArguments)
                        } else {
                            copyable("", link.setupLines)
                        }
                    }
                }
                .animation(.snappy(duration: 0.18), value: open)

                Button("Make a new key") { link.renewSecret(); copied = nil }.buttonStyle(QuietButtonStyle())
                    .help("Shuts out every assistant already set up, until it is given the new lines")
                    .padding(.leading, -10)
            }
        }
        .onAppear { if !Device.development || ProcessInfo.processInfo.environment["COFFEECAN_VENDOR"] == nil { open = link.connected == 0 } }
    }

    /// The assistants the steps are written for. Any that can start a local MCP server works: the last covers the rest.
    private enum Vendor: String, CaseIterable {
        case lmStudio = "LM Studio"
        case claude = "Claude"
        case other = "Other"

        var steps: [String] {
            let first = "Choose above what each profile gives. Every profile starts at Nothing."
            let last = "Keep Coffee Can open and unlocked. The assistant gets no answer while it is closed or locked."
            switch self {
            case .lmStudio:
                return [
                    first,
                    "In Bionic, LM Studio's assistant app, open Settings, then Integrations, MCP, Add custom MCP.",
                    "Name it Coffee Can, with a description such as Coffee Can: Net Worth Tracker, and paste the command below into Command.",
                    "Open Show Advanced options, press Add Argument and paste the arguments below.",
                    "With a model that runs on this Mac, what it reads stays on this Mac.",
                    last,
                ]
            case .claude:
                return [
                    first,
                    "Copy the lines below.",
                    "In the Claude app, open Settings, then Desktop app, Extensions, Manage, Local MCP servers, Edit config. In the file that opens, put the \"coffee-can\" entry inside \"mcpServers\", beside any that are already there.",
                    "Quit Claude and open it again. It reads these settings only when it starts, so nothing changes until you do.",
                    last,
                ]
            case .other:
                return [
                    first,
                    "Any assistant that can start a local MCP server on this Mac (stdio) works. Name the server coffee-can and give it the command and the arguments below.",
                    "Where both go on one line, as in a terminal, put the command in quotes: its path has a space in it.",
                    last,
                ]
            }
        }
    }

    /// Lines to give an assistant, with a button that copies them.
    private func copyable(_ label: String, _ lines: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            if !label.isEmpty { Text(label).font(.ui(size: 12)).foregroundStyle(Ink.muted) }
            Text(lines)
                .font(.ui(size: 11, design: .monospaced)).foregroundStyle(Ink.text).textSelection(.enabled)
                .padding(12).frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 8).fill(Ink.surface))
            Button(copied == lines ? "Copied" : "Copy") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(lines, forType: .string)
                copied = lines
                // The word is an answer to the click, not a state: it goes back after a moment.
                Task {
                    try? await Task.sleep(for: .seconds(2))
                    if copied == lines { copied = nil }
                }
            }
            .buttonStyle(QuietButtonStyle(tint: Ink.text))
            .padding(.leading, -10)
        }
    }

    private func step(_ number: Int, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text("\(number)").font(.ui(size: 12, weight: .medium)).monospacedDigit().foregroundStyle(Ink.faint).frame(width: 12, alignment: .trailing)
            Text(text).font(.ui(size: 12)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var status: String {
        guard link.connected > 0 else { return "No assistant is connected" }
        guard let last = link.lastAsked else { return "An assistant is connected" }
        return "An assistant is connected. It last asked for \(last.what), \(last.at.formatted(date: .omitted, time: .shortened))"
    }
}
#endif

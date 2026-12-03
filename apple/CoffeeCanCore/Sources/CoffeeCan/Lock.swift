// An optional lock on the app: Touch ID, an Apple Watch or the Mac's
// password, asked for when the app opens and when it has been left alone.
//
// It keeps the screen private. It does not encrypt anything: the
// spreadsheet is still in the user's Google account, and the app's cache is
// still a file on the Mac.

#if os(macOS)
import AppKit
#else
import UIKit
#endif
import LocalAuthentication
import SwiftUI

@MainActor
final class AppLock: ObservableObject {
    /// Whether the app asks before showing anything. Remembered between launches.
    @Published private(set) var enabled: Bool
    @Published private(set) var locked: Bool
    /// Why the last attempt did not go through, when it is worth saying.
    @Published var problem: String?
    @Published private(set) var asking = false

    /// How long the app may sit in the background before it locks again.
    private let grace: TimeInterval = 5 * 60
    private var leftAt: Date?
    private var observers: [NSObjectProtocol] = []

    init() {
        // A development run is for screenshots and must never stop to ask.
        let development = ProcessInfo.processInfo.environment["COFFEECAN_DEV"] == "1"
        let on = !development && UserDefaults.standard.bool(forKey: "appLock")
        enabled = on
        locked = on
        let app = NotificationCenter.default
        #if os(iOS)
        observers = [
            app.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.leftAt = Date() }
            },
            app.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.returned() }
            },
        ]
        #else
        let workspace = NSWorkspace.shared.notificationCenter
        observers = [
            app.addObserver(forName: NSApplication.didResignActiveNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.leftAt = Date() }
            },
            app.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.returned() }
            },
            // The Mac went to sleep, or another user took over the screen.
            workspace.addObserver(forName: NSWorkspace.screensDidSleepNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.lock() }
            },
            workspace.addObserver(forName: NSWorkspace.sessionDidResignActiveNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor in self?.lock() }
            },
        ]
        #endif
    }

    private func returned() {
        if enabled, let leftAt, Date().timeIntervalSince(leftAt) > grace { lock() }
        leftAt = nil
    }

    func lock() {
        if enabled { locked = true }
    }

    /// Asks for Touch ID or the password, and unlocks when it is given.
    func unlock() {
        guard locked else { return }
        ask("unlock Coffee Can") { [weak self] in self?.locked = false }
    }

    /// Turns the lock on or off. Either way the user proves who they are
    /// first: turning it on checks that it works, and turning it off should
    /// not be open to whoever happens to be at the keyboard.
    func setEnabled(_ on: Bool) {
        guard on != enabled else { return }
        ask(on ? "turn on the lock for Coffee Can" : "turn off the lock for Coffee Can") { [weak self] in
            self?.enabled = on
            UserDefaults.standard.set(on, forKey: "appLock")
        }
    }

    private func ask(_ reason: String, then done: @escaping () -> Void) {
        guard !asking else { return }
        let context = LAContext()
        var failure: NSError?
        // Touch ID or a watch when there is one, the Mac's password otherwise.
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &failure) else {
            problem = "This \(Device.touch ? "\(Device.name) cannot ask for Face ID or a passcode" : "Mac cannot ask for Touch ID or a password"): \(failure?.localizedDescription ?? "no reason given")."
            return
        }
        asking = true
        problem = nil
        context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason) { [weak self] ok, error in
            Task { @MainActor in
                guard let self else { return }
                self.asking = false
                if ok {
                    done()
                } else if let error = error as? LAError, error.code != .userCancel, error.code != .appCancel, error.code != .systemCancel {
                    self.problem = error.localizedDescription
                }
            }
        }
    }
}

/// What is shown in place of everything while the app is locked.
struct LockView: View {
    @EnvironmentObject private var lock: AppLock

    var body: some View {
        VStack(spacing: 18) {
            // The mark, as on the sign-in screen and on Android's locked screen.
            BrandMark(size: 96)
            Text("Coffee Can is locked").font(.ui(size: 20, weight: .semibold)).foregroundStyle(Ink.text)
            Button(lock.asking ? "Waiting" : "Unlock") { lock.unlock() }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(lock.asking)
                .keyboardShortcut(.defaultAction)
            if let problem = lock.problem {
                Text(problem).font(.body13).foregroundStyle(Ink.alert)
                    .multilineTextAlignment(.center).frame(maxWidth: 360)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Ink.background)
        .onAppear { lock.unlock() }
    }
}

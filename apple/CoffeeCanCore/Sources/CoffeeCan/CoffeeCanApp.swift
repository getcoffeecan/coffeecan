import SwiftUI

#if os(iOS)
@main
struct CoffeeCanApp: App {
    var body: some Scene {
        WindowGroup {
            // The window is there by now: light, dark or as the device is set.
            RootView().onAppear { Appearance.apply(Appearance.saved) }
        }
    }
}
#else
import AppKit

/// Started by an assistant with --mcp and its key, the executable is a relay
/// to the running app and opens no window (Assistant.swift). Otherwise it is
/// the app.
@main
enum Launch {
    static func main() {
        // Assistants' settings differ in how they pass arguments on: the flag and the key may come as two
        // arguments, or as one ("--mcp key", "--mcp=key") where both were typed into a single box. Any of them
        // is a relay: taken for the app, it would open a second copy of it beside the one that is running.
        let arguments = CommandLine.arguments.dropFirst().map { $0.trimmingCharacters(in: .whitespaces) }
        if let flag = arguments.firstIndex(where: { $0.hasPrefix("--mcp") }) {
            let joined = arguments[flag].dropFirst("--mcp".count).trimmingCharacters(in: CharacterSet(charactersIn: "= \t\"'"))
            let next = arguments.indices.contains(flag + 1) ? arguments[flag + 1] : ""
            Relay.run(secret: (joined.isEmpty ? next : joined).trimmingCharacters(in: CharacterSet(charactersIn: "\"' ")))
        }
        CoffeeCanApp.main()
    }
}

struct CoffeeCanApp: App {
    init() {
        // When run from the command line during development there is no app
        // bundle, so ask to be a regular app with a Dock icon and a key window.
        Appearance.apply(Appearance.saved)
        if Bundle.main.bundleIdentifier == nil {
            NSApplication.shared.setActivationPolicy(.regular)
            NSApplication.shared.activate(ignoringOtherApps: true)
        }
        // Development only: COFFEECAN_SIZE=1440x900 gives the window that size
        // in points, for screenshots of a set size.
        if let size = ProcessInfo.processInfo.environment["COFFEECAN_SIZE"]?.split(separator: "x").compactMap({ Double($0) }), size.count == 2 {
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                guard let window = NSApplication.shared.windows.first, let screen = window.screen ?? NSScreen.main else { return }
                let top = screen.visibleFrame.maxY
                window.setFrame(NSRect(x: screen.visibleFrame.minX + 20, y: top - size[1], width: size[0], height: size[1]), display: true)
            }
        }
    }

    var body: some Scene {
        Window("Coffee Can", id: "main") {
            RootView()
        }
        // No title bar and no toolbar: the content runs to the top edge.
        .windowStyle(.hiddenTitleBar)
        // Development only: COFFEECAN_TALL=1 opens a tall window, to see a long page whole.
        .defaultSize(width: 1200, height: ProcessInfo.processInfo.environment["COFFEECAN_TALL"] == nil ? 780 : 1700)
        .commands {
            CommandGroup(replacing: .newItem) {}
        }
    }
}
#endif

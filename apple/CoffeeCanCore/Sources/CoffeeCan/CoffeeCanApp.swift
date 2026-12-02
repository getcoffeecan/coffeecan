import SwiftUI

#if os(iOS)
@main
struct CoffeeCanApp: App {
    /// Development only: force an appearance to check both themes.
    private var forced: ColorScheme? {
        switch ProcessInfo.processInfo.environment["COFFEECAN_APPEARANCE"] {
        case "dark": .dark
        case "light": .light
        default: nil
        }
    }

    var body: some Scene {
        WindowGroup {
            RootView().preferredColorScheme(forced)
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
        let arguments = CommandLine.arguments
        if let flag = arguments.firstIndex(of: "--mcp") {
            Relay.run(secret: arguments.indices.contains(flag + 1) ? arguments[flag + 1] : "")
        }
        CoffeeCanApp.main()
    }
}

struct CoffeeCanApp: App {
    init() {
        // When run from the command line during development there is no app
        // bundle, so ask to be a regular app with a Dock icon and a key window.
        // Development only: force an appearance to check both themes.
        switch ProcessInfo.processInfo.environment["COFFEECAN_APPEARANCE"] {
        case "dark": NSApplication.shared.appearance = NSAppearance(named: .darkAqua)
        case "light": NSApplication.shared.appearance = NSAppearance(named: .aqua)
        default: break
        }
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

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

@main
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
    }

    var body: some Scene {
        Window("Coffee Can", id: "main") {
            RootView()
        }
        // No title bar and no toolbar: the content runs to the top edge.
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1200, height: 780)
        .commands {
            CommandGroup(replacing: .newItem) {}
        }
    }
}
#endif

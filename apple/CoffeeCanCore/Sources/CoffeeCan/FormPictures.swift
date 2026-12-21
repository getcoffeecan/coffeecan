#if os(macOS)
import AppKit
import SwiftUI

/// Development only: a picture of every form the holding editor can be, each at its full height, written to a
/// folder. scripts/check-forms.sh compares them with the pictures kept from the last time, so that a change to
/// the form that was not meant shows. Taken on the sample portfolio held at one day (COFFEECAN_SAMPLE_DAY), so
/// that nothing in them moves from one day to the next.
@MainActor
enum FormPictures {
    private static var started = false
    private static var window: NSWindow?
    private static let width: CGFloat = Device.panelWidth ?? 560

    /// The forms: each kind a new holding can start as, then every holding of the portfolio open for editing.
    private static func forms(_ model: AppModel) -> [(name: String, target: EditorTarget, starting: String?)] {
        let fresh = ["choose", "add", "newgold", "formula", "plain", "bank", "cash", "deposit", "fund", "newbond", "newproperty", "home",
                     "construction", "personal", "newprivate", "mortgage", "newdebt"]
        var all: [(String, EditorTarget, String?)] = fresh.map { ("new-" + $0.replacingOccurrences(of: "new", with: ""), EditorTarget.new, $0) }
        for holding in (model.view?.holdings ?? []).sorted(by: { $0.name < $1.name }) {
            let plain = holding.name.lowercased().map { $0.isLetter || $0.isNumber ? $0 : "-" }
            all.append(("edit-" + String(plain), .existing(holding), nil))
        }
        return all.map { (name: $0.0 == "new-add" ? "new-market" : $0.0, target: $0.1, starting: $0.2) }
    }

    static func write(to folder: String, model: AppModel) {
        guard !started, model.view != nil else { return }
        started = true
        try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        Task { @MainActor in
            for form in forms(model) {
                await picture(form.name, form.target, form.starting, model, folder)
            }
            exit(0)
        }
    }

    private static func picture(_ name: String, _ target: EditorTarget, _ starting: String?, _ model: AppModel, _ folder: String) async {
        let editor = HoldingEditor(target: target, starting: starting, unrolled: true) {}
            .environmentObject(model)
            .fixedSize(horizontal: false, vertical: true)
        let host = NSHostingView(rootView: editor)
        // A window of its own, far off the screen: a view that is in no window never loads what it shows.
        let window = NSWindow(contentRect: NSRect(x: -20000, y: -20000, width: width, height: 600), styleMask: .borderless,
                              backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        window.orderFrontRegardless()
        Self.window = window
        // The form fills itself in as it appears, and then takes its height.
        try? await Task.sleep(for: .milliseconds(500))
        let height = max(host.fittingSize.height, 100)
        window.setContentSize(NSSize(width: width, height: height))
        host.frame = NSRect(x: 0, y: 0, width: width, height: height)
        try? await Task.sleep(for: .milliseconds(250))
        // One pixel to a point: enough to see a change by, and a quarter of the size to keep.
        if let shot = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(width), pixelsHigh: Int(height.rounded(.up)), bitsPerSample: 8,
                                       samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) {
            shot.size = host.bounds.size
            host.cacheDisplay(in: host.bounds, to: shot)
            try? shot.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: folder).appendingPathComponent(name + ".png"))
        }
        window.orderOut(nil)
    }
}
#endif

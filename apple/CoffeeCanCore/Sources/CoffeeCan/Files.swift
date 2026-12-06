// Asking for files to read: the import's files, a holding's lot details.
//
// On the Mac the system's panel answers at once. On an iPhone or iPad the Files picker comes up over the page,
// and what it gives can only be read while the picker's leave lasts: each file is copied to a folder of the
// app's own (emptied at the next ask) so that it can be read afterwards like any other.

import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
#endif

/// One asking: how many files may be chosen, and what to do with them.
struct FileAsk: Identifiable {
    let id = UUID()
    let many: Bool
    let take: ([URL]) -> Void

    static let kinds: [UTType] = [.commaSeparatedText, .tabSeparatedText, .plainText]

    /// Asks. A view that asks carries `.asksForFiles` with the same binding.
    @MainActor
    static func ask(many: Bool = true, through ask: Binding<FileAsk?>, take: @escaping ([URL]) -> Void) {
        #if os(macOS)
        let panel = NSOpenPanel()
        panel.allowedContentTypes = kinds
        panel.allowsMultipleSelection = many
        if panel.runModal() == .OK { take(panel.urls) }
        #else
        ask.wrappedValue = FileAsk(many: many, take: take)
        #endif
    }

    #if !os(macOS)
    /// Copies of what the picker gave, readable after it has gone.
    static func kept(_ urls: [URL]) -> [URL] {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("picked", isDirectory: true)
        try? FileManager.default.removeItem(at: folder)
        var copies: [URL] = []
        for (index, url) in urls.enumerated() {
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            // A folder for each, so that two files of one name both keep it.
            let home = folder.appendingPathComponent(String(index), isDirectory: true)
            try? FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
            let copy = home.appendingPathComponent(url.lastPathComponent)
            if (try? FileManager.default.copyItem(at: url, to: copy)) != nil { copies.append(copy) }
        }
        return copies
    }
    #endif
}

private struct FileAsking: ViewModifier {
    @Binding var ask: FileAsk?
    @State private var shown = false
    @State private var pending: FileAsk?

    func body(content: Content) -> some View {
        #if os(macOS)
        content
        #else
        content
            .onChange(of: ask?.id) {
                guard let asked = ask else { return }
                pending = asked
                ask = nil
                shown = true
            }
            .fileImporter(isPresented: $shown, allowedContentTypes: FileAsk.kinds, allowsMultipleSelection: pending?.many ?? true) { result in
                guard let asked = pending, case .success(let urls) = result else { return }
                let copies = FileAsk.kept(urls)
                if !copies.isEmpty { asked.take(copies) }
            }
        #endif
    }
}

extension View {
    /// Shows the Files picker when something is asked through the binding (nothing to do on the Mac).
    func asksForFiles(_ ask: Binding<FileAsk?>) -> some View { modifier(FileAsking(ask: ask)) }
}

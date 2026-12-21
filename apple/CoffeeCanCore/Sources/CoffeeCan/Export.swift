// Taking the portfolio out of the app as a file: what is held, lot by lot or summed, what was bought and sold,
// and what was paid; for everyone or for the owners and accounts picked; as CSV, a spreadsheet file or a PDF.
// The tables are the core's (export.rs); this file is the choices, where the file goes (a save panel on the Mac,
// the share sheet on an iPhone or iPad) and the PDF's pages.

import CoffeeCanCore
import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
private typealias PageFont = NSFont
private typealias PageColour = NSColor
#else
import UIKit
private typealias PageFont = UIFont
private typealias PageColour = UIColor

/// The system's sheet for sending files somewhere: Files, Mail, AirDrop.
struct ShareSheet: UIViewControllerRepresentable {
    let files: [URL]
    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: files, applicationActivities: nil)
    }
    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}

/// Files on their way to the share sheet.
struct SharedFiles: Identifiable {
    let id = UUID()
    let files: [URL]
}

private struct Shared: Identifiable {
    let id = UUID()
    let files: [URL]
}
#endif

struct ExportSettings: View {
    let view: PortfolioView
    /// What the file is called after, and nothing more: the profile's name.
    let profile: String

    enum Format: String, CaseIterable { case csv = "CSV", xlsx = "Excel (XLSX)", pdf = "PDF" }

    private static let kinds: [(ExportKind, String)] = [
        (.positions, "Positions"), (.lots, "Positions with lots"), (.transactions, "Transactions"), (.income, "Income"),
    ]
    /// Not one of the core's kinds of table: worked out from the history, as the Performance page does.
    private static let performanceTitle = "Performance"
    @EnvironmentObject private var model: AppModel

    @State private var chosen: Set<String> = ["Positions"]
    @State private var owners: Set<String> = []
    @State private var accounts: Set<String> = []
    @State private var format: Format = .csv
    /// The stretch of time the performance table covers, as on the Performance page: all of it to begin with.
    @State private var period: PerformancePeriod = .all
    @State private var said: String?
    #if !os(macOS)
    @State private var sharing: Shared?
    #endif

    private var filter: ExportFilter { ExportFilter(owners: owners.sorted(), accounts: accounts.sorted()) }

    private var tables: [ExportTable] {
        var all = Self.kinds.filter { chosen.contains($0.1) }.map { kind, title -> ExportTable in
            var table = exportTable(view: view, kind: kind, filter: filter)
            table.title = title
            return table
        }
        // Over the period picked; "All" is each lot from the day it was bought. The table says which.
        if chosen.contains(Self.performanceTitle) {
            var table = exportPerformance(view: view, history: model.history, filter: filter, from: period.start())
            if period != .all { table.title = "\(Self.performanceTitle) \(period.rawValue)" }
            all.append(table)
        }
        return all
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Take a copy out of the app: for a spreadsheet of your own, an accountant, or your records.")
                .font(.body13).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
            row("What") {
                ForEach(Self.kinds, id: \.1) { _, title in
                    Chip(title: title, selected: chosen.contains(title)) { toggle(&chosen, title) }
                }
                Chip(title: Self.performanceTitle, selected: chosen.contains(Self.performanceTitle)) { toggle(&chosen, Self.performanceTitle) }
            }
            if chosen.contains(Self.performanceTitle) {
                row("Performance over") {
                    ForEach(PerformancePeriod.allCases.filter { $0.end() == nil }) { choice in
                        Chip(title: choice.rawValue, selected: period == choice) { period = choice }
                    }
                }
            }
            if view.owners.count > 1 {
                row("Whose") {
                    Chip(title: "Everyone", selected: owners.isEmpty) { owners = [] }
                    ForEach(view.owners, id: \.self) { owner in
                        Chip(title: owner, selected: owners.contains(owner)) { toggle(&owners, owner) }
                    }
                }
            }
            if view.accounts.count > 1 {
                row("Where") {
                    Chip(title: owners.isEmpty ? "Every account" : "All of theirs", selected: accounts.isEmpty) { accounts = [] }
                    // Only the accounts of the owners picked (Isaac, 2026-12-05).
                    ForEach(accountsOffered, id: \.id) { account in
                        Chip(title: account.name, selected: accounts.contains(account.name)) { toggle(&accounts, account.name) }
                    }
                }
            }
            row("As") {
                ForEach(Format.allCases, id: \.self) { kind in
                    Chip(title: kind.rawValue, selected: format == kind) { format = kind }
                }
            }
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Button("Export") { export() }
                    .buttonStyle(QuietButtonStyle(tint: Ink.text)).padding(.leading, -10)
                    .disabled(chosen.isEmpty)
                Text(said ?? summary).font(.ui(size: 12)).foregroundStyle(Ink.faint).lineLimit(1)
            }
        }
        #if !os(macOS)
        .sheet(item: $sharing) { shared in ShareSheet(files: shared.files) }
        #endif
        .onAppear {
            // COFFEECAN_EXPORT=folder writes every kind in every format there, in a development run.
            if Device.development, let folder = ProcessInfo.processInfo.environment["COFFEECAN_EXPORT"] {
                chosen = Set(Self.kinds.map(\.1) + [Self.performanceTitle])
                let base = URL(fileURLWithPath: folder).appendingPathComponent("export")
                for kind in Format.allCases { try? write(kind, to: base.appendingPathExtension(Self.ending(kind))) }
            }
        }
    }

    private func row<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        Group {
            if Device.phone {
                // On a narrow screen the label stands above its choices.
                VStack(alignment: .leading, spacing: 6) {
                    Text(title).font(.body13).foregroundStyle(Ink.text)
                    Flow(spacing: 5) { content() }
                }
            } else {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    Text(title).font(.body13).foregroundStyle(Ink.text).frame(width: 52, alignment: .leading)
                    Flow(spacing: 5) { content() }
                }
            }
        }
    }

    private func toggle(_ set: inout Set<String>, _ name: String) {
        if set.contains(name) { set.remove(name) } else { set.insert(name) }
        said = nil
        // An account picked earlier that the owners now picked have nothing in is no longer picked.
        accounts = accounts.intersection(accountsOffered.map(\.name))
    }

    /// The accounts to pick from: all of them, or with owners picked, those in which one of them holds something.
    private var accountsOffered: [AccountView] {
        guard !owners.isEmpty else { return view.accounts }
        var held = Set<String>()
        for lot in view.holdings.flatMap(\.lots) where owners.contains(lot.owner) { held.insert(lot.account) }
        return view.accounts.filter { held.contains($0.name) || owners.contains($0.owner) }
    }

    /// How many rows the choice comes to, before anything is written.
    private var summary: String {
        let rows = tables.map(\.rows.count).reduce(0, +)
        return chosen.isEmpty ? "Pick what to export." : "\(rows) row\(rows == 1 ? "" : "s")"
    }

    private static func ending(_ format: Format) -> String {
        switch format {
        case .csv: "csv"
        case .xlsx: "xlsx"
        case .pdf: "pdf"
        }
    }

    private func export() {
        let day = Dates.iso(Date())
        let what = chosen.count == 1 ? (chosen.first ?? "Export") : "Export"
        let name = "\(profile) \(what) \(day).\(Self.ending(format))"
        #if os(macOS)
        let panel = NSSavePanel()
        panel.nameFieldStringValue = name
        if let type = UTType(filenameExtension: Self.ending(format)) { panel.allowedContentTypes = [type] }
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            try write(format, to: url)
            said = "Saved \(url.lastPathComponent)"
        } catch {
            said = "It could not be saved: \(error.localizedDescription)"
        }
        #else
        // Written to a folder of the app's own that is emptied each time, then handed to the share sheet.
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("export", isDirectory: true)
        try? FileManager.default.removeItem(at: folder)
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try write(format, to: folder.appendingPathComponent(name))
            let files = (try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)).sorted { $0.lastPathComponent < $1.lastPathComponent }
            sharing = Shared(files: files)
            said = nil
        } catch {
            said = "It could not be written: \(error.localizedDescription)"
        }
        #endif
    }

    /// Writes what is chosen. A CSV holds one table: with several chosen, each gets a file of its own, named for it.
    private func write(_ format: Format, to url: URL) throws {
        let all = tables
        switch format {
        case .xlsx:
            try exportXlsx(tables: all).write(to: url)
        case .csv:
            for table in all {
                let own = all.count == 1 ? url
                    : url.deletingPathExtension().appendingPathExtension(table.title.lowercased().replacingOccurrences(of: " ", with: "-")).appendingPathExtension("csv")
                try exportCsv(table: table).write(to: own, atomically: true, encoding: .utf8)
            }
        case .pdf:
            try ExportPages.pdf(all, heading: profile, narrowed: (owners.sorted() + accounts.sorted()).joined(separator: ", ")).write(to: url)
        }
    }
}

/// The tables as pages of a PDF. A table that fits an upright page stands on one; one whose columns are tight
/// lies on its side (Isaac, 2026-12-05). Words run on to more lines, in a cell and in a heading, so nothing is cut
/// short; figures keep to one line. A table's headings stand at the top of every page it runs to.
enum ExportPages {
    static func pdf(_ tables: [ExportTable], heading: String, narrowed: String) -> Data {
        #if os(macOS)
        let paper = NSPrintInfo.shared.paperSize
        #else
        // Letter where it is the custom, else A4.
        let letter = ["US", "CA", "MX", "PH", "CL", "CO"].contains(Locale.current.region?.identifier ?? "")
        let paper = letter ? CGSize(width: 612, height: 792) : CGSize(width: 595, height: 842)
        #endif
        let short = min(paper.width, paper.height), long = max(paper.width, paper.height)
        let margin: CGFloat = 36
        let gap: CGFloat = 8
        let data = NSMutableData()
        var box = CGRect(x: 0, y: 0, width: short, height: long)
        guard let consumer = CGDataConsumer(data: data as CFMutableData),
              let context = CGContext(consumer: consumer, mediaBox: &box, nil) else { return Data() }
        let plain = PageFont.systemFont(ofSize: 8)
        let bold = PageFont.systemFont(ofSize: 8, weight: .semibold)
        // Money to the cent; a quantity or a price with what decimals it has, to four.
        let money = NumberFormatter()
        money.numberStyle = .decimal
        money.maximumFractionDigits = 2
        let fine = NumberFormatter()
        fine.numberStyle = .decimal
        fine.maximumFractionDigits = 4
        let words: (ExportCell, String) -> String = { cell, heading in
            switch cell {
            case .text(let value): value
            case .number(let value):
                ((heading == "Quantity" || heading == "Price") ? fine : money).string(from: NSNumber(value: value)) ?? ""
            case .empty: ""
            }
        }
        let wide: (String, PageFont) -> CGFloat = { text, font in
            ceil((text as NSString).size(withAttributes: [.font: font]).width)
        }
        // The widest single word: a column is never narrower, so that no word is broken or cut.
        let widestWord: (String, PageFont) -> CGFloat = { text, font in
            text.split(whereSeparator: { $0 == " " || $0 == "\n" }).map { wide(String($0), font) }.max() ?? 0
        }
        let attributes: (PageFont, PageColour, Bool) -> [NSAttributedString.Key: Any] = { font, colour, toRight in
            let style = NSMutableParagraphStyle()
            style.lineBreakMode = .byWordWrapping
            style.alignment = toRight ? .right : .left
            return [.font: font, .foregroundColor: colour, .paragraphStyle: style]
        }
        let tall: (String, CGFloat, PageFont) -> CGFloat = { text, width, font in
            guard !text.isEmpty else { return 0 }
            let size = (text as NSString).boundingRect(with: CGSize(width: width, height: 10_000), options: [.usesLineFragmentOrigin],
                                                       attributes: attributes(font, .black, false), context: nil).size
            return ceil(size.height)
        }
        var number = 0
        let day = Date().formatted(.dateTime.day().month(.abbreviated).year())

        for table in tables {
            let count = table.headings.count
            let right = (0..<count).map { at in
                table.rows.contains { row in
                    if at < row.count, case .number = row[at] { return true }
                    return false
                }
            }
            let cells: [[String]] = table.rows.map { row in (0..<count).map { $0 < row.count ? words(row[$0], table.headings[$0]) : "" } }
            // What each column would like: its widest cell or heading on one line, to a limit for words.
            var natural = table.headings.map { wide($0, bold) }
            var least = table.headings.map { widestWord($0, bold) }
            for row in cells {
                for at in 0..<count {
                    natural[at] = max(natural[at], wide(row[at], plain))
                    least[at] = max(least[at], right[at] ? wide(row[at], plain) : min(widestWord(row[at], plain), 120))
                }
            }
            natural = natural.indices.map { right[$0] ? natural[$0] : min(natural[$0], 200) }
            let gaps = gap * CGFloat(max(0, count - 1))
            // Upright if it fits as it likes; on its side when the columns are tight.
            let sideways = natural.reduce(0, +) + gaps > short - 2 * margin
            let page = CGRect(x: 0, y: 0, width: sideways ? long : short, height: sideways ? short : long)
            let room = page.width - 2 * margin
            var widths = natural
            let over = widths.reduce(0, +) + gaps - room
            if over > 0 {
                // The columns of words give way, each down to its longest word; figures stay whole.
                let give = widths.indices.map { right[$0] ? 0 : max(0, widths[$0] - least[$0]) }
                let all = give.reduce(0, +)
                if all > 0 {
                    let share = min(1, over / all)
                    widths = widths.indices.map { widths[$0] - give[$0] * share }
                }
                // Still too wide (very many columns): everything narrower together, as a last resort.
                let now = widths.reduce(0, +) + gaps
                if now > room { widths = widths.map { $0 * (room - gaps) / (now - gaps) } }
            }

            var index = 0
            repeat {
                number += 1
                var media = page
                let info = [kCGPDFContextMediaBox as String: Data(bytes: &media, count: MemoryLayout<CGRect>.size)] as CFDictionary
                context.beginPDFPage(info)
                // The page is measured from its top down here; `y` is how far up from the foot the next thing
                // starts. AppKit draws from the foot up; UIKit from the top down, on a page turned over for it.
                #if os(macOS)
                NSGraphicsContext.saveGraphicsState()
                NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
                #else
                context.saveGState()
                context.translateBy(x: 0, y: page.height)
                context.scaleBy(x: 1, y: -1)
                UIGraphicsPushContext(context)
                #endif
                var y = page.height - margin
                // Draws text in a box whose top is at `y`, and says how tall it came out.
                let draw: (String, CGFloat, CGFloat, PageFont, PageColour, Bool) -> Void = { text, x, width, font, colour, toRight in
                    let height = max(tall(text, width, font), 10)
                    #if os(macOS)
                    let top = y - height
                    #else
                    let top = page.height - y
                    #endif
                    (text as NSString).draw(with: CGRect(x: x, y: top, width: width, height: height),
                                            options: [.usesLineFragmentOrigin], attributes: attributes(font, colour, toRight), context: nil)
                }
                let title = "\(heading)  ·  \(table.title)" + (narrowed.isEmpty ? "" : "  ·  \(narrowed)")
                let titleFont = PageFont.systemFont(ofSize: 11, weight: .semibold)
                draw(title, margin, room - 90, titleFont, .black, false)
                draw(day, margin + room - 90, 90, PageFont.systemFont(ofSize: 9), .darkGray, true)
                y -= max(tall(title, room - 90, titleFont), 14) + 10
                // The headings, on as many lines as they need.
                let headTall = (0..<count).map { tall(table.headings[$0], widths[$0], bold) }.max() ?? 10
                var x = margin
                for at in 0..<count {
                    draw(table.headings[at], x, widths[at], bold, .black, right[at])
                    x += widths[at] + gap
                }
                y -= headTall + 3
                context.setStrokeColor(PageColour.gray.cgColor)
                context.setLineWidth(0.5)
                #if os(macOS)
                let rule = y
                #else
                let rule = page.height - y
                #endif
                context.move(to: CGPoint(x: margin, y: rule))
                context.addLine(to: CGPoint(x: margin + min(room, widths.reduce(0, +) + gaps), y: rule))
                context.strokePath()
                y -= 5
                while index < cells.count {
                    let rowTall = (0..<count).map { tall(cells[index][$0], widths[$0], plain) }.max() ?? 10
                    // No room left for it on this page: the next one.
                    if y - max(rowTall, 10) < margin + 14 { break }
                    x = margin
                    for at in 0..<count {
                        draw(cells[index][at], x, widths[at], plain, .black, right[at])
                        x += widths[at] + gap
                    }
                    y -= max(rowTall, 10) + 4
                    index += 1
                }
                if cells.isEmpty {
                    draw("Nothing to show for this choice.", margin, room, plain, .darkGray, false)
                }
                y = margin - 8
                draw("Page \(number)", margin, room, PageFont.systemFont(ofSize: 8), .gray, true)
                #if os(macOS)
                NSGraphicsContext.restoreGraphicsState()
                #else
                UIGraphicsPopContext()
                context.restoreGState()
                #endif
                context.endPDFPage()
            } while index < cells.count
        }
        context.closePDF()
        return data as Data
    }
}

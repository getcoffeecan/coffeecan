// Taking the portfolio out of the app as a file: what is held, lot by lot or summed, what was bought and sold,
// and what was paid; for everyone or for the owners and accounts picked; as CSV, a spreadsheet file or a PDF.
// The tables are the core's (export.rs); this file is the choices, the save panel and the PDF's pages.
// The Mac only for now.

#if os(macOS)
import AppKit
import CoffeeCanCore
import SwiftUI
import UniformTypeIdentifiers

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
    @State private var said: String?

    private var filter: ExportFilter { ExportFilter(owners: owners.sorted(), accounts: accounts.sorted()) }

    private var tables: [ExportTable] {
        var all = Self.kinds.filter { chosen.contains($0.1) }.map { kind, title -> ExportTable in
            var table = exportTable(view: view, kind: kind, filter: filter)
            table.title = title
            return table
        }
        // Each lot from the day it was bought: the page's "since it was bought".
        if chosen.contains(Self.performanceTitle) {
            all.append(exportPerformance(view: view, history: model.history, filter: filter, from: nil))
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
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(title).font(.body13).foregroundStyle(Ink.text).frame(width: 52, alignment: .leading)
            Flow(spacing: 5) { content() }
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
        let panel = NSSavePanel()
        let day = Dates.iso(Date())
        let what = chosen.count == 1 ? (chosen.first ?? "Export") : "Export"
        panel.nameFieldStringValue = "\(profile) \(what) \(day).\(Self.ending(format))"
        if let type = UTType(filenameExtension: Self.ending(format)) { panel.allowedContentTypes = [type] }
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            try write(format, to: url)
            said = "Saved \(url.lastPathComponent)"
        } catch {
            said = "It could not be saved: \(error.localizedDescription)"
        }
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

/// The tables as pages of a PDF: each starts a page, its headings stand at the top of every page it runs to, and
/// the columns are as wide as what is in them, made narrower together where the page is not wide enough.
enum ExportPages {
    static func pdf(_ tables: [ExportTable], heading: String, narrowed: String) -> Data {
        let paper = NSPrintInfo.shared.paperSize
        // On its side: these tables are wide.
        let page = CGRect(x: 0, y: 0, width: max(paper.width, paper.height), height: min(paper.width, paper.height))
        let margin: CGFloat = 36
        let data = NSMutableData()
        var box = page
        guard let consumer = CGDataConsumer(data: data as CFMutableData),
              let context = CGContext(consumer: consumer, mediaBox: &box, nil) else { return Data() }
        let plain = NSFont.systemFont(ofSize: 8)
        let bold = NSFont.systemFont(ofSize: 8, weight: .semibold)
        let line: CGFloat = 14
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
        let wide: (String, NSFont) -> CGFloat = { text, font in
            (text as NSString).size(withAttributes: [.font: font]).width
        }
        var number = 0
        let day = Date().formatted(.dateTime.day().month(.abbreviated).year())

        for table in tables {
            // As wide as its widest cell, to a limit; all made narrower together if the page asks.
            var widths = table.headings.map { wide($0, bold) + 10 }
            for row in table.rows {
                for (at, cell) in row.enumerated() where at < widths.count {
                    widths[at] = min(190, max(widths[at], wide(words(cell, table.headings[at]), plain) + 10))
                }
            }
            let room = page.width - 2 * margin
            let right = table.headings.indices.map { at in
                table.rows.contains { row in
                    if at < row.count, case .number = row[at] { return true }
                    return false
                }
            }
            // Too wide for the page: the columns of words give way, the figures stay whole.
            let all = widths.reduce(0, +)
            if all > room {
                let figuresWide = widths.indices.filter { right[$0] }.map { widths[$0] }.reduce(0, +)
                let wordsWide = all - figuresWide
                let share = wordsWide > 0 ? max(0.25, (room - figuresWide) / wordsWide) : 1
                widths = widths.indices.map { right[$0] ? widths[$0] : widths[$0] * share }
                let now = widths.reduce(0, +)
                if now > room { widths = widths.map { $0 * room / now } }
            }

            var index = 0
            repeat {
                number += 1
                context.beginPDFPage(nil)
                let graphics = NSGraphicsContext(cgContext: context, flipped: false)
                NSGraphicsContext.saveGraphicsState()
                NSGraphicsContext.current = graphics
                var y = page.height - margin
                let draw: (String, CGFloat, CGFloat, NSFont, NSColor, Bool) -> Void = { text, x, width, font, colour, toRight in
                    let style = NSMutableParagraphStyle()
                    style.lineBreakMode = .byTruncatingTail
                    style.alignment = toRight ? .right : .left
                    (text as NSString).draw(in: CGRect(x: x, y: y - 11, width: width - 8, height: 12),
                                            withAttributes: [.font: font, .foregroundColor: colour, .paragraphStyle: style])
                }
                draw("\(heading)  ·  \(table.title)" + (narrowed.isEmpty ? "" : "  ·  \(narrowed)"), margin, room * 0.75,
                     NSFont.systemFont(ofSize: 11, weight: .semibold), .black, false)
                draw(day, margin + room * 0.75, room * 0.25 + 8, NSFont.systemFont(ofSize: 9), .darkGray, true)
                y -= 24
                var x = margin
                for (at, name) in table.headings.enumerated() {
                    draw(name, x, widths[at], bold, .black, right[at])
                    x += widths[at]
                }
                y -= 4
                context.setStrokeColor(NSColor.gray.cgColor)
                context.setLineWidth(0.5)
                context.move(to: CGPoint(x: margin, y: y - 9))
                context.addLine(to: CGPoint(x: margin + min(room, widths.reduce(0, +)), y: y - 9))
                context.strokePath()
                y -= line
                while index < table.rows.count, y > margin + line {
                    x = margin
                    for (at, cell) in table.rows[index].enumerated() where at < widths.count {
                        draw(words(cell, table.headings[at]), x, widths[at], plain, .black, right[at])
                        x += widths[at]
                    }
                    y -= line
                    index += 1
                }
                if table.rows.isEmpty {
                    draw("Nothing to show for this choice.", margin, room, plain, .darkGray, false)
                }
                y = margin - 6
                draw("Page \(number)", margin, room + 8, NSFont.systemFont(ofSize: 8), .gray, true)
                NSGraphicsContext.restoreGraphicsState()
                context.endPDFPage()
            } while index < table.rows.count
        }
        context.closePDF()
        return data as Data
    }
}
#endif

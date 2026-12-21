// Taking the portfolio out of the app as a file, as Export.swift does on Apple: what is held, lot by lot or
// summed, what was bought and sold, what was paid and how each holding has done; for everyone or for the owners
// and accounts picked; as CSV, a spreadsheet file or a PDF. The tables are the core's (export.rs); this file is
// the choices, the share sheet and the PDF's pages.
package app.coffeecan

import android.content.Context
import android.content.Intent
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.pdf.PdfDocument
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import androidx.compose.material3.Text
import uniffi.coffeecan.ExportCell
import uniffi.coffeecan.ExportFilter
import uniffi.coffeecan.ExportKind
import uniffi.coffeecan.ExportTable
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.exportCsv
import uniffi.coffeecan.exportPerformance
import uniffi.coffeecan.exportTable
import uniffi.coffeecan.exportXlsx
import java.io.File
import java.text.NumberFormat
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min

private val Kinds = listOf(
    ExportKind.POSITIONS to "Positions", ExportKind.LOTS to "Positions with lots",
    ExportKind.TRANSACTIONS to "Transactions", ExportKind.INCOME to "Income",
)
private const val PerformanceTitle = "Performance"
private val Formats = listOf("csv" to "CSV", "xlsx" to "Excel (XLSX)", "pdf" to "PDF")

/** What goes inside Settings' Export section. */
@Composable
fun ExportPart(model: AppModel, view: PortfolioView) {
    val context = LocalContext.current
    var chosen by remember { mutableStateOf(setOf("Positions")) }
    var owners by remember { mutableStateOf(setOf<String>()) }
    var accounts by remember { mutableStateOf(setOf<String>()) }
    var format by remember { mutableStateOf("csv") }
    // The stretch of time the performance table covers, as on the Performance page: all of it to begin with.
    var period by remember { mutableStateOf("All") }
    var said by remember { mutableStateOf<String?>(null) }
    val profile = model.spreadsheet?.name ?: "Coffee Can"

    // With owners picked, only the accounts in which one of them holds something.
    val offered = if (owners.isEmpty()) view.accounts else {
        val held = view.holdings.flatMap { it.lots }.filter { it.owner in owners }.map { it.account }.toSet()
        view.accounts.filter { it.name in held || it.owner in owners }
    }
    fun tables(): List<ExportTable> {
        val filter = ExportFilter(owners.sorted(), accounts.sorted())
        val all = Kinds.filter { it.second in chosen }.map { (kind, title) -> exportTable(view, kind, filter).copy(title = title) }
        if (PerformanceTitle !in chosen) return all
        // Over the period picked; "All" is each lot from the day it was bought. The table says which.
        val table = exportPerformance(view, model.history, filter, periodStart(period))
        return all + if (period == "All") table else table.copy(title = "$PerformanceTitle $period")
    }
    fun flip(set: Set<String>, name: String) = if (name in set) set - name else set + name

    Text("Take a copy out of the app: for a spreadsheet of your own, an accountant, or your records.",
         color = Ink.muted, fontSize = 13.sp, lineHeight = 18.sp)
    Choice("What") {
        for ((_, title) in Kinds) Chip(title, title in chosen) { chosen = flip(chosen, title); said = null }
        Chip(PerformanceTitle, PerformanceTitle in chosen) { chosen = flip(chosen, PerformanceTitle); said = null }
    }
    if (PerformanceTitle in chosen) Choice("Performance over") {
        for (choice in Periods.filter { periodEnd(it) == null }) Chip(choice, period == choice) { period = choice; said = null }
    }
    if (view.owners.size > 1) Choice("Whose") {
        Chip("Everyone", owners.isEmpty()) { owners = emptySet(); said = null }
        for (owner in view.owners) Chip(owner, owner in owners) {
            owners = flip(owners, owner)
            // An account picked earlier that these owners have nothing in is no longer picked.
            val held = view.holdings.flatMap { it.lots }.filter { it.owner in owners }.map { it.account }.toSet()
            if (owners.isNotEmpty()) accounts = accounts.filter { name -> name in held || view.accounts.any { it.name == name && it.owner in owners } }.toSet()
            said = null
        }
    }
    if (view.accounts.size > 1) Choice("Where") {
        Chip(if (owners.isEmpty()) "Every account" else "All of theirs", accounts.isEmpty()) { accounts = emptySet(); said = null }
        for (account in offered) Chip(account.name, account.name in accounts) { accounts = flip(accounts, account.name); said = null }
    }
    Choice("As") { for ((key, title) in Formats) Chip(title, format == key) { format = key } }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Aside("Export") {
            if (chosen.isEmpty()) return@Aside
            said = runCatching {
                val files = write(context, tables(), format, profile, (owners.sorted() + accounts.sorted()).joinToString(", "))
                share(context, files)
                null as String?
            }.getOrElse { "It could not be written: ${it.message}" }
        }
        val rows = if (chosen.isEmpty()) -1 else tables().sumOf { it.rows.size }
        Text(said ?: if (rows < 0) "Pick what to export." else "$rows row${if (rows == 1) "" else "s"}", color = Ink.faint, fontSize = 12.sp, maxLines = 1)
    }
    // Development only: PRESET="export=1" writes every kind in every format to files/export-dev, to look at.
    LaunchedEffect(Unit) {
        if (model.development && model.preset["export"] == "1") {
            val filter = ExportFilter(emptyList(), emptyList())
            val every = Kinds.map { (kind, title) -> exportTable(view, kind, filter).copy(title = title) } +
                exportPerformance(view, model.history, filter, null)
            val folder = File(context.filesDir, "export-dev").apply { deleteRecursively(); mkdirs() }
            for ((key, _) in Formats) writeInto(folder, every, key, "export", profile, "")
        }
    }
}

@Composable
private fun Choice(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(title, color = Ink.text, fontSize = 13.sp)
        Chips { content() }
    }
}

/** Writes what is chosen into a folder of the app's own that is emptied each time, and says which files. */
private fun write(context: Context, tables: List<ExportTable>, format: String, profile: String, narrowed: String): List<File> {
    val folder = File(context.cacheDir, "export").apply { deleteRecursively(); mkdirs() }
    val what = if (tables.size == 1) tables[0].title else "Export"
    return writeInto(folder, tables, format, "$profile $what ${LocalDate.now()}".replace("/", "-"), profile, narrowed)
}

/** A CSV holds one table: with several chosen, each gets a file of its own, named for it. */
private fun writeInto(folder: File, tables: List<ExportTable>, format: String, name: String, profile: String, narrowed: String): List<File> =
    when (format) {
        "xlsx" -> listOf(File(folder, "$name.xlsx").apply { writeBytes(exportXlsx(tables)) })
        "pdf" -> listOf(File(folder, "$name.pdf").apply { outputStream().use { pdf(tables, profile, narrowed).apply { writeTo(it); close() } } })
        else -> tables.map { table ->
            val own = if (tables.size == 1) "$name.csv" else "$name.${table.title.lowercase().replace(" ", "-")}.csv"
            File(folder, own).apply { writeText(exportCsv(table)) }
        }
    }

/** Hands the files to the system's share sheet: Files, Drive, mail. */
private fun share(context: Context, files: List<File>) {
    val uris = ArrayList(files.map { FileProvider.getUriForFile(context, "${context.packageName}.export", it) })
    val send = if (uris.size == 1) Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, uris[0])
    else Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
    send.type = when (files.first().extension) {
        "pdf" -> "application/pdf"
        "xlsx" -> "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        else -> "text/csv"
    }
    send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    context.startActivity(Intent.createChooser(send, "Export").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}

/**
 * The tables as pages of a PDF, as on Apple: a table that fits an upright page stands on one, a tight one lies on
 * its side; words run on to more lines, in a cell and in a heading, and no column is narrower than its longest
 * word; figures keep to one line. A table's headings stand at the top of every page it runs to.
 */
private fun pdf(tables: List<ExportTable>, heading: String, narrowed: String): PdfDocument {
    val letter = Locale.getDefault().country in setOf("US", "CA", "MX", "PH", "CL", "CO")
    val short = if (letter) 612f else 595f
    val long = if (letter) 792f else 842f
    val margin = 36f
    val gap = 8f
    fun paint(size: Float, bold: Boolean = false, grey: Int = 0) = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = size
        typeface = if (bold) Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD) else Typeface.SANS_SERIF
        color = android.graphics.Color.rgb(grey, grey, grey)
    }
    val plain = paint(8f)
    val bold = paint(8f, bold = true)
    val money = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 2 }
    val fine = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 4 }
    fun words(cell: ExportCell, head: String) = when (cell) {
        is ExportCell.Text -> cell.value
        is ExportCell.Number -> (if (head == "Quantity" || head == "Price") fine else money).format(cell.value)
        else -> ""
    }
    fun wide(text: String, p: TextPaint) = ceil(p.measureText(text))
    fun widestWord(text: String, p: TextPaint) = text.split(' ', '\n').maxOfOrNull { wide(it, p) } ?: 0f
    fun layout(text: String, width: Float, p: TextPaint, right: Boolean) =
        StaticLayout.Builder.obtain(text, 0, text.length, p, max(1, width.toInt()))
            .setAlignment(if (right) Layout.Alignment.ALIGN_OPPOSITE else Layout.Alignment.ALIGN_NORMAL).build()
    fun tall(text: String, width: Float, p: TextPaint) = if (text.isEmpty()) 0f else layout(text, width, p, false).height.toFloat()

    val document = PdfDocument()
    var number = 0
    val day = LocalDate.now().format(DateTimeFormatter.ofPattern("d MMM yyyy"))
    for (table in tables) {
        val count = table.headings.size
        val right = (0 until count).map { at -> table.rows.any { it.getOrNull(at) is ExportCell.Number } }
        val cells = table.rows.map { row -> (0 until count).map { at -> row.getOrNull(at)?.let { words(it, table.headings[at]) } ?: "" } }
        val natural = table.headings.map { wide(it, bold) }.toMutableList()
        val least = table.headings.map { widestWord(it, bold) }.toMutableList()
        for (row in cells) for (at in 0 until count) {
            natural[at] = max(natural[at], wide(row[at], plain))
            least[at] = max(least[at], if (right[at]) wide(row[at], plain) else min(widestWord(row[at], plain), 120f))
        }
        for (at in 0 until count) if (!right[at]) natural[at] = min(natural[at], 200f)
        val gaps = gap * max(0, count - 1)
        // Upright if it fits as it likes; on its side when the columns are tight.
        val sideways = natural.sum() + gaps > short - 2 * margin
        val pageWide = if (sideways) long else short
        val pageTall = if (sideways) short else long
        val room = pageWide - 2 * margin
        var widths = natural.toList()
        val over = widths.sum() + gaps - room
        if (over > 0) {
            // The columns of words give way, each down to its longest word; figures stay whole.
            val give = widths.indices.map { if (right[it]) 0f else max(0f, widths[it] - least[it]) }
            val all = give.sum()
            if (all > 0) widths = widths.indices.map { widths[it] - give[it] * min(1f, over / all) }
            val now = widths.sum() + gaps
            if (now > room) widths = widths.map { it * (room - gaps) / (now - gaps) }
        }

        var index = 0
        do {
            number += 1
            val page = document.startPage(PdfDocument.PageInfo.Builder(pageWide.toInt(), pageTall.toInt(), number).create())
            val canvas = page.canvas
            var y = margin
            fun draw(text: String, x: Float, width: Float, p: TextPaint, toRight: Boolean) {
                if (text.isEmpty()) return
                canvas.save()
                canvas.translate(x, y)
                layout(text, width, p, toRight).draw(canvas)
                canvas.restore()
            }
            val title = "$heading  ·  ${table.title}" + if (narrowed.isEmpty()) "" else "  ·  $narrowed"
            val titlePaint = paint(11f, bold = true)
            draw(title, margin, room - 90, titlePaint, false)
            draw(day, margin + room - 90, 90f, paint(9f, grey = 90), true)
            y += max(tall(title, room - 90, titlePaint), 14f) + 10
            val headTall = (0 until count).maxOfOrNull { tall(table.headings[it], widths[it], bold) } ?: 10f
            var x = margin
            for (at in 0 until count) {
                draw(table.headings[at], x, widths[at], bold, right[at])
                x += widths[at] + gap
            }
            y += headTall + 3
            canvas.drawLine(margin, y, margin + min(room, widths.sum() + gaps), y, Paint().apply { color = android.graphics.Color.GRAY; strokeWidth = 0.5f })
            y += 5
            while (index < cells.size) {
                val rowTall = max((0 until count).maxOfOrNull { tall(cells[index][it], widths[it], plain) } ?: 10f, 10f)
                // No room left for it on this page: the next one.
                if (y + rowTall > pageTall - margin - 14) break
                x = margin
                for (at in 0 until count) {
                    draw(cells[index][at], x, widths[at], plain, right[at])
                    x += widths[at] + gap
                }
                y += rowTall + 4
                index += 1
            }
            if (cells.isEmpty()) draw("Nothing to show for this choice.", margin, room, paint(8f, grey = 90), false)
            y = pageTall - margin + 8
            draw("Page $number", margin, room, paint(8f, grey = 130), true)
            document.finishPage(page)
        } while (index < cells.size)
    }
    return document
}

// The import's screens: the files, the columns, the changes. What they stand on is in ImportState.kt, a port
// of the Mac's Import.swift; keep the three in step.

package app.coffeecan

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import uniffi.coffeecan.ImportPaidFate
import uniffi.coffeecan.FileRow
import uniffi.coffeecan.ImportChange
import uniffi.coffeecan.ImportExtract
import uniffi.coffeecan.ImportField
import uniffi.coffeecan.ImportKind
import uniffi.coffeecan.ImportMapping
import uniffi.coffeecan.ImportPreset
import uniffi.coffeecan.ImportTable
import uniffi.coffeecan.LotsReading
import uniffi.coffeecan.SkippedRow
import uniffi.coffeecan.importFields
import java.io.File

private typealias Step = ImportState.Step

@Composable
private fun Lbl(text: String) = Text(text, color = Ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)

@Composable
private fun Words(text: String, color: Color = Ink.muted) = Text(text, color = color, fontSize = 13.sp, lineHeight = 18.sp)

@Composable
private fun Small(text: String, color: Color = Ink.muted, lines: Int = Int.MAX_VALUE) =
    Text(text, color = color, fontSize = 12.sp, lineHeight = 16.sp, maxLines = lines, overflow = TextOverflow.Ellipsis)

/** A part of a screen: its pieces one under another. */
@Composable
private fun Block(space: Int = 10, content: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(space.dp)) { content() }
}

/** A box to tick. */
@Composable
private fun Tick(on: Boolean, action: () -> Unit) {
    Box(Modifier.clickable(onClick = action).padding(top = 2.dp, end = 12.dp, bottom = 10.dp)) {
        Box(Modifier.size(20.dp).clip(RoundedCornerShape(5.dp)).background(if (on) Ink.text else Color.Transparent)
                .border(1.2.dp, if (on) Ink.text else Ink.muted, RoundedCornerShape(5.dp)), contentAlignment = Alignment.Center) {
            if (on) Text("✓", color = Ink.background, fontSize = 13.sp, fontWeight = FontWeight.Bold)
        }
    }
}

/** The files chosen, read into memory with their names. One that cannot be opened is left out and named. */
private fun read(context: Context, uris: List<Uri>, failed: (String) -> Unit): List<Picked> = uris.mapNotNull { uri ->
    var name = uri.lastPathSegment?.substringAfterLast('/') ?: "file.csv"
    var modified: Long? = null
    runCatching {
        context.contentResolver.query(uri, null, null, null, null)?.use { found ->
            if (found.moveToFirst()) {
                found.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let { name = found.getString(it) ?: name }
                found.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED).takeIf { it >= 0 && !found.isNull(it) }
                    ?.let { modified = found.getLong(it).takeIf { at -> at > 0 } }
            }
        }
    }
    val bytes = runCatching { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
    if (bytes == null) {
        failed("$name could not be opened.")
        null
    } else Picked(name, bytes, modified)
}

/** One file chosen elsewhere in the app (a holding's lot details, from its editor), read as the import reads its own. */
fun pickedFile(context: Context, uri: Uri, failed: (String) -> Unit): Picked? = read(context, listOf(uri), failed).firstOrNull()

/** Any kind of file: a CSV is called many things by the apps that hand it over. */
val AnyFile = arrayOf("*/*")

@Composable
fun ImportPage(model: AppModel) {
    val context = LocalContext.current
    val s = remember {
        model.importer ?: ImportState(model).also { made ->
            model.importer = made
            model.lotsRequest?.let { request ->
                model.lotsRequest = null
                made.startFromEditor(request)
            }
        }
    }
    val positions = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) read(context, uris) { s.problem = it }.takeIf { it.size == uris.size }?.let { s.give(it, asTransactions = false) }
    }
    val transactions = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) read(context, uris) { s.problem = it }.takeIf { it.size == uris.size }?.let { s.give(it, asTransactions = true) }
    }
    val lots = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) s.attach(read(context, uris) { s.problem = it })
    }
    // The system's way back is one step back, and out of the import from its first screen. Not while it is writing.
    BackHandler {
        when {
            s.report != null -> s.report = null
            s.stage == Step.Columns -> s.stage = Step.File
            s.stage == Step.Review -> s.stage = Step.Columns
            s.stage == Step.Working -> Unit
            else -> model.closeImport()
        }
    }
    LaunchedEffect(Unit) { if (model.development && s.table == null && s.stage == Step.File) startForDevelopment(context, model, s) }

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 10.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Import from a file", color = Ink.text, fontSize = 20.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, maxLines = 1)
                if (s.report == null && s.forLots && s.stepName.isNotEmpty()) Small(s.stepName, lines = 1)
            }
            if (s.stage != Step.Working) QuietButton(if (s.stage == Step.Done) "Done" else "Cancel") { model.closeImport() }
        }
        Hairline()
        // While the changes are written the panel takes the whole of what is left of the screen (Isaac, 2026-12-08:
        // "now it is a square taking half the screen"), the can in the middle of it.
        if (s.report == null && s.stage == Step.Working) {
            Column(Modifier.fillMaxSize().padding(horizontal = if (Device.wide) 28.dp else 20.dp, vertical = 18.dp).widthIn(max = 760.dp),
                   verticalArrangement = Arrangement.spacedBy(22.dp)) {
                if (!s.forLots) StepTrail(listOf("The file", "The columns", "The changes"), 3)
                // Room between the can, the heading, the bar and the words (Isaac, 2026-12-08: they stood too close).
                Panel(spacing = 0.dp, centred = true, modifier = Modifier.weight(1f)) {
                    CoinDrop(170.dp)
                    Spacer(Modifier.height(34.dp))
                    Text("Importing into ${s.accountName}", color = Ink.text, fontSize = 20.sp, fontFamily = Display,
                         fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
                    Spacer(Modifier.height(26.dp))
                    Headway(s.headway)
                    Spacer(Modifier.height(20.dp))
                    Text(s.progress, color = Ink.muted, fontSize = 14.sp, textAlign = TextAlign.Center, modifier = Modifier.heightIn(min = 40.dp))
                    Spacer(Modifier.height(40.dp))
                }
                s.problem?.let { Words(it, Ink.alert) }
            }
            return@Column
        }
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = if (Device.wide) 28.dp else 20.dp, vertical = 18.dp)
                   .widthIn(max = 760.dp), verticalArrangement = Arrangement.spacedBy(22.dp)) {
            val report = s.report
            if (report != null) {
                ReportStep(s, report)
            } else {
                if (!s.forLots) {
                    StepTrail(listOf("The file", "The columns", "The changes"), when (s.stage) {
                        Step.File -> 0
                        Step.Columns -> 1
                        Step.Review -> 2
                        else -> 3
                    })
                }
                when (s.stage) {
                    Step.File -> Panel { FileStep(model, s, { positions.launch(AnyFile) }, { transactions.launch(AnyFile) }) }
                    Step.Columns -> Panel { ColumnsStep(s) }
                    Step.Review -> Panel { ReviewStep(s) { lots.launch(AnyFile) } }
                    Step.Working -> Unit
                    Step.Done -> Panel(spacing = 14.dp) {
                        BrandMark(72.dp)
                        DoneStep(model, s)
                    }
                }
                s.problem?.let { Words(it, Ink.alert) }
                // A way out for a file the import does not read: a copy with nothing of the user's in it, shown
                // first, which they send themselves.
                if (s.givenFiles.isNotEmpty() && s.stage in listOf(Step.File, Step.Columns, Step.Review)) {
                    Aside("Not reading your file right?", strong = false) { s.makeReport(context.cacheDir) }
                }
            }
            Spacer(Modifier.height(30.dp))
        }
    }
}

// MARK: 1. The account and the files

@Composable
private fun FileStep(model: AppModel, s: ImportState, choosePositions: () -> Unit, chooseTransactions: () -> Unit) {
    val context = LocalContext.current
    val view = s.view
    Words("Download the account's positions from your broker as CSV, its transactions, or both. The files are read on this device, and only what you agree to is written to your spreadsheet.")
    Block {
        Lbl("Which account are the files of?")
        if (view.accounts.isNotEmpty()) Chips {
            for (known in view.accounts) {
                val kept = view.importSetups.any { it.account.equals(known.name, true) }
                Chip(known.name + if (kept) "  ·  set up" else "", s.account == known.name) {
                    s.account = known.name
                    s.newAccount = ""
                }
            }
        }
        Field("", s.newAccount, if (view.accounts.isEmpty()) "Its name, such as Brokerage" else "Or a new account's name") {
            s.newAccount = it
            if (it.isNotEmpty()) s.account = ""
        }
    }
    val boxes: @Composable (Modifier) -> Unit = { each ->
        FileBox("Positions", if (s.positionsName.isEmpty() || s.bankInTransactions) emptyList() else listOf(s.positionsName),
                "What the account holds today.", each, choosePositions)
        FileBox("Transactions", s.activityNames + if (s.bankInTransactions && s.positionsName.isNotEmpty()) listOf(s.positionsName) else emptyList(),
                "Every purchase and sale: the dates and costs of each lot.", each, chooseTransactions)
    }
    if (Device.wide) Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) { boxes(Modifier.weight(1f)) }
    else Block(14) { boxes(Modifier.fillMaxWidth()) }
    if (s.accountsFound.size > 1) Block(8) {
        Lbl("These files have rows of ${s.accountsFound.size} accounts. Which one is this?")
        Chips { for (name in s.accountsFound) Chip(name, s.pickedAccount == name) { s.pick(name) } }
        Small("Only its rows are read. Import the others one at a time, each into its own account.", Ink.faint)
    }
    // What to download and what it has been read with: on the site, one tap away.
    Aside("Which file to download", strong = false) {
        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://getcoffeecan.com/import"))) }
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        PrimaryButton("Next: the columns", enabled = s.table != null && s.accountName.isNotEmpty() && !(s.accountsFound.size > 1 && s.pickedAccount == null)) {
            s.stage = Step.Columns
        }
        if (s.table != null) QuietButton("Start again") { s.again() }
    }
}

/** One of the two places a file is given. */
@Composable
private fun FileBox(title: String, given: List<String>, hint: String, modifier: Modifier, choose: () -> Unit) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Lbl(title)
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).border(1.dp, Ink.line, RoundedCornerShape(10.dp)).clickable(onClick = choose)
                   .heightIn(min = 96.dp).padding(horizontal = 14.dp, vertical = 16.dp),
               verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally) {
            if (given.isEmpty()) Text("Choose a file", color = Ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            else for (name in given) Text(name, color = Ink.text, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(if (given.isEmpty()) hint else "Tap to add another", color = Ink.muted, fontSize = 12.sp, textAlign = TextAlign.Center)
        }
    }
}

// MARK: 2. Which column is what

@Composable
private fun ColumnsStep(s: ImportState) {
    val table = s.table ?: return
    val mapping = s.mapping ?: return
    val shown = s.shown ?: (table to mapping)
    Words(if (s.remembered) "Read the way you set it up last time. Check it, and change what is not right."
          else "Each column the app could tell is marked. Tap a column to say what it is; leave the others as Not used.")
    // Which file's table is on the screen, where the import has more than one.
    if (s.otherActivity.isNotEmpty()) Chips {
        val first = when (mapping.kind) { ImportKind.ACTIVITY -> "Transactions"; ImportKind.BALANCE -> "Bank list"; else -> "Positions" }
        Chip(first + " · " + ImportState.rowCount(table, mapping), s.shownActivity == null) {
            s.shownActivity = null
            s.column = null
        }
        s.otherActivity.forEachIndexed { at, other ->
            Chip("Transactions · " + ImportState.rowCount(other.table, other.mapping), s.shownActivity == at) {
                s.shownActivity = at
                s.column = null
            }
        }
    }
    Grid(s, shown.first, shown.second)
    s.column?.let { column ->
        Block {
            Lbl("Column ${column + 1}" + (s.heading(column).let { if (it.isEmpty()) "" else ", $it" }) + ", is")
            Chips {
                Chip("Not used", s.use(column) == null) { s.assign(null, column) }
                for (field in importFields(shown.second.kind)) Chip(ImportState.fieldName(field), s.use(column) == field) { s.assign(field, column) }
            }
        }
    }
    if (s.shownActivity == null && mapping.kind != ImportKind.BALANCE && mapping.columns.none { it.field == ImportField.SYMBOL || it.field == ImportField.NAME }) {
        // A file of one holding's lots has no column for what it is: the user says.
        Block {
            Lbl(if (mapping.kind == ImportKind.ACTIVITY) "No column says what each row is of. These transactions are all of"
                else "No column says what each row is. The whole file is the lots of")
            Chips {
                for (holding in s.view.holdings.filter { held -> held.lots.any { it.account.equals(s.accountName, true) } }) {
                    Chip(holding.key, (mapping.subject ?: "").equals(holding.key, true)) { s.mapping = s.mapping?.copy(subject = holding.key) }
                }
            }
            Field("", mapping.subject ?: "", "Its symbol", Modifier.width(180.dp), Typing.Code) { typed -> s.mapping = s.mapping?.copy(subject = typed.ifEmpty { null }) }
        }
    }
    WordsAsked(s)
    s.dateDoubt?.let { doubt ->
        // Before anything is read by a guess: which is the month.
        Block(8) {
            Lbl("The dates in this file can be read two ways. $doubt is")
            Chips {
                Chip(ImportState.spelled(doubt, dayFirst = false), false) { s.settleDates(false) }
                Chip(ImportState.spelled(doubt, dayFirst = true), false) { s.settleDates(true) }
            }
        }
    }
    val found = remember(table, mapping, s.otherActivity, s.accountName, s.view) { s.reading(table, mapping) }
    NamesAsked(s, found)
    for (text in found.problems) Words(text, Ink.alert)
    if (found.problems.isEmpty()) {
        Words(ImportState.summary(found, mapping.kind))
        // Which rows, and why: a count alone leaves the user to wonder.
        LeftOut(found.skipped)
    }
    // What is rarely wrong, out of the way until it is asked for or is needed.
    val needed = found.problems.isNotEmpty() || table.header == null
    val open = s.moreOptions || needed
    Text("More about how the file is read  " + if (open) "⌃" else "⌄", color = Ink.muted, fontSize = 13.sp, fontWeight = FontWeight.Medium,
         modifier = Modifier.clickable(enabled = !needed) { s.moreOptions = !s.moreOptions }.padding(vertical = 4.dp))
    if (open) {
        Block {
            Lbl("The file is")
            Chips {
                Chip("What an account holds", mapping.kind == ImportKind.HOLDINGS) { s.setKind(ImportKind.HOLDINGS) }
                Chip("Transactions", mapping.kind == ImportKind.ACTIVITY) { s.setKind(ImportKind.ACTIVITY) }
                Chip("A bank's list with a balance", mapping.kind == ImportKind.BALANCE) { s.setKind(ImportKind.BALANCE) }
            }
        }
        Block {
            Lbl("Headings")
            Chips {
                Chip("None", mapping.header == null) { s.setHeader(null) }
                for (row in 0 until minOf(table.rows.size, 8)) {
                    if (table.rows[row].size > 1) Chip("Row ${row + 1}", mapping.header == row.toUInt()) { s.setHeader(row.toUInt()) }
                }
            }
        }
        if (s.dated(mapping)) Block {
            Lbl("A date like 03/04/2026 is")
            Chips {
                Chip("Told from the file", mapping.dayFirst == null) { s.mapping = s.mapping?.copy(dayFirst = null) }
                Chip("March 4", mapping.dayFirst == false) { s.mapping = s.mapping?.copy(dayFirst = false) }
                Chip("3 April", mapping.dayFirst == true) { s.mapping = s.mapping?.copy(dayFirst = true) }
            }
        }
        Block {
            Lbl("Figures are written")
            Chips {
                Chip("Either way", mapping.decimalComma == null) { s.mapping = s.mapping?.copy(decimalComma = null) }
                Chip("1,234.56", mapping.decimalComma == false) { s.mapping = s.mapping?.copy(decimalComma = false) }
                Chip("1.234,56", mapping.decimalComma == true) { s.mapping = s.mapping?.copy(decimalComma = true) }
            }
        }
        Field("The file is of (year-month-day)", s.statement, "2026-12-04", Modifier.width(220.dp)) { s.statement = it }
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        QuietButton("Back") { s.stage = Step.File }
        PrimaryButton("Next: what would change",
                      enabled = found.problems.isEmpty() && runCatching { java.time.LocalDate.parse(s.statement.trim()) }.isSuccess && s.dateDoubt == null) {
            s.review(found)
        }
    }
}

/** The file as a table: what each column is taken for above it, and every row in a box that scrolls. */
@Composable
private fun Grid(s: ImportState, table: ImportTable, mapping: ImportMapping) {
    val width = 132.dp
    val columns = table.columns.toInt()
    val first = mapping.header?.toInt() ?: 0
    val rows = remember(table, first) { table.rows.withIndex().filter { it.index >= first && it.value.isNotEmpty() }.take(2000) }
    Column(Modifier.horizontalScroll(rememberScrollState())) {
        Row(Modifier.padding(bottom = 8.dp)) {
            for (index in 0 until columns) {
                val field = s.use(index)
                val picked = s.column == index
                Box(Modifier.width(width).padding(end = 8.dp)) {
                    Text(field?.let(ImportState::fieldName) ?: "Not used", color = if (field == null) Ink.faint else Ink.text, fontSize = 12.sp,
                         fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                         modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(6.dp)).background(if (picked) Ink.surface else Color.Transparent)
                             .border(1.dp, if (picked) Ink.text else Ink.line, RoundedCornerShape(6.dp)).clickable { s.column = index }
                             .padding(horizontal = 8.dp, vertical = 8.dp))
                }
            }
        }
        LazyColumn(Modifier.width(width * columns).height(minOf(rows.size * 29, 300).dp)) {
            items(rows) { (index, row) ->
                Row {
                    for (at in 0 until columns) {
                        Text(row.getOrNull(at) ?: "", color = if (s.use(at) == null) Ink.faint else Ink.text, fontSize = 12.sp,
                             fontWeight = if (index.toUInt() == mapping.header) FontWeight.SemiBold else FontWeight.Normal,
                             maxLines = 1, overflow = TextOverflow.Ellipsis,
                             modifier = Modifier.width(width).padding(end = 12.dp, top = 6.dp, bottom = 6.dp))
                    }
                }
                Hairline()
            }
        }
    }
}

/** The rows of the file that were not taken, each with its row number and the reason. */
@Composable
private fun LeftOut(skipped: List<SkippedRow>) {
    if (skipped.isEmpty()) return
    Block(4) {
        Small("Left out of the file")
        for (row in skipped.take(40)) Small("Row ${row.line}, ${row.reason}: ${row.text}", Ink.faint, lines = 1)
        if (skipped.size > 40) Small("and ${skipped.size - 40} more", Ink.faint)
    }
}

/** The words of the transactions the app does not know, each with what it could mean. */
@Composable
private fun WordsAsked(s: ImportState) {
    val words = remember(s.table, s.mapping, s.otherActivity) { s.wordsFound() }
    if (words.isEmpty()) return
    Block {
        // Said plainly and without alarm: which file it is about, a row to know the word by, and that leaving it is allowed.
        Lbl("In the transactions, a word the app does not know")
        Words("Its rows are left out unless you say what it is. That is fine for anything that is not a purchase, a sale or income.")
        for (found in words) Block(6) {
            Text("${found.shown}, ${found.rows} row${if (found.rows == 1u) "" else "s"}", color = Ink.text, fontSize = 13.sp, fontWeight = FontWeight.Medium)
            if (found.example.isNotEmpty()) Small("as in: " + found.example, lines = 1)
            Chips { for ((means, title) in ImportState.meanings) Chip(title, found.means == means) { s.say(found.word, means) } }
        }
    }
}

/** What the files name and give no symbol for: it goes by its name unless a symbol is given. */
@Composable
private fun NamesAsked(s: ImportState, found: ImportExtract) {
    val given = s.mapping?.aliases ?: emptyList()
    // Cash has no symbol to give: nothing is said of it.
    val names = found.positions.filter { it.symbol.isEmpty() && it.name.isNotEmpty() && !s.isCash(it) }.map { it.name }.toSortedSet().take(12)
    if (names.isEmpty() && given.isEmpty()) return
    Block(6) {
        for (name in names) {
            Small("$name has no symbol, so it goes by its name.")
            val typed = s.aliasText[name]
            if (typed == null) Aside("Give it a symbol", strong = false) { s.aliasText = s.aliasText + (name to "") }
            else Row(verticalAlignment = Alignment.CenterVertically) {
                Field("", typed, "Symbol", Modifier.width(150.dp), Typing.Code) { s.aliasText = s.aliasText + (name to it) }
                if (typed.isNotBlank()) QuietButton("Use", strong = true) { s.giveSymbol(name) }
                QuietButton("Leave it") { s.aliasText = s.aliasText - name }
            }
        }
        for (alias in given) Row(verticalAlignment = Alignment.CenterVertically) {
            Small("${alias.from} goes by ${alias.to}")
            QuietButton("Undo") { s.dropSymbol(alias.from) }
        }
    }
}

// MARK: 3. What would change

@Composable
private fun ReviewStep(s: ImportState, chooseLots: () -> Unit) {
    val changes = s.proposals.indices.filter { s.proposals[it].change != ImportChange.SAME }
    val same = s.proposals.size - changes.size
    if (s.mapping?.kind == ImportKind.BALANCE) BalanceTarget(s)
    Words(if (changes.isEmpty()) "The file and the app agree: there is nothing to change in ${s.accountName}."
          else "This is what taking the file would change in ${s.accountName}. Untick what you do not want. Anything that would remove or reduce a holding starts unticked.")
    if (s.waiting.isNotEmpty()) {
        // Said where the list is, and each holding joins the list as Google answers for it.
        Lbl("Checking symbols with Google: ${s.waiting.size} to go. Each holding appears here once it is checked.")
    }
    Column {
        Hairline()
        for (index in changes) if (index !in s.waiting) {
            ChangeRow(s, index)
            Hairline()
        }
    }
    if (same > 0) Words("$same the same in both.")
    // What is asked about the whole list waits until the list is whole.
    if (s.waiting.isEmpty()) {
        UndatedBox(s, chooseLots)
        val warnings = (s.extract?.notes ?: emptyList()).filter { it.contains("more than the") }
        if (warnings.isNotEmpty()) Block(4) { for (line in warnings) Small(line, Ink.alert) }
        IncomeBox(s)
    }
    LeftOut(s.extract?.skipped ?: emptyList())
    val paying = if (s.withIncome) s.incomeNew().size else 0
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        QuietButton("Back") { s.stage = Step.Columns }
        PrimaryButton(when {
            s.asking > 0 -> "Checking symbols"
            s.ticked.isNotEmpty() -> "Take ${s.ticked.size} change${if (s.ticked.size == 1) "" else "s"}"
            paying > 0 -> "Record the income"
            else -> "Nothing to take"
        }, enabled = !(s.ticked.isEmpty() && paying == 0) && s.asking == 0) { s.take() }
    }
    if (changes.isEmpty()) Aside("Keep this setup and finish") { s.finish() }
}

/** For a bank's balance: which holding it is the balance of. */
@Composable
private fun BalanceTarget(s: ImportState) {
    val own = s.balanceHoldings()
    Block {
        Lbl("The balance is of")
        if (own.isNotEmpty()) Chips {
            for (holding in own) Chip(holding.name.ifEmpty { holding.key }, s.balanceOf == holding.key) {
                s.balanceOf = holding.key
                s.newBalanceName = ""
                s.reviewAgain()
            }
        }
        Field("", s.newBalanceName, if (own.isEmpty()) "A name for it, such as Everyday checking" else "Or a new one's name") { s.newBalanceName = it }
        if (s.newBalanceName.isNotBlank()) Aside("Use this name") {
            s.balanceOf = ""
            s.reviewAgain()
        }
        if (s.balanceOf.isEmpty()) Chips {
            for (kind in listOf("Checking", "Savings")) Chip(kind, s.bankKind == kind) {
                s.bankKind = kind
                s.reviewAgain()
            }
        }
    }
}

/** One change: what it is, its lots, and for a new holding what it comes in as. */
@Composable
private fun ChangeRow(s: ImportState, index: Int) {
    val proposal = s.proposals[index]
    val on = index in s.ticked
    val row = s.rowOf(proposal)
    Row(Modifier.fillMaxWidth().padding(vertical = 12.dp), verticalAlignment = Alignment.Top) {
        Tick(on) { s.ticked = if (on) s.ticked - index else s.ticked + index }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Text(proposal.title, color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Words(ImportState.words(proposal))
            // The lots, where the files have them: each can be checked before it is taken.
            for (lot in s.lotsOf(proposal)) Small(lot)
            // In red only what waits to be agreed to; the rest is said plainly.
            if (proposal.caution.isNotEmpty()) Small(proposal.caution, if (proposal.confirm) Ink.alert else Ink.muted)
            if (proposal.change == ImportChange.ADD && row != null && s.positionsTable == null && s.mapping?.kind == ImportKind.ACTIVITY && row.quantity != null) {
                // Transactions alone do not say how much is held now: what they come to, for the user to put right.
                val key = ImportState.key(row)
                val sum = (s.extract?.positions ?: emptyList()).filter { ImportState.key(it) == key }.mapNotNull { it.quantity }.sum()
                val typed = s.heldText[key]
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Small("Held now")
                    Field("", typed ?: ImportState.plain(sum), ImportState.plain(sum), Modifier.width(130.dp), Typing.Number) { s.heldText = s.heldText + (key to it) }
                    if (typed != null && typed.replace(",", "").toDoubleOrNull() != sum) QuietButton("Use", strong = true) { s.sayHeld(key) }
                    else if (s.hints[key.uppercase()]?.quantity == sum) Small("as the file says", Ink.faint)
                }
            }
            val chosen = s.kindOf(proposal)
            if (proposal.change == ImportChange.ADD && row != null && chosen != null) ComesInAs(s, index, row, chosen)
            // A bond's or a deposit's terms: for a new one of that kind, and for one the app has that the file knows better.
            if (row != null && proposal.change != ImportChange.GONE &&
                (if (proposal.change == ImportChange.ADD) chosen == ImportPreset.BOND || chosen == ImportPreset.DEPOSIT else row.bond)) {
                BondLine(s, row)
            }
            if (proposal.change == ImportChange.ADD && row != null) {
                val said = s.presets[ImportState.key(row)]
                if (row.symbol.isEmpty()) {
                    // To be followed by a symbol the file does not give: asked for here.
                    if (ImportState.followed(said)) SymbolFix(s, row)
                } else {
                    val known = s.answered[row.symbol]
                    if (ImportState.followed(chosen) && known == null && s.asking > 0) Small("Asking Google whether it has a price for this", Ink.faint)
                    // Not Google's symbol for it: the user may know the right one.
                    else if (known == false && (chosen == ImportPreset.PLAIN || ImportState.followed(said))) SymbolFix(s, row)
                }
            }
        }
    }
}

/** What kind of holding a new one comes in as: the app's guess, to be changed with a tap. */
@Composable
private fun ComesInAs(s: ImportState, index: Int, row: FileRow, chosen: ImportPreset) {
    val key = ImportState.key(row)
    val open = s.choosingKind == index
    Block(6) {
        Row(Modifier.clickable { s.choosingKind = if (open) null else index }.padding(top = 2.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Small("Comes in as")
            Text(ImportState.presetName(chosen) + if (open) "  ⌃" else "  ⌄", color = Ink.text, fontSize = 12.sp, fontWeight = FontWeight.Medium,
                 modifier = Modifier.clip(RoundedCornerShape(50)).background(Ink.surface).padding(horizontal = 10.dp, vertical = 6.dp))
        }
        if (open) {
            Chips {
                for (kind in ImportState.kinds(row)) Chip(ImportState.presetName(kind), kind == chosen) {
                    s.presets = s.presets + (key to kind)
                    s.choosingKind = null
                    // Followed by its symbol, and Google not yet asked about it: asked now.
                    if (ImportState.followed(kind) && row.symbol.isNotEmpty() && s.answered[row.symbol] == null) s.ask(row.symbol)
                }
            }
            // What it is: the asset types in use and the common ones, to pick with a tap, or free text.
            Small("Asset type")
            Chips {
                for (type in s.assetTypeChoices()) Chip(type, (s.assetTypes[key] ?: "").equals(type, true)) { s.assetTypes = s.assetTypes + (key to type) }
            }
            Field("", s.assetTypes[key] ?: "", "As its kind gives, or your own word") { s.assetTypes = s.assetTypes + (key to it) }
        } else s.assetTypes[key]?.trim()?.takeIf { it.isNotEmpty() }?.let { Small("Asset type: $it") }
    }
}

/** For a row whose symbol Google has no price for: why, and a place to type the one Google knows it by. */
@Composable
private fun SymbolFix(s: ImportState, row: FileRow) {
    val key = ImportState.key(row)
    Block(6) {
        Small(if (row.symbol.isEmpty()) "The file gives no symbol for it. With its symbol on Google Finance its price is followed; until then it comes in as a plain value at the file's price."
              else "Google Finance has no price for ${row.symbol}, so it comes in as a plain value at the file's price. If it trades outside the US, Google wants its exchange first, as in LON:VOD.")
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Field("", s.symbolText[key] ?: "", "Its symbol on Google Finance", Modifier.weight(1f), Typing.Code) { s.symbolText = s.symbolText + (key to it) }
            if ((s.symbolText[key] ?: "").isNotBlank() && s.asking == 0) QuietButton("Look up", strong = true) { s.lookUp(row) }
        }
        s.symbolNote[key]?.let { Small(it, Ink.alert) }
    }
}

/** A bond's terms on its row: what its description gave, to be corrected or filled in. */
@Composable
private fun BondLine(s: ImportState, row: FileRow) {
    val key = ImportState.key(row)
    val typed = s.bondText[key] ?: ImportState.BondText(row.maturity?.let(Dates::show) ?: "", row.coupon?.let { Format.open(it, 4) } ?: "")
    Block(6) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Small("Matures")
            Field("", typed.maturity, Dates.show("2030-05-15"), Modifier.width(140.dp), Typing.Date) { s.bondText = s.bondText + (key to typed.copy(maturity = it)) }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Small("Coupon")
            Field("", typed.coupon, "none", Modifier.width(90.dp), Typing.Number) { s.bondText = s.bondText + (key to typed.copy(coupon = it)) }
            Small("% a year")
            if (s.bondText[key] != null) QuietButton("Use", strong = true) { s.sayTerms(key) }
        }
        if (row.maturity == null && s.bondText[key] == null) Small("Without a date it comes in as a plain value.", Ink.faint)
    }
}

/** One ask for every holding that came in without its days: type the lots, give lot details files, or leave it. */
@Composable
private fun UndatedBox(s: ImportState, chooseLots: () -> Unit) {
    val undated = if (s.forLots) emptyList() else s.undated()
    if (undated.isEmpty() && s.attached.isEmpty() && s.entered.isEmpty()) return
    Block(12) {
        Lbl("Without a date of purchase")
        Words("These come in as one lot with no date, and stay out of returns until their lots are known. Type them here, give lot details files, or leave it: lots can be added later from each holding's page.")
        for (holding in undated) Block(6) {
            Text(holding.symbol + if (holding.name.isEmpty()) "" else " · " + holding.name, color = Ink.text, fontSize = 13.sp,
                 fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Small("${ImportState.plain(holding.quantity)} without a date", Ink.alert)
            val rows = s.drafts[holding.symbol]
            if (rows == null) Aside("Type its lots") { s.drafts = s.drafts + (holding.symbol to listOf(ImportState.Draft())) }
            else {
                rows.forEachIndexed { at, row ->
                    Field("", row.date, "Bought, as " + Dates.show("2021-03-15"), typing = Typing.Date) { typed -> s.draft(holding.symbol, at) { it.copy(date = typed) } }
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Field("", row.quantity, "Quantity", Modifier.weight(1f), Typing.Number) { typed -> s.draft(holding.symbol, at) { it.copy(quantity = typed) } }
                        Field("", row.cost, "Cost in all", Modifier.weight(1f), Typing.Number) { typed -> s.draft(holding.symbol, at) { it.copy(cost = typed) } }
                    }
                }
                Row(Modifier.offset(x = (-10).dp)) {
                    QuietButton("Another lot") { s.drafts = s.drafts + (holding.symbol to rows + ImportState.Draft()) }
                    QuietButton("Use these", strong = true) { s.useDrafts(holding.symbol) }
                    QuietButton("Leave it") {
                        s.drafts = s.drafts - holding.symbol
                        s.draftNote = s.draftNote - holding.symbol
                    }
                }
            }
            s.draftNote[holding.symbol]?.let { Small(it, Ink.alert) }
        }
        LotsBox(s, undated.map { it.symbol }, chooseLots)
    }
}

/** Where to give lot details, and what each file given came to. */
@Composable
private fun LotsBox(s: ImportState, unplaced: List<String>, chooseLots: () -> Unit) {
    Text("Or choose lot details files", color = Ink.text, fontSize = 13.sp, fontWeight = FontWeight.Medium, textAlign = TextAlign.Center,
         modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).border(1.dp, Ink.line, RoundedCornerShape(10.dp))
             .clickable(onClick = chooseLots).padding(vertical = 18.dp))
    s.attached.forEachIndexed { index, file ->
        Block(6) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) { Small(file.name, Ink.text, lines = 1) }
                // A file given by mistake is taken back out without starting over.
                QuietButton("Remove") {
                    s.attached = s.attached.filterIndexed { at, _ -> at != index }
                    s.settleChanges()
                }
            }
            if (file.note.isNotEmpty()) Small(file.note, if (file.used) Ink.muted else if (file.asks.isEmpty()) Ink.alert else Ink.text)
            // Lots that could be ones the transactions already gave, or more bought the same day: asked, not guessed.
            for (symbol in file.asks) {
                Small("Are those", Ink.text)
                Chips {
                    Chip("The same lots: skip them", false) {
                        s.lotsSaid = s.lotsSaid + (symbol to LotsReading.WITH_KNOWN)
                        s.settleChanges()
                    }
                    Chip("More lots: add them all", false) {
                        s.lotsSaid = s.lotsSaid + (symbol to LotsReading.ONLY_MISSING)
                        s.settleChanges()
                    }
                }
            }
            file.doubt?.let { doubt ->
                // Asked once: the answer goes for every file given here.
                Small("$doubt is", if (s.saidDayFirst == null) Ink.text else Ink.muted)
                Chips {
                    Chip(ImportState.spelled(doubt, dayFirst = false), s.saidDayFirst == false) { s.sayDayFirst(false) }
                    Chip(ImportState.spelled(doubt, dayFirst = true), s.saidDayFirst == true) { s.sayDayFirst(true) }
                }
            }
            if (!file.used && file.asks.isEmpty() && (file.doubt == null || s.saidDayFirst != null) && file.file != null && file.preview.isNotEmpty()) {
                // Not placed: its first lines to know it by, and the holdings it could be the lots of.
                Column(Modifier.horizontalScroll(rememberScrollState())) {
                    for (line in file.preview) Text(line, color = Ink.faint, fontSize = 11.sp, fontFamily = FontFamily.Monospace, maxLines = 1, softWrap = false)
                }
                if (unplaced.isNotEmpty()) {
                    Small("It is the lots of")
                    Chips { for (symbol in unplaced) Chip(symbol, false) { s.assignLots(index, symbol) } }
                }
            }
        }
    }
}

/** The dividends and interest the transactions list, as one thing to take or leave. */
@Composable
private fun IncomeBox(s: ImportState) {
    // Only what is new (Isaac, 2026-12-08): what is recorded already, or has nowhere to go, is not listed.
    if (s.incomeNew().isEmpty()) return
    Row(verticalAlignment = Alignment.Top) {
        Tick(s.withIncome) { s.withIncome = !s.withIncome }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val found = s.incomeSeen
            val lines = s.incomeNew()
            val adding = lines
            Lbl("Income: ${adding.size} payment${if (adding.size == 1) "" else "s"} of dividends and interest to record, ${Format.cents(adding.sumOf { it.amount })} in all")
            // Each payment, holding by holding (Isaac, 2026-12-08: one line for all of them had to be taken on faith).
            if (lines.isNotEmpty()) {
                val titles = (adding + lines).map { it.title }.distinct()
                Column(
                    Modifier.fillMaxWidth().heightIn(max = 260.dp).border(1.dp, Ink.line, RoundedCornerShape(8.dp))
                        .verticalScroll(rememberScrollState()).padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    for (title in titles) {
                        val own = lines.filter { it.title == title }.sortedByDescending { it.date }
                        val estimate = found?.holdings?.firstOrNull { it.title == title }?.let { h ->
                            h.dividend?.let { "sets its estimate: ${Format.cents(it)} a unit a year" }
                                ?: h.yieldPct?.let { "sets its estimate: ${Format.open(it, 2)}% a year" }
                        }
                        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            Text(title, color = Ink.text, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                            if (estimate != null) Text(estimate, color = Ink.muted, fontSize = 12.sp)
                            for (line in own) {
                                val counts = line.fate == ImportPaidFate.ADDED || line.fate == ImportPaidFate.WITH_ITS_HOLDING
                                val word = when (line.fate) {
                                    // One whose holding this import brings in is recorded like any other, once the holding is there.
                                    ImportPaidFate.ADDED, ImportPaidFate.WITH_ITS_HOLDING -> ""
                                    ImportPaidFate.RECORDED -> "recorded"
                                    ImportPaidFate.LEFT_OUT -> "left out"
                                }
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Text(Dates.show(line.date), color = Ink.text, fontSize = 13.sp, modifier = Modifier.width(92.dp))
                                    Text(listOf(line.kind, word).filter { it.isNotEmpty() }.joinToString(", "), color = Ink.muted, fontSize = 13.sp, maxLines = 1, modifier = Modifier.weight(1f))
                                    Text(Format.cents(line.amount), color = if (counts) Ink.text else Ink.muted, fontSize = 13.sp)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// MARK: 4. After the changes

@Composable
private fun DoneStep(model: AppModel, s: ImportState) {
    // One line for what was done: the changes, the payments, or both.
    val said = listOfNotNull(
        if (s.taken == 0) null else "${s.taken} change${if (s.taken == 1) "" else "s"} made",
        if (s.recordedPayments == 0) null else "${s.recordedPayments} payment${if (s.recordedPayments == 1) "" else "s"} of income recorded",
    ).joinToString(" and ")
    Text(if (said.isEmpty()) "Nothing was changed." else "$said in ${s.accountName}.", color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.Medium)
    Words("The next file with the same columns for this account will be read the same way.")
    val mapping = s.mapping
    if (mapping?.kind == ImportKind.HOLDINGS && mapping.columns.any { it.field == ImportField.SYMBOL || it.field == ImportField.NAME } &&
        s.lotsMissing() && s.activity.isEmpty()) {
        // After positions that came without their days: a second step, for those who want it.
        Block(8) {
            Lbl("Next, if you want it: the transactions")
            Words("Some holdings came in without a date of purchase. Import the account again with its transactions beside the positions, and each holding gets the dates and costs of its purchases.")
            Aside("Import with transactions") { s.again() }
        }
    }
    // Another account's files, or more of this one's: the first screen comes up with this account picked.
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        PrimaryButton("Done") { model.closeImport() }
        QuietButton("Import more files", strong = true) { s.again() }
    }
}

// MARK: A file the import does not read

@Composable
private fun ReportStep(s: ImportState, files: List<ImportState.Scrubbed>) {
    val context = LocalContext.current
    Text("Send us how the file is laid out", color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.Medium)
    Words("These are copies with every name, symbol, account and figure replaced. Headings, dates and the words for what each row did are as they were. Look through them: nothing leaves this device unless you send it.")
    for (file in files) Block(6) {
        Lbl(file.name)
        Small(file.about, Ink.faint)
        Box(Modifier.fillMaxWidth().height(minOf(file.lines.size * 16 + 24, if (files.size > 1) 170 else 300).dp)
                .border(1.dp, Ink.line, RoundedCornerShape(8.dp)).horizontalScroll(rememberScrollState())) {
            LazyColumn(Modifier.width(2400.dp).padding(10.dp)) {
                items(file.lines) { line ->
                    Text(line.ifEmpty { " " }, color = Ink.text, fontSize = 11.sp, fontFamily = FontFamily.Monospace, maxLines = 1, softWrap = false)
                }
            }
        }
    }
    if (s.reportNote.isNotEmpty()) Words(s.reportNote)
    val copies = files.mapNotNull { it.file }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        PrimaryButton("Write the email", enabled = copies.isNotEmpty()) {
            s.reportNote = runCatching {
                mail(context, copies, s.reportWords())
                "Pick your mail app: the message is addressed to support@getcoffeecan.com with the copies attached. Say what went wrong, and send it when you are ready."
            }.getOrElse { "The copies could not be handed over: ${it.message}" }
        }
        QuietButton("Back") { s.report = null }
    }
}

/** Hands the copies to the system's share sheet as a message to support. Sending it is the user's to do. */
private fun mail(context: Context, files: List<File>, words: String) {
    val uris = ArrayList(files.map { FileProvider.getUriForFile(context, "${context.packageName}.export", it) })
    val send = if (uris.size == 1) Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, uris[0])
    else Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
    send.type = "text/csv"
    send.putExtra(Intent.EXTRA_EMAIL, arrayOf("support@getcoffeecan.com"))
    send.putExtra(Intent.EXTRA_SUBJECT, "A file the import does not read")
    send.putExtra(Intent.EXTRA_TEXT, words)
    send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    context.startActivity(Intent.createChooser(send, "Send to support").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}

/**
 * A development run can open on files and a stage, for a look at the screens. The files are in the app's
 * files/import-dev folder (pushed there by hand):
 * PRESET="import=positions.csv,tx:transactions.csv;import_account=Name;import_stage=columns|review;import_lots=a.csv;import_report=1"
 * Nothing is ever taken from here.
 */
private fun startForDevelopment(context: Context, model: AppModel, s: ImportState) {
    val folder = File(context.filesDir, "import-dev")
    fun files(names: String) = names.split(",").filter { it.isNotBlank() }.mapNotNull { name ->
        File(folder, name.trim()).takeIf { it.isFile }?.let { Picked(it.name, it.readBytes(), it.lastModified()) }
    }
    val asked = model.preset["import"] ?: return
    // import_lots_of=KEY: the file as a holding's lot details chosen from its editor, in the account named.
    model.preset["import_lots_of"]?.let { key ->
        files(asked).firstOrNull()?.let { s.startFromEditor(AppModel.LotsRequest(key, model.preset["import_account"], it)) }
        return
    }
    s.newAccount = model.preset["import_account"] ?: ""
    if (s.view.accounts.any { it.name == s.newAccount }) {
        s.account = s.newAccount
        s.newAccount = ""
    }
    val names = asked.split(",").filter { it.isNotBlank() }
    files(names.filter { it.startsWith("tx:") }.joinToString(",") { it.removePrefix("tx:") }).takeIf { it.isNotEmpty() }?.let { s.give(it, asTransactions = true) }
    files(names.filter { !it.startsWith("tx:") }.joinToString(",")).takeIf { it.isNotEmpty() }?.let { s.give(it, asTransactions = false) }
    val table = s.table ?: return
    val mapping = s.mapping ?: return
    s.column = 0
    when (model.preset["import_stage"]) {
        // The screen that stands while the changes are written, with nothing written.
        "working" -> {
            s.progress = "3 of 8: Example Total Market Fund"
            s.headway = 0.35f
            s.stage = Step.Working
        }
        "columns" -> s.stage = Step.Columns
        "review" -> {
            s.review(s.reading(table, mapping))
            model.preset["import_lots"]?.let { s.attach(files(it)) }
        }
    }
    if (model.preset["import_report"] != null && s.givenFiles.isNotEmpty()) s.makeReport(context.cacheDir)
}

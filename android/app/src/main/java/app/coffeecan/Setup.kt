// Before there is a portfolio to show: sign-in, and making or picking the spreadsheet.

package app.coffeecan

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.coffeecan.SpreadsheetRef

/** The logo, for the ground it is on. */
@Composable
fun BrandMark(size: Dp) {
    Image(
        painterResource(if (Appearance.dark) R.drawable.mark_dark else R.drawable.mark_light),
        contentDescription = "Coffee Can",
        modifier = Modifier.size(size),
    )
}

/** A narrow column in the middle of the screen. */
@Composable
private fun Centered(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
        Column(
            Modifier.widthIn(max = 420.dp).verticalScroll(rememberScrollState()),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) { content() }
    }
}

/** What is shown while the app waits: the mark, with the words under it. */
@Composable
fun Loading(text: String) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(22.dp)) {
            BrandMark(160.dp)
            Text(text, color = Ink.muted, fontSize = 15.sp)
        }
    }
}

@Composable
fun SignInScreen(model: AppModel) {
    Centered {
        BrandMark(96.dp)
        Text("Coffee Can", color = Ink.text, fontSize = 30.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.6).sp)
        Text(
            "A private net worth tracker. Everything you enter lives in a spreadsheet in your own Google Drive. There is no Coffee Can server, and we can't see what you own.",
            color = Ink.muted, fontSize = 15.sp, lineHeight = 22.sp, textAlign = TextAlign.Center,
        )
        GoogleButton(waiting = model.stage == Stage.SigningIn) { model.signIn() }
        // A look at the app before giving Google's permission: a made-up portfolio carried in the app.
        if (model.stage == Stage.SignedOut) QuietButton("Look around with sample data", strong = true) { model.openSample() }
        Text(
            "One permission is requested: to use the spreadsheet Coffee Can creates. It cannot see anything else in your Drive.",
            color = Ink.faint, fontSize = 12.sp, lineHeight = 17.sp, textAlign = TextAlign.Center,
        )
        model.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, textAlign = TextAlign.Center) }
    }
}

/** Sign in with Google, as Google's branding guidelines draw it: their dark button, with the "G" in its own colours. */
@Composable
fun GoogleButton(waiting: Boolean, action: () -> Unit) {
    Row(Modifier.clip(RoundedCornerShape(50)).background(androidx.compose.ui.graphics.Color(0xFF131314))
            .border(1.dp, androidx.compose.ui.graphics.Color(0xFF8E918F), RoundedCornerShape(50))
            .clickable(enabled = !waiting, onClick = action).padding(start = 14.dp, end = 18.dp, top = 12.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Image(painterResource(R.drawable.google_g), contentDescription = null, modifier = Modifier.size(20.dp))
        Text(if (waiting) "Waiting for Google" else "Sign in with Google", color = androidx.compose.ui.graphics.Color(0xFFE3E3E3),
             fontSize = 15.sp, fontWeight = FontWeight.Medium)
    }
}

/** What a field takes, which decides the keyboard. */
/** How a field is typed into. `Signed` is a number that may start with "+": the decimal pad has a minus and no plus. */
enum class Typing { Words, Number, Signed, Date, Code }

/** A plain field: a label over a filled box. */
@Composable
fun Field(label: String, text: String, prompt: String = "", modifier: Modifier = Modifier, typing: Typing = Typing.Words,
          focused: ((Boolean) -> Unit)? = null, autofocus: Boolean = false, wrong: Boolean = false, change: (String) -> Unit) {
    // Takes the cursor as it comes on screen, where asked to.
    val cursor = androidx.compose.runtime.remember { androidx.compose.ui.focus.FocusRequester() }
    if (autofocus) androidx.compose.runtime.LaunchedEffect(Unit) { runCatching { cursor.requestFocus() } }
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (label.isNotEmpty()) Eyebrow(label, maxLines = 1)
        Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(Ink.surface)
                // The form was refused over this field: outlined in red until it is put right.
                .then(if (wrong) Modifier.border(1.5.dp, Ink.alert, RoundedCornerShape(8.dp)) else Modifier)
                .padding(start = 12.dp, end = if (typing == Typing.Date) 40.dp else 12.dp, top = 12.dp, bottom = 12.dp)) {
            if (text.isEmpty()) Text(prompt, color = Ink.faint, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                value = text, onValueChange = change, singleLine = true,
                textStyle = TextStyle(color = Ink.text, fontSize = 16.sp),
                cursorBrush = SolidColor(Ink.text),
                keyboardOptions = KeyboardOptions(
                    keyboardType = when (typing) {
                        Typing.Number -> KeyboardType.Decimal
                        Typing.Signed -> KeyboardType.Phone
                        // A date gets the whole keyboard: the number pad has no slash.
                        else -> KeyboardType.Text
                    },
                    capitalization = when (typing) {
                        Typing.Code -> KeyboardCapitalization.Characters
                        Typing.Words -> KeyboardCapitalization.Sentences
                        else -> KeyboardCapitalization.None
                    },
                    autoCorrect = false,
                ),
                modifier = Modifier.fillMaxWidth().focusRequester(cursor).then(if (focused != null) Modifier.onFocusChanged { focused(it.isFocused) } else Modifier),
            )
            if (typing == Typing.Date) DatePick(text, Modifier.align(Alignment.CenterEnd), change)
        }
    }
}

/** A field for a few lines of the user's own words: it grows with what is typed, and keeps its line breaks. */
@Composable
fun NotesField(label: String, text: String, prompt: String = "", limit: Int = Int.MAX_VALUE, change: (String) -> Unit) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (label.isNotEmpty()) Eyebrow(label, maxLines = 1)
        Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(Ink.surface).padding(12.dp)) {
            if (text.isEmpty()) Text(prompt, color = Ink.faint, fontSize = 16.sp, lineHeight = 22.sp)
            BasicTextField(
                value = text, onValueChange = { change(it.take(limit)) }, minLines = 3, maxLines = 12,
                textStyle = TextStyle(color = Ink.text, fontSize = 16.sp, lineHeight = 22.sp),
                cursorBrush = SolidColor(Ink.text),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Text, capitalization = KeyboardCapitalization.Sentences),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

/** The calendar at the end of a date field: picks a day in place of typing it. The field still takes typing and pasting. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun DatePick(text: String, modifier: Modifier, change: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    // Takes a line's height in the box and spills into its padding, so the field stays as tall as the others.
    androidx.compose.material3.Icon(
        androidx.compose.material.icons.Icons.Filled.DateRange, "Pick a date", tint = Ink.muted,
        modifier = modifier.offset(x = 30.dp).size(20.dp).wrapContentSize(unbounded = true).clip(RoundedCornerShape(8.dp)).clickable { open = true }.padding(8.dp).size(18.dp),
    )
    if (!open) return
    val ink = Ink
    val dark = Appearance.dark
    val base = if (dark) androidx.compose.material3.darkColorScheme() else androidx.compose.material3.lightColorScheme()
    val scheme = base.copy(
        primary = ink.text, onPrimary = ink.background, surface = ink.background, onSurface = ink.text, onSurfaceVariant = ink.muted,
        surfaceContainerHigh = ink.background, surfaceTint = ink.background, outline = ink.line, outlineVariant = ink.line,
        secondaryContainer = ink.surface, onSecondaryContainer = ink.text,
    )
    androidx.compose.material3.MaterialTheme(colorScheme = scheme) {
        val start = (Dates.parse(text) ?: java.time.LocalDate.now()).atStartOfDay(java.time.ZoneOffset.UTC).toInstant().toEpochMilli()
        val state = androidx.compose.material3.rememberDatePickerState(initialSelectedDateMillis = start)
        androidx.compose.material3.DatePickerDialog(
            onDismissRequest = { open = false },
            confirmButton = {
                androidx.compose.material3.TextButton(onClick = {
                    state.selectedDateMillis?.let {
                        change(Dates.show(java.time.Instant.ofEpochMilli(it).atZone(java.time.ZoneOffset.UTC).toLocalDate().toString()))
                    }
                    open = false
                }) { Text("Done") }
            },
            dismissButton = { androidx.compose.material3.TextButton(onClick = { open = false }) { Text("Cancel") } },
        ) {
            androidx.compose.material3.DatePicker(state = state, showModeToggle = false, title = null, headline = null)
        }
    }
}

@Composable
fun CreateSpreadsheetScreen(model: AppModel) {
    var title by remember { mutableStateOf("") }
    var currency by remember { mutableStateOf("USD") }
    val common = listOf("USD", "EUR", "GBP", "CAD", "AUD", "CHF", "JPY", "AED", "INR", "SGD")
    Centered {
        BrandMark(72.dp)
        Text("Set up your spreadsheet", color = Ink.text, fontSize = 24.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp)
        Text(
            "Coffee Can will add a spreadsheet to your Google Drive and keep everything there. You can open and edit it in Google Sheets whenever you like.",
            color = Ink.muted, fontSize = 15.sp, lineHeight = 22.sp, textAlign = TextAlign.Center,
        )
        Field("Name", title, prompt = "Coffee Can") { title = it }
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Eyebrow("Show amounts in")
            // Two rows of the common ones; any other can be set later in the app.
            for (row in common.chunked(5)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (code in row) Chip(code, selected = code == currency) { currency = code }
                }
            }
        }
        PrimaryButton(if (model.working) "Creating" else "Create spreadsheet", enabled = !model.working) {
            model.createSpreadsheet(title, currency)
        }
        model.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, textAlign = TextAlign.Center) }
        if (model.canGoBack) {
            QuietButton("Back to your portfolio") { model.backToPortfolio() }
        } else {
            // Somebody joining a household has a spreadsheet already, in another person's Drive: making an empty one first would only be in the way.
            QuietButton("Open one shared with you") { model.openShared() }
            model.sharingProblem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, textAlign = TextAlign.Center) }
            QuietButton("Sign out") { model.signOut() }
        }
    }
}


@Composable
fun Chip(title: String, selected: Boolean, partial: Boolean = false, action: () -> Unit) {
    Text(
        title,
        // Picked, but not the whole of it (an asset type with a subtype left out): outlined, not filled.
        color = if (partial) Ink.text else if (selected) Ink.background else Ink.muted,
        fontSize = 13.sp,
        fontWeight = FontWeight.Medium,
        modifier = Modifier.clip(RoundedCornerShape(50)).background(if (partial) Ink.background else if (selected) Ink.text else Ink.surface)
            .then(if (partial) Modifier.border(1.5.dp, Ink.text, RoundedCornerShape(50)) else Modifier)
            .clickable(onClick = action).padding(horizontal = 12.dp, vertical = 7.dp),
    )
}

@Composable
fun ChooseSpreadsheetScreen(model: AppModel, sheets: List<SpreadsheetRef>) {
    Centered {
        BrandMark(72.dp)
        Text("Which spreadsheet?", color = Ink.text, fontSize = 24.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp)
        Text("These are the Coffee Can spreadsheets in your Google Drive. Each is its own profile.",
             color = Ink.muted, fontSize = 15.sp, lineHeight = 22.sp, textAlign = TextAlign.Center)
        Column(Modifier.fillMaxWidth()) {
            Hairline()
            for (sheet in sheets) {
                Text(
                    sheet.name.ifEmpty { "Untitled" }, color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.Medium,
                    modifier = Modifier.fillMaxWidth().clickable { model.open(sheet) }.padding(vertical = 16.dp),
                )
                Hairline()
            }
        }
        Spacer(Modifier.height(4.dp))
        QuietButton("Sign out") { model.signOut() }
    }
}

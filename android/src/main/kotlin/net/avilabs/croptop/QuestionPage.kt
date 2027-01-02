package net.avilabs.croptop

import android.content.ClipData
import android.content.Intent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import kotlinx.coroutines.delay
import net.avilabs.croptop.core.ReportsPage
import sayso.Reporting

/** The least height that Android asks for in what one touches. */
private val EASY_TO_TOUCH = 48.dp

/** Milliseconds before a report can be sent: the second tap of two quick ones on "Next" would send it unseen. */
private const val LOOK_FIRST = 500L

/** Whether a crash report may be sent, the choice for later ones, and a problem in somebody's own words. */
@Composable
fun QuestionPage(model: Model, page: ReportsPage) {
    val (words, reports) = model.words to model.reports
    val title = when (page) {
        ReportsPage.Settings -> words.settings
        is ReportsPage.Crash -> words.crashTitle
        is ReportsPage.Problem -> words.problemQuestion
        is ReportsPage.CheckProblem -> words.checkTitle
        is ReportsPage.Sent -> words.thanks
        ReportsPage.TooLate -> words.tooLate
    }
    // Each page is a new one, at its start and with nothing of the last one typed into it.
    key(page) {
        Page(title, words.back, reports::closePage) {
            Reading {
                if (model.questions.notSaved) Warning("${words.notKept}. ${words.notKeptText}")
                when (page) {
                    ReportsPage.Settings -> Choices(model)
                    is ReportsPage.Crash -> Crash(model, page.report)
                    is ReportsPage.Problem -> Problem(model, page.text)
                    is ReportsPage.CheckProblem -> {
                        var isSeen by remember { mutableStateOf(false) }
                        LaunchedEffect(Unit) {
                            delay(LOOK_FIRST)
                            isSeen = true
                        }
                        Answers {
                            OutlinedButton(reports::closePage) { Text(words.back) }
                            Button(reports::sendProblem, enabled = isSeen) { Text(words.send) }
                        }
                        WholeReport(model, page.report)
                    }
                    is ReportsPage.Sent -> Sent(model, page)
                    ReportsPage.TooLate -> {
                        Text(words.tooLateText)
                        Button(reports::closePage) { Text(words.done) }
                    }
                }
            }
        }
    }
}

@Composable
private fun Choices(model: Model) {
    val (words, reports) = model.words to model.reports
    Title(words.afterACrash)
    Text(words.reportText)
    Column(Modifier.selectableGroup()) {
        for ((reporting, name) in listOf(Reporting.ASK to words.ask, Reporting.ALWAYS to words.always, Reporting.NEVER to words.never)) {
            val isChosen = model.questions.reporting == reporting
            Row(
                Modifier.fillMaxWidth().heightIn(min = EASY_TO_TOUCH).selectable(isChosen, role = Role.RadioButton) { reports.setReporting(reporting) },
                Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
            ) {
                RadioButton(isChosen, onClick = null)
                Text(name)
            }
        }
    }
    OutlinedButton(reports::reportProblem) { Text(words.reportAProblem) }
}

@Composable
private fun Crash(model: Model, report: String) {
    val (words, reports) = model.words to model.reports
    var note by rememberSaveable { mutableStateOf("") }
    var always by rememberSaveable { mutableStateOf(false) }
    Text(words.crashText)
    Words(model, note, { note = it }, words.note)
    Text(words.noteText, style = MaterialTheme.typography.bodySmall)
    if (model.questions.reporting == Reporting.ALWAYS) {
        Text(words.whyAsked)
    } else {
        Row(
            Modifier.fillMaxWidth().heightIn(min = EASY_TO_TOUCH).toggleable(always, role = Role.Switch) { always = it },
            Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
        ) {
            Text(words.alwaysFromNowOn, Modifier.weight(1f))
            Switch(always, onCheckedChange = null)
        }
    }
    Answers {
        OutlinedButton(reports::closePage) { Text(words.dontSend) }
        Button({ reports.sendCrash(note, always) }) { Text(words.send) }
    }
    WholeReport(model, report)
}

@Composable
private fun Problem(model: Model, before: String) {
    val (words, reports) = model.words to model.reports
    var text by rememberSaveable { mutableStateOf(before) }
    Words(model, text, { text = it }, words.problemQuestion, lines = 5)
    Text(words.problemText)
    Answers {
        OutlinedButton(reports::closePage) { Text(words.back) }
        Button({ reports.checkProblem(text) }, enabled = text.isNotBlank()) { Text(words.next) }
    }
}

@Composable
private fun Sent(model: Model, page: ReportsPage.Sent) {
    val (words, context) = model.words to LocalContext.current
    var hasNoMail by remember { mutableStateOf(false) }
    var isCopied by remember { mutableStateOf(false) }
    Text(words.thanksText)
    ToTheLetter(page.number)
    Column {
        TextButton({ hasNoMail = !context.show(page.mail.toUri(), Intent.ACTION_SENDTO) }) { Text(words.write) }
        if (hasNoMail) Warning(words.noMail)
        TextButton({
            context.copy(model, ClipData.newPlainText(null, page.toCopy), notice = null)
            isCopied = true
        }) { Text(if (isCopied) words.copied else words.copy) }
    }
    Button(model.reports::closePage) { Text(words.done) }
}

@Composable
private fun Words(model: Model, text: String, onChange: (String) -> Unit, label: String, lines: Int = 1) {
    val isTooLong = remember(text) { model.reports.isTooLong(text) }
    OutlinedTextField(
        text, onChange, Modifier.fillMaxWidth(), label = { Text(label) }, minLines = lines, isError = isTooLong,
        supportingText = if (isTooLong) ({ Warning(model.words.tooLong) }) else null,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences),
    )
}

@Composable
private fun WholeReport(model: Model, report: String) {
    Title(model.words.wholeReport)
    Surface(Modifier.fillMaxWidth(), RoundedCornerShape(12.dp), MaterialTheme.colorScheme.surfaceContainer) {
        Column(Modifier.padding(12.dp)) { ToTheLetter(report) }
    }
}

/** What is sent, or a report's number. */
@Composable
private fun ToTheLetter(text: String) = SelectionContainer {
    Text(text, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
}

@Composable
private fun Title(text: String) =
    Text(text, Modifier.semantics { heading() }, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleMedium)

@Composable
private fun Answers(content: @Composable () -> Unit) =
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) { content() }

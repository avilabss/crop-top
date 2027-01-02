package net.avilabs.croptop

import android.content.Context
import android.database.ContentObserver
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.os.BundleCompat
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.avilabs.croptop.core.CropTop
import net.avilabs.croptop.core.Field
import net.avilabs.croptop.core.FieldState
import net.avilabs.croptop.core.FrameView
import net.avilabs.croptop.core.Outcome
import net.avilabs.croptop.core.Reports
import net.avilabs.croptop.core.SettingsState
import net.avilabs.croptop.core.Stage
import net.avilabs.croptop.core.Words
import net.avilabs.croptop.core.offer

/** Something to tell once. [saved] is a picture that can be shown where it lies now. */
class Notice(val text: String, val saved: Uri? = null)

/** The core and what it shows, as Compose wants it. For the main thread only. */
class Model(
    private val context: Context, val core: CropTop, private val memory: Long, val words: Words, val reports: Reports,
    changes: Changes, questions: Changes,
) {
    val offer = offer()
    var state by mutableStateOf(core.state())
        private set

    /** The picture for the frame. */
    var preview by mutableStateOf<ImageBitmap?>(null)
        private set

    /** Where [preview] and its frame are to be drawn now. */
    var view by mutableStateOf(core.frame())
        private set

    /** The core has turned them already, and [preview] is still the old one. */
    private var isTurning = false
    var questions by mutableStateOf(reports.state())
        private set
    val notices = Channel<Notice>(Channel.BUFFERED)

    /** What is typed. The core has the last word: a link fills them in, and a shape can clear one. */
    val fields = Field.entries.associateWith { TextFieldState() }
    private val told = Field.entries.associateWithTo(mutableMapOf()) { "" }

    private val scope = MainScope()
    private var shownPreview = 0u
    private var chosen = emptyList<Uri>()
    private var choice = Choice(context)
    private var isBegun = false

    /** What waits for the answer about a crash, which one of the pictures may have caused. */
    private val waiting = mutableListOf<() -> Unit>()

    init {
        val scale = Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE)
        context.contentResolver.registerContentObserver(scale, false, object : ContentObserver(Handler(Looper.getMainLooper())) {
            override fun onChange(selfChange: Boolean) = followCalm()
        })
        followCalm()
        refresh()
        scope.launch {
            for (change in changes.news) {
                val number = core.state().preview
                if (number != shownPreview) {
                    preview = withContext(Dispatchers.Default) { core.preview()?.toBitmap()?.asImageBitmap() }
                    shownPreview = number
                    isTurning = false
                }
                refresh()
            }
        }
        scope.launch { snapshotFlow { fields.values.map { it.text.toString() } }.collect { refresh() } }
        scope.launch {
            for (change in questions.news) {
                this@Model.questions = reports.state()
                if (!this@Model.questions.asksFirst) waiting.toList().also { waiting.clear() }.forEach { it() }
            }
        }
    }

    /** Whether somebody asked Android for less movement. */
    private fun followCalm() = core.setCalm(Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f)

    /** Tells the core first what was typed, or its older text would take the place of a newer one. */
    private fun refresh() {
        for ((field, typed) in fields) {
            val text = typed.text.toString()
            if (text != told[field]) core.typeText(field, text)
        }
        val now = core.state()
        for ((field, typed) in fields) {
            val text = now.settings.of(field).text
            if (!typed.text.contentEquals(text)) typed.setTextAndPlaceCursorAtEnd(text)
            told[field] = text
        }
        state = now
        show(core.frame())
    }

    fun show(new: FrameView) {
        if (!isTurning) view = new
    }

    fun turn() {
        isTurning = preview != null
        core.turn()
    }

    /**
     * With each new screen. [kept] is what [keep] wrote down, if Android ended the app since. A dialog that was open then can bring its
     * answer right away, so this has to come first.
     */
    fun begin(kept: Bundle?) {
        if (isBegun) return
        isBegun = true
        reports.cameToFront()
        kept?.getString(CHOICE)?.let { choice = Choice(context, it) }
        choice.forgetOthers()
        if (kept == null) return
        chosen = BundleCompat.getParcelableArrayList(kept, PICTURES, Uri::class.java).orEmpty()
        val pictures = choice.pictures(chosen, words.pasted, memory)
        whenAnswered { core.chooseAgain(pictures, kept.getString(CORE).orEmpty()) }
    }

    fun keep(to: Bundle) {
        to.putParcelableArrayList(PICTURES, ArrayList(chosen))
        to.putString(CHOICE, choice.name)
        to.putString(CORE, core.keep())
    }

    fun choose(pictures: List<Uri>) {
        if (pictures.isEmpty()) return
        chosen = pictures
        // Also for the same address, which may have another picture by now.
        choice.isOver = true
        choice = Choice(context)
        choice.forgetOthers()
        val new = choice.pictures(pictures, words.pasted, memory)
        whenAnswered { core.choose(new) }
    }

    private fun whenAnswered(choose: () -> Unit) {
        if (questions.asksFirst) waiting += choose else choose()
    }

    fun pasteLink(text: String) {
        if (!core.openLink(text)) tell(words.noLink)
    }

    fun tell(text: String) {
        notices.trySend(Notice(text))
    }

    /** What can be saved now: the one result, or all that are finished. */
    val savable get() = if (state.isReady) state.results.filter { it.isDone } else emptyList()

    /** Tells how it went. [save] is called beside the main thread, and gives back where the last one is now. */
    fun save(files: List<Finished>, save: (List<Finished>) -> Uri) {
        scope.launch {
            val place = withContext(Dispatchers.IO) { runCatching { save(files) } }
            if (place.isSuccess) show(core.nod())
            notices.trySend(
                when {
                    place.exceptionOrNull() is FileExists -> Notice(words.fileExists)
                    place.isFailure -> Notice(words.notSaved)
                    // No app shows a kind that Android doesn't know.
                    files.size == 1 -> Notice(words.saved, place.getOrNull().takeIf { files[0].isKnown })
                    else -> Notice(words.savedAll.replace("{count}", "${files.size}"))
                },
            )
        }
    }

    /** All of them, to stay for a day whatever changes here. Null, and people are told, if something else is asked for by now. */
    fun finished(results: List<Outcome>): List<Finished>? {
        val files = results.mapNotNull { core.handOut(it.id) }
        if (files.isNotEmpty() && files.size == results.size) return files.map { Finished(context, it) }
        if (results.isNotEmpty()) tell(words.changedMeanwhile)
        return null
    }

    private companion object {
        const val PICTURES = "pictures"
        const val CHOICE = "choice"
        const val CORE = "core"
    }
}

fun SettingsState.of(field: Field): FieldState = when (field) {
    Field.WIDTH -> width
    Field.HEIGHT -> height
    Field.DPI -> dpi
    Field.MIN_SIZE -> min
    Field.MAX_SIZE -> max
}

val Stage.isEmpty get() = this == Stage.EMPTY || this == Stage.OPENING

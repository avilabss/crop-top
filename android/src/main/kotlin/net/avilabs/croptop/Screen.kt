package net.avilabs.croptop

import android.view.KeyEvent
import androidx.activity.compose.PredictiveBackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.OpenMultipleDocuments
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia.ImageOnly
import androidx.compose.foundation.background
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberSliderState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.DragAndDropEvent
import androidx.compose.ui.draganddrop.DragAndDropTarget
import androidx.compose.ui.draganddrop.mimeTypes
import androidx.compose.ui.draganddrop.toAndroidDragEvent
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.receiveAsFlow
import net.avilabs.croptop.core.Outcome
import net.avilabs.croptop.core.Stage

/** From here on, and with more width than height, the settings stand beside the picture. Android's own limit for that. */
private val WIDE = 600.dp

/** Beside the picture: enough for two fields and a unit in a row. */
private val SETTINGS = 380.dp

/** Of a page to read, about 70 letters a line. */
private val READABLE = 600.dp

/** Where to take pictures from. */
class Sources(val photos: () -> Unit, val files: () -> Unit, val clipboard: () -> Unit)

@Composable
fun Screen(model: Model, activity: MainActivity) {
    val picker = rememberLauncherForActivityResult(PickMultipleVisualMedia(), model::choose)
    // For what the picker doesn't show, such as drawings and pictures among other files.
    val files = rememberLauncherForActivityResult(OpenMultipleDocuments(), model::choose)
    val sources = remember(model) {
        Sources({ picker.launch(PickVisualMediaRequest(ImageOnly)) }, { files.launch(arrayOf("image/*")) }, { activity.pastePicture(model) })
    }
    val saving = rememberSaving(model, activity)
    val focus = LocalFocusManager.current
    var page by rememberSaveable { mutableStateOf<String?>(null) }
    val actions = remember(model, saving) {
        // Or the keyboard would be back after the system's dialog, in place of the picture.
        Actions({ focus.clearFocus(); saving(it) }, { results -> model.finished(results)?.let(activity::share) }, { page = LOOK + it.id })
    }
    val snackbars = remember { SnackbarHostState() }
    LaunchedEffect(model) {
        // A newer one takes the place of the last: that a picture couldn't be saved must not wait behind "Saved".
        model.notices.receiveAsFlow().collectLatest { notice ->
            val pressed = snackbars.showSnackbar(notice.text, notice.saved?.let { model.words.showFile }, duration = SnackbarDuration.Long)
            if (pressed == SnackbarResult.ActionPerformed) activity.show(notice.saved!!)
        }
    }

    val questions = model.questions.page
    val result = page?.removePrefix(LOOK)?.toUIntOrNull()?.let { id -> model.state.results.find { it.id == id } }
    val isCovered = questions != null || result != null || page == ABOUT || page == LICENCES
    SideEffect { activity.shortcuts = if (isCovered) emptyList() else shortcuts(model, activity, sources, saving) }
    val messages = @Composable { SnackbarHost(snackbars) }
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        // Under a page, neither a screen reader nor the keyboard gets there.
        val covered = Modifier.focusProperties { onEnter = { cancelFocusChange() } }.focusGroup().clearAndSetSemantics { }
        Box(if (isCovered) covered else Modifier) {
            Main(model, activity, sources, actions, isCovered, { page = it }) { if (result == null) messages() }
        }
        when {
            questions != null -> QuestionPage(model, questions)
            result != null -> ResultPage(model, result, actions, messages) { page = null }
            page == ABOUT -> AboutPage(model, { page = LICENCES }) { page = null }
            page == LICENCES -> LicencesPage(model) { page = ABOUT }
        }
    }
}

const val ABOUT = "about"
const val LICENCES = "licences"

/** Followed by the number of a result. */
private const val LOOK = "look "

private fun shortcuts(model: Model, activity: MainActivity, sources: Sources, save: (List<Outcome>) -> Unit): List<Shortcut> {
    val words = model.words
    return listOf(
        Shortcut(KeyEvent.KEYCODE_O, words.open, sources.files),
        Shortcut(KeyEvent.KEYCODE_S, words.save) { save(model.savable) },
        Shortcut(KeyEvent.KEYCODE_R, words.turn) { model.turn() },
        Shortcut(KeyEvent.KEYCODE_C, words.copyPicture) { model.savable.singleOrNull()?.let { activity.copyPicture(model, it) } },
        Shortcut(KeyEvent.KEYCODE_V, words.pastePicture) { if (activity.canPastePicture()) sources.clipboard() else activity.pasteLink(model) },
    )
}

@Composable
private fun Main(
    model: Model, activity: MainActivity, sources: Sources, actions: Actions, isCovered: Boolean, open: (String) -> Unit,
    isOver: MutableState<Boolean> = remember { mutableStateOf(false) }, messages: @Composable () -> Unit,
) = BoxWithConstraints(Modifier.fillMaxSize().pictureTarget(model, activity, isOver)) {
    val isEmpty = model.state.stage.isEmpty
    val space = WindowInsets.safeDrawing.asPaddingValues()
    // Between the system's bars, or above the keyboard.
    val free = maxHeight - space.calculateTopPadding() - space.calculateBottomPadding()
    val types = WindowInsets.ime.asPaddingValues().calculateBottomPadding() > 0.dp
    val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
    val top = WindowInsets.safeDrawing.only(WindowInsetsSides.Top)

    val density = LocalDensity.current.density.toDouble()
    val picture: @Composable (Modifier) -> Unit = { modifier ->
        // Also while it's empty: how a picture lands in its frame is worked out before the frame is on the screen.
        val tellsRoom = Modifier.onSizeChanged { model.show(model.core.setRoom(it.width / density, it.height / density)) }
        Box(modifier.clip(RoundedCornerShape(12.dp)).then(tellsRoom)) {
            when (model.state.stage) {
                Stage.EMPTY, Stage.OPENING -> EmptyPage(model, activity, sources, isOver, isSeen = !isCovered)
                Stage.ONE -> StageView(model, Modifier.fillMaxSize().background(stageColor))
                Stage.MANY -> ManyResults(model, actions)
            }
            Working(model.state.working, Modifier.align(Alignment.BottomCenter))
        }
    }
    val bar: @Composable () -> Unit = {
        // The settings keep room beside a long text.
        ResultBar(model, actions, maxText = free / 3)
    }
    if (maxWidth >= WIDE && maxWidth > maxHeight) {
        Row(Modifier.fillMaxSize().windowInsetsPadding(sides)) {
            Column(Modifier.weight(1f).fillMaxHeight().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Vertical)).padding(16.dp, 8.dp)) {
                picture(Modifier.weight(1f).fillMaxWidth())
                if (model.state.stage == Stage.ONE && !types) Tools(model)
            }
            // On a phone held sideways, the picture keeps half of it.
            Column(Modifier.width(minOf(SETTINGS, this@BoxWithConstraints.maxWidth / 2)).fillMaxHeight()) {
                TopBar(model, activity, sources, isEmpty, open, Modifier.windowInsetsPadding(top))
                Settings(model, activity, isWide = true, Modifier.weight(1f))
                messages()
                // The keyboard leaves such a phone, less than 400 high, just enough for the field.
                if (!types || free > 400.dp) bar()
            }
        }
    } else {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            TopBar(model, activity, sources, isEmpty, open, Modifier.windowInsetsPadding(sides).windowInsetsPadding(top))
            // Below it, two groups of settings and the result fit on a phone. A smaller one than 200 leaves no room between its corners.
            val height = maxOf(free * if (isEmpty) 0.45f else 0.4f, 200.dp)
            // The keyboard leaves a phone enough for the fields and the result only. Tablets have more than 600.
            if (!types || free > 600.dp) picture(Modifier.windowInsetsPadding(sides).padding(horizontal = 16.dp).fillMaxWidth().height(height))
            if (model.state.stage == Stage.ONE && !types) Tools(model, Modifier.windowInsetsPadding(sides).padding(horizontal = 16.dp))
            Settings(model, activity, isWide = this@BoxWithConstraints.maxWidth >= WIDE, Modifier.weight(1f).windowInsetsPadding(sides))
            messages()
            bar()
        }
    }
}

/** Takes what is dragged here from another window. [isOver] while a picture is. */
@Composable
private fun Modifier.pictureTarget(model: Model, activity: MainActivity, isOver: MutableState<Boolean>): Modifier {
    val color = MaterialTheme.colorScheme.primary.copy(alpha = 0.2f)
    val target = remember(model, isOver) {
        object : DragAndDropTarget {
            override fun onEntered(event: DragAndDropEvent) { isOver.value = true }

            override fun onExited(event: DragAndDropEvent) { isOver.value = false }

            override fun onEnded(event: DragAndDropEvent) { isOver.value = false }

            override fun onDrop(event: DragAndDropEvent): Boolean {
                val drop = event.toAndroidDragEvent()
                // Holds for as long as this screen does.
                activity.requestDragAndDropPermissions(drop)
                val pictures = drop.clipData.addresses()
                model.choose(pictures)
                return pictures.isNotEmpty()
            }
        }
    }
    return dragAndDropTarget({ event -> event.mimeTypes().any { it.startsWith("image/") } }, target)
        .drawWithContent {
            drawContent()
            if (isOver.value) drawRect(color)
        }
}

/** From the edge of the pink, so that no text gets under the marks, which begin 24 away from it: also not one that scrolls. */
private val BESIDE_MARKS = 32.dp

@Composable
private fun EmptyPage(model: Model, activity: MainActivity, sources: Sources, isOver: State<Boolean>, isSeen: Boolean) {
    val words = model.words
    // While the system's own dialogs are open, nobody may look into the clipboard.
    val canPaste = remember(LocalWindowInfo.current.isWindowFocused) { activity.canPastePicture() }
    val mouse = remember { MutableInteractionSource() }
    val isUnderMouse = mouse.collectIsHoveredAsState()
    var middle by remember { mutableStateOf(IntSize.Zero) }
    Box(Modifier.fillMaxSize().background(Pink).hoverable(mouse)) {
        StartMarks(model, { middle }, { isOver.value || isUnderMouse.value }, isSeen, Modifier.fillMaxSize())
        Box(Modifier.fillMaxSize().padding(BESIDE_MARKS).verticalScroll(rememberScrollState()), Alignment.Center) {
            Column(Modifier.onSizeChanged { middle = it }, Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
                Button(sources.photos, colors = ButtonDefaults.buttonColors(Color.White, Color(0xFF17181C))) {
                    Icon(painterResource(R.drawable.picture), null, Modifier.padding(end = 8.dp))
                    Text(words.choosePictures, style = MaterialTheme.typography.titleMedium)
                }
                val onPink = ButtonDefaults.textButtonColors(contentColor = Color.White)
                TextButton(sources.files, colors = onPink) { Text(words.files) }
                if (canPaste) TextButton(sources.clipboard, colors = onPink) { Text(words.pastePicture) }
                Text(words.private, color = Color.White, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
            }
        }
    }
}

@Composable
private fun Working(text: String, modifier: Modifier) {
    if (text.isEmpty()) return
    Text(
        text,
        modifier.padding(12.dp).background(Color(0xFF17181C), CircleShape).padding(14.dp, 4.dp).semantics { liveRegion = LiveRegionMode.Polite },
        Color.White, style = MaterialTheme.typography.bodyMedium,
    )
}

@Composable
private fun TopBar(model: Model, activity: MainActivity, sources: Sources, isEmpty: Boolean, open: (String) -> Unit, modifier: Modifier) =
    Row(modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        val words = model.words
        Text(
            BuildConfig.APP_NAME, Modifier.weight(1f).semantics { heading() }, fontWeight = FontWeight.Bold,
            style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        if (!isEmpty) Box {
            var isOpen by remember { mutableStateOf(false) }
            TextButton({ isOpen = true }) {
                Icon(painterResource(R.drawable.picture), null, Modifier.padding(end = 8.dp))
                Text(words.otherPictures)
            }
            Menu(isOpen, { isOpen = false }) {
                item(words.photos, sources.photos)
                item(words.files, sources.files)
                if (activity.canPastePicture()) item(words.pastePicture, sources.clipboard)
            }
        }
        Box {
            var isOpen by remember { mutableStateOf(false) }
            IconButton({ isOpen = true }) { Icon(painterResource(R.drawable.menu), words.menu) }
            Menu(isOpen, { isOpen = false }) {
                item(words.pasteLink) { activity.pasteLink(model) }
                item(words.settings, model.reports::openSettings)
                item(words.about) { open(ABOUT) }
            }
        }
    }

private class MenuScope(private val close: () -> Unit) {
    @Composable
    fun item(name: String, act: () -> Unit) = DropdownMenuItem({ Text(name) }, {
        close()
        act()
    })
}

@Composable
private fun Menu(isOpen: Boolean, close: () -> Unit, items: @Composable MenuScope.() -> Unit) =
    DropdownMenu(isOpen, close) { MenuScope(close).items() }

@Composable
private fun Tools(model: Model, modifier: Modifier = Modifier) = Row(modifier, Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    val words = model.words
    val now by remember(model) { derivedStateOf { model.view.zoom.toFloat() } }
    val zoom = rememberSliderState(now, steps = 0, 1f..model.offer.mostZoom.toFloat())
    SideEffect { zoom.value = now }
    Icon(painterResource(R.drawable.zoom), null)
    Slider(
        zoom, { model.show(model.core.zoomTo(it.toDouble())) }, Modifier.weight(1f).semantics { contentDescription = words.zoom },
    )
    TextButton(model::turn) {
        Icon(painterResource(R.drawable.turn), null, Modifier.padding(end = 8.dp))
        Text(words.turn)
    }
}

/** Lies over all else until it's closed, and follows the gesture to go back. */
@Composable
fun Page(title: String, back: String, close: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    var pulled by remember { mutableFloatStateOf(0f) }
    PredictiveBackHandler { gesture ->
        try {
            gesture.collect { pulled = it.progress }
            close()
        } finally {
            pulled = 0f
        }
    }
    Surface(
        Modifier.fillMaxSize()
            // As far as Android's own screens shrink.
            .graphicsLayer { (1 - pulled * 0.1f).let { scaleX = it; scaleY = it } }
            .semantics { paneTitle = title; isTraversalGroup = true },
        if (pulled > 0) RoundedCornerShape(28.dp) else RoundedCornerShape(0.dp), MaterialTheme.colorScheme.background,
    ) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(close) { Icon(painterResource(R.drawable.back), back) }
                Text(title, Modifier.padding(8.dp).semantics { heading() }, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleLarge)
            }
            content()
        }
    }
}

/** For words, which scroll. */
@Composable
fun ColumnScope.Reading(content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.weight(1f).verticalScroll(rememberScrollState()).widthIn(max = READABLE).fillMaxWidth().padding(16.dp, 8.dp, 16.dp, 24.dp),
    Arrangement.spacedBy(16.dp), content = content,
)

@Composable
fun Warning(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier.semantics { liveRegion = LiveRegionMode.Polite }, warningColor, style = MaterialTheme.typography.bodyMedium)

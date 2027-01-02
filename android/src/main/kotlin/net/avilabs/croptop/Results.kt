package net.avilabs.croptop

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Point
import android.view.View
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import net.avilabs.croptop.core.Outcome
import net.avilabs.croptop.core.Stage

private val THUMBNAIL = 60.dp

/** What can be done with finished files. */
class Actions(val save: (List<Outcome>) -> Unit, val share: (List<Outcome>) -> Unit, val look: (Outcome) -> Unit)

/** Always in sight: the one result there is, or what can be done with all of them. [maxText] is for long texts about it. */
@Composable
fun ResultBar(model: Model, actions: Actions, maxText: Dp) {
    val state = model.state
    val isMany = state.stage == Stage.MANY
    val one = state.results.firstOrNull().takeIf { !isMany }
    if (one == null && !(isMany && state.results.any { it.isDone })) return
    Surface(color = MaterialTheme.colorScheme.surfaceContainer) {
        Column(
            Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
                .padding(16.dp, 10.dp),
            Arrangement.spacedBy(6.dp),
        ) {
            if (one != null) {
                Result(model, one, actions, isOutdated = state.outdated, isOne = true, maxText)
            } else {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val isReady = model.savable.isNotEmpty()
                    Button({ actions.save(model.savable) }, Modifier.weight(1f), isReady) { Text(model.words.saveAll) }
                    IconButton({ actions.share(model.savable) }, enabled = isReady) { Icon(painterResource(R.drawable.share), model.words.share) }
                }
            }
        }
    }
}

@Composable
fun ManyResults(model: Model, actions: Actions) = LazyColumn(Modifier.fillMaxSize()) {
    items(model.state.results, { it.id.toInt() }) { result ->
        Column(Modifier.padding(vertical = 8.dp), Arrangement.spacedBy(4.dp)) { Result(model, result, actions, model.state.outdated, isOne = false, Dp.Unspecified) }
        HorizontalDivider()
    }
}

@Composable
private fun Result(model: Model, result: Outcome, actions: Actions, isOutdated: Boolean, isOne: Boolean, maxText: Dp, isOpen: Boolean = false) {
    val words = model.words
    val fades = Modifier.alpha(if (isOutdated) 0.5f else 1f)
    if (result.isDone) FlowRow(fades.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.Center, Alignment.CenterVertically) {
        // Room for the longest of the facts in letters of any size, or the buttons go below.
        Row(Modifier.widthIn(min = 170.dp * LocalDensity.current.fontScale).weight(1f), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            if (!isOpen) Thumbnail(model, result, !isOutdated) { actions.look(result) }
            Column(if (isOne) Modifier.semantics { liveRegion = LiveRegionMode.Polite } else Modifier) {
                if (!isOne) Text(result.name, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                Text(result.facts, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.bodyMedium)
                result.meets?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton({ actions.share(listOf(result)) }, enabled = !isOutdated) { Icon(painterResource(R.drawable.share), words.share) }
            // With several, "Save all" is the one that stands out.
            val save = { actions.save(listOf(result)) }
            if (isOne) Button(save, enabled = !isOutdated) { Text(words.save) } else FilledTonalButton(save, enabled = !isOutdated) { Text(words.save) }
        }
    }
    val texts = if (isOne) Modifier.heightIn(max = maxText).verticalScroll(rememberScrollState()) else Modifier
    Column(fades.then(texts), Arrangement.spacedBy(4.dp)) {
        for (warning in result.warnings) Warning(warning)
        Notes(result.notes.joinToString(" "))
    }
}

/** One line of what it's good to know, and all of it after a tap. */
@Composable
private fun Notes(text: String) {
    if (text.isEmpty()) return
    var isOpen by remember(text) { mutableStateOf(false) }
    var isLonger by remember(text) { mutableStateOf(false) }
    Row(
        if (isLonger || isOpen) Modifier.clickable { isOpen = !isOpen } else Modifier,
        Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
    ) {
        Text(
            text, Modifier.weight(1f), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall,
            maxLines = if (isOpen) Int.MAX_VALUE else 1, overflow = TextOverflow.Ellipsis, onTextLayout = { if (!isOpen) isLonger = it.hasVisualOverflow },
        )
        if (isLonger && !isOpen) Icon(painterResource(R.drawable.open), null, Modifier.size(18.dp), MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** It opens the picture, and can be dragged into another app. */
@Composable
private fun Thumbnail(model: Model, result: Outcome, isEnabled: Boolean, look: () -> Unit) {
    val picture = picture(model, result, with(LocalDensity.current) { THUMBNAIL.roundToPx() })
    val view = LocalView.current
    Box(
        Modifier.size(THUMBNAIL).clip(RoundedCornerShape(8.dp)).background(stageColor)
            // Compose's own source of a drag never hears of a finger on what can be tapped as well.
            .pointerInput(picture, result.id) {
                detectDragGesturesAfterLongPress({
                    val files = picture?.let { model.finished(listOf(result)) } ?: return@detectDragGesturesAfterLongPress
                    val flags = View.DRAG_FLAG_GLOBAL or View.DRAG_FLAG_GLOBAL_URI_READ
                    view.startDragAndDrop(clip(files), Shadow(picture.asAndroidBitmap(), size.width), null, flags)
                }) { _, _ -> }
            }
            .clickable(isEnabled, model.words.look, onClick = look),
        Alignment.Center,
    ) {
        if (picture != null) Image(picture, model.words.look, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
    }
}

/** The picture under the finger that drags it. */
private class Shadow(private val picture: Bitmap, side: Int) : View.DragShadowBuilder() {
    private val scale = side.toFloat() / maxOf(picture.width, picture.height)

    override fun onProvideShadowMetrics(size: Point, touch: Point) {
        size.set((picture.width * scale).roundToInt().coerceAtLeast(1), (picture.height * scale).roundToInt().coerceAtLeast(1))
        touch.set(size.x / 2, size.y / 2)
    }

    override fun onDrawShadow(canvas: Canvas) {
        canvas.scale(scale, scale)
        canvas.drawBitmap(picture, 0f, 0f, Paint(Paint.FILTER_BITMAP_FLAG))
    }
}

/** Null until it's read from the disk. */
@Composable
private fun picture(model: Model, result: Outcome, side: Int): ImageBitmap? {
    val picture by produceState<ImageBitmap?>(null, result.id, side) {
        value = withContext(Dispatchers.Default) { model.core.picture(result.id, side.toUInt())?.toBitmap()?.asImageBitmap() }
    }
    return picture
}

/** The finished picture as large as the screen. */
@Composable
fun ResultPage(model: Model, result: Outcome, actions: Actions, messages: @Composable () -> Unit, close: () -> Unit) = Page(model.words.look, model.words.close, close) {
    val screen = LocalWindowInfo.current.containerSize
    val picture = picture(model, result, maxOf(screen.width, screen.height))
    Box(Modifier.weight(1f).fillMaxWidth().background(stageColor), Alignment.Center) {
        if (picture != null) Image(picture, model.words.look, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
    }
    messages()
    Column(Modifier.padding(16.dp, 10.dp), Arrangement.spacedBy(6.dp)) {
        // About ten lines, so that the picture stays the larger part. More of them scroll.
        Result(model, result, actions, model.state.outdated, isOne = true, 200.dp, isOpen = true)
    }
}

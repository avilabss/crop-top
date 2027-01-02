package net.avilabs.croptop

import android.view.PointerIcon.TYPE_GRAB
import android.view.PointerIcon.TYPE_HORIZONTAL_DOUBLE_ARROW
import android.view.PointerIcon.TYPE_TOP_LEFT_DIAGONAL_DOUBLE_ARROW
import android.view.PointerIcon.TYPE_TOP_RIGHT_DIAGONAL_DOUBLE_ARROW
import android.view.PointerIcon.TYPE_VERTICAL_DOUBLE_ARROW
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerIcon
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.changedToDownIgnoreConsumed
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerHoverIcon
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChangedIgnoreConsumed
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import kotlin.math.pow
import kotlinx.coroutines.flow.first
import net.avilabs.croptop.core.CropTop
import net.avilabs.croptop.core.FrameView

/** How far beside a corner or an edge a press still counts as on it. A finger covers more than Android's least 48 for a button. */
private const val MOUSE = 14.0
private const val FINGER = 28.0

/** The frame to crop in. Where things are comes from the core; this draws them and passes on hands and keys. */
@Composable
fun StageView(model: Model, modifier: Modifier) {
    val core = model.core
    val preview = model.preview
    LaunchedEffect(model) {
        // Nothing runs while the frame rests.
        while (true) {
            snapshotFlow { model.view.gliding }.first { it }
            var before = withFrameNanos { it }
            while (model.view.gliding) withFrameNanos {
                model.show(core.glide((it - before) / 1e9))
                before = it
            }
        }
    }
    // Tells the screen reader only what is new, not each step on the way there.
    val place by remember(model) { derivedStateOf { model.view.run { listOf(width, height, left, top) } } }

    val actions = remember(model) { model.frameActions() }

    val density = LocalDensity.current.density
    val focus = remember { FocusRequester() }
    var isFocused by remember { mutableStateOf(false) }
    val usesKeys = LocalInputModeManager.current.inputMode == InputMode.Keyboard
    var pointer by remember { mutableIntStateOf(TYPE_GRAB) }
    val (marks, corners) = MaterialTheme.colorScheme.primary to RoundedCornerShape(12.dp)
    Spacer(
        modifier.clip(corners)
            .drawBehind { if (preview != null) drawStage(preview, model.view, marks) }
            .then(if (isFocused && usesKeys) Modifier.border(3.dp, marks, corners) else Modifier)
            .semantics {
                contentDescription = model.words.crop + ". " + model.words.how
                stateDescription = place.let { core.cropPlace() }
                customActions = actions
            }
            // Or Android would take a corner near the edge for its gesture to go back.
            .systemGestureExclusion()
            .focusRequester(focus).onFocusChanged { isFocused = it.isFocused }
            .onKeyEvent { event -> core.pressed(event)?.let(model::show) != null }
            .focusable()
            .pointerHoverIcon(PointerIcon(pointer))
            .pointerInput(core) {
                awaitPointerEventScope {
                    while (true) {
                        val event = awaitPointerEvent()
                        if (event.type == PointerEventType.Press) focus.requestFocus()
                        if (event.type == PointerEventType.Move || event.type == PointerEventType.Enter) pointer = core.icon(event, density)
                        core.pass(event, density, model::show)
                    }
                }
            },
    )
}

/** For screen readers, which take the fingers for themselves. */
private fun Model.frameActions(): List<CustomAccessibilityAction> {
    fun action(name: String, across: Double, down: Double, resize: Boolean) = CustomAccessibilityAction(name) {
        show(core.adjust(across, down, resize))
        true
    }
    return listOf(
        action(words.cropLeft, -1.0, 0.0, false), action(words.cropRight, 1.0, 0.0, false),
        action(words.cropUp, 0.0, -1.0, false), action(words.cropDown, 0.0, 1.0, false),
        action(words.cropWider, 1.0, 0.0, true), action(words.cropNarrower, -1.0, 0.0, true),
        action(words.cropTaller, 0.0, 1.0, true), action(words.cropShorter, 0.0, -1.0, true),
    )
}

private fun CropTop.pass(event: PointerEvent, density: Float, show: (FrameView) -> Unit) {
    for (change in event.changes) {
        val (x, y) = change.position.x / density.toDouble() to change.position.y / density.toDouble()
        val pointer = change.id.value.toUInt()
        when {
            event.type == PointerEventType.Scroll ->
                // 20 percent for each notch of a wheel.
                show(zoomAt(x, y, 1.2.pow(-change.scrollDelta.y.toDouble())))
            change.changedToDownIgnoreConsumed() ->
                show(press(pointer, x, y, if (change.type == PointerType.Mouse) MOUSE else FINGER))
            // Also when the system takes the finger away.
            change.changedToUpIgnoreConsumed() -> show(release(pointer))
            change.pressed && change.positionChangedIgnoreConsumed() -> show(drag(pointer, x, y))
            else -> continue
        }
        change.consume()
    }
}

/** How the mouse's pointer looks there. While a button is held, it keeps the look it had. */
private fun CropTop.icon(event: PointerEvent, density: Float): Int {
    val mouse = event.changes.firstOrNull { it.type == PointerType.Mouse && !it.pressed } ?: return TYPE_GRAB
    val (across, down) = grip(mouse.position.x / density.toDouble(), mouse.position.y / density.toDouble(), MOUSE).map { it.toInt() }
    return when {
        across == 0 && down == 0 -> TYPE_GRAB
        down == 0 -> TYPE_HORIZONTAL_DOUBLE_ARROW
        across == 0 -> TYPE_VERTICAL_DOUBLE_ARROW
        across == down -> TYPE_TOP_LEFT_DIAGONAL_DOUBLE_ARROW
        else -> TYPE_TOP_RIGHT_DIAGONAL_DOUBLE_ARROW
    }
}

/** Null for a key that isn't for the frame. */
private fun CropTop.pressed(event: KeyEvent): FrameView? {
    if (event.type != KeyEventType.KeyDown || event.isCtrlPressed || event.isAltPressed) return null
    val resize = event.isShiftPressed
    return when (event.key) {
        Key.DirectionLeft -> nudge(-1.0, 0.0, resize)
        Key.DirectionRight -> nudge(1.0, 0.0, resize)
        Key.DirectionUp -> nudge(0.0, -1.0, resize)
        Key.DirectionDown -> nudge(0.0, 1.0, resize)
        // 10 percent for each press.
        Key.Plus, Key.Equals, Key.NumPadAdd -> zoomTo(frame().zoom * 1.1)
        Key.Minus, Key.NumPadSubtract -> zoomTo(frame().zoom / 1.1)
        else -> null
    }
}

private fun DrawScope.drawStage(image: ImageBitmap, view: FrameView, marks: Color) {
    val middle = view.crop.run { Offset((x + width / 2).toFloat(), (y + height / 2).toFloat()) } * density
    rotate(view.angle.toFloat(), middle) { drawUpright(image, view, marks) }
}

private fun DrawScope.drawUpright(image: ImageBitmap, view: FrameView, marks: Color) {
    val (place, density) = view.picture to density
    fun drawPicture(alpha: Float) = withTransform({
        // Not by whole pixels, or the picture would tremble as it moves.
        translate(place.x.toFloat() * density, place.y.toFloat() * density)
        scale(place.width.toFloat() * density / image.width, place.height.toFloat() * density / image.height, Offset.Zero)
    }) { drawImage(image, alpha = alpha, filterQuality = FilterQuality.Medium) }

    val crop = view.crop
    val (left, top) = crop.x.toFloat() * density to crop.y.toFloat() * density
    val (width, height) = crop.width.toFloat() * density to crop.height.toFloat() * density
    val (right, bottom) = left + width to top + height
    drawPicture(0.25f)
    clipRect(left, top, right, bottom) { drawPicture(1f) }

    fun line(x: Float, y: Float, width: Float, height: Float, color: Color) = drawRect(color, Offset(x, y), Size(width, height))
    val thin = 1.dp.toPx()
    line(left, top, width, thin, Color.White)
    line(left, bottom - thin, width, thin, Color.White)
    line(left, top, thin, height, Color.White)
    line(right - thin, top, thin, height, Color.White)
    // The marks of the icon, around the corners. On a small crop they don't meet.
    val thick = 5.dp.toPx()
    fun long(side: Float) = thick + minOf(side / 3, 28.dp.toPx())
    drawMarks(Offset(left, top), Size(width, height), long(width), long(height), thick, marks)
}

/** Around the corners of a frame, just outside of it. [across] and [down] is how long they are. */
fun DrawScope.drawMarks(corner: Offset, frame: Size, across: Float, down: Float, thick: Float, color: Color) {
    val (left, top) = corner
    val (right, bottom) = left + frame.width to top + frame.height
    for ((x, wide) in listOf(left - thick to left - thick, right to right + thick - across)) {
        for ((y, high) in listOf(top - thick to top - thick, bottom to bottom + thick - down)) {
            drawRect(color, Offset(wide, y), Size(across, thick))
            drawRect(color, Offset(x, high), Size(thick, down))
        }
    }
}

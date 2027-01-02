package net.avilabs.croptop

import androidx.compose.foundation.layout.Spacer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import net.avilabs.croptop.core.MarksView

/**
 * The corners of a frame without a picture, on the start screen. The core says where they are and when they move. [inside] is the size
 * of what is in the middle, and [isHeld] tells whether a picture or the mouse is over the stage. Both are read as they change.
 */
@Composable
fun StartMarks(model: Model, inside: () -> IntSize, isHeld: () -> Boolean, isSeen: Boolean, modifier: Modifier) {
    val density = LocalDensity.current.density
    val owner = LocalLifecycleOwner.current
    var stage by remember { mutableStateOf(IntSize.Zero) }
    var marks by remember { mutableStateOf<MarksView?>(null) }
    if (isSeen) LaunchedEffect(model, density, owner) {
        owner.repeatOnLifecycle(Lifecycle.State.STARTED) {
            // Nothing yet, so the time that nobody saw them doesn't count.
            var before: Long? = null
            // A new state can have another shape.
            snapshotFlow { Around(stage, inside(), isHeld(), model.state) }.collectLatest { (stage, inside, isHeld) ->
                if (stage == IntSize.Zero || inside == IntSize.Zero) return@collectLatest
                fun units(pixels: Int) = pixels / density.toDouble()
                do {
                    val new = withFrameNanos { now ->
                        val seconds = (now - (before ?: now)) / 1e9
                        before = now
                        model.core.marks(seconds, units(stage.width), units(stage.height), units(inside.width), units(inside.height), isHeld)
                    }
                    marks = new
                    val wait = new.wait?.also { delay(it.seconds) }
                } while (wait != null)
            }
        }
    }
    Spacer(
        modifier.onSizeChanged { stage = it }.drawBehind {
            val view = marks ?: return@drawBehind
            val (frame, long) = view.place to view.long.dp.toPx()
            val corner = Offset(frame.x.toFloat(), frame.y.toFloat()) * density
            val size = Size(frame.width.toFloat(), frame.height.toFloat()) * density
            drawMarks(corner, size, long, long, 4.dp.toPx(), Color.White)
        },
    )
}

private data class Around(val stage: IntSize, val inside: IntSize, val isHeld: Boolean, val state: Any)

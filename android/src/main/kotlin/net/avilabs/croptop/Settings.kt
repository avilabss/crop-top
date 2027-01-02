package net.avilabs.croptop

import android.content.ClipData
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.FlowRowScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextFieldLabelPosition
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import net.avilabs.croptop.core.Field
import net.avilabs.croptop.core.FileUnit
import net.avilabs.croptop.core.LengthUnit
import net.avilabs.croptop.core.Shape

/** The longer side of the little drawing on a shape's button. */
private val DRAWING = 18.dp

/** What to make of the picture: its shape, size, file size and format. */
@Composable
fun Settings(model: Model, activity: MainActivity, isWide: Boolean, modifier: Modifier) {
    val (words, core, settings) = Triple(model.words, model.core, model.state.settings)
    Column(modifier.verticalScroll(rememberScrollState()).padding(vertical = 8.dp), Arrangement.spacedBy(16.dp)) {
        model.state.partly?.let { Warning(it, Modifier.padding(horizontal = 16.dp)) }
        Group(words.shape) {
            Chips(isWide, listOf(null) + model.offer.shapes, { !settings.sidesSayTheShape && settings.shape == it }) { shape, isChosen ->
                val name = shape?.let { "${it.across} × ${it.down}" } ?: words.anyShape
                Chip(name, isChosen, { core.chooseShape(shape) }) { ShapeDrawing(shape) }
            }
        }
        Group(words.size) {
            Fields {
                NumberField(model, Field.WIDTH, words.width)
                NumberField(model, Field.HEIGHT, words.height)
                val units = listOf(
                    LengthUnit.PIXELS to words.pixels, LengthUnit.MILLIMETRES to "mm", LengthUnit.CENTIMETRES to "cm", LengthUnit.INCHES to words.inches,
                )
                UnitField(words.unit, units, settings.unit, core::chooseUnit)
            }
            Problems(model, Field.WIDTH, Field.HEIGHT)
            Printing(model)
        }
        Group(words.fileSize) {
            Fields {
                NumberField(model, Field.MIN_SIZE, words.atLeast)
                NumberField(model, Field.MAX_SIZE, words.atMost)
                UnitField(words.unit, listOf(FileUnit.KB to "KB", FileUnit.MB to "MB"), settings.fileUnit, core::chooseFileUnit)
            }
            Problems(model, Field.MIN_SIZE, Field.MAX_SIZE)
        }
        Group(words.format) {
            Chips(isWide, model.offer.formats, { settings.format == it.format }) { offered, isChosen ->
                Chip(offered.name, isChosen, { core.chooseFormat(offered.format) })
            }
        }
        TextButton({ activity.copy(model, ClipData.newPlainText(null, core.link()), words.linkCopied) }, Modifier.padding(horizontal = 4.dp)) {
            Text(words.copyLink)
        }
    }
}

@Composable
private fun Group(name: String, content: @Composable ColumnScope.() -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
    Text(
        name, Modifier.padding(horizontal = 16.dp).semantics { heading() }, fontWeight = FontWeight.Bold,
        style = MaterialTheme.typography.titleSmall,
    )
    content()
}

/** Beside each other. On a phone they move sideways, so that all settings fit under the picture. */
@Composable
private fun <T> Chips(isWide: Boolean, all: List<T>, isChosen: (T) -> Boolean, chip: @Composable (T, Boolean) -> Unit) {
    val between = Arrangement.spacedBy(8.dp)
    if (isWide) {
        FlowRow(Modifier.padding(horizontal = 16.dp).selectableGroup(), between) { for (one in all) chip(one, isChosen(one)) }
        return
    }
    val chosen = all.indexOfFirst(isChosen)
    val row = rememberLazyListState()
    // A link can choose one that is out of sight.
    LaunchedEffect(chosen) {
        if (chosen >= 0 && row.layoutInfo.visibleItemsInfo.none { it.index == chosen }) row.animateScrollToItem(chosen)
    }
    LazyRow(Modifier.selectableGroup(), row, PaddingValues(horizontal = 16.dp), horizontalArrangement = between) {
        items(all) { chip(it, isChosen(it)) }
    }
}

@Composable
private fun Chip(name: String, isChosen: Boolean, choose: () -> Unit, drawing: (@Composable () -> Unit)? = null) =
    FilterChip(isChosen, choose, { Text(name) }, Modifier.semantics { role = Role.RadioButton }, leadingIcon = drawing)

/** The shape itself, or a dashed square for any. */
@Composable
private fun ShapeDrawing(shape: Shape?) {
    val color = LocalContentColor.current
    Spacer(
        Modifier.size(DRAWING).drawBehind {
            val (across, down) = (shape?.across ?: 1u).toFloat() to (shape?.down ?: 1u).toFloat()
            val stroke = 1.5.dp.toPx()
            val longer = maxOf(across, down)
            val sides = Size((size.width - stroke) * across / longer, (size.height - stroke) * down / longer)
            val dashes = if (shape == null) PathEffect.dashPathEffect(floatArrayOf(2 * stroke, 1.5f * stroke)) else null
            drawRect(color, Offset((size.width - sides.width) / 2, (size.height - sides.height) / 2), sides, style = Stroke(stroke, pathEffect = dashes))
        },
    )
}

/** Beside each other, or with large letters below each other. */
@Composable
private fun Fields(content: @Composable FlowRowScope.() -> Unit) =
    FlowRow(Modifier.padding(horizontal = 16.dp).fillMaxWidth(), Arrangement.spacedBy(8.dp), content = content)

/** Wide enough for five digits, in letters of any size. */
@Composable
private fun fieldWidth(): Dp = 92.dp * maxOf(1f, LocalDensity.current.fontScale)

@Composable
private fun FlowRowScope.NumberField(model: Model, field: Field, name: String) {
    val state = model.state.settings.of(field)
    OutlinedTextField(
        model.fields.getValue(field), Modifier.width(fieldWidth()).weight(1f),
        labelPosition = TextFieldLabelPosition.Cutout(isAlwaysMinimized = true), label = { Text(name, maxLines = 1) },
        placeholder = { Text(state.hint, maxLines = 1) }, isError = state.problem != null,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal), lineLimits = TextFieldLineLimits.SingleLine,
    )
}

@Composable
private fun Problems(model: Model, vararg fields: Field) {
    for (field in fields) model.state.settings.of(field).problem?.let { Warning(it, Modifier.padding(horizontal = 16.dp)) }
}

@Composable
private fun <T> FlowRowScope.UnitField(name: String, units: List<Pair<T, String>>, chosen: T, choose: (T) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    val shown = units.first { it.first == chosen }.second
    val text = rememberTextFieldState(shown)
    LaunchedEffect(shown) { text.setTextAndPlaceCursorAtEnd(shown) }
    // A little wider than the numbers, for its arrow.
    ExposedDropdownMenuBox(isOpen, { isOpen = it }, Modifier.width(fieldWidth()).weight(1.1f)) {
        OutlinedTextField(
            text, Modifier.fillMaxWidth().menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable), readOnly = true,
            labelPosition = TextFieldLabelPosition.Cutout(isAlwaysMinimized = true), label = { Text(name, maxLines = 1) },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(isOpen) }, lineLimits = TextFieldLineLimits.SingleLine,
            contentPadding = PaddingValues(start = 12.dp),
        )
        DropdownMenu(isOpen, { isOpen = false }, Modifier.exposedDropdownSize()) {
            for ((unit, unitName) in units) DropdownMenuItem({ Text(unitName) }, {
                isOpen = false
                choose(unit)
            })
        }
    }
}

/** The resolution, which only printing asks for. */
@Composable
private fun Printing(model: Model) {
    var isOpen by rememberSaveable { mutableStateOf(false) }
    val problem = model.state.settings.dpi.problem
    LaunchedEffect(problem != null) { if (problem != null) isOpen = true }
    TextButton({ isOpen = !isOpen }, Modifier.padding(horizontal = 4.dp)) {
        Text(model.words.print)
        Icon(painterResource(R.drawable.open), null, Modifier.padding(start = 4.dp).size(18.dp).rotate(if (isOpen) 180f else 0f))
    }
    if (isOpen) {
        Fields { NumberField(model, Field.DPI, model.words.resolution) }
        Problems(model, Field.DPI)
    }
}

package net.avilabs.croptop

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun AboutPage(model: Model, openLicences: () -> Unit, close: () -> Unit) = Page(model.words.about, model.words.back, close) {
    val (words, context) = model.words to LocalContext.current
    Reading {
        Text(BuildConfig.VERSION_NAME, style = MaterialTheme.typography.titleMedium)
        Text(words.private)
        Column {
            for (place in listOf(BuildConfig.APP_SITE to BuildConfig.APP_SITE, words.source to BuildConfig.APP_SOURCE)) {
                Link(place.first) { context.show(webAddress(place.second)) }
            }
            Link(words.licences, openLicences)
        }
        Text(words.credit)
    }
}

/** Begins where the other words do. Rounded, it would cut a corner off them. */
@Composable
private fun Link(name: String, open: () -> Unit) =
    TextButton(open, shape = RectangleShape, contentPadding = PaddingValues(vertical = 8.dp)) { Text(name) }

@Composable
fun LicencesPage(model: Model, close: () -> Unit) = Page(model.words.licences, model.words.back, close) {
    val context = LocalContext.current
    val parts by produceState(emptyList<String>()) {
        value = withContext(Dispatchers.IO) { context.assets.open("licences.txt").use { it.reader().readText() }.split("\n\n") }
    }
    // Only what is in sight is drawn, as there is more than a thousand times the screen of it.
    SelectionContainer {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp)) {
            items(parts) { Text(it + "\n", style = MaterialTheme.typography.bodySmall) }
        }
    }
}

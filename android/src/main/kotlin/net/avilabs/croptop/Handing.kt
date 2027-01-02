package net.avilabs.croptop

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.annotation.RequiresApi
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import androidx.core.content.IntentCompat
import androidx.core.net.toUri
import java.io.File
import java.io.IOException
import net.avilabs.croptop.core.Outcome

/** A finished file, and the address under which other apps may read it. */
class Finished(context: Context, path: String) {
    val file = File(path)
    val address: Uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)

    private val known = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension)

    /** To Android as a picture. It doesn't know every kind in every version. */
    val isKnown = known != null
    val kind = known ?: "image/${file.extension}"
}

// Saving

/**
 * Saves results as new files beside people's other pictures, for which no permission is needed from Android 10. Before, the system
 * asks where to, and a file that is there already could be chosen.
 */
@Composable
fun rememberSaving(model: Model, context: Context): (List<Outcome>) -> Unit {
    val resolver = context.contentResolver
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) return { results ->
        model.finished(results)?.let { files -> model.save(files) { all -> all.map(resolver::addToPictures).last() } }
    }
    // The files as they were when somebody asked for it. Android can end the app while its dialog is open.
    var asked by rememberSaveable { mutableStateOf(arrayListOf<String>()) }
    val asking = rememberLauncherForActivityResult(StartActivityForResult()) { answer ->
        val place = answer.data?.data ?: return@rememberLauncherForActivityResult
        model.save(asked.map { Finished(context, it) }) { all ->
            if (all.size > 1) return@save all.map { resolver.addTo(place, it) }.last()
            // The dialog has made a new file already, if none was there.
            if (!resolver.isEmpty(place)) throw FileExists()
            resolver.fill(place, all[0].file)
            place
        }
    }
    return save@{ results ->
        val files = model.finished(results) ?: return@save
        asked = files.mapTo(arrayListOf()) { it.file.path }
        asking.launch(
            if (files.size > 1) Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
            else Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(files[0].kind)
                .putExtra(Intent.EXTRA_TITLE, files[0].file.name),
        )
    }
}

/** It stays as it is: it may be the original, and Android has no way to put a whole file in the place of another one here. */
class FileExists : IOException()

/** Android finds a free name if there is one like it. */
@RequiresApi(Build.VERSION_CODES.Q)
private fun ContentResolver.addToPictures(finished: Finished): Uri {
    // Among the pictures, Android refuses kinds that this version of it doesn't know, such as AVIF in 11.
    val (kinds, folder) = if (finished.isKnown) MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) to Environment.DIRECTORY_PICTURES
    else MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) to Environment.DIRECTORY_DOWNLOADS
    val file = ContentValues().apply {
        put(MediaStore.MediaColumns.DISPLAY_NAME, finished.file.name)
        put(MediaStore.MediaColumns.MIME_TYPE, if (finished.isKnown) finished.kind else "application/octet-stream")
        put(MediaStore.MediaColumns.RELATIVE_PATH, "$folder/${BuildConfig.APP_NAME}")
        // Nobody else sees it before it is whole.
        put(MediaStore.MediaColumns.IS_PENDING, 1)
    }
    val place = insert(kinds, file) ?: throw IOException("no place for it")
    try {
        write(finished.file, place)
        val shown = update(place, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        if (shown != 1) throw IOException("nobody would see it")
    } catch (e: Exception) {
        attempt { delete(place, null, null) }
        throw e
    }
    return place
}

/** Into a folder that somebody chose, also under a free name. */
private fun ContentResolver.addTo(folder: Uri, finished: Finished): Uri {
    val parent = DocumentsContract.buildDocumentUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder))
    val place = DocumentsContract.createDocument(this, parent, finished.kind, finished.file.name) ?: throw IOException("no place for it")
    fill(place, finished.file)
    return place
}

private fun ContentResolver.isEmpty(place: Uri) = openInputStream(place)!!.use { it.read() < 0 }

/** Writes a new file, or deletes it: half a picture looks like a whole one in a list of files. */
private fun ContentResolver.fill(place: Uri, file: File) = try {
    write(file, place)
} catch (e: Exception) {
    attempt { DocumentsContract.deleteDocument(this, place) }
    throw e
}

private fun ContentResolver.write(file: File, place: Uri) = openOutputStream(place)!!.use { to -> file.inputStream().use { it.copyTo(to) } }

// Giving to other apps

fun Context.share(files: List<Finished>) {
    val send = Intent(if (files.size == 1) Intent.ACTION_SEND else Intent.ACTION_SEND_MULTIPLE).setType("image/*")
    if (files.size == 1) send.putExtra(Intent.EXTRA_STREAM, files[0].address)
    else send.putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(files.map { it.address }))
    // The system's sheet needs the permission as well, to show the pictures.
    send.clipData = clip(files)
    // Not to this app itself, which takes pictures as well.
    val itself = arrayOf(ComponentName(this, MainActivity::class.java))
    startActivity(
        Intent.createChooser(send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null).putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, itself),
    )
}

fun clip(files: List<Finished>) =
    ClipData(ClipDescription(files[0].file.name, files.map { it.kind }.distinct().toTypedArray()), ClipData.Item(files[0].address)).apply {
        files.drop(1).forEach { addItem(ClipData.Item(it.address)) }
    }

/** False if no app takes it. */
fun Context.show(address: Uri, action: String = Intent.ACTION_VIEW): Boolean = try {
    startActivity(Intent(action, address).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    true
} catch (_: ActivityNotFoundException) {
    false
}

private val Context.clipboard get() = getSystemService(ClipboardManager::class.java)

fun Context.copy(model: Model, clip: ClipData, notice: String?) {
    clipboard.setPrimaryClip(clip)
    // From Android 13 the system shows what was copied by itself.
    if (notice != null) model.tell(notice)
}

fun Context.copyPicture(model: Model, result: Outcome) {
    val files = model.finished(listOf(result)) ?: return
    copy(model, clip(files), model.words.pictureCopied.takeIf { Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU })
}

// Taking from other apps

/** Can be asked without the system telling people that the app looked. Always false while another window has the keyboard. */
fun Context.canPastePicture() = clipboard.primaryClipDescription?.hasMimeType("image/*") == true

fun Context.pastePicture(model: Model) = model.choose(clipboard.primaryClip.addresses())

fun Context.pasteLink(model: Model) =
    model.pasteLink(clipboard.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty())

fun ClipData?.addresses(): List<Uri> = if (this == null) emptyList() else (0 until itemCount).mapNotNull { getItemAt(it).uri }.fromApps()

/** Not files, by which another app could name one of this app's own. */
private fun List<Uri>.fromApps() = filter { it.scheme == ContentResolver.SCHEME_CONTENT }

/** Pictures, or a link with settings, that another app opened or shared with this one. */
fun Activity.take(intent: Intent, model: Model) {
    when (intent.action) {
        Intent.ACTION_VIEW -> {
            val address = intent.data ?: return
            // Android also gives the app links to the site that hold no settings. They only open it.
            if (address.scheme == ContentResolver.SCHEME_CONTENT) model.choose(listOf(address)) else model.core.openLink("$address")
        }
        // Another app can write anything there.
        Intent.ACTION_SEND ->
            model.choose(listOfNotNull(attempt { IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java) }).fromApps())
        Intent.ACTION_SEND_MULTIPLE -> {
            val all: List<*>? = attempt { IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java) }
            model.choose(all.orEmpty().filterIsInstance<Uri>().fromApps())
        }
    }
}

fun webAddress(place: String): Uri = "https://$place".toUri()

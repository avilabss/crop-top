package net.avilabs.croptop

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import androidx.annotation.RequiresApi
import com.sun.jna.Pointer
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.UUID
import kotlin.concurrent.thread
import kotlin.math.sqrt
import net.avilabs.croptop.core.Chosen
import net.avilabs.croptop.core.Pixels

/** Files and other apps fail in every way there is. Null then. */
fun <T> attempt(work: () -> T): T? = try {
    work()
} catch (_: Exception) {
    null
}

/**
 * Copies of the pictures that were chosen together, in a folder of their own. Every new setting reads all pictures again, and by then
 * other apps may have taken back their permission, such as for what lies in the clipboard. A file, because reading into Java's memory
 * can need more than Android allows an app.
 */
class Choice(private val context: Context, val name: String = "${UUID.randomUUID()}") {
    val folder = all(context).resolve(name)

    /** Others were chosen since. */
    @Volatile
    var isOver = false

    /** [most] is how many bytes the largest photo may take. */
    fun pictures(addresses: List<Uri>, unnamed: String, most: Long) = addresses.map { ChosenPicture(context, it, unnamed, this, most) }

    /** Deletes the copies of what was chosen before. */
    fun forgetOthers() {
        // Listed right away, so that it never sees what is chosen later.
        val others = all(context).listFiles().orEmpty().filter { it != folder }
        thread { others.forEach(File::deleteRecursively) }
    }

    private companion object {
        fun all(context: Context) = context.cacheDir.resolve("opened")
    }
}

/** A picture that the system or another app gave an address of. The core asks for it on its own thread. */
class ChosenPicture(
    private val context: Context, private val address: Uri, private val unnamed: String, private val choice: Choice, private val most: Long,
) : Chosen {
    private val name by lazy {
        attempt {
            context.contentResolver.query(address, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { if (it.moveToFirst()) it.getString(0) else null }
        } ?: unnamed
    }
    private val copy = choice.folder.resolve(UUID.nameUUIDFromBytes("$address".toByteArray()).toString())

    override fun name() = name

    override fun path(): String? = attempt {
        name // Asked for now: later the core can't wait for another app.
        if (!copy.exists()) copyIt()
        copy.path
    }

    private fun copyIt() {
        choice.folder.mkdirs()
        // Under another name until it's whole, as Android can end the app in the middle of it.
        val part = File("$copy.part")
        try {
            context.contentResolver.openInputStream(address)!!.use { from ->
                part.outputStream().use { to ->
                    val bytes = ByteArray(DEFAULT_BUFFER_SIZE)
                    var length = 0L
                    while (true) {
                        val read = from.read(bytes)
                        if (read < 0) break
                        length += read
                        // The core reads the whole file into memory. Another app could also go on sending forever.
                        if (length > most || choice.isOver) throw IOException("not wanted")
                        to.write(bytes, 0, read)
                    }
                }
            }
            if (!part.renameTo(copy)) throw IOException("no place for a copy")
        } finally {
            part.delete()
            if (choice.isOver) choice.folder.deleteRecursively()
        }
    }

    override fun read(most: ULong): ByteArray? = null

    override fun decode(most: ULong): Pixels? = attempt {
        val bitmap = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) decoded(copy, most.toDouble()) else simplyDecoded(copy, most.toLong())
        bitmap?.toPixels()
    }
}

@RequiresApi(Build.VERSION_CODES.P)
private fun decoded(file: File, most: Double): Bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, info, _ ->
    // The others can't be read.
    decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
    decoder.isUnpremultipliedRequired = true
    decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
    val share = sqrt(most / info.size.width / info.size.height)
    if (share < 1) decoder.setTargetSize((info.size.width * share).toInt(), (info.size.height * share).toInt())
}

/** Android 8 has only this one, which can't turn a picture. What needs that are JPEGs, and those the core opens. */
private fun simplyDecoded(file: File, most: Long): Bitmap? {
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.path, options)
    // It only knows these steps, and takes the smaller of two.
    var step = 1
    while (options.outWidth.toLong() / step * (options.outHeight / step) > most) step *= 2
    return BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply {
        inSampleSize = step
        inPremultiplied = false
        inPreferredColorSpace = ColorSpace.get(ColorSpace.Named.SRGB)
    })
}

/** The bytes themselves, in Rust's memory. Only for as long as somebody holds the object. */
private fun Pixels.bytes(): ByteBuffer = Pointer(address().toLong()).getByteBuffer(0, width().toLong() * height().toLong() * 4)

private fun Bitmap.toPixels(): Pixels {
    // Photos with more than 8 bits for a colour come with more bytes for each.
    val bitmap = if (config == Bitmap.Config.ARGB_8888) this else copy(Bitmap.Config.ARGB_8888, false)
    return Pixels(bitmap.width.toUInt(), bitmap.height.toUInt()).also { bitmap.copyPixelsToBuffer(it.bytes()) }
}

/** For the screen. The pixels are gone afterwards. */
fun Pixels.toBitmap(): Bitmap = use {
    val (width, height) = width().toInt() to height().toInt()
    val from = bytes().order(ByteOrder.LITTLE_ENDIAN).asIntBuffer()
    val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    // Row by row, so that Java's memory holds little of it.
    val row = IntArray(width)
    for (y in 0 until height) {
        from.get(row)
        for (x in 0 until width) {
            val pixel = row[x]
            // Red and blue change places.
            row[x] = (pixel and 0xFF00FF00.toInt()) or (pixel and 0xFF shl 16) or (pixel shr 16 and 0xFF)
        }
        // Multiplies see-through colours, as screens want them.
        bitmap.setPixels(row, 0, width, 0, y, width, 1)
    }
    // Smooth also when it's drawn much smaller.
    bitmap.setHasMipMap(true)
    bitmap
}

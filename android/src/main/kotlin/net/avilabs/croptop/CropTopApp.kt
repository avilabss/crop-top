package net.avilabs.croptop

import android.app.ActivityManager
import android.app.Application
import android.os.Handler
import android.os.Process
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.concurrent.thread
import kotlinx.coroutines.channels.Channel
import net.avilabs.croptop.core.CropTop
import net.avilabs.croptop.core.Listener
import net.avilabs.croptop.core.Reports
import net.avilabs.croptop.core.reportsApp
import net.avilabs.croptop.core.reportsFolder
import sayso.startSaySo

/** Holds what there is one of, as Android throws screens away and makes them anew. */
class CropTopApp : Application() {
    /** Comes a moment after the start, and up to 3 seconds later after two crashes in a row, as reports that wait then go out first. */
    var model by mutableStateOf<Model?>(null)
        private set

    override fun onCreate() {
        super.onCreate()
        // Beside the main thread, as it loads the core and reads files.
        thread {
            // First of all, so that whatever crashes later is noticed. Some makers' phones hand all other files on to a new phone,
            // whatever the manifest says, and a yes to reports is one for this device.
            val app = reportsApp()
            val saySo = startSaySo(this, app.server, app.name, noBackupFilesDir.resolve(reportsFolder()))
            val (changes, questions) = Changes() to Changes()
            val reports = Reports(saySo, questions)
            val memory = memoryForPhoto()
            val core = CropTop(cacheDir.resolve("results").path, memory.toULong(), changes)
            val words = core.words()
            Handler(mainLooper).post { model = Model(this, core, memory, words, reports, changes, questions) }
        }
    }

    /**
     * Bytes that the largest photo may take. Writing the result can take twice as much again, and Android ends the app that takes too
     * much. Half of the memory in all is less than that, and enough for a photo of 108 megapixels on a phone with 4 GB.
     */
    private fun memoryForPhoto(): Long {
        val memory = ActivityManager.MemoryInfo().also { getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
        // 32-bit code can't reach more than 4 GB, of which the system and Java have their part. With this the app was seen to take 1.8 GB at most.
        val most = if (Process.is64Bit()) Long.MAX_VALUE else 512L shl 20
        return minOf(memory.totalMem / 6, most)
    }
}

/** Hears from the core on any thread, and passes it on once for many changes. */
class Changes : Listener {
    val news = Channel<Unit>(Channel.CONFLATED)

    override fun changed() {
        news.trySend(Unit)
    }
}

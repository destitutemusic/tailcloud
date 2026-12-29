package app.tailcloud

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import androidx.activity.enableEdgeToEdge
import org.json.JSONArray
import java.io.File

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    handleShareIntent(intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleShareIntent(intent)
  }

  @Suppress("DEPRECATION")
  private fun handleShareIntent(intent: Intent?) {
    if (intent == null) return
    val uris: List<Uri> = when (intent.action) {
      Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))
      Intent.ACTION_SEND_MULTIPLE ->
        intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM) ?: emptyList()
      else -> return
    }
    if (uris.isEmpty()) return
    val uploadsDir = File(cacheDir, "shared-uploads").apply { mkdirs() }
    val queue = File(cacheDir, "tailcloud-shared-files.json")
    val queued = try {
      if (queue.exists()) JSONArray(queue.readText()) else JSONArray()
    } catch (_: Exception) {
      JSONArray()
    }
    for ((index, uri) in uris.withIndex()) {
      try {
        val name = displayName(uri) ?: "shared-$index"
        val safeName = name.replace('/', '_').replace('\\', '_').replace("\u0000", "_")
        val target = File(uploadsDir, "${System.currentTimeMillis()}-$index-$safeName")
        val input = contentResolver.openInputStream(uri) ?: continue
        input.use { stream ->
          target.outputStream().use { output -> stream.copyTo(output) }
        }
        queued.put(target.absolutePath)
      } catch (_: Exception) {
        // Ignore unreadable shares; other files in the batch still enqueue.
      }
    }
    try {
      queue.writeText(queued.toString())
    } catch (_: Exception) {
      // Best effort; the next upload attempt can retry.
    }
    intent.removeExtra(Intent.EXTRA_STREAM)
  }

  private fun displayName(uri: Uri): String? {
    return contentResolver.query(
      uri,
      arrayOf(OpenableColumns.DISPLAY_NAME),
      null,
      null,
      null,
    )?.use { cursor ->
      if (cursor.moveToFirst()) cursor.getString(0) else null
    }
  }
}

package info.antono.cerbo.app

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class OpenFileArgs {
  lateinit var path: String
}

// Opens a vault file in another app. Vaults live in the app's private
// storage, and since Android 7 a file:// path from there cannot be handed to
// another app, so the file goes out as a content:// URI of the app's
// FileProvider (res/xml/file_paths.xml) with a read grant. The opener plugin
// sends a bare file path and fails on Android. src-tauri/src/android.rs calls
// this.
@TauriPlugin
class FileOpenerPlugin(private val activity: Activity) : Plugin(activity) {
  @Command
  fun openFile(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(OpenFileArgs::class.java)
      val uri = FileProvider.getUriForFile(
        activity,
        "${activity.packageName}.fileprovider",
        File(args.path)
      )
      // The type comes from the file name; with none known, let any app offer.
      val type = activity.contentResolver.getType(uri)
        ?.takeUnless { it == "application/octet-stream" }
        ?: "*/*"
      val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, type)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      activity.startActivity(intent)
      invoke.resolve()
    } catch (ex: ActivityNotFoundException) {
      invoke.reject("No app on this phone opens this kind of file.")
    } catch (ex: Exception) {
      invoke.reject(ex.message)
    }
  }
}

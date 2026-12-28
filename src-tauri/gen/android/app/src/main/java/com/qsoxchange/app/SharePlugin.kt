package com.qsoxchange.app

import android.app.Activity
import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class DownloadArgs {
  /** The file written to share (in the cache's share folder). */
  lateinit var path: String
  /** Its name in Downloads. */
  lateinit var name: String
  var mime: String = "application/octet-stream"
}

@InvokeArg
class CopyInArgs {
  /** What the open window gave: a content:// address, or a path. */
  lateinit var uri: String
}

@InvokeArg
class ShareArgs {
  lateinit var paths: Array<String>
  var title: String? = null
}

/** Files handed to another app through Android's share sheet: email, Drive, the POTA site in a browser. The files are
 * in the app's cache, which the FileProvider in the manifest serves (res/xml/file_paths.xml). */
@TauriPlugin
class SharePlugin(private val activity: Activity) : Plugin(activity) {
  @Command
  fun share(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(ShareArgs::class.java)
      val authority = "${activity.packageName}.fileprovider"
      val uris = ArrayList(args.paths.map { FileProvider.getUriForFile(activity, authority, File(it)) })
      if (uris.isEmpty()) return invoke.reject("No files to share")
      val intent = if (uris.size == 1) {
        Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, uris[0])
      } else {
        Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
      }
      intent.type = "text/plain"
      args.title?.let { intent.putExtra(Intent.EXTRA_SUBJECT, it) }
      // Every file readable by the app chosen: the grant covers what's in the clip, not only the first stream.
      val clip = ClipData.newUri(activity.contentResolver, args.title ?: "QSOXchange", uris[0])
      uris.drop(1).forEach { clip.addItem(ClipData.Item(it)) }
      intent.clipData = clip
      intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      activity.startActivity(Intent.createChooser(intent, args.title))
      invoke.resolve()
    } catch (ex: Exception) {
      invoke.reject(ex.message)
    }
  }

  /** A file written to share, saved into Downloads/QSOXchange, where Files and any app sees it: through MediaStore,
   * which needs no permission (Android 10 on). A computer's save window gives Android's open window, whose answer is a
   * content:// address a file can't be written to by path: the file came out empty (#75). Android 8 and 9 have no
   * MediaStore Downloads: the app's own Download folder, then. The name saved under (Android adds (1) to a repeat). */
  @Command
  fun saveToDownloads(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(DownloadArgs::class.java)
      val source = File(args.path)
      if (!source.isFile) return invoke.reject("Nothing to save: ${args.name} wasn't written")
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
        val dir = File(activity.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "QSOXchange").apply { mkdirs() }
        val out = File(dir, args.name)
        source.copyTo(out, overwrite = true)
        return invoke.resolve(JSObject().put("where", out.absolutePath))
      }
      val resolver = activity.contentResolver
      val values = ContentValues().apply {
        put(MediaStore.Downloads.DISPLAY_NAME, args.name)
        put(MediaStore.Downloads.MIME_TYPE, args.mime)
        put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/QSOXchange")
        put(MediaStore.Downloads.IS_PENDING, 1)
      }
      val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
        ?: return invoke.reject("Android wouldn't make the file in Downloads")
      try {
        resolver.openOutputStream(uri)?.use { out -> source.inputStream().use { it.copyTo(out) } }
          ?: throw IllegalStateException("Android wouldn't open the file in Downloads")
        resolver.update(uri, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
      } catch (e: Exception) {
        resolver.delete(uri, null, null)
        throw e
      }
      val name = resolver.query(uri, arrayOf(MediaStore.Downloads.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
      } ?: args.name
      invoke.resolve(JSObject().put("where", "Downloads/QSOXchange/$name"))
    } catch (e: Exception) {
      invoke.reject("Couldn't save to Downloads: ${e.message}")
    }
  }

  /** A file chosen in Android's open window, copied into the app's cache so it can be read as a file: the window gives a
   * content:// address, which can't be opened by path. A path is given back as it is. */
  @Command
  fun copyIn(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(CopyInArgs::class.java)
      if (!args.uri.startsWith("content://")) return invoke.resolve(JSObject().put("path", args.uri))
      val uri = Uri.parse(args.uri)
      val resolver = activity.contentResolver
      val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
      }?.replace(Regex("[/\\\\]"), "_") ?: "file"
      val dir = File(activity.cacheDir, "in").apply {
        deleteRecursively()
        mkdirs()
      }
      val out = File(dir, name)
      resolver.openInputStream(uri)?.use { input -> out.outputStream().use { input.copyTo(it) } }
        ?: return invoke.reject("Android wouldn't open that file")
      invoke.resolve(JSObject().put("path", out.absolutePath))
    } catch (e: Exception) {
      invoke.reject("Couldn't open that file: ${e.message}")
    }
  }
}

package app.crmchat.android

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import java.io.File
import java.io.IOException
import kotlin.concurrent.thread

/**
 * A saved chat (desktop/src/export.rs) goes from the app's cache to a folder
 * the person picks in Android's own picker (web/src/export.ts). The app is
 * let into that one folder and nowhere else, so it needs no permission.
 */
class FolderSave(private val activity: ComponentActivity, private val tell: (String, Boolean) -> Unit) {
  private var folder: Uri? = null

  private val picker =
    activity.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
      folder = result.data?.data?.takeIf { result.resultCode == Activity.RESULT_OK }
      tell("crm:folder", folder != null)
    }

  /** Asks where; the page hears whether a folder was picked. */
  fun pick() {
    try {
      picker.launch(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE))
    } catch (error: ActivityNotFoundException) {
      tell("crm:folder", false)
    }
  }

  /** Moves what is in the app's own `export` cache into the picked folder. */
  fun save(path: String) {
    val tree = folder
    folder = null
    thread(name = "folder-save") {
      val own = File(activity.cacheDir, "export")
      val source = File(path).canonicalFile
      val saved =
        try {
          // Only what the export wrote: the page can name no other file.
          if (tree == null || source.parentFile != own.canonicalFile || !source.isDirectory) {
            false
          } else {
            val root =
              DocumentsContract.buildDocumentUriUsingTree(
                tree,
                DocumentsContract.getTreeDocumentId(tree),
              )
            copy(source, root)
            true
          }
        } catch (error: IOException) {
          failed(error)
        } catch (error: RuntimeException) {
          // The provider's: no longer let in, or its disk is full.
          failed(error)
        }
      own.deleteRecursively()
      activity.runOnUiThread { tell("crm:folder-saved", saved) }
    }
  }

  private fun failed(error: Exception): Boolean {
    Log.e("CrmFolderSave", "could not save a chat: ${error.javaClass.simpleName}")
    return false
  }

  private fun copy(source: File, parent: Uri) {
    val resolver = activity.contentResolver
    val mime =
      if (source.isDirectory) {
        DocumentsContract.Document.MIME_TYPE_DIR
      } else {
        MimeTypeMap.getSingleton().getMimeTypeFromExtension(source.extension.lowercase())
          ?: "application/octet-stream"
      }
    val made =
      DocumentsContract.createDocument(resolver, parent, mime, source.name)
        ?: throw IOException("not made")
    if (source.isDirectory) {
      source.listFiles().orEmpty().forEach { copy(it, made) }
    } else {
      val out = resolver.openOutputStream(made) ?: throw IOException("not opened")
      out.use { to -> source.inputStream().use { it.copyTo(to) } }
    }
  }
}

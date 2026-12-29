package app.crmchat.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ShareRulesTest {
  private val own = "app.crmchat.android"

  @Test
  fun onlyWhatAnotherAppGivesOutIsTaken() {
    assertTrue(ShareRules.foreign("content", "media", own))
    assertTrue(ShareRules.foreign("content", "10@com.example.files", own))
    // An app with a longer name is another app.
    assertTrue(ShareRules.foreign("content", "app.crmchat.androidx", own))
    assertFalse(ShareRules.foreign("file", "", own))
    assertFalse(ShareRules.foreign("content", null, own))
    assertFalse(ShareRules.foreign("content", "$own.fileprovider", own))
    assertFalse(ShareRules.foreign("content", "0@$own.fileprovider", own))
  }

  @Test
  fun filesComeFromTheClipWhereThereIsNoStream() {
    val found = ShareRules.files(emptyList(), listOf("a", "b"), text = false, textType = false)
    assertEquals(listOf("a", "b"), found.files)
    // Android copies the streams into the clip: not each file twice.
    val both = ShareRules.files(listOf("a"), listOf("a"), text = true, textType = true)
    assertEquals(listOf("a"), both.files)
    assertNull(both.picture)
  }

  @Test
  fun aPictureBesideALinkIsNoFile() {
    val link = ShareRules.files(emptyList(), listOf("p"), text = true, textType = true)
    assertEquals(emptyList<String>(), link.files)
    assertEquals("p", link.picture)
    // A photo with a text, given by the clip alone, is one.
    val photo = ShareRules.files(emptyList(), listOf("p"), text = true, textType = false)
    assertEquals(listOf("p"), photo.files)
  }

  @Test
  fun whatIsTooMuchIsCounted() {
    val found = ShareRules.files((1..33).toList(), emptyList(), text = false, textType = false)
    assertEquals((1..30).toList(), found.files)
    assertEquals(3, found.over)
  }

  @Test
  fun textsAreSaidOnce() {
    assertEquals("one\ntwo", ShareRules.text(listOf("one", "", "two"), listOf("one")))
    assertEquals("clip", ShareRules.text(listOf(" "), listOf("clip")))
    assertEquals("", ShareRules.text(emptyList(), emptyList()))
  }

  @Test
  fun googlePhotosIsKnownUnderAnotherName() {
    val picker = "com.google.android.apps.photos.picker.external.ExternalPickerActivity"
    assertTrue(PhotoAppRules.isGooglePhotos("app.morphe.android.apps.photos", picker))
    assertTrue(PhotoAppRules.isGooglePhotos("com.google.android.apps.photos", "a.B"))
    assertFalse(PhotoAppRules.isGooglePhotos("org.gallery", "org.gallery.Pick"))
    assertTrue(PhotoAppRules.isAnother("org.gallery", own))
    assertFalse(PhotoAppRules.isAnother("com.google.android.documentsui", own))
    assertFalse(PhotoAppRules.isAnother("com.google.android.providers.media.module", own))
    assertFalse(PhotoAppRules.isAnother(own, own))
  }
}

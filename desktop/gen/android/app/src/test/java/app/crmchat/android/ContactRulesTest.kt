package app.crmchat.android

import app.crmchat.android.ContactRules.Change
import app.crmchat.android.ContactRules.Entry
import app.crmchat.android.ContactRules.Kind
import app.crmchat.android.ContactRules.Raw
import app.crmchat.android.ContactRules.Step
import app.crmchat.android.ContactRules.Swap
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Made-up people and numbers only. */
class ContactRulesTest {
  private val raws = listOf(Raw(1, true))
  private val name = Entry(10, 1, Kind.NAME, "Ann Bell")
  private val mobile = Entry(11, 1, Kind.PHONE, "+44 20 7946 0001")
  private val work = Entry(12, 1, Kind.PHONE, "+44 20 7946 0002")
  private val mail = Entry(13, 1, Kind.EMAIL, "ann@example.org")
  private val ann = listOf(name, mobile, work, mail)

  private fun steps(change: Change, raws: List<Raw> = this.raws, entries: List<Entry> = ann) =
    ContactRules.steps(change, raws, entries, raws.firstOrNull()?.id)

  private fun phones(vararg swaps: Swap) = Change(phones = swaps.toList())

  @Test
  fun onlyWhatWasChangedIsTouched() {
    assertEquals(
      listOf(Step.Put(mobile, "+44 20 7946 0009")),
      steps(phones(Swap(mobile.value, "+44 20 7946 0009"))),
    )
    assertEquals(listOf(Step.Put(name, "Ann Hill")), steps(Change(name = " Ann Hill ")))
    assertEquals(
      listOf(Step.Add(1, Kind.EMAIL, "a@example.org")),
      steps(Change(emails = listOf(Swap(null, "a@example.org")))),
    )
    assertEquals(listOf(Step.Drop(work)), steps(phones(Swap(work.value, null))))
  }

  @Test
  fun nothingIsWrittenThatIsThereAlready() {
    assertEquals(emptyList<Step>(), steps(Change()))
    assertEquals(emptyList<Step>(), steps(Change(name = "Ann Bell")))
    assertEquals(emptyList<Step>(), steps(phones(Swap(null, "+442079460001"))))
    assertEquals(emptyList<Step>(), steps(Change(emails = listOf(Swap(null, "ANN@example.org")))))
    // Taken off elsewhere meanwhile.
    assertEquals(emptyList<Step>(), steps(phones(Swap("+44 20 7946 0555", null))))
  }

  /** What is written is looked at by asking again: nothing may be left. */
  @Test
  fun aChangeThatIsDoneAsksForNothingMore() {
    val to = "+44 (20) 7946 0001"
    val change = Change("Ann Hill", listOf(Swap(mobile.value, to), Swap(work.value, null)))
    assertEquals(3, steps(change)?.size)
    val done = listOf(name.copy(value = "Ann Hill"), mobile.copy(value = to), mail)
    assertEquals(emptyList<Step>(), steps(change, entries = done))
  }

  @Test
  fun anEmptyNameIsNotWritten() {
    assertEquals(emptyList<Step>(), steps(Change(name = "  ")))
  }

  @Test
  fun aNumberIsFoundHoweverItIsWritten() {
    val to = "+44 20 7946 0009"
    for (from in listOf("+442079460001", "0044 (20) 7946-0001", "020 7946 0001")) {
      assertEquals(from, listOf(Step.Put(mobile, to)), steps(phones(Swap(from, to))))
    }
    // Too short to tell, and another country's.
    for (from in listOf("0001", "+49 20 7946 0001")) {
      assertEquals(from, listOf(Step.Add(1, Kind.PHONE, to)), steps(phones(Swap(from, to))))
    }
  }

  @Test
  fun whichOfTwoIsNotGuessed() {
    val abroad = Entry(14, 1, Kind.PHONE, "+1 20 7946 0001")
    assertNull(steps(phones(Swap("020 7946 0001", null)), entries = ann + abroad))
  }

  @Test
  fun theOldNumberGoesFromEveryAccount() {
    val both = listOf(Raw(1, true), Raw(2, true))
    val again = Entry(21, 2, Kind.PHONE, "+442079460001")
    assertEquals(
      listOf(Step.Put(mobile, "+1 202 555 0100"), Step.Put(again, "+1 202 555 0100")),
      steps(phones(Swap(mobile.value, "+1 202 555 0100")), both, ann + again),
    )
    // The new one is in the first already: it is not there twice.
    assertEquals(listOf(Step.Drop(mobile)), steps(phones(Swap(mobile.value, work.value))))
  }

  @Test
  fun anotherAppsOwnLineIsLeftAndNothingIsHalfDone() {
    val both = listOf(Raw(1, true), Raw(2, false))
    val theirs = Entry(21, 2, Kind.PHONE, "+1 202 555 0100")
    val change = Change(name = "Ann Hill", phones = listOf(Swap(theirs.value, null)))
    assertNull(steps(change, both, ann + theirs))
    val closed = mail.copy(writable = false)
    assertNull(steps(Change(emails = listOf(Swap(mail.value, "b@example.org"))), entries = listOf(closed)))
  }

  @Test
  fun aContactOfAnotherAppAloneGetsARawOneBesideIt() {
    val theirs = listOf(Raw(2, false))
    val entries = listOf(Entry(20, 2, Kind.NAME, "Ann"), Entry(21, 2, Kind.PHONE, "+1 202 555 0100"))
    assertEquals(
      listOf(
        Step.Add(null, Kind.NAME, "Ann Hill", leads = true),
        Step.Add(null, Kind.EMAIL, "a@example.org"),
      ),
      steps(Change("Ann Hill", emails = listOf(Swap(null, "a@example.org"))), theirs, entries),
    )
  }

  @Test
  fun theNewNameIsShownOverAnotherAccounts() {
    val both = listOf(Raw(2, false), Raw(1, true))
    val theirs = Entry(20, 2, Kind.NAME, "Ann from work")
    assertEquals(
      listOf(Step.Put(name, "Ann Hill", leads = true)),
      steps(Change(name = "Ann Hill"), both, ann + theirs),
    )
  }

  @Test
  fun aNewContactHasWhatIsGiven() {
    assertEquals(
      listOf(Step.Add(null, Kind.NAME, "Ann"), Step.Add(null, Kind.PHONE, "+1 202 555 0100")),
      ContactRules.fresh(
        Change(" Ann ", listOf(Swap(null, "+1 202 555 0100"), Swap(null, " "), Swap("1", null))),
      ),
    )
    assertNull(ContactRules.fresh(Change(name = " ")))
  }
}

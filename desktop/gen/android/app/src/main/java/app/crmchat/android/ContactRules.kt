package app.crmchat.android

/**
 * What to write into a contact of the phone, for a change made on the page
 * (PhoneContactWriter.kt). A contact of Android's is put together from raw
 * ones, one per account and app; some of them are another app's own, which
 * only that app may change. Only what the person changed is touched.
 */
object ContactRules {
  enum class Kind { NAME, PHONE, EMAIL }

  /** One of the contact's raw ones. */
  data class Raw(val id: Long, val writable: Boolean)

  /** One line of a raw contact. */
  data class Entry(
    val id: Long,
    val raw: Long,
    val kind: Kind,
    val value: String,
    val writable: Boolean = true,
  )

  /** `from` alone: taken off. `to` alone: added. Both: changed. */
  data class Swap(val from: String?, val to: String?)

  data class Change(
    val name: String? = null,
    val phones: List<Swap> = emptyList(),
    val emails: List<Swap> = emptyList(),
  )

  sealed interface Step {
    /** `leads`: this name is the contact's, whatever its other raw ones say. */
    data class Put(val entry: Entry, val value: String, val leads: Boolean = false) : Step

    data class Drop(val entry: Entry) : Step

    /** `raw` null: into a new raw contact, joined to this contact. */
    data class Add(
      val raw: Long?,
      val kind: Kind,
      val value: String,
      val leads: Boolean = false,
    ) : Step
  }

  /**
   * The steps for a contact that is there; none when it is already so. Null
   * when it cannot be done whole: a line to change is another app's, or it is
   * not clear which one is meant.
   */
  fun steps(change: Change, raws: List<Raw>, entries: List<Entry>, nameRaw: Long?): List<Step>? {
    val writable = raws.filter { it.writable }.map { it.id }.toSet()
    val lines = entries.map { it.copy(writable = it.writable && it.raw in writable) }
    // Where Android takes the contact's name from comes first.
    val home = nameRaw?.takeIf { it in writable } ?: raws.firstOrNull { it.writable }?.id
    val steps = mutableListOf<Step>()
    change.name?.trim()?.takeIf { it.isNotEmpty() }?.let { name ->
      steps += rename(name, lines, home, nameRaw, several = raws.size > 1)
    }
    for ((kind, swaps) in listOf(Kind.PHONE to change.phones, Kind.EMAIL to change.emails)) {
      for (swap in swaps) {
        steps += swapped(kind, swap, lines.filter { it.kind == kind }, home) ?: return null
      }
    }
    return steps.distinct()
  }

  /** The steps for a new contact; null when nothing is given. */
  fun fresh(change: Change): List<Step.Add>? {
    val added =
      listOfNotNull(clean(change.name)?.let { Step.Add(null, Kind.NAME, it) }) +
        change.phones.mapNotNull { clean(it.to) }.map { Step.Add(null, Kind.PHONE, it) } +
        change.emails.mapNotNull { clean(it.to) }.map { Step.Add(null, Kind.EMAIL, it) }
    return added.distinct().ifEmpty { null }
  }

  private fun rename(
    name: String,
    lines: List<Entry>,
    home: Long?,
    nameRaw: Long?,
    several: Boolean,
  ): List<Step> {
    val names = lines.filter { it.kind == Kind.NAME }
    val shown = names.firstOrNull { it.raw == nameRaw }
    if (shown?.value == name) return emptyList()
    val own = names.firstOrNull { it.raw == home && it.writable }
    return listOf(
      if (own == null) {
        // Another app's raw contacts alone: the new one has to lead.
        Step.Add(home, Kind.NAME, name, leads = several || home == null)
      } else {
        Step.Put(own, name, leads = several)
      },
    )
  }

  private fun swapped(kind: Kind, swap: Swap, lines: List<Entry>, home: Long?): List<Step>? {
    val from = clean(swap.from)
    val to = clean(swap.to)
    if (from == to) return emptyList()
    val meant = if (from == null) emptyList() else meant(kind, from, lines) ?: return null
    if (meant.any { !it.writable }) return null
    if (to == null) return meant.map { Step.Drop(it) }
    val there = lines.filter { it !in meant && plain(kind, it.value) == plain(kind, to) }
    if (meant.isEmpty()) {
      // New, or the old one has gone meanwhile.
      return if (there.isEmpty()) listOf(Step.Add(home, kind, to)) else emptyList()
    }
    // The same number may be in several raw contacts: the old one would show
    // again if it stayed in one of them. No raw contact gets the new one twice.
    val (done, old) = meant.partition { it.value == to }
    val having = (there + done).map { it.raw }.toMutableSet()
    return old.map { if (having.add(it.raw)) Step.Put(it, to) else Step.Drop(it) }
  }

  /** The lines that say `value`; null when it is not clear which do. */
  private fun meant(kind: Kind, value: String, lines: List<Entry>): List<Entry>? {
    val same = lines.filter { plain(kind, it.value) == plain(kind, value) }
    if (same.isNotEmpty() || kind != Kind.PHONE) return same
    // "+44 20 7946 0000" and "020 7946 0000" are one number.
    val near = lines.filter { sameEnd(it.value, value) }
    return if (near.map { plain(kind, it.value) }.distinct().size > 1) null else near
  }

  private fun clean(value: String?): String? = value?.trim()?.takeIf { it.isNotEmpty() }

  /** Without what only sets a number apart for the eye. */
  private fun plain(kind: Kind, value: String): String =
    when (kind) {
      Kind.NAME -> value
      Kind.EMAIL -> value.trim().lowercase()
      Kind.PHONE ->
        value.filterNot { it.isWhitespace() || it in "-().\u2010\u2011\u2013/" }
          .let { if (it.startsWith("00")) "+" + it.drop(2) else it }
    }

  private fun sameEnd(one: String, other: String): Boolean {
    val a = plain(Kind.PHONE, one)
    val b = plain(Kind.PHONE, other)
    // One with its country, one without.
    val (long, short) = if (a.startsWith("+")) a to b else b to a
    if (!long.startsWith("+") || short.startsWith("+")) return false
    val rest = short.trimStart('0')
    return rest.length >= NATIONAL_DIGITS && rest.all { it.isDigit() } && long.endsWith(rest)
  }

  private const val NATIONAL_DIGITS = 7
}

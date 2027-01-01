// MainActivity makes its helpers in its own fields, before Android gives it a
// context. A helper that asks the activity for one in a field of its own
// (`val resolver = activity.contentResolver`) stops the app at every start,
// and no other check starts the Android app.
import { readFileSync } from "node:fs"

const sources = "desktop/gen/android/app/src/main/java/app/crmchat/android"
const needsContext =
  /\bactivity\.(contentResolver|applicationContext|packageManager|packageName|resources|cacheDir|filesDir|assets|theme|window|intent|getSystemService|getSharedPreferences|getString)\b/
/** A field that takes its value at once: `=`, neither `get() =` nor `by lazy`, nor a function kept for later. */
const field = /^  (?:(?:private|internal) )?va[lr] \w+(?:: [^={]+)? =(?! *\{)/
const early = (source) =>
  source
    .replaceAll(/=\n\s+/g, "= ")
    .split("\n")
    .filter((line) => field.test(line) && needsContext.test(line))

const stopped = "  private val resolver: ContentResolver = activity.contentResolver"
const later = "  private val resolver: ContentResolver\n    get() = activity.contentResolver"
if (early(stopped).length !== 1 || early(later).length !== 0) throw new Error("This check no longer sees the fault.")

const [fields] = readFileSync(`${sources}/MainActivity.kt`, "utf8").split("override fun onCreate")
const helpers = new Set([...fields.matchAll(/\b([A-Z]\w+)\(this[,)]/g)].map(([, name]) => name))
if (helpers.size === 0) throw new Error("No helper found in MainActivity.kt.")
const faults = [...helpers].flatMap((name) =>
  early(readFileSync(`${sources}/${name}.kt`, "utf8")).map((line) => `${name}.kt: ${line.trim()}`),
)
if (faults.length > 0) {
  console.error(`Asked before Android gives the activity a context; the app would not start:\n${faults.join("\n")}`)
  process.exit(1)
}
console.log(`${helpers.size} helpers of MainActivity ask for no context too early.`)

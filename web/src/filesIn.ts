/**
 * Files put into the open chat without its paper clip, as in Telegram
 * Desktop: pasted (a screenshot, files copied in the file manager) or
 * dropped anywhere on the page. They wait in the send preview like picked
 * ones (`ChoseAttachment`).
 */
import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Stream from 'effect/Stream'

/**
 * The files a paste or a drop brings. None when it brings text as well: a
 * word processor adds a picture of the words it copies, and the words are
 * what is meant.
 */
export const filesOf = (
  data: Pick<DataTransfer, 'files' | 'getData'> | null,
): ReadonlyArray<File> =>
  data === null || data.getData('text/plain') !== '' ? [] : [...data.files]

/** Whether what is dragged over the page is files. */
const dragsFiles = (event: DragEvent) =>
  event.dataTransfer?.types.includes('Files') === true

/** The files pasted into or dropped on the page, each time. */
export const filesIn = (page: Document): Stream.Stream<ReadonlyArray<File>> =>
  Stream.callback<ReadonlyArray<File>>(queue =>
    Effect.acquireRelease(
      Effect.sync(() => {
        const listening = new AbortController()
        const { signal } = listening
        const take = (event: Event, data: DataTransfer | null) => {
          const files = filesOf(data)
          if (files.length > 0) {
            event.preventDefault()
            Queue.offerUnsafe(queue, files)
          }
        }
        page.addEventListener(
          'paste',
          event => {
            take(event, event.clipboardData)
          },
          { signal },
        )
        // Without this the browser opens a dropped file in the page's place.
        page.addEventListener(
          'dragover',
          event => {
            if (dragsFiles(event)) {
              event.preventDefault()
            }
          },
          { signal },
        )
        page.addEventListener(
          'drop',
          event => {
            if (dragsFiles(event)) {
              event.preventDefault()
            }
            take(event, event.dataTransfer)
          },
          { signal },
        )
        return listening
      }),
      listening => Effect.sync(() => listening.abort()),
    ),
  )

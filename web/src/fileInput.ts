/**
 * Every file input of the page forgets its files once they were taken, so
 * choosing the same one again counts too.
 *
 * Never `.value('')` on a file input: that is put back on every redraw, and
 * one can come between the input getting its files and its `change`, which
 * then has none: the person chose a file and nothing happened.
 */
export const forgetChosenFiles = (page: Document): void => {
  page.addEventListener('change', ({ target }) => {
    if (target instanceof HTMLInputElement && target.type === 'file') {
      // After the page has read them.
      setTimeout(() => {
        target.value = ''
      }, 0)
    }
  })
}

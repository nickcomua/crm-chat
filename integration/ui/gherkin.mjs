// A small Gherkin parser for the subset the scenarios use (scenarios/*.feature
// and scenarios/ui-only/*.feature): Feature, its description, Background,
// Rule, Scenario (Example), Scenario Outline (Scenario Template) with tagged
// Examples, tags, comments, steps (Given, When, Then, And, But, *), data
// tables and doc strings. Outlines are expanded: each Examples row is a
// scenario, `<name>` replaced in its title, steps, tables and doc strings.
//
// No dependency: the flake builds the runner offline and the web shell's
// node_modules has no Gherkin package (docs/plans/network-contract.md, "The
// UI half").

const KEYWORDS = ['Given ', 'When ', 'Then ', 'And ', 'But ', '* ']

const tagsOf = line =>
  line
    .split(/\s+/)
    .filter(word => word.startsWith('@'))
    .map(tag => tag.slice(1))

const cells = line =>
  line
    .trim()
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split(/(?<!\\)\|/)
    .map(cell => cell.trim().replace(/\\\|/g, '|').replace(/\\n/g, '\n').replace(/\\\\/g, '\\'))

/**
 * Parses one feature file's text. Answers
 * `{ name, tags, description, background: [steps], scenarios: [...] }`,
 * each scenario `{ name, tags (its own, its Examples', the feature's and
 * its rule's), line, steps: [{ keyword, text, line, table?, docString? }] }`
 * with the Background's steps (the feature's, then its rule's) first.
 */
export const parseFeature = (source, path = '<feature>') => {
  const lines = source.split(/\r?\n/)
  const feature = { path, name: '', tags: [], description: [], background: [], scenarios: [] }
  let pendingTags = []
  // What steps are added to: the background, a scenario or an outline.
  let current
  let rule
  let outline
  let examples
  let lastStep
  let inDoc
  const fail = (at, message) => {
    throw new Error(`${path}:${at + 1}: ${message}`)
  }

  const finishOutline = () => {
    if (outline === undefined) return
    if (outline.examples.length === 0) fail(outline.line - 1, `the outline "${outline.name}" has no Examples`)
    for (const block of outline.examples) {
      const [header, ...rows] = block.rows
      if (header === undefined) fail(block.line - 1, 'Examples without a header row')
      rows.forEach((row, index) => {
        const values = Object.fromEntries(header.map((name, i) => [name, row[i] ?? '']))
        const fill = text => text.replace(/<([^<>]+)>/g, (whole, name) => (name in values ? values[name] : whole))
        feature.scenarios.push({
          // A title without a <name> takes its row's values, so each is told apart.
          name: `${fill(outline.name)}${block.name === '' ? '' : ` (${block.name})`}${/<[^<>]+>/.test(outline.name) ? '' : ` [${row.join(', ')}]`}`,
          example: index + 1,
          tags: [...new Set([...feature.tags, ...(outline.rule?.tags ?? []), ...outline.tags, ...block.tags])],
          line: block.rowLines[index],
          background: [...feature.background, ...(outline.rule?.background ?? [])],
          steps: outline.steps.map(step => ({
            ...step,
            text: fill(step.text),
            ...(step.table === undefined ? {} : { table: step.table.map(r => r.map(fill)) }),
            ...(step.docString === undefined ? {} : { docString: fill(step.docString) }),
          })),
        })
      })
    }
    outline = undefined
    examples = undefined
  }

  lines.forEach((raw, at) => {
    if (inDoc !== undefined) {
      if (raw.trim() === inDoc.fence) {
        lastStep.docString = inDoc.lines.join('\n')
        inDoc = undefined
        return
      }
      inDoc.lines.push(raw.startsWith(inDoc.indent) ? raw.slice(inDoc.indent.length) : raw.trimStart())
      return
    }
    const line = raw.trim()
    if (line === '' || line.startsWith('#')) return
    if (line.startsWith('@')) {
      pendingTags.push(...tagsOf(line))
      return
    }
    const take = () => {
      const tags = pendingTags
      pendingTags = []
      return tags
    }
    const head = (word, text) => (text.startsWith(`${word}:`) ? text.slice(word.length + 1).trim() : undefined)
    let name
    if ((name = head('Feature', line)) !== undefined) {
      feature.name = name
      feature.tags = take()
      current = undefined
      return
    }
    if ((name = head('Rule', line)) !== undefined) {
      finishOutline()
      rule = { name, tags: take(), background: [] }
      current = undefined
      return
    }
    if ((name = head('Background', line)) !== undefined) {
      finishOutline()
      take()
      current = rule === undefined ? feature.background : rule.background
      lastStep = undefined
      return
    }
    if ((name = head('Scenario Outline', line) ?? head('Scenario Template', line)) !== undefined) {
      finishOutline()
      outline = { name, tags: take(), line: at + 1, steps: [], examples: [], rule }
      current = outline.steps
      lastStep = undefined
      return
    }
    if ((name = head('Scenario', line) ?? head('Example', line)) !== undefined) {
      finishOutline()
      const scenario = {
        name,
        tags: [...new Set([...feature.tags, ...(rule?.tags ?? []), ...take()])],
        line: at + 1,
        background: [...feature.background, ...(rule?.background ?? [])],
        steps: [],
      }
      feature.scenarios.push(scenario)
      current = scenario.steps
      lastStep = undefined
      return
    }
    if ((name = head('Examples', line) ?? head('Scenarios', line)) !== undefined) {
      if (outline === undefined) fail(at, 'Examples outside a Scenario Outline')
      examples = { name, tags: take(), line: at + 1, rows: [], rowLines: [] }
      outline.examples.push(examples)
      current = undefined
      lastStep = undefined
      return
    }
    if (line.startsWith('|')) {
      if (examples !== undefined && current === undefined) {
        if (examples.rows.length > 0) examples.rowLines.push(at + 1)
        examples.rows.push(cells(line))
        return
      }
      if (lastStep === undefined) fail(at, 'a table with no step')
      lastStep.table = [...(lastStep.table ?? []), cells(line)]
      return
    }
    if (line.startsWith('"""') || line.startsWith('```')) {
      if (lastStep === undefined) fail(at, 'a doc string with no step')
      const fence = line.slice(0, 3)
      inDoc = { fence, indent: raw.slice(0, raw.indexOf(fence)), lines: [] }
      return
    }
    const keyword = KEYWORDS.find(word => line.startsWith(word))
    if (keyword !== undefined) {
      if (current === undefined) fail(at, `a step outside a scenario: ${line}`)
      lastStep = { keyword: keyword.trim(), text: line.slice(keyword.length).trim(), line: at + 1 }
      current.push(lastStep)
      return
    }
    // Free text: the feature's description (or a scenario's: dropped).
    if (feature.scenarios.length === 0 && current === undefined && outline === undefined) {
      feature.description.push(line)
      return
    }
    if (current !== undefined && current.length > 0) fail(at, `not a step: ${line}`)
  })
  if (inDoc !== undefined) fail(lines.length - 1, 'an unclosed doc string')
  finishOutline()
  if (feature.name === '') fail(0, 'no Feature')
  return feature
}

/** Every step text of a feature: its backgrounds' and its scenarios'. */
export const stepsOf = feature => [
  ...feature.background,
  ...feature.scenarios.flatMap(scenario => [...scenario.background.slice(feature.background.length), ...scenario.steps]),
]

#!/usr/bin/env node
// The UI half's offline check (decision 3 of docs/plans/network-contract.md):
//
//   - every step of scenarios/*.feature and scenarios/ui-only/*.feature
//     matches exactly one UI binding (steps/index.mjs);
//   - the shared bindings' sentences are exactly the network half's
//     (integration/networks/src/steps/mod.rs), so the halves cannot drift;
//   - bindings that are still `pending` (fail when run) are counted and
//     listed: none may be a shared sentence's.
//
// Run as `node coverage.mjs [repo root]`; exits 1 on a problem. run.mjs
// calls `check` before it runs anything.
import { readFileSync, readdirSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

import { parseFeature, stepsOf } from './gherkin.mjs'
import { bindings, matching } from './steps/index.mjs'

const here = dirname(fileURLToPath(import.meta.url))

/** The feature files: the shared list and the UI-only suite. */
export const featureFiles = root => {
  const dir = join(root, 'scenarios')
  const list = sub =>
    readdirSync(join(dir, sub))
      .filter(name => name.endsWith('.feature'))
      .sort()
      .map(name => ({ path: join(dir, sub, name), name: sub === '' ? name : `${sub}/${name}`, shared: sub === '' }))
  return [...list(''), ...list('ui-only')]
}

export const loadFeatures = root =>
  featureFiles(root).map(file => ({ ...file, feature: parseFeature(readFileSync(file.path, 'utf8'), file.name) }))

/** The network half's bound sentences, read from its source. */
export const networkSentences = root => {
  const source = readFileSync(join(root, 'integration/networks/src/steps/mod.rs'), 'utf8')
  return [...source.matchAll(/bind!\(\s*"((?:[^"\\]|\\.)*)"/g)].map(match => match[1].replace(/\\"/g, '"'))
}

/** Every problem, and what was counted. */
export const check = root => {
  const problems = []
  const used = new Set()
  let steps = 0
  for (const { name, shared, feature } of loadFeatures(root)) {
    for (const step of stepsOf(feature)) {
      steps += 1
      const found = matching(step.text)
      if (found.length === 1) {
        used.add(found[0])
        if (shared && found[0].pending !== undefined) problems.push(`${name}:${step.line}: a shared step is bound as pending: ${step.text}`)
      } else if (found.length === 0) {
        problems.push(`${name}:${step.line}: no UI binding for ${JSON.stringify(step.text)}`)
      } else {
        problems.push(`${name}:${step.line}: ${JSON.stringify(step.text)} matches ${found.map(b => String(b.sentence)).join(' | ')}`)
      }
    }
  }
  const ours = new Set(bindings.filter(b => b.origin === 'shared').map(b => b.sentence))
  const theirs = new Set(networkSentences(root))
  for (const sentence of theirs) if (!ours.has(sentence)) problems.push(`the network half binds ${JSON.stringify(sentence)}; the UI half does not`)
  for (const sentence of ours) if (!theirs.has(sentence)) problems.push(`the UI half binds ${JSON.stringify(sentence)} as shared; the network half does not`)
  const unused = bindings.filter(b => b.origin === 'ui-only' && !used.has(b)).map(b => String(b.sentence))
  for (const sentence of unused) problems.push(`the UI-only binding ${sentence} matches no step`)
  const pendingUsed = bindings.filter(b => b.pending !== undefined && used.has(b))
  return {
    problems,
    steps,
    bindings: bindings.length,
    shared: ours.size,
    uiOnly: bindings.length - ours.size,
    pending: pendingUsed.map(b => `${String(b.sentence)}: ${b.pending}`),
  }
}

export const report = result =>
  [
    `${result.steps} steps; ${result.bindings} UI bindings (${result.shared} shared, the network half's; ${result.uiOnly} UI-only)`,
    `${result.pending.length} UI-only bindings are pending (their scenarios fail, saying so):`,
    ...result.pending.map(line => `  - ${line}`),
    ...(result.problems.length === 0 ? ['coverage: ok'] : [`coverage: ${result.problems.length} problems`, ...result.problems.map(p => `  ${p}`)]),
  ].join('\n')

if (process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = resolve(process.argv[2] ?? join(here, '../..'))
  const result = check(root)
  console.log(report(result))
  process.exit(result.problems.length === 0 ? 0 : 1)
}

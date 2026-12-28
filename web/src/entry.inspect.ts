// The entry of the test and debuggable builds only (CRM_CHAT_INSPECTOR=1,
// vite.config.ts): the app with Effect UI's inspector around it, which reads
// the Model and the log of messages and Commands.
//
// The inspector offers its tools to `document.modelContext`, where a browser
// with WebMCP takes them. Here the page keeps them itself, in
// `crmChatInspector`, for whoever may run scripts in the page: the test
// drivers, over DevTools or WebDriver (integration/driver.mjs, `inspect`).
// So there is no server, no port and no change to the page's policy, and
// another app on a phone has nothing to connect to.
import { DevTools } from '@effect/ui-devtools'

import { start } from './start'

type Tool = Readonly<{
  name: string
  description: string
  inputSchema?: object
  execute: (input: unknown) => Promise<unknown>
}>

const PREFIX = 'effect_ui_'
const tools = new Map<string, Tool>()

Object.defineProperty(document, 'modelContext', {
  configurable: true,
  value: {
    registerTool: (
      tool: Tool,
      options?: Readonly<{ signal?: AbortSignal }>,
    ) => {
      const name = tool.name.replace(PREFIX, '')
      tools.set(name, tool)
      options?.signal?.addEventListener('abort', () => tools.delete(name))
    },
  },
})

Object.defineProperty(globalThis, 'crmChatInspector', {
  value: {
    tools: () =>
      [...tools].map(([name, { description, inputSchema }]) => ({
        name,
        description,
        inputSchema,
      })),
    call: (name: string, input: unknown) => {
      const tool = tools.get(name)
      return tool === undefined
        ? Promise.reject(new Error(`the inspector has no tool ${name}`))
        : tool.execute(input)
    },
  },
})

// `panel` is the package's own option for no overlay (its Vite plugin's
// `overlay: false`): a button over a corner of the page would take clicks
// meant for the app.
// The drivers tell a Command that waits before it asks again by its `wait`
// (integration/driver.mjs, `pending`).
const options = {
  panel: false,
  size: 2_000,
  fields: ['wait'],
  webMcp: { dispatch: true },
}
// Only debug builds have this entry, so an experimental API is fine here.
// oxlint-disable-next-line effecttsgo/experimental-api-usage
start(DevTools.layer(options))

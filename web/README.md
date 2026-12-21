# CRM Chat Web Shell

An Effect UI (`effect/ui`) web application built with Effect v4.

## Getting Started

Serve the Nix-built website with `vite preview`. The Telegram app
credentials are built in (`src/telegramApp.ts`, see `../docs/secrets.md`):

```bash
nix run .#website-serve --accept-flake-config   # http://127.0.0.1:4173/
```

For UI work without TDLib:

```bash
npm install
npm run dev
```

## Reading and driving the app without a browser driver

`@effect/ui-devtools` has an MCP server that reads the app's state and message
log, and sends it messages. It needs an open page, but no browser driver:

```bash
CRM_CHAT_DEVTOOLS=1 npm run dev      # http://127.0.0.1:4774/mcp
CRM_CHAT_DEVTOOLS=4811 npm run dev   # the same on another port
```

Tools: `get_state` (the Model), `list_entries`, `get_chain`, `get_message_schema`,
`dispatch` (for example `{"_tag":"ClickedTheme"}` to instance 0), `wait`,
`find_instances` (by CSS selector) and more; see
`node_modules/@effect/ui-devtools/README.md`. It skips the DOM, so it does not
prove that a button can be seen or clicked: keep the UI scenarios for that. The
server has no token and shows the open account's chats to every local user, so
it is off unless asked for, and never in a build.

The test builds have the same tools without a server:
`CRM_CHAT_INSPECTOR=1 npm run build` puts them in the page as
`crmChatInspector.tools()` and `crmChatInspector.call('get_state', {...})`, for
whoever may run scripts in it over DevTools or WebDriver. `.#desktop-mock`,
`.#android.debuggable` and `.#android.inspectable` are built so. Any other
build stops if the inspector gets into it, and `checks.inspector` looks for it
in the released sites. On Android the WebView's DevTools socket takes only adb's
shell, root and the app itself, so other apps cannot reach the tools.

## Learn More

- [Effect Documentation](https://effect.website)

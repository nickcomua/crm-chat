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

## Learn More

- [Effect Documentation](https://effect.website)

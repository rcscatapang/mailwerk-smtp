# Mailwerk

A macOS menubar app that catches email from local development. Your app sends to a local SMTP server, and Mailwerk shows the message instead of delivering it.

> **Status:** scaffold. The menubar app runs, but the SMTP server and the inbox are not built yet.

## Planned for the first release

- An SMTP server on `127.0.0.1` with a configurable port. It accepts any username and password.
- An inbox with HTML, text, header, and raw source views, plus attachments.
- One mailbox per project, chosen by the SMTP username.
- A native notification when a message arrives.

## Design rules

- Only Rust opens sockets and touches storage. The React UI calls Tauri commands.
- The SMTP server listens on `127.0.0.1` only, so other machines on the network cannot reach it.
- Caught HTML is untrusted. The UI renders it in a sandboxed frame with scripts disabled and remote content blocked.

## Stack

| Layer | Choice |
|---|---|
| Shell | Tauri 2 |
| Core | Rust |
| UI | React 19, TypeScript, Vite |
| Styling | Tailwind CSS v4, shadcn/ui |
| Data fetching | TanStack Query over Tauri commands |

## Development

Prerequisites: Rust (stable, via rustup), Node.js 22 or later, Xcode Command Line Tools.

```sh
npm install
npm run tauri dev     # run the app with hot reload
npm run tauri build   # produce a local .app and .dmg
```

Run these checks before committing:

```sh
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
```

## License

[MIT](LICENSE)

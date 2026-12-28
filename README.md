<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="src/assets/mailwerk-lockup-dark.svg">
    <img src="src/assets/mailwerk-lockup-light.svg" alt="Mailwerk" width="281">
  </picture>
</h1>

A macOS menubar app that catches email from local development. Your app sends to a local SMTP server, and Mailwerk shows the message instead of delivering it.

## Download

Get the `.dmg` from the [latest release](https://github.com/rcscatapang/mailwerk-smtp/releases/latest), open it, and drag Mailwerk to Applications. You need a Mac with Apple silicon and macOS 13.3 or later.

Apple has not checked this app, so macOS blocks it the first time you open it. To allow it, go to System Settings > Privacy & Security and click **Open Anyway**.

## Features

- **One mailbox per project.** The SMTP username names the mailbox, and the first message creates it.
- **Real previews.** See the HTML at desktop and mobile widths and in dark mode, plus the text, headers, raw source, and attachments.
- **Email checks.** Find missing text versions, misleading links, and HTML or CSS that Gmail, Outlook, or Apple Mail does not support.
- **Link checks.** Request every link in a message and see which ones fail. Nothing is requested until you press the button.
- **Failed sends.** When your app cannot send, see the reason and the SMTP conversation.
- **Search and notifications.** Search one mailbox or all of them, and mute the noisy ones.
- **Coding agents.** Claude Code and other MCP clients can read your caught mail. This is off by default.

## Connect a project

Point your app at Mailwerk with any password and TLS off. For Laravel, that is:

```sh
MAIL_MAILER=smtp
MAIL_HOST=127.0.0.1
MAIL_PORT=2525
MAIL_USERNAME=my-project
MAIL_PASSWORD=null
```

Settings has steps to paste for other stacks, including Symfony, WordPress, Nodemailer, Django, Rails, Spring Boot, .NET, Phoenix, Go, and Rust. It can also send a test email.

## Security

- The SMTP server and the agent server listen on `127.0.0.1` only.
- Previews run in a sandboxed frame that blocks scripts, forms, and frames. A setting also blocks remote content.
- Agents can only read, and every request needs a token.

## Development

Mailwerk uses Tauri 2, Rust, SQLite, React, and Tailwind CSS. You need stable Rust, Node.js 22.18 or later, and the Xcode Command Line Tools.

```sh
npm install
npm run tauri dev     # run the app with hot reload
npm run tauri build   # produce a local .app and .dmg
```

Run these checks before you open a pull request:

```sh
npm run build
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

Only Rust touches stored mail and runs the servers. The React UI calls Tauri commands.

## License

[MIT](LICENSE)

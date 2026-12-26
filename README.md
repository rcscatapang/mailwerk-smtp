<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="src/assets/mailwerk-lockup-dark.svg">
    <img src="src/assets/mailwerk-lockup-light.svg" alt="Mailwerk" width="281">
  </picture>
</h1>

A macOS menubar app that catches email from local development. Your app sends to a local SMTP server, and Mailwerk shows the message instead of delivering it.

> **Status:** early development. There is no release yet, so build it from source.

## What works now

- An SMTP server on `127.0.0.1:2525`. It accepts any username and password. Messages can be up to 25 MB.
- One mailbox per project. The SMTP username names it, ignoring case, and the first message creates it. Mail sent without a username goes to "No project".
- One window with your mailboxes, the message list, and the open message. New mail appears at once, and the up and down arrows move through messages.
- Unread counts for each mailbox. Opening a message marks it as read, and one button marks a whole mailbox. Right-click a message to mark it as unread, save it, or delete it. Swipe left on it, or drag it with a mouse, to mark or delete it.
- Search by subject, sender, recipient, and body, in one mailbox or in all of them.
- The Delete key removes the open message. A mailbox can be emptied or deleted after a confirmation.
- Keyboard shortcuts for messages, mailboxes, views, and text size. The menu bar shows them, and Settings lists them all.
- A notification when mail arrives. Messages that arrive together share one, and each mailbox can be muted.
- Each mailbox keeps its newest 500 messages. You can change the limit in Settings.
- An HTML preview with the remote images, web fonts, and embedded images a customer would see. Links open in your browser. A setting blocks remote content.
- Desktop and mobile widths for the preview, so you can see an email's phone layout.
- Text, HTML source, header, and raw source views, each with a copy button. "Details" shows every recipient, including Bcc.
- To, Cc, Bcc, and Reply-To, each on its own line.
- The SMTP conversation of each message, with the login hidden.
- The reason when an app fails to send, such as TLS being on or a message over 25 MB. These reports are cleared when Mailwerk quits.
- Checks for common mistakes, such as a missing text version, a link that shows one site and opens another, or an address that works only on your computer. They also list the HTML and CSS that Gmail, Outlook, or Apple Mail does not support, with data from [Can I email](https://www.caniemail.com). The checks send no requests.
- A list of the links in a message. "Check links" requests each one and shows whether it works. Nothing is requested before you press it. It never requests the links of the List-Unsubscribe header, which are listed too.
- Attachments can be saved, and any message can be saved as an `.eml` file.
- Coding agents such as Claude Code can list mailboxes, search messages, and read a message over MCP. This is off until you turn it on in Settings, which shows the command to connect Claude Code.
- Messages are kept after a restart.
- A menubar menu with the server state and the unread count. Mailwerk keeps catching mail with its window closed, and its Dock icon shows only while a window is open.
- A Settings page for the port, notifications, storage, and launching at login. A login launch opens no window.
- Light and dark mode. Mailwerk follows macOS unless you choose one in Settings.
- Small, normal, or large text in the app, in the system, rounded, or mono font of macOS. Email previews keep their own size and fonts.

To connect a project, open Settings and choose its stack under "Connect a project". Mailwerk shows the settings to paste, with your port and project name, and can send a test email. The empty window shows the same steps. These stacks are listed:

- PHP: Laravel, Symfony, WordPress, PHPMailer
- JavaScript: Nodemailer, which also covers Next.js and NestJS
- Python: Django, Flask, FastAPI, smtplib
- Ruby on Rails, Spring Boot, .NET, Phoenix
- Go: Laravel Go, net/smtp
- Rust: Laravel Rust, lettre

Any other app that sends over SMTP can use host `127.0.0.1`, port `2525`, the project name as the username, and any password. Leave TLS off. For Laravel PHP, that is:

```sh
MAIL_MAILER=smtp
MAIL_HOST=127.0.0.1
MAIL_PORT=2525
MAIL_USERNAME=my-project
MAIL_PASSWORD=null
```

If port 2525 is already in use, the window names the app that holds it and lets you choose another port.

## Design rules

- Only Rust touches storage and runs the SMTP server. The React UI calls Tauri commands. The one thing the UI loads from the network is the remote content of the message you preview. Rust sends requests only when you check links.
- The SMTP server listens on `127.0.0.1` only, so other machines on the network cannot reach it.
- Agents can only read. They connect to a separate port on `127.0.0.1`, and every request needs a token. Requests from web pages are refused.
- Caught HTML is untrusted. It has its own URL scheme and is shown in a sandboxed frame. Its content policy always blocks scripts, forms, and frames, and blocks remote images, fonts, and styles when you turn remote content off.

## Stack

| Layer | Choice |
|---|---|
| Shell | Tauri 2 |
| Core | Rust, Tokio, SQLite, rmcp |
| UI | React 19, TypeScript, Vite |
| Styling | Tailwind CSS v4, shadcn/ui |
| Data fetching | TanStack Query over Tauri commands |

## Development

Prerequisites: Rust (stable, via rustup), Node.js 22.18 or later, Xcode Command Line Tools.

```sh
npm install
npm run tauri dev     # run the app with hot reload
npm run tauri build   # produce a local .app and .dmg
```

Run these checks before committing:

```sh
npm run build
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

To update the email client data in `client_support.json`, run `npm run update-client-support`.

## License

[MIT](LICENSE)

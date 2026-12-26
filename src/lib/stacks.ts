interface Step {
  /** Says where the snippet goes. */
  instruction: string;
  snippet: string;
}

interface Stack {
  label: string;
  /** What else the project needs. */
  note?: string;
  steps: (project: string, port: number) => Step[];
}

/** Quotes a value only when Laravel's `.env` parser needs it. */
function envValue(value: string): string {
  if (/^[\w.@-]+$/.test(value)) return value;
  return `"${value.replace(/[\\"$]/g, "\\$&")}"`;
}

/** A string in JavaScript, Python, C#, Go, and Rust. */
function doubleQuoted(value: string): string {
  return JSON.stringify(value);
}

/** A string in PHP and Ruby, where double quotes would expand variables. */
function singleQuoted(value: string): string {
  return `'${value.replace(/[\\']/g, "\\$&")}'`;
}

function elixirString(value: string): string {
  return doubleQuoted(value).replace(/#\{/g, "\\#{");
}

/** Java reads `.properties` files as Latin-1, so other characters are escaped. */
function propertiesValue(value: string): string {
  return value
    .replace(/\\/g, "\\\\")
    .replace(
      /[^\x20-\x7e]/g,
      (unit) => `\\u${unit.charCodeAt(0).toString(16).padStart(4, "0")}`,
    );
}

/**
 * The stacks to choose from, in menu order. Mailwerk accepts any password, but
 * several mail libraries skip the login when it is empty.
 */
export const STACKS = {
  laravel: {
    label: "Laravel PHP",
    steps: (project, port) => [
      {
        instruction:
          "In the project's .env file, replace the lines with these names:",
        snippet: `MAIL_MAILER=smtp
MAIL_HOST=127.0.0.1
MAIL_PORT=${port}
MAIL_USERNAME=${envValue(project)}
MAIL_PASSWORD=null`,
      },
    ],
  },
  laravelGo: {
    label: "Laravel Go",
    note: "Laravel Go has no SMTP mailer of its own, so these steps add one.",
    steps: (project, port) => [
      {
        instruction: "Save this as mails/mailwerk.go:",
        snippet: `package mails

import (
	"context"
	"net/smtp"
	"slices"

	"go.laravel.com/mail"
)

type Mailwerk struct{}

func (Mailwerk) Send(ctx context.Context, email *mail.Email) error {
	message, err := email.MIME(ctx)
	if err != nil {
		return err
	}

	var to []string
	for _, address := range slices.Concat(email.To, email.CC, email.BCC) {
		to = append(to, address.Email)
	}

	auth := smtp.PlainAuth("", ${doubleQuoted(project)}, "mailwerk", "127.0.0.1")
	return smtp.SendMail("127.0.0.1:${port}", auth, email.From.Email, to, message)
}`,
      },
      {
        instruction:
          "In bootstrap/app.go, import app/mails and add this to laravel.Options:",
        snippet: `Register: func(app *laravel.Registrar) error {
	app.Mailer("mailwerk", mails.Mailwerk{})
	return nil
},`,
      },
      {
        instruction: "In the project's .env file, change MAIL_MAILER to this:",
        snippet: "MAIL_MAILER=mailwerk",
      },
    ],
  },
  laravelRust: {
    label: "Laravel Rust",
    note: "Laravel Rust has no SMTP mailer of its own, so these steps add one.",
    steps: (project, port) => [
      {
        instruction: "Run this command in the project:",
        snippet:
          "cargo add lettre --no-default-features --features smtp-transport,tokio1",
      },
      {
        instruction: "Save this as src/mailwerk.rs:",
        snippet: `use laravel::mail::{Email, SentMessage, Transport};
use lettre::address::Envelope;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

pub struct Mailwerk;

impl Transport for Mailwerk {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let mut to = Vec::new();
        for address in email.to().iter().chain(email.cc()).chain(email.bcc()) {
            to.push(address.email().parse()?);
        }
        let envelope = Envelope::new(Some(email.from().email().parse()?), to)?;

        AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous("127.0.0.1")
            .port(${port})
            .credentials(Credentials::new(${doubleQuoted(project)}.into(), "mailwerk".into()))
            .build()
            .send_raw(&envelope, &email.to_mime().await?)
            .await?;
        Ok(SentMessage::new(email.id()))
    }
}`,
      },
      {
        instruction: "Add this line to src/lib.rs:",
        snippet: "mod mailwerk;",
      },
      {
        instruction:
          "In src/app.rs, add these calls after Application::configure():",
        snippet: `.with_config(|config, _| {
    config.mail.add_mailer(
        "mailwerk",
        laravel::config::mail::MailerConfig::custom("mailwerk"),
    );
})
.with_services(|app| {
    app.mail()
        .extend("mailwerk", async |_, _| Ok(crate::mailwerk::Mailwerk));
})`,
      },
      {
        instruction: "In the project's .env file, change MAIL_MAILER to this:",
        snippet: "MAIL_MAILER=mailwerk",
      },
    ],
  },
  symfony: {
    label: "Symfony",
    steps: (project, port) => [
      {
        instruction: "Paste this line into the project's .env.local file:",
        snippet: `MAILER_DSN="smtp://${encodeURIComponent(project)}:mailwerk@127.0.0.1:${port}"`,
      },
    ],
  },
  wordpress: {
    label: "WordPress",
    note: "Create the mu-plugins folder if it does not exist. WordPress loads the file without activation.",
    steps: (project, port) => [
      {
        instruction: "Save this as wp-content/mu-plugins/mailwerk.php:",
        snippet: `<?php
add_action('phpmailer_init', function ($mailer) {
    $mailer->isSMTP();
    $mailer->Host = '127.0.0.1';
    $mailer->Port = ${port};
    $mailer->SMTPAuth = true;
    $mailer->Username = ${singleQuoted(project)};
    $mailer->Password = 'mailwerk';
});`,
      },
    ],
  },
  phpmailer: {
    label: "PHP (PHPMailer)",
    steps: (project, port) => [
      {
        instruction: "Set these on your PHPMailer object, here named $mailer:",
        snippet: `$mailer->isSMTP();
$mailer->Host = '127.0.0.1';
$mailer->Port = ${port};
$mailer->SMTPAuth = true;
$mailer->Username = ${singleQuoted(project)};
$mailer->Password = 'mailwerk';`,
      },
    ],
  },
  nodemailer: {
    label: "Node.js, Next.js, NestJS (Nodemailer)",
    steps: (project, port) => [
      {
        instruction: "Create the Nodemailer transport with these options:",
        snippet: `const transport = nodemailer.createTransport({
  host: "127.0.0.1",
  port: ${port},
  auth: { user: ${doubleQuoted(project)}, pass: "mailwerk" },
});`,
      },
    ],
  },
  django: {
    label: "Django",
    steps: (project, port) => [
      {
        instruction: "Paste these lines into the project's settings.py:",
        snippet: `EMAIL_BACKEND = "django.core.mail.backends.smtp.EmailBackend"
EMAIL_HOST = "127.0.0.1"
EMAIL_PORT = ${port}
EMAIL_HOST_USER = ${doubleQuoted(project)}
EMAIL_HOST_PASSWORD = "mailwerk"
EMAIL_USE_TLS = False
EMAIL_USE_SSL = False`,
      },
    ],
  },
  flask: {
    label: "Flask (Flask-Mail)",
    steps: (project, port) => [
      {
        instruction: "Add these lines before you create the Mail object:",
        snippet: `app.config.update(
    MAIL_SERVER="127.0.0.1",
    MAIL_PORT=${port},
    MAIL_USERNAME=${doubleQuoted(project)},
    MAIL_PASSWORD="mailwerk",
    MAIL_USE_TLS=False,
    MAIL_USE_SSL=False,
)`,
      },
    ],
  },
  fastapi: {
    label: "FastAPI (fastapi-mail)",
    steps: (project, port) => [
      {
        instruction: "Use this as the fastapi-mail connection config:",
        snippet: `conf = ConnectionConfig(
    MAIL_SERVER="127.0.0.1",
    MAIL_PORT=${port},
    MAIL_USERNAME=${doubleQuoted(project)},
    MAIL_PASSWORD="mailwerk",
    MAIL_FROM="app@example.com",
    MAIL_STARTTLS=False,
    MAIL_SSL_TLS=False,
)`,
      },
    ],
  },
  python: {
    label: "Python (smtplib)",
    steps: (project, port) => [
      {
        instruction: "Send a message with this code:",
        snippet: `with smtplib.SMTP("127.0.0.1", ${port}) as smtp:
    smtp.login(${doubleQuoted(project)}, "mailwerk")
    smtp.send_message(message)`,
      },
    ],
  },
  rails: {
    label: "Ruby on Rails",
    steps: (project, port) => [
      {
        instruction:
          "Paste these lines into the configure block of config/environments/development.rb:",
        snippet: `config.action_mailer.delivery_method = :smtp
config.action_mailer.perform_deliveries = true
config.action_mailer.smtp_settings = {
  address: '127.0.0.1',
  port: ${port},
  user_name: ${singleQuoted(project)},
  password: 'mailwerk',
  authentication: :plain
}`,
      },
    ],
  },
  spring: {
    label: "Spring Boot",
    note: "The project needs the spring-boot-starter-mail dependency.",
    steps: (project, port) => [
      {
        instruction: "Paste these lines into application.properties:",
        snippet: `spring.mail.host=127.0.0.1
spring.mail.port=${port}
spring.mail.username=${propertiesValue(project)}
spring.mail.password=mailwerk`,
      },
    ],
  },
  dotnet: {
    label: ".NET (MailKit)",
    note: "The file needs using lines for MailKit, MailKit.Net.Smtp, and MailKit.Security.",
    steps: (project, port) => [
      {
        instruction: "Send a message with this code:",
        snippet: `using var client = new SmtpClient();
await client.ConnectAsync("127.0.0.1", ${port}, SecureSocketOptions.None);
await client.AuthenticateAsync(${doubleQuoted(project)}, "mailwerk");
await client.SendAsync(message);
await client.DisconnectAsync(true);`,
      },
    ],
  },
  go: {
    label: "Go (net/smtp)",
    steps: (project, port) => [
      {
        instruction: "Send a message with this code:",
        snippet: `auth := smtp.PlainAuth("", ${doubleQuoted(project)}, "mailwerk", "127.0.0.1")
err := smtp.SendMail("127.0.0.1:${port}", auth, from, to, message)`,
      },
    ],
  },
  phoenix: {
    label: "Phoenix (Swoosh)",
    note: "Replace my_app and MyApp with your app's names. The project needs the gen_smtp package.",
    steps: (project, port) => [
      {
        instruction: "Paste these lines into config/dev.exs:",
        snippet: `config :my_app, MyApp.Mailer,
  adapter: Swoosh.Adapters.SMTP,
  relay: "127.0.0.1",
  port: ${port},
  username: ${elixirString(project)},
  password: "mailwerk",
  auth: :always,
  tls: :never`,
      },
    ],
  },
  rust: {
    label: "Rust (lettre)",
    steps: (project, port) => [
      {
        instruction: "Create the lettre transport with this code:",
        snippet: `let mailer = SmtpTransport::builder_dangerous("127.0.0.1")
    .port(${port})
    .credentials(Credentials::new(${doubleQuoted(project)}.into(), "mailwerk".into()))
    .build();`,
      },
    ],
  },
  other: {
    label: "Other",
    note: "Any password works. Leave TLS and SSL off.",
    steps: (project, port) => [
      {
        instruction: "Use these SMTP settings in any app or library:",
        snippet: `Host: 127.0.0.1
Port: ${port}
Username: ${project}
Password: mailwerk`,
      },
    ],
  },
} satisfies Record<string, Stack>;

export type StackId = keyof typeof STACKS;

export const STACK_IDS = Object.keys(STACKS) as StackId[];

export function isStackId(value: unknown): value is StackId {
  return STACK_IDS.some((id) => id === value);
}

export function getStack(id: StackId): Stack {
  return STACKS[id];
}

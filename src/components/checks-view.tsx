import type { Checks, Feature, Message, Problem } from "@/lib/tauri";
import { cn } from "@/lib/utils";

export function ChecksView({ message }: { message: Message }) {
  const { problems, unsupportedFeatures, supportUpdated } = message.checks;

  return (
    <div className="min-h-0 flex-1 space-y-6 overflow-y-auto px-4 pt-2 pb-4 text-xs select-text">
      <section>
        <h2 className="text-sm font-semibold">Message</h2>
        {problems.length === 0 ? (
          <p className="pt-2 text-muted-foreground">No problems found.</p>
        ) : (
          <ul className="divide-y">
            {problems.map((problem) => (
              <ProblemItem key={problem.title} problem={problem} />
            ))}
          </ul>
        )}
        <p className="pt-2 text-muted-foreground">
          SPF, DKIM, and blacklists depend on the server that sends the real
          email, so Mailwerk cannot check them.
        </p>
      </section>
      {message.html !== null && (
        <Support features={unsupportedFeatures} updated={supportUpdated} />
      )}
    </div>
  );
}

function ProblemItem({ problem }: { problem: Problem }) {
  const isWarning = problem.level === "warning";

  return (
    <li className="space-y-1 py-2.5">
      <p className="flex items-baseline justify-between gap-4 text-sm">
        {problem.title}
        <span
          className={cn(
            "shrink-0 text-xs",
            isWarning
              ? "font-medium text-destructive"
              : "text-muted-foreground",
          )}
        >
          {isWarning ? "Warning" : "Note"}
        </span>
      </p>
      <p className="text-muted-foreground">{problem.advice}</p>
      {problem.examples.length > 0 && (
        <ul className="font-mono break-all">
          {problem.examples.map((example) => (
            <li key={example}>{example}</li>
          ))}
        </ul>
      )}
    </li>
  );
}

interface SupportProps {
  features: Feature[];
  updated: Checks["supportUpdated"];
}

function Support({ features, updated }: SupportProps) {
  return (
    <section>
      <h2 className="text-sm font-semibold">Email client support</h2>
      <p className="pt-1 text-muted-foreground">
        The HTML and CSS in this email that Gmail, Outlook, or Apple Mail does
        not support. Partial support is not listed.
      </p>
      {features.length === 0 ? (
        <p className="pt-2">Nothing found.</p>
      ) : (
        <ul className="divide-y pt-1">
          {features.map((feature) => (
            <li key={feature.url} className="space-y-1 py-2">
              <p className="flex items-baseline justify-between gap-4">
                <a
                  href={feature.url}
                  className="min-w-0 font-mono break-words text-primary hover:underline"
                >
                  {feature.title}
                </a>
                <span className="max-w-[60%] shrink-0 text-right">
                  Not in {feature.unsupported.join(", ")}
                </span>
              </p>
              <p className="text-muted-foreground">{feature.advice}</p>
            </li>
          ))}
        </ul>
      )}
      <p className="pt-2 text-muted-foreground">
        Data from{" "}
        <a
          href="https://www.caniemail.com"
          className="text-primary hover:underline"
        >
          Can I email
        </a>
        , {updated}.
      </p>
    </section>
  );
}

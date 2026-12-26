import { useQuery } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { checkLinks, type LinkResult, type Message } from "@/lib/tauri";
import { cn } from "@/lib/utils";

/** Only these open. The app refuses every other type of link. */
const OPENS = /^(https?|mailto):/i;

export function LinksView({ message }: { message: Message }) {
  // Runs only when the button is pressed. The cache keeps the results while
  // the user looks at other views.
  const check = useQuery({
    queryKey: ["checked-links", message.id],
    queryFn: () => checkLinks(message.id),
    enabled: false,
    retry: false,
  });
  const results = new Map(check.data?.map(({ url, result }) => [url, result]));
  const canCheck = message.links.some(({ url }) => /^https?:/i.test(url));

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-3 border-b px-4 py-2 text-xs text-muted-foreground">
        <Button
          variant="outline"
          size="sm"
          disabled={!canCheck || check.isFetching}
          aria-describedby="check-links-help"
          onClick={() => void check.refetch()}
        >
          {check.isFetching ? "Checking…" : "Check links"}
        </Button>
        <p id="check-links-help">
          This requests every web link once. It can use up one-time links, such
          as password resets.
        </p>
      </div>
      {check.isError && (
        <p role="alert" className="px-4 pt-3 text-sm text-destructive">
          {String(check.error)}
        </p>
      )}
      <ul className="min-h-0 flex-1 divide-y overflow-y-auto px-4 text-xs select-text">
        {message.links.map(({ text, url }, index) => (
          <li key={index} className="flex items-start gap-4 py-2.5">
            <div className="min-w-0 flex-1 space-y-0.5">
              {text && <p className="text-sm break-words">{text}</p>}
              {OPENS.test(url) ? (
                <a
                  href={url}
                  className="break-all text-blue-600 hover:underline dark:text-blue-400"
                >
                  {url}
                </a>
              ) : (
                <span className="break-all text-muted-foreground">{url}</span>
              )}
            </div>
            <Result result={results.get(url)} />
          </li>
        ))}
      </ul>
    </div>
  );
}

function Result({ result }: { result: LinkResult | undefined }) {
  if (!result) return null;
  const isWorking = result.status === "working";

  return (
    <p
      className={cn(
        "max-w-[40%] shrink-0 text-right break-words",
        isWorking
          ? "text-green-700 dark:text-green-400"
          : "font-medium text-destructive",
      )}
    >
      {describe(result)}
    </p>
  );
}

function describe(result: LinkResult): string {
  switch (result.status) {
    case "working":
      return `Working (${result.code})`;
    case "broken":
      return `Broken (${result.code})`;
    case "unreachable":
      return `Unreachable: ${result.reason}`;
  }
}

import { useEffect, useRef, useState } from "react";
import { Search, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useMenuCommands } from "@/hooks/use-menu-commands";
import { KEYS } from "@/lib/shortcuts";

/** Long enough that typing a word runs one search, not one per letter. */
const TYPING_PAUSE_MS = 150;

interface SearchFieldProps {
  /** The text it starts with. */
  initial: string;
  onSearch: (text: string) => void;
  /** `returnFocus` is true when the user closed it, not when it lost the focus. */
  onClose: (returnFocus: boolean) => void;
}

/** Takes the focus when it opens empty. Escape clears and closes it. */
export function SearchField({ initial, onSearch, onClose }: SearchFieldProps) {
  const input = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(initial);

  useEffect(() => {
    const timer = setTimeout(() => onSearch(text.trim()), TYPING_PAUSE_MS);
    return () => clearTimeout(timer);
  }, [text, onSearch]);

  useMenuCommands({ search: () => input.current?.select() });

  function close(returnFocus: boolean) {
    onSearch("");
    onClose(returnFocus);
  }

  function onBlur() {
    // Another app took the focus. The field gets it back with the window.
    if (!document.hasFocus()) return;
    if (text.trim() === "") close(false);
  }

  return (
    <div className="relative min-w-0 flex-1">
      <Search
        aria-hidden
        className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
      />
      <Input
        ref={input}
        type="search"
        aria-label="Search messages"
        placeholder="Search"
        title={`Search messages (${KEYS.search})`}
        className="pr-8 pl-7 [&::-webkit-search-cancel-button]:appearance-none"
        autoFocus={initial === ""}
        spellCheck={false}
        autoComplete="off"
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => event.key === "Escape" && close(true)}
        onBlur={onBlur}
      />
      <Button
        variant="ghost"
        size="icon"
        className="absolute top-0 right-0"
        aria-label="Close search"
        title="Close search (Esc)"
        onClick={() => close(true)}
      >
        <X aria-hidden />
      </Button>
    </div>
  );
}

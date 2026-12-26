import { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { Input } from "@/components/ui/input";

/** Long enough that typing a word runs one search, not one per letter. */
const TYPING_PAUSE_MS = 150;

interface SearchFieldProps {
  /** The text it starts with. */
  initial: string;
  onSearch: (text: string) => void;
}

/** Focused by Cmd+F. Escape clears it. */
export function SearchField({ initial, onSearch }: SearchFieldProps) {
  const input = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(initial);

  useEffect(() => {
    const timer = setTimeout(() => onSearch(text.trim()), TYPING_PAUSE_MS);
    return () => clearTimeout(timer);
  }, [text, onSearch]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (!event.metaKey || event.shiftKey || event.key !== "f") return;
      event.preventDefault();
      input.current?.select();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  function clear() {
    setText("");
    onSearch("");
    input.current?.blur();
  }

  return (
    <div className="relative">
      <Search
        aria-hidden
        className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
      />
      <Input
        ref={input}
        type="search"
        aria-label="Search messages"
        placeholder="Search"
        title="Search messages (⌘F)"
        className="pl-7"
        spellCheck={false}
        autoComplete="off"
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => event.key === "Escape" && clear()}
      />
    </div>
  );
}

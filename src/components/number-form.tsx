import { useState, type FormEvent } from "react";
import { CheckSwap } from "@/components/check-swap";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { cn } from "@/lib/utils";

interface NumberFormProps {
  /** The field's ID. The caller labels it. */
  id: string;
  buttonLabel: string;
  initial: number;
  min: number;
  max?: number;
  /** Keeps the button while the number is unchanged, to try it again. */
  canRetry?: boolean;
  isPending: boolean;
  /** Shows a check on the button. */
  justSaved: boolean;
  problem: string | null | undefined;
  onSubmit: (value: number) => void;
}

/**
 * A whole number that applies only when the button or Return is pressed. The
 * button shows once the number changes, and keeps its space until then.
 */
export function NumberForm({
  id,
  buttonLabel,
  initial,
  min,
  max,
  canRetry = false,
  isPending,
  justSaved,
  problem,
  onSubmit,
}: NumberFormProps) {
  const [value, setValue] = useState(String(initial));

  const showButton =
    canRetry || isPending || justSaved || value !== String(initial);

  function submit(event: FormEvent) {
    event.preventDefault();
    onSubmit(Number(value));
  }

  return (
    <form onSubmit={submit} className="space-y-2">
      <div className="flex items-center gap-2">
        <Input
          id={id}
          type="number"
          required
          min={min}
          max={max}
          value={value}
          onChange={(event) => setValue(event.target.value)}
          className="w-24 [appearance:textfield] tabular-nums [&::-webkit-inner-spin-button]:appearance-none"
        />
        <Button
          type="submit"
          variant="outline"
          className={cn(!showButton && "invisible")}
          disabled={isPending}
        >
          <CheckSwap done={justSaved}>{buttonLabel}</CheckSwap>
        </Button>
      </div>
      {problem && (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
    </form>
  );
}

import { useId, useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

interface NumberFormProps {
  label: string;
  buttonLabel: string;
  initial: number;
  min: number;
  max?: number;
  isPending: boolean;
  problem: string | null | undefined;
  onSubmit: (value: number) => void;
}

/** A whole number that applies only when the button or Return is pressed. */
export function NumberForm({
  label,
  buttonLabel,
  initial,
  min,
  max,
  isPending,
  problem,
  onSubmit,
}: NumberFormProps) {
  const id = useId();
  const [value, setValue] = useState(String(initial));

  function submit(event: FormEvent) {
    event.preventDefault();
    onSubmit(Number(value));
  }

  return (
    <form onSubmit={submit} className="space-y-2">
      <div className="flex items-center gap-2">
        <label htmlFor={id} className="text-sm">
          {label}
        </label>
        <Input
          id={id}
          type="number"
          required
          min={min}
          max={max}
          value={value}
          onChange={(event) => setValue(event.target.value)}
          className="w-28"
        />
        <Button type="submit" size="sm" variant="outline" disabled={isPending}>
          {buttonLabel}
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

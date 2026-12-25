import { useEffect } from "react";
import { useMutation } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";

const CONFIRMATION_MS = 1500;

export function CopyButton({
  text,
  className,
}: {
  text: string;
  className?: string;
}) {
  const copy = useMutation({
    mutationFn: () => navigator.clipboard.writeText(text),
  });
  const { isIdle, reset } = copy;

  useEffect(() => {
    if (isIdle) return;
    const timer = setTimeout(reset, CONFIRMATION_MS);
    return () => clearTimeout(timer);
  }, [isIdle, reset]);

  return (
    <Button
      variant="outline"
      size="sm"
      className={className}
      aria-live="polite"
      onClick={() => copy.mutate()}
    >
      {copy.isSuccess ? "Copied" : copy.isError ? "Copy failed" : "Copy"}
    </Button>
  );
}

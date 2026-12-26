import { useMutation } from "@tanstack/react-query";
import { Copy } from "lucide-react";
import { CheckSwap } from "@/components/check-swap";
import { Button } from "@/components/ui/button";
import { useJustDone } from "@/hooks/use-just-done";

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
  const copied = useJustDone(copy.isSuccess, copy.submittedAt);

  return (
    <Button
      variant="outline"
      className={className}
      onClick={() => copy.mutate()}
    >
      <CheckSwap done={copied}>
        <Copy aria-hidden />
      </CheckSwap>
      {copy.isError ? "Copy failed" : "Copy"}
    </Button>
  );
}

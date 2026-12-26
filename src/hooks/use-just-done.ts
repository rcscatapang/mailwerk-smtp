import { useEffect, useState } from "react";

const SHOWN_MS = 1500;

/** True for a moment after each success. `submittedAt` tells them apart. */
export function useJustDone(succeeded: boolean, submittedAt: number): boolean {
  const [expired, setExpired] = useState(0);

  useEffect(() => {
    if (!succeeded) return;
    const timer = setTimeout(() => setExpired(submittedAt), SHOWN_MS);
    return () => clearTimeout(timer);
  }, [succeeded, submittedAt]);

  return succeeded && expired !== submittedAt;
}

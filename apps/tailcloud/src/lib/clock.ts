import { useEffect, useState } from "react";

/** Injectable wall clock for live link status and refresh timers. */
export interface UiClock {
  nowSeconds(): number;
}

export const systemUiClock: UiClock = {
  nowSeconds: () => Math.floor(Date.now() / 1000),
};

export function useNowSeconds(clock: UiClock, refreshIntervalMs: number): number {
  const [now, setNow] = useState(() => clock.nowSeconds());
  useEffect(() => {
    const timer = window.setInterval(() => {
      setNow(clock.nowSeconds());
    }, refreshIntervalMs);
    return () => window.clearInterval(timer);
  }, [clock, refreshIntervalMs]);
  return now;
}

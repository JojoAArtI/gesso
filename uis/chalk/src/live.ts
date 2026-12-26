import type { Events } from "@gesso/sdk";
import { useEffect, useState } from "preact/hooks";

/** The current value of something, kept up to date. Null until it first loads. */
export function useLive<T extends keyof Events>(get: () => Promise<Events[T]>, type: T): Events[T] | null {
  const [value, set] = useState<Events[T] | null>(null);
  useEffect(() => {
    let live = true;
    let pushed = false;
    // Listen first, so nothing falls between the first look and the first event.
    const stop = gesso.on(type, (data) => {
      pushed = true;
      set(() => data);
    });
    get().then((data) => live && !pushed && set(() => data), console.error);
    return () => {
      live = false;
      stop();
    };
  }, []);
  return value;
}

/** Follow the Windows light or dark setting. */
export function useTheme() {
  const info = useLive(() => gesso.system.info(), "info.changed");
  useEffect(() => {
    if (info) document.documentElement.classList.toggle("dark", info.dark);
  }, [info?.dark]);
  return info;
}

export function useNow() {
  const [now, set] = useState(() => new Date());
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => {
      set(new Date());
      // Wake just after the minute turns. That's all a clock without seconds needs.
      timer = setTimeout(tick, 60_050 - (Date.now() % 60_000));
    };
    tick();
    return () => clearTimeout(timer);
  }, []);
  return now;
}

/** For clicks whose failure needs no message: the window closed a moment earlier, say. */
export const attempt = (call: Promise<unknown>) => void call.catch(console.error);

// Drawn on a 20 by 20 grid.
const draw = (path: string) => (
  <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
    <path d={path} />
  </svg>
);

export const Offline = () => draw("M4 4l12 12M5.5 11a6.5 6.5 0 0 1 3-1.7M2.8 8a10 10 0 0 1 3-2M9 5a10 10 0 0 1 8.2 3M10 15.5h.01");
export const Wired = () => draw("M4 4h12v8H4zM10 12v4M6.5 16h7");
export const Wifi = ({ bars }: { bars: number }) =>
  draw(
    ["M10 15.5h.01", "M7.4 12.7a3.7 3.7 0 0 1 5.2 0", "M5 10a7 7 0 0 1 10 0", "M2.6 7.2a10.5 10.5 0 0 1 14.8 0"]
      .slice(0, Math.max(1, Math.min(4, bars)))
      .join(""),
  );
export const Sound = ({ percent, muted }: { percent: number; muted: boolean }) =>
  draw(
    "M3 8v4h2.5L9 15V5L5.5 8z" +
      (muted || percent === 0 ? "M12.5 8l4 4M16.5 8l-4 4" : "M12 8a3 3 0 0 1 0 4" + (percent > 50 ? "M14.3 5.7a6 6 0 0 1 0 8.6" : "")),
  );
export const Battery = ({ percent, charging }: { percent: number; charging: boolean }) => (
  <svg width="24" height="20" viewBox="0 0 24 20" aria-hidden="true">
    <rect x="2" y="5.5" width="17" height="9" rx="2.5" />
    <path d="M21.5 8.7v2.6" />
    <rect
      x="4" y="7.5" height="5" rx="1" stroke="none"
      width={Math.max(1.5, (13 * percent) / 100)}
      fill={percent <= 15 && !charging ? "#c8452f" : "currentColor"}
      opacity={charging ? 0.45 : 1}
    />
    {charging && <path d="M11.5 3.5L8 10.5h4.5L10 16.5" />}
  </svg>
);
/** A loaded brush stroke: the button that opens the launcher. */
export const Mark = () => (
  <svg width="26" height="26" viewBox="0 0 26 26" aria-hidden="true" style="stroke-width:5">
    <path d="M5 16.5C8 8.5 12 7 13.5 10.5S15 19 21 10" />
  </svg>
);

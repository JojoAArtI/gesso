import "./theme.css";
import "./widgets.css";
import type { Metrics } from "@gesso/sdk";
import { render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { attempt, useNow, useTheme } from "./live";

function Widgets() {
  useTheme();
  const now = useNow();
  return (
    <main class="sheet">
      <Time now={now} />
      <Month now={now} />
      <Load />
      <Note />
    </main>
  );
}

function Time({ now }: { now: Date }) {
  const parts = new Intl.DateTimeFormat([], { hour: "numeric", minute: "2-digit" }).formatToParts(now);
  const half = parts.find((p) => p.type === "dayPeriod")?.value;
  const time = parts.filter((p) => p.type !== "dayPeriod").map((p) => p.value).join("").trim();
  return (
    <header>
      <div class="time num">{time}{half && <small>{half}</small>}</div>
      <div class="day">{now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}</div>
    </header>
  );
}

function Month({ now }: { now: Date }) {
  const locale = new Intl.Locale(navigator.language) as Intl.Locale & { getWeekInfo?: () => { firstDay: number } };
  const firstDay = (locale.getWeekInfo?.().firstDay ?? 1) % 7;
  const [year, month] = [now.getFullYear(), now.getMonth()];
  const blanks = (new Date(year, month, 1).getDay() - firstDay + 7) % 7;
  const days = new Date(year, month + 1, 0).getDate();
  // 1 January 2023 was a Sunday.
  const names = Array.from({ length: 7 }, (_, i) => new Date(2023, 0, 1 + firstDay + i).toLocaleDateString([], { weekday: "narrow" }));
  return (
    <section class="month num" aria-label="This month">
      {names.map((n, i) => <span class="name" key={i}>{n}</span>)}
      {Array.from({ length: blanks }, (_, i) => <span key={`b${i}`} />)}
      {Array.from({ length: days }, (_, i) => <span key={i + 1} class={i + 1 === now.getDate() ? "today" : ""}>{i + 1}</span>)}
    </section>
  );
}

function Load() {
  const [m, set] = useState<Metrics | null>(null);
  useEffect(() => {
    const look = () => attempt(gesso.system.metrics().then(set));
    look();
    const timer = setInterval(look, 2000);
    return () => clearInterval(timer);
  }, []);
  if (!m) return null;
  const gb = (mb: number) => (mb / 1024).toFixed(1);
  return (
    <section class="load num">
      <div style={{ "--at": `${m.cpuPercent}%` }}>Processor<span>{m.cpuPercent}%</span><i /></div>
      <div style={{ "--at": `${m.memoryPercent}%` }}>Memory<span>{gb(m.memoryUsedMb)} of {gb(m.memoryTotalMb)} GB</span><i /></div>
    </section>
  );
}

function Note() {
  const [text, setText] = useState("");
  const timer = useRef<ReturnType<typeof setTimeout>>();
  useEffect(() => attempt(gesso.settings.all().then((s) => typeof s.note === "string" && setText(s.note))), []);
  const save = (value: string, wait: number) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => attempt(gesso.settings.set({ key: "note", value })), wait);
  };
  return (
    <textarea
      class="note" spellcheck={false} placeholder="Write something down" aria-label="Note" value={text}
      onInput={(e) => { setText(e.currentTarget.value); save(e.currentTarget.value, 500); }}
      onBlur={() => save(text, 0)}
    />
  );
}

render(<Widgets />, document.getElementById("app")!);

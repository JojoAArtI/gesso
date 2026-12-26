import "./theme.css";
import "./launcher.css";
import type { AppInfo } from "@gesso/sdk";
import { render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { attempt, useTheme } from "./live";

const ACROSS = 5;

function Launcher() {
  useTheme();
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<AppInfo[] | null>(null);
  const [at, setAt] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const searching = query.trim() !== "";
  const latest = useRef(0);

  const search = async (text: string) => {
    const mine = ++latest.current;
    const found = await gesso.apps.search({ query: text, limit: text.trim() ? 30 : ACROSS * 3 });
    // Answers can come back out of order while you type.
    if (mine === latest.current) {
      setHits(found);
      setAt(0);
    }
  };
  useEffect(() => void attempt(search(query)), [query]);

  useEffect(
    () =>
      gesso.on("surface.changed", ({ surface, visible }) => {
        if (surface !== "launcher") return;
        setQuery("");
        if (visible) {
          attempt(search(""));
          input.current?.focus();
        }
      }),
    [],
  );
  useEffect(() => list.current?.querySelector(".on")?.scrollIntoView({ block: "nearest" }), [at]);

  const close = () => attempt(gesso.surface.close({ name: "launcher" }));
  const open = (app: AppInfo) => {
    attempt(gesso.apps.launch({ id: app.id }));
    close();
  };
  const togglePin = async (app: AppInfo) => {
    await (app.pinned ? gesso.taskbar.unpin({ id: app.id }) : gesso.taskbar.pin({ id: app.id }));
    setHits((all) => all?.map((a) => (a.id === app.id ? { ...a, pinned: !a.pinned } : a)) ?? null);
    input.current?.focus();
  };

  const onKey = (e: KeyboardEvent) => {
    const count = hits?.length ?? 0;
    const row = searching ? 1 : ACROSS;
    const move = ({ ArrowDown: row, ArrowUp: -row, ...(searching ? {} : { ArrowRight: 1, ArrowLeft: -1 }) } as Record<string, number>)[e.key];
    if (e.key === "Escape") query ? setQuery("") : close();
    else if (e.key === "Enter" && hits?.[at]) open(hits[at]);
    else if (move && count) setAt((i) => (i + move >= 0 && i + move < count ? i + move : i));
    else return;
    e.preventDefault();
  };

  return (
    <main class="launcher" onKeyDown={onKey}>
      <input
        ref={input} autofocus spellcheck={false} placeholder="Open an app" aria-label="Open an app"
        value={query} onInput={(e) => setQuery(e.currentTarget.value)}
      />
      {!searching ? (
        <div class="often" ref={list}>
          {hits?.map((app, i) => (
            <button key={app.id} tabIndex={-1} class={i === at ? "on" : ""} onPointerMove={() => setAt(i)} onClick={() => open(app)}>
              <img src={app.icon ?? ""} alt="" loading="lazy" />
              <span class="clip">{app.name}</span>
            </button>
          ))}
        </div>
      ) : hits?.length === 0 ? (
        <p class="none">No app is called “{query.trim()}”.</p>
      ) : (
        <div class="found" ref={list}>
          {hits?.map((app, i) => (
            <div key={app.id} class={`hit ${i === at ? "on" : ""}`} onPointerMove={() => setAt(i)}>
              <button class="open" tabIndex={-1} onClick={() => open(app)}>
                <img src={app.icon ?? ""} alt="" loading="lazy" />
                <span class="clip">{app.name}</span>
              </button>
              <button class="pin" tabIndex={-1} onClick={() => attempt(togglePin(app))}>{app.pinned ? "Unpin" : "Pin"}</button>
            </div>
          ))}
        </div>
      )}
    </main>
  );
}

render(<Launcher />, document.getElementById("app")!);

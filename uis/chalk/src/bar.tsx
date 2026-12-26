import "./theme.css";
import "./bar.css";
import type { PowerAction, SystemStatus, TaskbarItem } from "@gesso/sdk";
import { type ComponentChildren, render } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import * as Icon from "./icons";
import { attempt, useLive, useNow, useTheme } from "./live";
import { usePigment } from "./pigment";

const BAR = 52;
type Open = { kind: "app"; id: string; x: number } | { kind: "status"; x: number } | null;

function Bar() {
  const info = useTheme();
  const items = useLive(() => gesso.taskbar.items(), "taskbar.changed") ?? [];
  const status = useLive(() => gesso.system.status(), "system.changed");
  const [open, setOpen] = useState<Open>(null);
  const close = () => setOpen(null);
  const middle = (e: MouseEvent) => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return r.left + r.width / 2;
  };

  const clickApp = (e: MouseEvent, item: TaskbarItem) => {
    const again = open?.kind === "app" && open.id === item.appId;
    close();
    if (item.windows.length === 0) attempt(gesso.apps.launch({ id: item.appId }));
    else if (item.windows.length === 1) attempt(gesso.windows.toggle({ id: item.windows[0].id }));
    else if (!again) setOpen({ kind: "app", id: item.appId, x: middle(e) });
  };
  const shown = open?.kind === "app" ? items.find((i) => i.appId === open.id) : undefined;

  return (
    <>
      {open && (open.kind === "status" || shown) && (
        <Menu x={open.x} onClose={close}>
          {shown ? <AppMenu item={shown} onDone={close} /> : <Panel status={status} trayIcons={!!info?.features.trayIcons} onDone={close} />}
        </Menu>
      )}
      <nav class="bar" aria-label="Taskbar">
        <button class="mark" title="Apps (Alt+Space)" aria-label="Apps" onClick={() => attempt(gesso.surface.toggle({ name: "launcher" }))}>
          <Icon.Mark />
        </button>
        <div class="apps">
          {items.map((item) => (
            <App
              key={item.appId}
              item={item}
              onClick={(e) => clickApp(e, item)}
              onMenu={(e) => setOpen({ kind: "app", id: item.appId, x: middle(e) })}
            />
          ))}
        </div>
        {status && (
          <button
            class="status"
            aria-label="Sound, network and power"
            title={open ? undefined : (status.network?.name ?? undefined)}
            onClick={(e) => setOpen(open?.kind === "status" ? null : { kind: "status", x: middle(e) })}
          >
            <Network network={status.network} />
            {status.volume && <Icon.Sound {...status.volume} />}
            {status.battery && <Icon.Battery {...status.battery} />}
          </button>
        )}
        <Clock />
      </nav>
    </>
  );
}

function App({ item, onClick, onMenu }: { item: TaskbarItem; onClick: (e: MouseEvent) => void; onMenu: (e: MouseEvent) => void }) {
  const pigment = usePigment(item.icon);
  const front = item.windows.find((w) => w.active);
  return (
    <button
      class={`app ${item.active ? "active" : ""}`}
      style={pigment ? { "--pigment": pigment } : undefined}
      title={front?.title ?? item.name}
      aria-label={item.name}
      onClick={onClick}
      onAuxClick={(e) => e.button === 1 && item.canPin && attempt(gesso.apps.launch({ id: item.appId }))}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(e);
      }}
    >
      <AppIcon url={item.icon} name={item.name} />
      {front && <span class="title clip">{front.title}</span>}
      <span class="strokes">{item.windows.slice(0, 3).map((w) => <i key={w.id} />)}</span>
    </button>
  );
}

function AppIcon({ url, name }: { url: string | null; name: string }) {
  const [broken, setBroken] = useState(false);
  return url && !broken ? (
    <img src={url} alt="" onError={() => setBroken(true)} />
  ) : (
    <span class="blank">{name.slice(0, 1).toUpperCase()}</span>
  );
}

function Clock() {
  const now = useNow();
  return (
    <button class="clock num" title={now.toLocaleDateString([], { dateStyle: "full" })} onClick={() => attempt(gesso.system.openSettings({ page: "dateandtime" }))}>
      <b>{now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}</b>
      <span>{now.toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" })}</span>
    </button>
  );
}

const Network = ({ network }: { network: SystemStatus["network"] }) =>
  network?.kind === "wifi" ? <Icon.Wifi bars={network.bars ?? 4} /> : network?.kind === "wired" ? <Icon.Wired /> : <Icon.Offline />;

/** Grows the bar's window upwards to make room, and shrinks it back afterwards. */
function Menu({ x, onClose, children }: { x: number; onClose: () => void; children: ComponentChildren }) {
  const box = useRef<HTMLDivElement>(null);
  const [left, setLeft] = useState<number | null>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const fit = () => {
      setLeft(Math.max(8, Math.min(innerWidth - el.offsetWidth - 8, x - el.offsetWidth / 2)));
      attempt(gesso.surface.resize({ height: BAR + el.offsetHeight + 28 }));
    };
    const watch = new ResizeObserver(fit);
    watch.observe(el);
    return () => watch.disconnect();
  }, [x]);
  useEffect(() => {
    // The bar never takes focus, so there is no blur to close on. Leaving does it instead.
    let timer: ReturnType<typeof setTimeout>;
    const leave = () => (timer = setTimeout(onClose, 500));
    const enter = () => clearTimeout(timer);
    const click = (e: Event) => e.target === document.documentElement && onClose();
    const root = document.documentElement;
    root.addEventListener("pointerleave", leave);
    root.addEventListener("pointerenter", enter);
    root.addEventListener("pointerdown", click);
    return () => {
      clearTimeout(timer);
      root.removeEventListener("pointerleave", leave);
      root.removeEventListener("pointerenter", enter);
      root.removeEventListener("pointerdown", click);
      attempt(gesso.surface.resize({ height: BAR }));
    };
  }, []);
  return (
    <div class="menu" ref={box} style={{ left: `${left ?? 0}px`, width: "270px", visibility: left === null ? "hidden" : "visible" }}>
      {children}
    </div>
  );
}

function AppMenu({ item, onDone }: { item: TaskbarItem; onDone: () => void }) {
  const run = (call: () => Promise<unknown>) => () => {
    attempt(call());
    onDone();
  };
  return (
    <>
      {item.windows.map((w) => (
        <div class="row" key={w.id}>
          <button class={w.active ? "now" : ""} onClick={run(() => gesso.windows.focus({ id: w.id }))}>
            <span class="clip">{w.title}</span>
          </button>
          <button class="shut" aria-label={`Close ${w.title}`} title="Close" onClick={() => attempt(gesso.windows.close({ id: w.id }))}>
            <svg width="14" height="14" viewBox="0 0 14 14"><path d="M3 3l8 8M11 3l-8 8" /></svg>
          </button>
        </div>
      ))}
      {item.windows.length > 0 && item.canPin && <hr />}
      {item.canPin && (
        <>
          <button onClick={run(() => gesso.apps.launch({ id: item.appId }))}>{item.windows.length ? "New window" : `Open ${item.name}`}</button>
          <button onClick={run(() => (item.pinned ? gesso.taskbar.unpin({ id: item.appId }) : gesso.taskbar.pin({ id: item.appId })))}>
            {item.pinned ? "Unpin" : "Pin"}
          </button>
        </>
      )}
    </>
  );
}

function Panel({ status, trayIcons, onDone }: { status: SystemStatus | null; trayIcons: boolean; onDone: () => void }) {
  const [sure, setSure] = useState<PowerAction | null>(null);
  const settings = (page: string) => () => {
    attempt(gesso.system.openSettings({ page }));
    onDone();
  };
  const power = (action: PowerAction, label: string) => {
    // Restart and Shut down close everything, so they take a second click.
    const risky = action === "restart" || action === "shutdown";
    const armed = sure === action;
    return (
      <button class={armed ? "sure" : ""} onClick={() => (risky && !armed ? setSure(action) : attempt(gesso.system.power({ action })))}>
        {armed ? "Sure?" : label}
      </button>
    );
  };
  const network = status?.network;
  return (
    <div class="panel">
      {status?.volume && (
        <div class="sound">
          <button aria-label={status.volume.muted ? "Unmute" : "Mute"} onClick={() => attempt(gesso.system.setMuted({ muted: !status.volume!.muted }))}>
            <Icon.Sound {...status.volume} />
          </button>
          <input
            type="range" min="0" max="100" aria-label="Volume"
            value={status.volume.percent}
            onInput={(e) => attempt(gesso.system.setVolume({ percent: e.currentTarget.valueAsNumber }))}
          />
          <span class="num">{status.volume.percent}</span>
        </div>
      )}
      <button onClick={settings(network?.kind === "wired" ? "network-ethernet" : "network-wifi")}>
        <Network network={network ?? null} />
        <span class="clip">{network?.kind === "offline" ? "Not connected" : (network?.name ?? "Connected")}</span>
      </button>
      {status?.battery && (
        <button onClick={settings("powersleep")}>
          <Icon.Battery {...status.battery} />
          Battery
          <span class="detail num">{status.battery.percent}%{status.battery.charging ? ", charging" : ""}</span>
        </button>
      )}
      <hr />
      {!trayIcons && (
        <button onClick={() => { attempt(gesso.tray.showNative()); onDone(); }}>Show Windows tray icons</button>
      )}
      <button onClick={() => { attempt(gesso.shell.manage()); onDone(); }}>Change UI</button>
      <hr />
      <div class="power">
        {power("lock", "Lock")}
        {power("sleep", "Sleep")}
        {power("restart", "Restart")}
        {power("shutdown", "Shut down")}
      </div>
    </div>
  );
}

render(<Bar />, document.getElementById("app")!);

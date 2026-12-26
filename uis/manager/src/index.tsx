import "./index.css";
import type { Access, InstalledUi, Manifest, Permission, RegistryEntry, ShellConfig } from "@gesso/sdk";
import { type ComponentChildren, render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";

// The words people see. The same list, for UI authors, is in docs/API.md.
const CAN: Record<Permission, string> = {
  "windows:read": "See your open windows and their titles",
  "windows:control": "Focus, minimize and close windows",
  "apps:read": "See your installed apps",
  "apps:launch": "Open apps",
  "taskbar:pin": "Pin and unpin apps",
  tray: "See and click tray icons",
  "system:read": "See battery, network name, volume and system load",
  "system:control": "Change volume and open Windows settings pages",
  "system:power": "Lock, sleep, restart and shut down",
};

type Tab = "uis" | "community" | "options";

function Manager() {
  const [tab, setTab] = useState<Tab>("uis");
  const [uis, setUis] = useState<InstalledUi[]>([]);
  const [asking, setAsking] = useState<Manifest | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  const wanted = useRef<Manifest | null>(null);
  const refresh = async () => {
    const all = await gesso.manage.uis();
    setUis(all);
    // Gesso drops a UI whose bar never starts. Say so, or it looks like the click did nothing.
    const lost = wanted.current;
    if (lost && !all.some((ui) => ui.active && ui.manifest.id === lost.id)) {
      wanted.current = null;
      setProblem(`${lost.name} didn't start, so Gesso switched back.`);
    }
  };
  const activate = (manifest: Manifest, accept: Access | null) =>
    run(async () => {
      wanted.current = null;
      await gesso.manage.activate({ id: manifest.id, accept });
      wanted.current = manifest;
    });
  /** Run something and show what went wrong, if anything did. */
  const run = async (work: () => Promise<unknown>) => {
    setProblem(null);
    try {
      await work();
    } catch (e) {
      setProblem((e as Error).message);
    }
    await refresh().catch(() => {});
  };

  useEffect(() => {
    const theme = ({ dark }: { dark: boolean }) => document.documentElement.classList.toggle("dark", dark);
    gesso.on("info.changed", theme);
    gesso.system.info().then(theme);
    run(refresh);
    // Surfaces open when the active UI changes, whoever changed it.
    gesso.on("surface.changed", () => void refresh().catch(() => {}));
    // Someone may have dropped a UI in the folder meanwhile.
    addEventListener("focus", () => void refresh().catch(() => {}));
  }, []);

  const use = (ui: InstalledUi) =>
    ui.accepted ? activate(ui.manifest, null) : setAsking(ui.manifest);

  const item = (id: Tab, label: string) => (
    <button aria-current={tab === id ? "page" : undefined} onClick={() => { setTab(id); setProblem(null); }}>{label}</button>
  );
  return (
    <div class="window">
      <nav aria-label="Sections">
        {item("uis", "Your UIs")}
        {item("community", "Community")}
        {item("options", "Options")}
        <button class="quit" onClick={() => run(() => gesso.manage.quit())}>Quit Gesso</button>
      </nav>
      <main>
        {tab === "uis" && (
          <Page title="Your UIs" lead="Switch any time. Windows underneath stays the same." problem={problem}>
            {uis.map((ui) => (
              <Row
                key={ui.manifest.id} name={ui.manifest.name} author={ui.manifest.author} text={ui.manifest.description}
              >
                {!ui.builtIn && <button class="quiet" onClick={() => run(async () => {
                  if (ui.active) wanted.current = null;
                  await gesso.manage.remove({ id: ui.manifest.id });
                })}>Remove</button>}
                {ui.active ? <span class="using">In use</span> : <button class="act main" onClick={() => use(ui)}>Use</button>}
              </Row>
            ))}
            <p class="foot">
              Making one? Put its folder in the UI folder and it shows up here.
            </p>
            <button class="act" style="margin-top:10px" onClick={() => run(() => gesso.manage.openFolder())}>Open UI folder</button>
          </Page>
        )}
        {tab === "community" && <Community uis={uis} problem={problem} run={run} use={use} />}
        {tab === "options" && <Options problem={problem} run={run} />}
      </main>
      {asking && (
        <Consent
          manifest={asking}
          onCancel={() => setAsking(null)}
          onAccept={() => {
            setAsking(null);
            activate(asking, { permissions: asking.permissions, network: asking.network });
          }}
        />
      )}
    </div>
  );
}

function Page({ title, lead, problem, children }: { title: string; lead: string; problem: string | null; children: ComponentChildren }) {
  return (
    <>
      <h1>{title}</h1>
      <p class="lead">{lead}</p>
      {problem && <p class="problem" role="alert">{problem}</p>}
      {children}
    </>
  );
}

const Row = ({ name, author, text, children }: { name: string; author: string; text: string; children: ComponentChildren }) => (
  <article class="ui">
    <h2>{name}<span>by {author}</span></h2>
    <p>{text}</p>
    <div class="do">{children}</div>
  </article>
);

type Run = (work: () => Promise<unknown>) => Promise<void>;

function Community({ uis, problem, run, use }: { uis: InstalledUi[]; problem: string | null; run: Run; use: (ui: InstalledUi) => void }) {
  const [list, setList] = useState<RegistryEntry[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  useEffect(() => void run(async () => setList(await gesso.manage.registry())), []);
  const install = async (id: string) => {
    setBusy(id);
    await run(() => gesso.manage.install({ id }));
    setBusy(null);
  };
  return (
    <Page title="Community" lead="UIs other people made. Each one links to its code, and tells you what it can do before you use it." problem={problem}>
      {list?.map((entry) => {
        const mine = uis.find((u) => u.manifest.id === entry.id);
        const update = mine && mine.manifest.version !== entry.version;
        return (
          <Row key={entry.id} name={entry.name} author={entry.author} text={entry.description}>
            {(!mine || update) && (
              <button class="act" disabled={busy !== null} onClick={() => install(entry.id)}>
                {busy === entry.id ? "Installing" : update ? "Update" : "Install"}
              </button>
            )}
            {mine && !update && (mine.active ? <span class="using">In use</span> : <button class="act main" onClick={() => use(mine)}>Use</button>)}
          </Row>
        );
      })}
      {list?.length === 0 && <p class="ui">Nothing here yet. Make the first one: copy templates/plain from the Gesso repo and send a pull request.</p>}
    </Page>
  );
}

function Options({ problem, run }: { problem: string | null; run: Run }) {
  const [config, setConfig] = useState<ShellConfig | null>(null);
  useEffect(() => void run(async () => setConfig(await gesso.manage.config())), []);
  const option = (key: keyof ShellConfig, label: string, text: string) => (
    <label class="option">
      {label}
      <span>{text}</span>
      <input
        type="checkbox" checked={config?.[key]} disabled={!config}
        onChange={(e) => {
          const next = { ...config!, [key]: e.currentTarget.checked };
          run(async () => {
            await gesso.manage.setConfig({ config: next });
            setConfig(next);
          });
        }}
      />
    </label>
  );
  return (
    <Page title="Options" lead="These apply to every UI." problem={problem}>
      {option("replaceTaskbar", "Replace the Windows taskbar", "Turn this off to see both.")}
      {option("showWidgets", "Show widgets on the desktop", "Only if the UI has some.")}
      {option("startWithWindows", "Start with Windows", "Open Gesso when you sign in.")}
      <p class="foot">
        If a UI ever breaks, press <kbd>Ctrl+Alt+Shift+G</kbd> to get back here. Quitting Gesso always brings the Windows taskbar back.
      </p>
    </Page>
  );
}

function Consent({ manifest, onAccept, onCancel }: { manifest: Manifest; onAccept: () => void; onCancel: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => box.current?.showModal(), []);
  const network = manifest.network;
  return (
    <dialog ref={box} onCancel={onCancel}>
      <h2>Use {manifest.name}?</h2>
      <p>{manifest.author} made this, not Gesso. It will be able to:</p>
      <ul>
        {manifest.permissions.map((p) => <li key={p}>{CAN[p]}</li>)}
        {network.map((n) => <li key={n}>Send and receive data from {n.replace("https://", "")}</li>)}
        {manifest.permissions.length + network.length === 0 && <li>Show things on your screen, and nothing else</li>}
      </ul>
      {network.length === 0 && <p>It can't go online.</p>}
      <footer>
        <button class="act" onClick={onCancel}>Cancel</button>
        <button class="act main" onClick={onAccept}>Use {manifest.name}</button>
      </footer>
    </dialog>
  );
}

render(<Manager />, document.getElementById("app")!);

// Drives the bundled UIs in a real browser, through the preview server.
// Needs `npm run build`, `cargo build -p gesso-cli` and Playwright.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";

const { chromium } = createRequire(import.meta.url)("playwright");
const root = join(import.meta.dirname, "..");
const exe = join(root, "target/debug", process.platform === "win32" ? "gesso-ui.exe" : "gesso-ui");
const browser = await chromium.launch();
const servers = [];
let port = 4710;

async function open(folder) {
  const mine = port++;
  const server = spawn(exe, ["play", folder, "--port", String(mine)]);
  servers.push(server);
  await new Promise((ready, fail) => {
    server.stdout.once("data", ready);
    server.once("exit", () => fail(new Error(`The preview of ${folder} didn't start`)));
  });
  const page = await browser.newPage({ viewport: { width: 1280, height: 760 } });
  page.setDefaultTimeout(5000);
  page.errors = [];
  page.on("pageerror", (e) => page.errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && page.errors.push(m.text()));
  await page.goto(`http://127.0.0.1:${mine}/__gesso/play`);
  const frame = (name) => page.frameLocator(`iframe[name=${name}]`);
  return { page, bar: frame("bar"), launcher: frame("launcher"), widgets: frame("widgets") };
}

const tests = {
  async "Chalk: the bar shows, switches and minimizes windows"() {
    const { page, bar } = await open(join(root, "uis/chalk/dist"));
    const active = bar.locator(".app.active");
    await active.getByText("How to stretch a canvas").waitFor();
    await bar.getByRole("button", { name: "Music" }).click();
    await active.getByText("Side B").waitFor();
    await active.click();
    await active.waitFor({ state: "detached" });
    assert.deepEqual(page.errors, []);
  },

  async "Chalk: menus grow the bar and shrink it back"() {
    const { page, bar } = await open(join(root, "uis/chalk/dist"));
    const height = () => page.locator("iframe[name=bar]").evaluate((f) => f.offsetHeight);
    await bar.getByRole("button", { name: "Files" }).click();
    await bar.getByRole("button", { name: "Downloads", exact: true }).click();
    await bar.locator(".app.active").getByText("Downloads").waitFor();
    await page.waitForFunction(() => document.querySelector("iframe[name=bar]").offsetHeight === 52);
    await bar.getByRole("button", { name: "Mail" }).click({ button: "right" });
    await bar.getByRole("button", { name: "Unpin" }).waitFor();
    assert.ok((await height()) > 100);
    await bar.getByRole("button", { name: "Unpin" }).click();
    await bar.getByRole("button", { name: "Mail" }).waitFor({ state: "detached" });
    assert.deepEqual(page.errors, []);
  },

  async "Chalk: type, Enter, and the app opens"() {
    const { page, bar, launcher } = await open(join(root, "uis/chalk/dist"));
    await bar.getByRole("button", { name: "Apps" }).click();
    await launcher.getByRole("textbox").pressSequentially("term");
    await launcher.locator(".on").getByText("Terminal").waitFor();
    await page.keyboard.press("Enter");
    await bar.locator(".app.active").getByText("Terminal").waitFor();
    await page.locator("iframe[name=launcher]").waitFor({ state: "hidden" });
    assert.deepEqual(page.errors, []);
  },

  async "Chalk: shutting down takes a second click"() {
    const { bar } = await open(join(root, "uis/chalk/dist"));
    await bar.getByRole("button", { name: "Sound, network and power" }).click();
    await bar.getByRole("button", { name: "Shut down" }).click();
    await bar.getByRole("button", { name: "Sure?" }).waitFor();
  },

  async "Chalk: the note is saved"() {
    const { page, widgets } = await open(join(root, "uis/chalk/dist"));
    await widgets.getByLabel("Note").fill("buy linen");
    await page.waitForTimeout(700);
    await page.reload();
    await widgets.getByLabel("Note").and(widgets.locator(":not(:placeholder-shown)")).waitFor();
    assert.equal(await widgets.getByLabel("Note").inputValue(), "buy linen");
  },

  async "Plain: every surface works"() {
    const { page, bar, launcher, widgets } = await open(join(root, "templates/plain"));
    await widgets.getByText(/Processor \d+%/).waitFor();
    await bar.getByRole("button", { name: "Apps" }).click();
    await launcher.getByPlaceholder("Search apps").fill("paint");
    await launcher.getByRole("button", { name: "Paint" }).click();
    await bar.locator("button.on").getByText("Paint").waitFor();
    assert.deepEqual(page.errors, []);
  },

  async "A UI can't go online or do things it didn't ask for"() {
    const folder = mkdtempSync(join(tmpdir(), "gesso-"));
    cpSync(join(root, "templates/plain"), folder, { recursive: true });
    const manifest = JSON.parse(readFileSync(join(folder, "gesso.json"), "utf8"));
    manifest.permissions = [];
    writeFileSync(join(folder, "gesso.json"), JSON.stringify(manifest));
    writeFileSync(join(folder, "bar.html"), "<p>hello</p>");
    const { page, bar } = await open(folder);
    await bar.getByText("hello").waitFor();
    const frame = page.frame({ name: "bar" });
    const result = await frame.evaluate(async () => {
      const blocked = [];
      addEventListener("securitypolicyviolation", (e) => blocked.push(e.effectiveDirective));
      const code = (call) => call.then(() => "worked", (e) => e.code ?? "blocked");
      const out = [
        await code(gesso.windows.list()),
        await code(gesso.manage.quit()),
        await code(fetch("https://example.com")),
        await code(gesso.system.info()),
      ];
      await new Promise((r) => setTimeout(r, 50));
      return { out, blocked };
    });
    assert.deepEqual(result.out, ["permission_denied", "permission_denied", "blocked", "worked"]);
    assert.ok(result.blocked.includes("connect-src"));
  },
};

let failed = 0;
await Promise.all(
  Object.entries(tests).map(async ([name, test]) => {
    try {
      await test();
      console.log(`ok    ${name}`);
    } catch (e) {
      failed++;
      console.log(`FAIL  ${name}\n${e.stack}`);
    }
  }),
);
for (const s of servers) s.kill();
await browser.close();
process.exit(failed ? 1 : 0);

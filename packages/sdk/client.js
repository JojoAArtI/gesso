// Turns the raw transport into `window.gesso`. The host and the preview server inject this
// into every page before its own scripts run, so a UI never bundles or imports it.
(() => {
  const transport = window.__GESSO_TRANSPORT__;
  if (!transport || window.gesso) return;
  delete window.__GESSO_TRANSPORT__;

  const call = async (method, params) => {
    const reply = await transport.call(method, params ?? {});
    if (reply.error) {
      const error = new Error(reply.error.message);
      error.code = reply.error.code;
      throw error;
    }
    return reply.result ?? undefined;
  };

  const handlers = new Map();
  let subscribed = false;
  const on = (type, handler) => {
    if (!handlers.has(type)) handlers.set(type, new Set());
    handlers.get(type).add(handler);
    if (!subscribed) {
      subscribed = true;
      transport.subscribe(({ type, data }) => {
        for (const handler of handlers.get(type) ?? []) {
          try {
            handler(data);
          } catch (error) {
            console.error(error);
          }
        }
      });
    }
    return () => handlers.get(type).delete(handler);
  };

  // gesso.windows.focus({ id }) becomes call("windows.focus", { id }).
  const group = (name) =>
    new Proxy({}, { get: (_, method) => (params) => call(`${name}.${String(method)}`, params) });
  const groups = ["windows", "apps", "taskbar", "tray", "system", "settings", "shell", "manage"];
  const gesso = { on };
  for (const name of groups) gesso[name] = group(name);
  // `gesso.surface.open()` is a call, `gesso.surface.name` is which surface this page is.
  gesso.surface = new Proxy({}, {
    get: (_, key) =>
      key === "name" ? transport.surface : (params) => call(`surface.${String(key)}`, params),
  });
  Object.defineProperty(window, "gesso", { value: Object.freeze(gesso) });
})();

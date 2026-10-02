// Screenshot / drive the running Ariadne WebView2 over the DevTools protocol.
//
// Why not PrintWindow: Tauri v2 hosts WebView2 through DirectComposition with **no child
// HWND**, so PrintWindow(PW_RENDERFULLCONTENT) returns a black frame (verified). Why not
// CopyFromScreen: that grabs the physical screen, i.e. whatever the user has in front.
// CDP reads the page's own pixels and needs no foreground window at all.
//
// Needs the app started with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS set to
// `--remote-debugging-port=9222` (that env var must be in the *launching* process).
//
// Usage:
//   node runs/cdp.mjs out.png [--size 2560x1400] [--wait 400] [--eval "js"]... [--click "selector"]
//
// `--size` emulates a viewport, which is how the full-screen layout gets judged without
// maximizing (and re-focusing) the user's window.
//
// Node 22 has a global WebSocket, so this stays dependency-free.

import { writeFileSync } from "node:fs";

const args = process.argv.slice(2);
const out = args[0];
if (!out) {
  console.error("usage: node runs/cdp.mjs out.png [--wait ms] [--eval js] [--click sel]");
  process.exit(2);
}

/** 收集按顺序执行的步骤（保持命令行给的次序）。 */
const steps = [];
let size = null;
let scheme = null;
for (let i = 1; i < args.length; i += 1) {
  const a = args[i];
  if (a === "--size") {
    const [w, h] = String(args[++i] ?? "").split("x").map(Number);
    if (!w || !h) throw new Error("--size wants WxH, e.g. 2560x1400");
    size = { width: w, height: h };
  } else if (a === "--scheme") scheme = String(args[++i] ?? "light");
  else if (a === "--wait") steps.push({ kind: "wait", ms: Number(args[++i] ?? 300) });
  else if (a === "--eval") steps.push({ kind: "eval", js: args[++i] ?? "" });
  else if (a === "--click") steps.push({ kind: "click", sel: args[++i] ?? "" });
  // 真·鼠标移动。合成的 mouseenter 到不了 Vue Flow 的处理器（它内部走自己的 hook，
  // 不是 DOM 监听），所以悬停态只能用 Input.dispatchMouseEvent 造。
  // 值是**求值为元素的 JS 表达式**（可以是 querySelector 结果或 find(...)）。
  else if (a === "--hover") steps.push({ kind: "hover", expr: args[++i] ?? "" });
  else throw new Error(`unknown arg ${a}`);
}

const PORT = Number(process.env.CDP_PORT ?? 9222);
const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
const page = list.find((t) => t.type === "page") ?? list[0];
if (!page) throw new Error(`no CDP target on :${PORT} — is the app running with the flag?`);
console.log(`target: ${page.title} ${page.url}`);

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => {
  ws.onopen = res;
  ws.onerror = () => rej(new Error("websocket failed"));
});

let seq = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  const slot = pending.get(msg.id);
  if (!slot) return;
  pending.delete(msg.id);
  if (msg.error) slot.rej(new Error(`${msg.error.message}`));
  else slot.res(msg.result);
};

function send(method, params = {}) {
  const id = ++seq;
  return new Promise((res, rej) => {
    pending.set(id, { res, rej });
    ws.send(JSON.stringify({ id, method, params }));
  });
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

await send("Page.enable");
if (scheme) {
  // 模拟偏好配色：不必改系统主题就能验证深色那一套调色板对不对
  await send("Emulation.setEmulatedMedia", {
    features: [{ name: "prefers-color-scheme", value: scheme }],
  });
}
if (size) {
  await send("Emulation.setDeviceMetricsOverride", {
    width: size.width,
    height: size.height,
    deviceScaleFactor: 1,
    mobile: false,
  });
  // 视口换了，布局与画布都要重算一轮
  await sleep(400);
}
// 让渲染稳定：CDP 抓的是合成帧，动画/懒加载没落地就会抓到半截
for (const step of steps) {
  if (step.kind === "wait") {
    await sleep(step.ms);
    continue;
  }
  if (step.kind === "hover") {
    // 先算出元素中心，再把真实指针移过去
    const at = await send("Runtime.evaluate", {
      expression: `(() => { const el = (${step.expr}); if (!el) return null;
        const b = el.getBoundingClientRect();
        return { x: Math.round(b.x + b.width / 2), y: Math.round(b.y + b.height / 2), t: (el.textContent || '').slice(0, 20) }; })()`,
      returnByValue: true,
    });
    const p = at.result.value;
    if (!p) {
      console.log(`hover -> NOT FOUND ${step.expr}`);
      continue;
    }
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: p.x, y: p.y, buttons: 0 });
    console.log(`hover -> (${p.x},${p.y}) ${JSON.stringify(p.t)}`);
    await sleep(400);
    continue;
  }
  const js =
    step.kind === "click"
      ? `(() => { const el = document.querySelector(${JSON.stringify(step.sel)});
           if (!el) return "NOT FOUND " + ${JSON.stringify(step.sel)};
           el.click(); return "clicked"; })()`
      : step.js;
  const { result } = await send("Runtime.evaluate", { expression: js, returnByValue: true, awaitPromise: true });
  console.log(`eval -> ${JSON.stringify(result.value)}`);
  await sleep(250);
}
await sleep(500);

const shot = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
writeFileSync(out, Buffer.from(shot.data, "base64"));
console.log(`saved ${out}`);
ws.close();

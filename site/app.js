"use strict";
(async () => {
  const canvas = document.getElementById("stage");
  const ctx = canvas.getContext("2d");
  const statusEl = document.getElementById("statusText");
  const metaEl = document.getElementById("metaText");
  const archBtn = document.getElementById("archBtn");
  const svgBtn = document.getElementById("svgBtn");
  const jsonBtn = document.getElementById("jsonBtn");
  const tabs = Array.from(document.querySelectorAll("button.tab"));

  let panelId = 0;
  let archIdx = 0;
  let hoverX = -1;
  let hoverY = -1;
  let manifestText = "";
  let wasm = null;

  function readOutStr(len) {
    const ptr = wasm.out_buf_ptr();
    const bytes = new Uint8Array(wasm.memory.buffer, ptr, len);
    return new TextDecoder("utf-8").decode(bytes);
  }

  function render() {
    if (!wasm) return;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth || 980;
    const h = canvas.clientHeight || 420;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const len = wasm.render_panel(panelId, w, h, archIdx, hoverX, hoverY);
    const cmds = JSON.parse(readOutStr(len));
    for (const cmd of cmds) {
      if (cmd.t === "rect") {
        if (cmd.f) {
          ctx.fillStyle = cmd.f;
          ctx.fillRect(cmd.x, cmd.y, cmd.w, cmd.h);
        }
        if (cmd.s) {
          ctx.strokeStyle = cmd.s;
          ctx.lineWidth = cmd.sw || 1;
          ctx.strokeRect(cmd.x, cmd.y, cmd.w, cmd.h);
        }
      } else if (cmd.t === "text") {
        ctx.fillStyle = cmd.c || "#eaf2fc";
        ctx.font = `${cmd.sz || 12}px ui-monospace, SFMono-Regular, Menlo, monospace`;
        ctx.fillText(cmd.txt, cmd.x, cmd.y);
      }
    }
    statusEl.textContent = `Rendered ${cmds.length} aprender-present-core DrawCommands`;
  }

  function downloadText(filename, content, mime) {
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  }

  try {
    const [wasmResp, manResp] = await Promise.all([
      fetch("ruchy_site.wasm"),
      fetch("manifest.txt"),
    ]);
    if (!wasmResp.ok || !manResp.ok) {
      throw new Error(`HTTP error: wasm=${wasmResp.status}, manifest=${manResp.status}`);
    }
    manifestText = await manResp.text();
    const wasmBytes = await wasmResp.arrayBuffer();
    const inst = await WebAssembly.instantiate(wasmBytes, {});
    wasm = inst.instance.exports;

    const encoded = new TextEncoder().encode(manifestText);
    const inPtr = wasm.alloc_input(encoded.length);
    new Uint8Array(wasm.memory.buffer, inPtr, encoded.length).set(encoded);
    const nKernels = wasm.load_manifest(encoded.length);
    metaEl.textContent = `Loaded ${nKernels} hot kernels from committed receipts (${wasmBytes.byteLength} B raw WASM)`;
    render();
  } catch (err) {
    statusEl.textContent = `Dashboard init error: ${err.message}`;
  }

  tabs.forEach((btn) => {
    btn.addEventListener("click", () => {
      panelId = Number(btn.dataset.panel) || 0;
      tabs.forEach((b) => b.classList.toggle("active", b === btn));
      render();
    });
  });

  archBtn.addEventListener("click", () => {
    archIdx = archIdx === 0 ? 1 : 0;
    archBtn.textContent = archIdx === 0 ? "Arch: x86_64" : "Arch: aarch64";
    render();
  });

  canvas.addEventListener("mousemove", (ev) => {
    const r = canvas.getBoundingClientRect();
    hoverX = ev.clientX - r.left;
    hoverY = ev.clientY - r.top;
    if (panelId === 2) render();
  });

  svgBtn.addEventListener("click", () => {
    if (!wasm) return;
    const len = wasm.export_panel_svg(panelId, 980, 420, archIdx);
    downloadText(`ruchy-panel-${panelId + 1}.svg`, readOutStr(len), "image/svg+xml");
  });

  jsonBtn.addEventListener("click", () => {
    downloadText("ruchy-receipts-manifest.txt", manifestText, "text/plain");
  });

  window.addEventListener("resize", render);
})();

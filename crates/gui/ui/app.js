"use strict";
// El texto que viene del repo entra con textContent: nunca como HTML.
const { invoke, Channel } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const KEPT_LINES = 5000;
let repo = null;
let valid = false;
let running = false;
let lines = [];
let pendingFrame = false;

function item(text) {
  const element = document.createElement("li");
  element.textContent = text;
  return element;
}

function buttons() {
  $("run").disabled = running || !valid;
  $("cancel").disabled = !running;
  $("pick").disabled = running;
}

async function openRepo(path) {
  $("error").textContent = "";
  try {
    const overview = await invoke("open_repo", { path });
    repo = path;
    valid = overview.valid;
    $("name").textContent = overview.name;
    $("findings").replaceChildren(...overview.findings.map((f) => item(f.text)));
    $("stages").replaceChildren(...overview.stages.map((s) => {
      const after = s.dependsOn.length ? ` <- ${s.dependsOn.join(", ")}` : "";
      return item(`${s.name}${after} [${s.events.join(", ")}] acceso: ${s.access}`);
    }));
    $("log").textContent = "";
    await loadHistory();
  } catch (error) {
    repo = null;
    valid = false;
    for (const id of ["name", "findings", "stages", "runs", "log"]) $(id).replaceChildren();
    $("error").textContent = String(error);
  }
  buttons();
}

async function loadHistory() {
  try {
    const runs = await invoke("list_runs", { path: repo });
    $("runs").replaceChildren(...runs.map((run) => {
      const button = document.createElement("button");
      button.type = "button";
      const date = new Date(run.started_at * 1000).toLocaleString();
      button.textContent = `#${run.id} ${run.result} ${run.commit} ${run.event} ${date}`;
      button.addEventListener("click", () => showRun(run.id));
      const element = document.createElement("li");
      element.append(button);
      return element;
    }));
  } catch (error) {
    $("error").textContent = String(error);
  }
}

async function showRun(run) {
  try {
    const stages = await invoke("run_log", { path: repo, run });
    $("log").textContent = stages
      .map((s) => `== ${s.name}: ${s.status} (${s.seconds.toFixed(1)} s)\n${s.log}`)
      .join("\n\n");
  } catch (error) {
    $("error").textContent = String(error);
  }
}

// Una vez por cuadro: miles de líneas seguidas no deben congelar la ventana
function append(text) {
  lines.push(text);
  if (lines.length > KEPT_LINES) lines = lines.slice(-KEPT_LINES);
  if (pendingFrame) return;
  pendingFrame = true;
  requestAnimationFrame(() => {
    pendingFrame = false;
    $("output").textContent = lines.join("\n");
  });
}

function outcome(code) {
  if (code === 0) return "correcto";
  if (code === 1) return "falló";
  if (code === 130) return "cancelado";
  return `no se ejecutó (código ${code})`;
}

async function run() {
  lines = [];
  $("output").textContent = "";
  $("error").textContent = "";
  $("status").textContent = "corriendo";
  running = true;
  buttons();
  const onMessage = new Channel();
  onMessage.onmessage = (message) => {
    if (message.kind === "line") {
      append(message.text);
      return;
    }
    running = false;
    $("status").textContent = outcome(message.code);
    buttons();
    loadHistory();
  };
  try {
    await invoke("start_run", { path: repo, event: $("event").value, onMessage });
  } catch (error) {
    running = false;
    $("status").textContent = "";
    $("error").textContent = String(error);
    buttons();
  }
}

$("open").addEventListener("submit", (event) => {
  event.preventDefault();
  if (!running) openRepo($("path").value.trim());
});
$("pick").addEventListener("click", async () => {
  const path = await invoke("pick_repo");
  if (path) {
    $("path").value = path;
    openRepo(path);
  }
});
$("run").addEventListener("click", run);
$("cancel").addEventListener("click", () => {
  $("status").textContent = "cancelando";
  invoke("cancel_run");
});

invoke("initial_repo").then((path) => {
  if (path) {
    $("path").value = path;
    openRepo(path);
  }
});

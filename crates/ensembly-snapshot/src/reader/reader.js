const token = new URLSearchParams(window.location.search).get("token") || "";

const VIEWS = [
  ["overview", "Overview"],
  ["pages", "Pages"],
  ["routines", "Routines"],
  ["memory", "Memory"],
  ["agents", "Agents & Skills"],
  ["docs", "Docs & Data"],
  ["bundles", "Git Bundles"],
  ["files", "All Files"],
  ["search", "Full-Text Search"],
];

const OVERVIEW_FILES = [
  "MANIFEST.json",
  "RECOVERY-PLAN.md",
  "RESTORE-PROMPT.md",
  "SHA256SUMS",
];

let catalog = null;
let current = "overview";

function el(tag, text) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  return node;
}

function clear(node) {
  node.replaceChildren();
}

async function api(path) {
  const sep = path.includes("?") ? "&" : "?";
  const res = await fetch(path + sep + "token=" + encodeURIComponent(token), {
    cache: "no-store",
  });
  if (!res.ok) {
    throw new Error("request failed (" + res.status + ")");
  }
  return res;
}

function byPath(path) {
  return catalog.files.find((file) => file.path === path);
}

function under(prefix) {
  return catalog.files.filter(
    (file) => file.path === prefix || file.path.startsWith(prefix + "/"),
  );
}

function fileButton(file) {
  if (file.directory || file.git_bundle || !file.text) {
    return el("span", file.path);
  }
  const button = el("button", file.path);
  button.type = "button";
  button.className = "linkish";
  button.addEventListener("click", () => showFile(file.path));
  return button;
}

function fileTable(files) {
  const table = el("table");
  const head = el("thead");
  const row = el("tr");
  for (const label of ["Path", "Size", "SHA-256"]) {
    row.appendChild(el("th", label));
  }
  head.appendChild(row);
  table.appendChild(head);
  const body = el("tbody");
  for (const file of files) {
    if (file.directory) continue;
    const tr = el("tr");
    const pathCell = el("td");
    pathCell.appendChild(fileButton(file));
    tr.appendChild(pathCell);
    tr.appendChild(el("td", String(file.size)));
    const hash = el("td", file.sha256);
    hash.className = "mono";
    tr.appendChild(hash);
    body.appendChild(tr);
  }
  table.appendChild(body);
  return table;
}

async function showFile(path) {
  const view = document.getElementById("view");
  clear(view);
  view.appendChild(el("h2", path));
  const pre = el("pre");
  try {
    const text = await (await api("/api/file?path=" + encodeURIComponent(path))).text();
    pre.textContent = pretty(path, text);
  } catch (err) {
    pre.textContent = err.message;
  }
  view.appendChild(pre);
}

function pretty(path, text) {
  if (!path.endsWith(".json")) return text;
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch (_err) {
    return text;
  }
}

function checksumCard() {
  const box = el("div");
  box.className = "summary";
  const sums = catalog.checksums;
  if (!sums.present) {
    box.appendChild(el("p", "SHA256SUMS is not in this snapshot."));
    return box;
  }
  const bad = sums.mismatch + sums.missing + sums.malformed;
  if (bad > 0) box.classList.add("warn");
  box.appendChild(
    el(
      "p",
      "SHA256SUMS: " +
        sums.ok +
        " ok, " +
        sums.mismatch +
        " mismatch, " +
        sums.missing +
        " missing, " +
        sums.malformed +
        " malformed.",
    ),
  );
  return box;
}

async function renderOverview(view) {
  view.appendChild(checksumCard());
  for (const path of OVERVIEW_FILES) {
    view.appendChild(el("h2", path));
    const pre = el("pre");
    if (!byPath(path)) {
      pre.textContent = "Not in this snapshot.";
    } else {
      try {
        const text = await (await api("/api/file?path=" + encodeURIComponent(path))).text();
        pre.textContent = pretty(path, text);
      } catch (err) {
        pre.textContent = err.message;
      }
    }
    view.appendChild(pre);
  }
}

function renderList(view, title, files) {
  view.appendChild(el("h2", title));
  const shown = files.filter((file) => !file.directory);
  if (shown.length === 0) {
    view.appendChild(el("p", "Nothing in this section."));
    return;
  }
  view.appendChild(fileTable(shown));
}

function renderRoutines(view) {
  const meta = "routines/all-routines-metadata.json";
  view.appendChild(el("h2", meta));
  const pre = el("pre");
  view.appendChild(pre);
  const prompts = under("routines").filter(
    (file) => file.path !== meta && file.path.endsWith(".json") && file.text,
  );
  if (byPath(meta)) {
    api("/api/file?path=" + encodeURIComponent(meta))
      .then((res) => res.text())
      .then((text) => {
        pre.textContent = pretty(meta, text);
      })
      .catch((err) => {
        pre.textContent = err.message;
      });
  } else {
    pre.textContent = "Not in this snapshot.";
  }
  view.appendChild(el("h2", "Prompt files"));
  if (prompts.length === 0) {
    view.appendChild(el("p", "No per-bot JSON under routines/."));
    return;
  }
  const picker = el("select");
  for (const file of prompts) {
    picker.appendChild(new Option(file.path, file.path));
  }
  const body = el("pre");
  async function load() {
    const text = await (await api("/api/file?path=" + encodeURIComponent(picker.value))).text();
    body.textContent = pretty(picker.value, text);
  }
  picker.addEventListener("change", () => {
    load().catch((err) => {
      body.textContent = err.message;
    });
  });
  view.appendChild(picker);
  view.appendChild(body);
  load().catch((err) => {
    body.textContent = err.message;
  });
}

function buildTree(files) {
  const root = { dirs: new Map(), files: [] };
  for (const file of files) {
    if (file.directory) continue;
    const parts = file.path.split("/");
    let node = root;
    for (let i = 0; i < parts.length - 1; i += 1) {
      if (!node.dirs.has(parts[i])) {
        node.dirs.set(parts[i], { dirs: new Map(), files: [] });
      }
      node = node.dirs.get(parts[i]);
    }
    node.files.push(file);
  }
  return root;
}

function renderTree(node) {
  const list = el("ul");
  list.className = "tree";
  const names = Array.from(node.dirs.keys()).sort();
  for (const name of names) {
    const item = el("li", name + "/");
    item.appendChild(renderTree(node.dirs.get(name)));
    list.appendChild(item);
  }
  for (const file of node.files) {
    const item = el("li");
    item.appendChild(fileButton(file));
    const meta = el("span", "  " + file.size + "  " + file.sha256);
    meta.className = "mono";
    item.appendChild(meta);
    list.appendChild(item);
  }
  return list;
}

function renderSearch(view) {
  const form = el("form");
  form.className = "search";
  const input = el("input");
  input.type = "search";
  input.placeholder = "Search text, JSON, and Markdown";
  input.autocomplete = "off";
  const button = el("button", "Search");
  button.type = "submit";
  button.className = "go";
  form.appendChild(input);
  form.appendChild(button);
  const results = el("div");
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    clear(results);
    const q = input.value.trim();
    if (!q) return;
    api("/api/search?q=" + encodeURIComponent(q))
      .then((res) => res.json())
      .then((payload) => {
        if (!payload.matches.length) {
          results.appendChild(el("p", "No matches."));
          return;
        }
        for (const hit of payload.matches) {
          const card = el("div");
          card.className = "card";
          const title = el("p");
          const link = el("button", hit.path + ":" + hit.line);
          link.type = "button";
          link.className = "linkish";
          link.addEventListener("click", () => showFile(hit.path));
          title.appendChild(link);
          card.appendChild(title);
          const snip = el("pre", hit.snippet);
          card.appendChild(snip);
          results.appendChild(card);
        }
      })
      .catch((err) => {
        results.appendChild(el("p", err.message));
      });
  });
  view.appendChild(form);
  view.appendChild(results);
}

async function render() {
  const view = document.getElementById("view");
  clear(view);
  if (current === "overview") {
    await renderOverview(view);
    return;
  }
  if (current === "pages") {
    renderList(view, "Pages", under("pages"));
    return;
  }
  if (current === "routines") {
    renderRoutines(view);
    return;
  }
  if (current === "memory") {
    renderList(view, "Memory", under("memory"));
    return;
  }
  if (current === "agents") {
    renderList(view, "Agents", under("agents"));
    renderList(view, "Skills", under("skills"));
    return;
  }
  if (current === "docs") {
    const docs = catalog.files.filter((file) => {
      return (
        file.path === "connectors.md" ||
        file.path === "plugins.md" ||
        file.path.startsWith("ops/") ||
        file.path.startsWith("season/") ||
        file.path.startsWith("settings/")
      );
    });
    renderList(view, "Docs & Data", docs);
    return;
  }
  if (current === "bundles") {
    view.appendChild(el("h2", "Git Bundles"));
    view.appendChild(
      el("p", "Listed with size and SHA-256. Bundle bytes are not extracted."),
    );
    view.appendChild(fileTable(under("git-bundles")));
    return;
  }
  if (current === "files") {
    view.appendChild(el("h2", "All Files"));
    view.appendChild(renderTree(buildTree(catalog.files)));
    return;
  }
  renderSearch(view);
}

function selectView(id) {
  current = id;
  for (const button of document.querySelectorAll("#nav button")) {
    if (button.dataset.view === id) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  render().catch((err) => {
    const view = document.getElementById("view");
    clear(view);
    view.appendChild(el("p", err.message));
  });
}

function boot() {
  const nav = document.getElementById("nav");
  for (const [id, label] of VIEWS) {
    const button = el("button", label);
    button.type = "button";
    button.dataset.view = id;
    button.addEventListener("click", () => selectView(id));
    nav.appendChild(button);
  }
  document.getElementById("lock").addEventListener("click", () => {
    fetch("/api/lock?token=" + encodeURIComponent(token), {
      method: "POST",
      cache: "no-store",
    }).finally(() => {
      clear(document.body);
      const note = el("p", "Locked. RAM cleared.");
      note.className = "locked";
      document.body.appendChild(note);
    });
  });
  api("/api/catalog")
    .then((res) => res.json())
    .then((payload) => {
      catalog = payload;
      selectView("overview");
    })
    .catch((err) => {
      document.getElementById("view").appendChild(el("p", err.message));
    });
}

boot();

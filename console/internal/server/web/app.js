// CodeNow console UI: a form over the site config (with the raw JSON as an
// advanced view), plus administrator accounts. No framework, no build step.
const $ = (id) => document.getElementById(id);

const TEMPLATE = {
  name: "我的中转站",
  panel: "new_api",
  site_url: "https://relay.example.com",
  api_base_url: "https://relay.example.com/v1",
  brand: { app_name: null, logo_url: null, primary_color: null, support_url: null },
  login: { mode: "password", bridge_url: null, register_url: null },
  groups: [],
  topup: { methods: ["alipay", "wxpay"], amounts: [10, 50, 100], redeem_enabled: true },
  notice: null,
  codex: { provider_id: "codenow", key_placement: "bearer_token", wire_api: "responses" },
};
const KNOWN_METHODS = ["alipay", "wxpay", "stripe"];

let me = null;
let current = null; // site id being edited, null for a new one
let base = null; // last loaded config, so fields the form does not know survive a save
let view = "form";

// ------------------------------------------------------------------ api

async function api(method, path, body) {
  const res = await fetch(path, {
    method,
    headers: body ? { "Content-Type": "application/json" } : {},
    body: body ? JSON.stringify(body) : undefined,
    credentials: "same-origin",
  });
  const data = await res.json().catch(() => ({}));
  if (res.status === 401 && path !== "/api/admin/login") {
    showLogin();
    throw new Error("请重新登录");
  }
  if (!res.ok) throw new Error(data.error || res.statusText);
  return data;
}

function setMsg(el, text, kind = "") {
  el.textContent = text;
  el.className = "msg" + (kind ? " " + kind : "");
}

// ------------------------------------------------------------------ shell

function showLogin() {
  $("app").classList.add("hidden");
  $("login").classList.remove("hidden");
}

async function showApp() {
  me = await api("GET", "/api/admin/me");
  $("key-id").textContent = me.key_id;
  $("whoami").textContent = `${me.username}（${me.role === "owner" ? "所有者" : "编辑"}）`;
  $("open-admins").classList.toggle("hidden", me.role !== "owner");
  $("login").classList.add("hidden");
  $("app").classList.remove("hidden");
  await loadSites();
}

function showPanel(name) {
  for (const id of ["empty", "editor", "admins"]) {
    $(id).classList.toggle("hidden", id !== name);
  }
}

$("login-form").onsubmit = async (e) => {
  e.preventDefault();
  try {
    await api("POST", "/api/admin/login", {
      username: $("login-user").value.trim(),
      password: $("login-password").value,
    });
    $("login-password").value = "";
    $("login-msg").textContent = "";
    await showApp();
  } catch (err) {
    $("login-msg").textContent = err.message;
  }
};

$("logout").onclick = async () => {
  await api("POST", "/api/admin/logout");
  showLogin();
};

// ------------------------------------------------------------------ sites

async function loadSites() {
  const list = await api("GET", "/api/admin/sites");
  const ul = $("sites");
  ul.replaceChildren();
  for (const rec of list) {
    const li = document.createElement("li");
    li.textContent = `${rec.config.name}（${rec.config.site_id}）`;
    const meta = document.createElement("div");
    meta.className = "muted";
    meta.textContent = `v${rec.config.version} · ${new Date(rec.updated_at).toLocaleString()}`;
    li.appendChild(meta);
    if (rec.config.site_id === current) li.classList.add("active");
    li.onclick = () => edit(rec.config);
    ul.appendChild(li);
  }
}

function edit(cfg) {
  current = cfg ? cfg.site_id : null;
  showPanel("editor");
  $("output").classList.add("hidden");
  $("site-id").value = current || "";
  $("site-id").disabled = Boolean(current);
  const { site_id, version, ...rest } = structuredClone(cfg || TEMPLATE);
  base = rest;
  toForm(rest);
  switchView("form");
  setMsg($("editor-msg"), "");
  void loadSites();
}

$("new-site").onclick = () => edit(null);

// ------------------------------------------------------------------ form <-> config

const form = $("site-form");

function getPath(obj, path) {
  return path.split(".").reduce((o, k) => (o == null ? undefined : o[k]), obj);
}

function setPath(obj, path, value) {
  const keys = path.split(".");
  let o = obj;
  for (const k of keys.slice(0, -1)) o = o[k] ??= {};
  o[keys.at(-1)] = value;
}

const blankToNull = (v) => (v.trim() === "" ? null : v.trim());

function toForm(cfg) {
  for (const el of form.elements) {
    if (!el.name) continue;
    const v = getPath(cfg, el.name);
    if (el.type === "checkbox") el.checked = Boolean(v);
    else if (el.name === "topup.amounts") el.value = (v || []).join(", ");
    else el.value = v ?? "";
  }
  if (!form.elements["login.mode"].value) form.elements["login.mode"].value = "password";
  if (!form.elements["codex.key_placement"].value) form.elements["codex.key_placement"].value = "bearer_token";
  syncColor();

  const methods = cfg.topup?.methods || [];
  for (const box of $("methods").querySelectorAll("input[type=checkbox]")) {
    box.checked = methods.includes(box.value);
  }
  $("methods-extra").value = methods.filter((m) => !KNOWN_METHODS.includes(m)).join(", ");

  $("groups").replaceChildren();
  for (const g of cfg.groups || []) addGroupRow(g);
}

function fromForm() {
  const cfg = structuredClone(base || {});
  for (const el of form.elements) {
    if (!el.name) continue;
    let value;
    if (el.type === "checkbox") value = el.checked;
    else if (el.name === "topup.amounts") {
      value = el.value
        .split(/[,，\s]+/)
        .filter(Boolean)
        .map(Number)
        .filter((n) => Number.isInteger(n) && n > 0);
    } else if (el.tagName === "SELECT" || ["name", "panel", "site_url", "api_base_url"].includes(el.name)) {
      value = el.value.trim();
    } else if (el.name === "codex.provider_id") {
      value = el.value.trim() || "codenow";
    } else value = blankToNull(el.value);
    setPath(cfg, el.name, value);
  }
  const methods = [...$("methods").querySelectorAll("input[type=checkbox]:checked")].map((b) => b.value);
  for (const m of $("methods-extra").value.split(/[,，\s]+/)) {
    if (m && !methods.includes(m)) methods.push(m);
  }
  setPath(cfg, "topup.methods", methods);
  cfg.groups = [...$("groups").children].map(readGroupRow);
  return cfg;
}

function cell(child) {
  const td = document.createElement("td");
  td.appendChild(child);
  return td;
}

function input(value, placeholder) {
  const el = document.createElement("input");
  el.value = value ?? "";
  if (placeholder) el.placeholder = placeholder;
  return el;
}

function addGroupRow(g = {}) {
  const tr = document.createElement("tr");
  const ready = document.createElement("input");
  ready.type = "checkbox";
  ready.checked = Boolean(g.codex_ready);
  const remove = document.createElement("button");
  remove.type = "button";
  remove.className = "link danger";
  remove.textContent = "删除";
  remove.onclick = () => tr.remove();
  tr.append(
    cell(input(g.id, "codex")),
    cell(input(g.display_name, "Codex 专线")),
    cell(input(g.default_model, "如 gpt-5.5")),
    cell(input(g.description)),
    cell(ready),
    cell(remove),
  );
  $("groups").appendChild(tr);
}

function readGroupRow(tr) {
  const [id, name, model, desc] = [...tr.querySelectorAll("input:not([type=checkbox])")].map((i) => i.value.trim());
  return {
    id,
    display_name: name,
    description: desc || null,
    default_model: model,
    codex_ready: tr.querySelector("input[type=checkbox]").checked,
  };
}

$("add-group").onclick = () => addGroupRow();

$("import-groups").onclick = async () => {
  if (!current) return setMsg($("editor-msg"), "请先保存站点", "err");
  try {
    const res = await api("POST", `/api/admin/sites/${encodeURIComponent(current)}/probe`);
    if (!res.groups) return setMsg($("editor-msg"), res.note || "站点没有返回分组列表", "err");
    const have = new Set([...$("groups").children].map((tr) => readGroupRow(tr).id));
    let added = 0;
    for (const [name, info] of Object.entries(res.groups)) {
      if (have.has(name)) continue;
      addGroupRow({ id: name, display_name: name, description: info?.desc || null, codex_ready: false });
      added++;
    }
    setMsg($("editor-msg"), `导入了 ${added} 个分组。请填写默认模型，并勾选支持 Codex 的分组。`, "ok");
  } catch (err) {
    setMsg($("editor-msg"), err.message, "err");
  }
};

// Color picker and text field stay in sync.
function syncColor() {
  const v = form.elements["brand.primary_color"].value;
  if (/^#[0-9a-f]{6}$/i.test(v)) $("color-picker").value = v;
}
form.elements["brand.primary_color"].oninput = syncColor;
$("color-picker").oninput = (e) => {
  form.elements["brand.primary_color"].value = e.target.value;
};

// ------------------------------------------------------------------ form / JSON views

function switchView(next) {
  if (next === view) return true;
  if (next === "json") {
    $("config-json").value = JSON.stringify(fromForm(), null, 2);
  } else {
    let cfg;
    try {
      cfg = JSON.parse($("config-json").value);
    } catch (err) {
      setMsg($("editor-msg"), "JSON 格式错误：" + err.message, "err");
      return false;
    }
    base = cfg;
    toForm(cfg);
  }
  view = next;
  form.classList.toggle("hidden", view !== "form");
  $("config-json").classList.toggle("hidden", view !== "json");
  $("tab-form").classList.toggle("active", view === "form");
  $("tab-json").classList.toggle("active", view === "json");
  return true;
}

$("tab-form").onclick = () => switchView("form");
$("tab-json").onclick = () => switchView("json");

function currentConfig() {
  if (view === "form") return fromForm();
  return JSON.parse($("config-json").value);
}

// ------------------------------------------------------------------ site actions

$("save").onclick = async () => {
  const id = $("site-id").value.trim();
  if (!id) return setMsg($("editor-msg"), "请填写站点 ID", "err");
  let cfg;
  try {
    cfg = currentConfig();
  } catch (err) {
    return setMsg($("editor-msg"), "JSON 格式错误：" + err.message, "err");
  }
  try {
    const rec = await api("PUT", `/api/admin/sites/${encodeURIComponent(id)}`, cfg);
    edit(rec.config);
    setMsg($("editor-msg"), `已保存，版本 v${rec.config.version}`, "ok");
  } catch (err) {
    setMsg($("editor-msg"), err.message, "err");
  }
};

$("delete").onclick = async () => {
  if (!current || !confirm(`确定删除站点 ${current}？已发出的客户端将无法加载配置。`)) return;
  try {
    await api("DELETE", `/api/admin/sites/${encodeURIComponent(current)}`);
    current = null;
    showPanel("empty");
    await loadSites();
  } catch (err) {
    setMsg($("editor-msg"), err.message, "err");
  }
};

function show(obj) {
  $("output").textContent = typeof obj === "string" ? obj : JSON.stringify(obj, null, 2);
  $("output").classList.remove("hidden");
}

$("probe").onclick = async () => {
  if (!current) return setMsg($("editor-msg"), "请先保存站点", "err");
  try {
    show(await api("POST", `/api/admin/sites/${encodeURIComponent(current)}/probe`));
  } catch (err) {
    setMsg($("editor-msg"), err.message, "err");
  }
};

$("build-env").onclick = async () => {
  if (!current) return setMsg($("editor-msg"), "请先保存站点", "err");
  try {
    const env = await api("GET", `/api/admin/sites/${encodeURIComponent(current)}/build-env`);
    show(Object.entries(env).map(([k, v]) => `${k}=${v}`).join("\n"));
  } catch (err) {
    setMsg($("editor-msg"), err.message, "err");
  }
};

// ------------------------------------------------------------------ administrators

async function loadAdmins() {
  const list = await api("GET", "/api/admin/admins");
  const rows = $("admin-rows");
  rows.replaceChildren();
  for (const a of list) {
    const tr = document.createElement("tr");
    const name = document.createElement("span");
    name.textContent = a.username + (a.username === me.username ? "（你）" : "");
    const role = document.createElement("span");
    role.textContent = a.role === "owner" ? "所有者" : "编辑";
    const created = document.createElement("span");
    created.className = "muted";
    created.textContent = new Date(a.created_at).toLocaleString();
    const actions = document.createElement("span");
    actions.className = "row";
    const pick = document.createElement("button");
    pick.className = "link";
    pick.textContent = "编辑";
    pick.onclick = () => {
      $("admin-name").value = a.username;
      $("admin-role").value = a.role;
      $("admin-password").focus();
    };
    actions.appendChild(pick);
    if (a.username !== me.username) {
      const del = document.createElement("button");
      del.className = "link danger";
      del.textContent = "删除";
      del.onclick = async () => {
        if (!confirm(`删除管理员 ${a.username}？`)) return;
        try {
          await api("DELETE", `/api/admin/admins/${encodeURIComponent(a.username)}`);
          await loadAdmins();
        } catch (err) {
          setMsg($("admins-msg"), err.message, "err");
        }
      };
      actions.appendChild(del);
    }
    tr.append(cell(name), cell(role), cell(created), cell(actions));
    rows.appendChild(tr);
  }
}

$("open-admins").onclick = async () => {
  showPanel("admins");
  setMsg($("admins-msg"), "");
  try {
    await loadAdmins();
  } catch (err) {
    setMsg($("admins-msg"), err.message, "err");
  }
};

$("close-admins").onclick = () => (current ? showPanel("editor") : showPanel("empty"));

$("admin-form").onsubmit = async (e) => {
  e.preventDefault();
  const name = $("admin-name").value.trim().toLowerCase();
  if (!name) return setMsg($("admins-msg"), "请填写用户名", "err");
  const body = { role: $("admin-role").value };
  if ($("admin-password").value) body.password = $("admin-password").value;
  try {
    await api("PUT", `/api/admin/admins/${encodeURIComponent(name)}`, body);
    $("admin-name").value = "";
    $("admin-password").value = "";
    setMsg($("admins-msg"), `已保存 ${name}`, "ok");
    await loadAdmins();
  } catch (err) {
    setMsg($("admins-msg"), err.message, "err");
  }
};

// ------------------------------------------------------------------ own password

$("open-password").onclick = () => {
  $("pw-current").value = "";
  $("pw-new").value = "";
  $("pw-msg").textContent = "";
  $("password-dialog").showModal();
};
$("pw-cancel").onclick = () => $("password-dialog").close();
$("password-form").onsubmit = async (e) => {
  e.preventDefault();
  try {
    await api("POST", "/api/admin/password", { current: $("pw-current").value, new: $("pw-new").value });
    $("password-dialog").close();
    alert("密码已修改");
  } catch (err) {
    $("pw-msg").textContent = err.message;
  }
};

showApp().catch(showLogin);

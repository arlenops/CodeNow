// Minimal admin UI: sites are edited as JSON. Replace with a proper form UI later.
const $ = (id) => document.getElementById(id);

const TEMPLATE = {
  name: "我的中转站",
  panel: "new_api",
  site_url: "https://relay.example.com",
  api_base_url: "https://relay.example.com/v1",
  brand: { app_name: "我的中转站 CodeNow", logo_url: null, primary_color: null, support_url: null },
  login: { mode: "password", bridge_url: null, register_url: "https://relay.example.com/register" },
  groups: [
    { id: "codex", display_name: "Codex 专线", description: null, default_model: "gpt-5.5", codex_ready: true },
  ],
  topup: { methods: ["alipay", "wxpay"], amounts: [10, 50, 100], redeem_enabled: true },
  notice: null,
  codex: { provider_id: "codenow", key_placement: "bearer_token", wire_api: "responses" },
};

let current = null; // site id being edited, null for a new one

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

function showLogin() {
  $("app").classList.add("hidden");
  $("login").classList.remove("hidden");
}

async function showApp() {
  const me = await api("GET", "/api/admin/me");
  $("key-id").textContent = me.key_id;
  $("login").classList.add("hidden");
  $("app").classList.remove("hidden");
  await loadSites();
}

async function loadSites() {
  const list = await api("GET", "/api/admin/sites");
  const ul = $("sites");
  ul.innerHTML = "";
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
  $("empty").classList.add("hidden");
  $("editor").classList.remove("hidden");
  $("output").classList.add("hidden");
  $("site-id").value = current || "";
  $("site-id").disabled = Boolean(current);
  const { site_id, version, ...rest } = cfg || TEMPLATE;
  $("config").value = JSON.stringify(rest, null, 2);
  setMsg("");
  void loadSites();
}

function setMsg(text, isError = false) {
  $("editor-msg").textContent = text;
  $("editor-msg").className = "msg" + (isError ? " err" : "");
}

function show(obj) {
  $("output").textContent = typeof obj === "string" ? obj : JSON.stringify(obj, null, 2);
  $("output").classList.remove("hidden");
}

$("login-form").onsubmit = async (e) => {
  e.preventDefault();
  try {
    await api("POST", "/api/admin/login", { password: $("password").value });
    $("password").value = "";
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

$("new-site").onclick = () => edit(null);

$("save").onclick = async () => {
  const id = $("site-id").value.trim();
  let cfg;
  try {
    cfg = JSON.parse($("config").value);
  } catch (err) {
    return setMsg("JSON 格式错误：" + err.message, true);
  }
  try {
    const rec = await api("PUT", `/api/admin/sites/${encodeURIComponent(id)}`, cfg);
    setMsg(`已保存，版本 v${rec.config.version}`);
    edit(rec.config);
  } catch (err) {
    setMsg(err.message, true);
  }
};

$("delete").onclick = async () => {
  if (!current || !confirm(`确定删除站点 ${current}？已发出的客户端将无法加载配置。`)) return;
  try {
    await api("DELETE", `/api/admin/sites/${encodeURIComponent(current)}`);
    current = null;
    $("editor").classList.add("hidden");
    $("empty").classList.remove("hidden");
    await loadSites();
  } catch (err) {
    setMsg(err.message, true);
  }
};

$("probe").onclick = async () => {
  if (!current) return setMsg("请先保存站点", true);
  try {
    show(await api("POST", `/api/admin/sites/${encodeURIComponent(current)}/probe`));
  } catch (err) {
    setMsg(err.message, true);
  }
};

$("build-env").onclick = async () => {
  if (!current) return setMsg("请先保存站点", true);
  try {
    const env = await api("GET", `/api/admin/sites/${encodeURIComponent(current)}/build-env`);
    show(Object.entries(env).map(([k, v]) => `${k}=${v}`).join("\n"));
  } catch (err) {
    setMsg(err.message, true);
  }
};

showApp().catch(showLogin);

// CodeNow UI strings, kept in their own i18next namespace ("codenow") so the
// upstream locale files (src/i18n/locales/*.json) stay untouched and merge cleanly.
import i18n, { ensureLocaleLoaded } from "@/i18n";
import { LANGUAGES, type Language } from "@/i18n/languages";
import { settingsApi } from "@/lib/api/settings";

export const NS = "codenow";

const zh = {
  common: {
    loadingSite: "正在加载站点配置…",
    siteFailed: "无法加载站点配置：{{error}}",
    siteFailedHint: "请检查网络后重启软件，或联系站点客服。",
    checkingSession: "正在检查登录状态…",
    nav: "导航",
  },
  tabs: {
    groups: "分组与同步",
    account: "账户与充值",
    launch: "启动",
    settings: "设置",
  },
  login: {
    title: "登录 {{site}} 账号",
    email: "邮箱",
    username: "用户名",
    password: "密码",
    otp: "两步验证码",
    otpHint: "打开验证器 App 查看 6 位数字，也可以输入备用码。",
    submit: "登录",
    verify: "验证",
    pending: "登录中…",
    back: "返回",
    browser: "用浏览器登录",
    browserWaiting: "请在浏览器中完成登录，完成后会自动回到这里。",
    noAccount: "还没有账号？",
    register: "去注册",
  },
  groups: {
    loading: "加载分组…",
    failed: "加载分组失败：{{error}}",
    empty: "当前账号没有可用于 Codex 的分组，请联系站点客服。",
    title: "选择分组",
    intro:
      "点「同步」后，会在你的账号下创建这个分组的专属密钥，并自动写入本机 Codex 配置。",
    ratio: "倍率 {{ratio}}",
    inUse: "使用中",
    defaultModel: "默认模型 {{model}}",
    sync: "同步",
    syncing: "同步中…",
    synced: "已同步「{{group}}」，模型 {{model}}",
    written: "密钥 {{key}} 已写入 {{path}}",
    backedUp: "（原配置已备份）",
  },
  account: {
    balance: "账户余额",
    used: "已用 {{amount}}",
    topup: "在线充值",
    pay: "去支付",
    payOpened: "请在打开的页面完成支付，到账后余额会自动刷新",
    scanToPay: "请用手机扫码支付",
    scanWaiting: "支付完成后余额会自动刷新。",
    credited: "充值已到账",
    redeem: "兑换码",
    redeemPlaceholder: "输入兑换码",
    redeemButton: "兑换",
    redeemed: "兑换成功",
    methods: {
      alipay: "支付宝",
      wxpay: "微信支付",
      stripe: "Stripe",
      easypay: "易支付",
    },
  },
  launch: {
    title: "启动 ChatGPT 桌面端",
    intro:
      "配置只在启动时读取。已打开的会先关闭再重新打开，打开后切到 Codex 即可使用。",
    button: "一键启动",
    pending: "正在启动…",
    started: "已打开，请在左上角切换到 Codex。",
    restarted: "已重启，新配置已生效。",
    notInstalledBefore: "没有检测到 ChatGPT 桌面端，",
    notInstalledLink: "前往官网下载",
    notInstalledAfter: "，安装后回到这里再点一次。",
    unsupported:
      "当前系统没有 ChatGPT 桌面端。配置已写好，可以直接在终端运行 codex。",
  },
  settings: {
    codexTitle: "Codex 配置",
    codexIntro:
      "每次同步前都会自动备份 ~/.codex/config.toml，可以随时恢复到上一次同步前的状态。",
    restore: "恢复上一次的配置",
    restored: "已恢复同步前的 Codex 配置",
    noBackup: "没有可恢复的备份",
    language: "界面语言",
    logoutTitle: "退出登录",
    removeConfig: "同时从 Codex 配置中移除本站点",
    logout: "退出登录",
    site: "站点：{{name}}（{{url}}）",
    version: "配置版本：{{version}}",
    support: "联系客服",
    credits: "基于开源项目 CC Switch（MIT）开发。",
  },
};

type Dict = typeof zh;

const en: Dict = {
  common: {
    loadingSite: "Loading site settings…",
    siteFailed: "Could not load site settings: {{error}}",
    siteFailedHint:
      "Check your network and restart the app, or contact the site's support.",
    checkingSession: "Checking sign-in…",
    nav: "Navigation",
  },
  tabs: {
    groups: "Groups & sync",
    account: "Account & top-up",
    launch: "Launch",
    settings: "Settings",
  },
  login: {
    title: "Sign in to {{site}}",
    email: "Email",
    username: "Username",
    password: "Password",
    otp: "Two-factor code",
    otpHint:
      "Enter the 6-digit code from your authenticator app, or a backup code.",
    submit: "Sign in",
    verify: "Verify",
    pending: "Signing in…",
    back: "Back",
    browser: "Sign in with browser",
    browserWaiting:
      "Finish signing in in your browser; you will be brought back here.",
    noAccount: "No account yet?",
    register: "Sign up",
  },
  groups: {
    loading: "Loading groups…",
    failed: "Could not load groups: {{error}}",
    empty:
      "This account has no groups that work with Codex. Please contact the site's support.",
    title: "Choose a group",
    intro:
      "Sync creates a key for this group in your account and writes it to Codex on this computer.",
    ratio: "×{{ratio}}",
    inUse: "In use",
    defaultModel: "Default model {{model}}",
    sync: "Sync",
    syncing: "Syncing…",
    synced: "Synced “{{group}}”, model {{model}}",
    written: "Key {{key}} written to {{path}}",
    backedUp: " (previous config backed up)",
  },
  account: {
    balance: "Balance",
    used: "Used {{amount}}",
    topup: "Top up",
    pay: "Pay",
    payOpened:
      "Finish paying on the page that opened; your balance updates automatically.",
    scanToPay: "Scan with your phone to pay",
    scanWaiting: "Your balance updates automatically once paid.",
    credited: "Top-up received",
    redeem: "Redeem code",
    redeemPlaceholder: "Enter a code",
    redeemButton: "Redeem",
    redeemed: "Code redeemed",
    methods: {
      alipay: "Alipay",
      wxpay: "WeChat Pay",
      stripe: "Stripe",
      easypay: "EasyPay",
    },
  },
  launch: {
    title: "Launch the ChatGPT desktop app",
    intro:
      "Codex reads its config at startup, so a running app is closed and reopened. Switch to Codex once it opens.",
    button: "Launch",
    pending: "Launching…",
    started: "Opened. Switch to Codex in the top-left corner.",
    restarted: "Restarted with the new config.",
    notInstalledBefore: "The ChatGPT desktop app was not found. ",
    notInstalledLink: "Download it",
    notInstalledAfter: ", then come back and launch again.",
    unsupported:
      "The ChatGPT desktop app is not available on this system. Codex is configured; run codex in a terminal.",
  },
  settings: {
    codexTitle: "Codex config",
    codexIntro:
      "~/.codex/config.toml is backed up before every sync; you can restore the state from before the last sync.",
    restore: "Restore previous config",
    restored: "Restored the Codex config from before the sync",
    noBackup: "No backup to restore",
    language: "Language",
    logoutTitle: "Sign out",
    removeConfig: "Also remove this site from the Codex config",
    logout: "Sign out",
    site: "Site: {{name}} ({{url}})",
    version: "Config version: {{version}}",
    support: "Contact support",
    credits: "Built on the open-source CC Switch (MIT).",
  },
};

/** Languages the CodeNow UI offers; every other upstream language shows English. */
export const CODENOW_LANGUAGES = [
  { id: "zh", label: "简体中文" },
  { id: "en", label: "English" },
] as const;

for (const { id } of LANGUAGES) {
  const dict = id === "zh" || id === "zh-TW" ? zh : en;
  i18n.addResourceBundle(id, NS, dict, true, true);
}

/** Labels for payment methods the site config lists; unknown ids are shown as-is. */
export function methodLabel(t: (key: string) => string, method: string) {
  const key = `account.methods.${method}`;
  const label = t(key);
  return label === key ? method : label;
}

/**
 * Switch the UI language and remember it. Startup re-applies the language saved in
 * the backend settings (src/main.tsx → syncLanguageFromSettings), so save it there too.
 */
export async function changeLanguage(language: Language): Promise<void> {
  await ensureLocaleLoaded(language);
  await i18n.changeLanguage(language);
  try {
    window.localStorage.setItem("language", language);
    const settings = await settingsApi.get();
    await settingsApi.save({ ...settings, language });
  } catch (error) {
    console.warn("[codenow] could not persist language", error);
  }
}

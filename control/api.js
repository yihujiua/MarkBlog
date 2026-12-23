/* 控制面前端 · 统一响应层（§5.2 / G7 与 verify 单行 JSON 同构）
   零依赖、零框架。唯一凭据来源：sessionStorage（不进 UI 表单、不落仓库 / N7 / A13）。 */
export const POLL_MS = 2000;

export function esc(s) {
  return String(s ?? '')
    .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
}

let toastTimer = null;
export function toast(msg, kind = '') {
  const el = document.getElementById('toast');
  el.className = `toast show ${kind}`;
  el.textContent = String(msg);
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.className = 'toast'; }, 6000);
}

/** 401 不给输入框（token 不进 UI 表单），只给可行动的注入提示。 */
export function actionable(r) {
  if (r.status === 401) {
    return `${r.issues.join('；')}\n写凭据不进入 UI 表单与仓库：启动服务时注入 MARKBLOG_TOKEN，\n必要时在浏览器会话中 sessionStorage.setItem('markblog_token', '<token>') 后重试。`;
  }
  if (r.status === 403) return `跨站写请求被拒绝：${r.issues.join('；')}`;
  // 501 是"系统还没做"，400 是"你的输入有问题"——两者的信任含义不同，不合并成一句失败
  if (r.status === 501) return `待落地：${r.issues.join('；')}\n（本版本尚未实现该能力；结构化 501 不是输入错误，也不是故障）`;
  if (r.status === 400) return `输入校验失败：${r.issues.join('；')}\n（字段或取值不符合 CONFIG_SCHEMA，请修正后重试）`;
  if (!r.ok) return r.issues.length ? r.issues.join('；') : `请求失败（HTTP ${r.status}）`;
  return '';
}

export async function call(method, path, body) {
  const headers = {};
  let payload;
  if (body !== undefined) {
    headers['Content-Type'] = 'application/json';
    payload = JSON.stringify(body);
  }
  // 自托管档的写凭据：仅在会话内存中，绝不写入 ui-overrides.json / blog.toml / 表单。
  const t = sessionStorage.getItem('markblog_token');
  if (t) headers['X-Markblog-Token'] = t;
  try {
    const res = await fetch(path, { method, headers, body: payload });
    let json;
    try { json = await res.json(); }
    catch { json = { ok: false, data: null, issues: ['响应不是 JSON'], warnings: [] }; }
    return {
      status: res.status,
      ok: json.ok === true,
      data: json.data ?? null,
      issues: json.issues ?? [],
      warnings: json.warnings ?? [],
    };
  } catch (e) {
    return { status: 0, ok: false, data: null, issues: [`控制面不可达：${e}`], warnings: [] };
  }
}

function setStatus(id, text, cls = '') {
  const el = document.getElementById(id);
  if (!el) return;
  el.textContent = text;
  el.className = `mono ${cls}`;
}

/** 状态栏：一次 GET /api/status 就把身份、门禁、轮询时间摆上台面。 */
export async function refreshStatus() {
  const r = await call('GET', '/api/status');
  const d = r.data || {};
  const now = new Date().toTimeString().slice(0, 8);
  setStatus('st-poll', `轮询 2s · 最近同步 ${now}`);
  setStatus('st-digest', `digest ${d.digest ? String(d.digest).slice(0, 16) + '…' : '—'}`);
  const bad = (r.issues || []).length;
  setStatus('st-verify', bad ? `verify ok:false · ${bad} issues` : 'verify ok:true', bad ? 'err' : 'ok');
  return r;
}

/** 写操作统一出口：成功/失败都给可见反馈，501/401 用可行动文案。 */
export function report(r, successText) {
  if (r.ok) { toast(successText || '操作完成', 'ok'); return true; }
  toast(actionable(r), r.status === 501 || r.status === 401 ? 'warn' : 'err');
  return false;
}

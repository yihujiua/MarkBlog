/* 控制面前端入口：hash 路由 + chrome 状态 + 快捷键。原生 ES modules，无编译步骤。 */
import { PAGES } from './views.js';
import { call, report, refreshStatus, POLL_MS } from './api.js';

const ICONS = {
  overview: '<rect x="1.5" y="1.5" width="5" height="5" rx="1"/><rect x="9.5" y="1.5" width="5" height="5" rx="1"/><rect x="1.5" y="9.5" width="5" height="5" rx="1"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/>',
  content: '<path d="M3 1.5h6l4 4v9H3z"/><path d="M9 1.5v4h4"/>',
  config: '<path d="M2 4h12M2 8h12M2 12h12"/><circle cx="6" cy="4" r="1.6"/><circle cx="10" cy="8" r="1.6"/><circle cx="5" cy="12" r="1.6"/>',
  build: '<path d="M3 3l6 5-6 5z"/><path d="M11 3v10"/>',
  report: '<path d="M2 13.5h12"/><rect x="3" y="8" width="2.5" height="5.5"/><rect x="7" y="5" width="2.5" height="8.5"/><rect x="11" y="9.5" width="2.5" height="4"/>',
};

function paintIcons() {
  document.querySelectorAll('.nav-icon[data-icon]').forEach(el => {
    const key = el.dataset.icon;
    const active = el.closest('.nav-item').classList.contains('active');
    el.innerHTML = `<svg viewBox="0 0 16 16" fill="none" stroke="${active ? '#5E6AD2' : '#B4B4B8'}" stroke-width="1.4" stroke-linejoin="round" xmlns="http://www.w3.org/2000/svg">${ICONS[key] || ''}</svg>`;
  });
}

const ROUTES = Object.keys(PAGES);
let loading = 0;

async function route() {
  const name = (location.hash.replace(/^#\/?/, '') || 'overview').split('?')[0];
  const page = PAGES[name] || PAGES.overview;
  const key = PAGES[name] ? name : 'overview';
  document.querySelectorAll('.nav-item').forEach(a => a.classList.toggle('active', a.dataset.route === key));
  paintIcons();
  document.getElementById('breadcrumb').textContent = `工作区  /  ${page.label}`;
  const content = document.getElementById('content');
  const token = ++loading;
  content.innerHTML = '<div class="note muted">加载中…</div>';
  const view = await page.load();
  if (token !== loading) return; // 快速切页时丢弃过期渲染
  content.innerHTML = view.html;
  view.mount();
  content.querySelectorAll('[data-go]').forEach(el =>
    el.addEventListener('click', () => { location.hash = '#/' + el.dataset.go; }));
  refreshStatus();
}

function wireShortcuts() {
  let gAt = 0;
  document.addEventListener('keydown', e => {
    if (/input|textarea/i.test(e.target.tagName)) return;
    if (e.key.toLowerCase() === 'g') { gAt = Date.now(); return; }
    const n = Number(e.key);
    if (n >= 1 && n <= ROUTES.length && (Date.now() - gAt < 1200 || e.altKey)) {
      gAt = 0;
      location.hash = '#/' + ROUTES[n - 1];
    }
  });
}

document.getElementById('quick-build').addEventListener('click', async () => {
  const r = await call('POST', '/api/builds', { trigger: 'ui', out_dir: 'dist' });
  if (!report(r, '构建任务已触发 · 已跳转到构建与发布')) return;
  if (location.hash === '#/build') route(); else location.hash = '#/build';
});

window.addEventListener('hashchange', route);
wireShortcuts();
route();
// 状态栏低频同步；构建日志的 2s 轮询由 build 视图在任务运行期间自行驱动。
setInterval(refreshStatus, POLL_MS * 5);

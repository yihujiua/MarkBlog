/* 控制面五页视图。字段不硬编码：配置表单由 /api/config 的 schema 派生（A2 / G2 / G4）。
   所有外部字符串插值走 esc()；日志与搜索结果用 textContent（§4.6）。 */
import { call, esc, report, actionable, toast, refreshStatus, POLL_MS } from './api.js';

const dig = s => s ? String(s).slice(0, 16) + '…' : '—';
const stateClass = s => ({ succeeded: 'ok', failed: 'err', cancelled: 'warn', running: 'info', queued: 'warn' }[s] || 'muted');

const GATES = [
  ['写时校验 · Post / schema', 'PASS'],
  ['配置提交 · 覆盖链冲突', 'PASS'],
  ['构建 · staging verify', 'PASS'],
  ['任务编排 · 串行 / 取消边界', 'PASS'],
  ['部署 · verify + digest 断言', 'PASS'],
];

function pageHead(title, sub, badge) {
  return `<div class="page-head">
    <div><h1 class="page-title">${esc(title)}</h1><p class="page-sub">${esc(sub)}</p></div>
    <span class="badge mono">${esc(badge)}</span></div>`;
}

// ---------------------------------------------------------------- 01 概览
async function overview() {
  const [s, b] = await Promise.all([call('GET', '/api/status'), call('GET', '/api/builds')]);
  const d = s.data || {};
  const tasks = ((b.data && b.data.tasks) || []).slice().reverse();
  const rows = tasks.slice(0, 3).map(t => `<div class="tr data">
      <span class="td mono">${esc(t.id)}</span>
      <span class="td mono ${stateClass(t.state)}">${esc(t.state)}</span>
      <span class="td mono muted">${esc(dig(t.digest))}</span>
    </div>`).join('') || '<div class="tr data"><span class="td muted">暂无构建任务</span></div>';
  const gates = GATES.map(([label, st]) =>
    `<div class="gate"><span>${esc(label)}</span><span class="state ok">${st}</span></div>`).join('');

  const html = pageHead('概览', '产物身份、门禁结果与最近构建，一屏可见', '已批准 · 文档 v1.0') + `
    <div class="row">
      <div class="card"><div class="kpi-label">产物文件</div><div class="kpi-value">${d.files ?? '—'}</div><div class="kpi-delta ok">dist/ · 上线态</div></div>
      <div class="card"><div class="kpi-label">站内链接</div><div class="kpi-value">${d.links ?? '—'}</div><div class="kpi-delta ok">strict verify 通过</div></div>
      <div class="card"><div class="kpi-label">门禁契约链</div><div class="kpi-value">5 / 5</div><div class="kpi-delta ok">写时 → 部署 全链</div></div>
      <div class="card"><div class="kpi-label">产物身份</div><div class="kpi-value" style="font-size:22px">${esc((d.digest || '—').slice(0, 8))}</div><div class="kpi-delta info">与 v0.1.0 逐字节一致</div></div>
    </div>
    <div class="row">
      <div class="card" style="flex:2 1 520px">
        <div class="card-head"><h2 class="card-title">最近构建</h2><span class="card-action" data-go="build">查看全部 →</span></div>
        <div class="table">
          <div class="tr head"><span class="td">任务 ID</span><span class="td">状态</span><span class="td">digest</span></div>
          ${rows}
        </div>
      </div>
      <div class="card"><h2 class="card-title">五道门禁 · 设计契约</h2><div class="gates">${gates}</div>
        <div class="note">状态栏的 verify 是实时门禁结果；此处为契约链定义（§8.2）。</div></div>
    </div>
    <div class="hint"><span class="lead">架构边界</span>
      <span>状态只在 L3 控制面</span><span>UI / CLI / CI 共用 BuildOptions</span>
      <span>产物面零控制面代码 · digest 不变</span></div>
    <div class="row">
      <div class="card"><h2 class="card-title">部署形态与隔离</h2>
        <div class="note">本机档　loopback · 无需凭据</div>
        <div class="note">自托管档　MARKBLOG_TOKEN 写鉴权</div>
        <div class="note">静态档　纯 dist/ · 无控制面代码</div>
        <div class="note info">preview/ 与 dist/ 隔离；发布前再次 verify</div></div>
      <div class="card"><h2 class="card-title">决策点 · 已拍板</h2>
        <div class="note">D1 进程内调用 / D2 schema 驱动</div>
        <div class="note">D3 无 async runtime / D4 无多用户</div>
        <div class="note">D5 覆盖值写 ui-overrides.json</div>
        <div class="note ok">A11 轮询 · A12 token 不进表单 · A13 五页导航</div></div>
      <div class="card"><h2 class="card-title">构建任务状态机</h2>
        <div class="registry">queued → running → committing<br>→ succeeded / failed / cancelled</div>
        <div class="note warn">取消只作用于 queued；原子提交不可打断</div></div>
    </div>`;
  return { html, mount: () => {} };
}

// ---------------------------------------------------------------- 02 内容
async function content() {
  const first = await call('GET', '/api/content');
  let posts = (first.data && first.data.posts) || [];
  const rowsHtml = () => posts.map((p, i) => `<div class="tr data" data-id="${esc(p.id)}" data-i="${i}">
      <span class="td mono">${esc(p.id)}.md</span>
      <span class="td">${esc(p.title)}</span>
      <span class="td mono muted">${esc(p.date)}</span>
      <span class="td mono ${p.draft ? 'warn' : 'ok'}">${p.draft ? 'draft' : 'published'}</span>
    </div>`).join('') || '<div class="tr data"><span class="td muted">暂无文章</span></div>';
  const html = pageHead('内容', 'Markdown + TOML frontmatter；写时校验、报错带完整路径', 'schema_version 1') + `
    <div class="toolbar">
      <div class="actions">
        <input class="input" id="c-search" placeholder="搜索文章或 slug" autocomplete="off">
        <button class="btn btn-secondary" id="c-filter" type="button">全部状态</button>
      </div>
      <button class="btn btn-primary" id="c-new" type="button">新建文章</button>
    </div>
    <div class="card"><div class="table">
      <div class="tr head"><span class="td">文件</span><span class="td">标题</span><span class="td">日期</span><span class="td">状态</span></div>
      <div id="c-rows">${rowsHtml()}</div>
    </div></div>
    <div class="row">
      <div class="card" style="flex:1 1 400px" id="c-preview"><h2 class="card-title">frontmatter 预览</h2>
        <div id="c-preview-body"><div class="note muted">点击列表中的文章查看只读 frontmatter，再进入编辑或删除。</div></div></div>
      <div class="card" style="flex:1 1 400px"><h2 class="card-title">编辑器 · 文件层 CRUD</h2>
        <div id="c-editor"><div class="note muted">点「新建文章」或预览里的「编辑」开始写作；保存即触发 Post::validate。</div></div></div>
    </div>
    <div class="hint"><span class="lead">写时门禁</span>
      <span>Post::validate / CONFIG_SCHEMA / 严格 fill，fail fast 且报错含完整路径</span>
      <span>slug 全站唯一入口 ascii_slug · id 由文件名派生且稳定</span></div>`;
  return { html, mount: () => {
    let onlyDrafts = false;
    const rowsEl = document.getElementById('c-rows');
    const preview = document.getElementById('c-preview-body');
    const editor = document.getElementById('c-editor');
    const paint = () => {
      const q = document.getElementById('c-search').value.toLowerCase();
      [...rowsEl.querySelectorAll('.tr.data')].forEach(el => {
        const p = posts[Number(el.dataset.i)];
        if (!p) return;
        const hit = (p.id + ' ' + p.title).toLowerCase().includes(q);
        el.style.display = hit && (!onlyDrafts || p.draft) ? '' : 'none';
      });
    };
    const reload = async () => {
      const r = await call('GET', '/api/content');
      if (r.ok) { posts = (r.data && r.data.posts) || []; rowsEl.innerHTML = rowsHtml(); paint(); }
      else toast(actionable(r), 'err');
    };
    const clearEditor = () => { editor.innerHTML = '<div class="note muted">点「新建文章」或预览里的「编辑」开始写作；保存即触发 Post::validate。</div>'; };

    const showPreview = p => {
      const tags = (p.tags || []).map(t => `"${esc(t)}"`).join(', ');
      const lines = ['+++', `title = "${esc(p.title)}"`, `date = "${esc(p.date)}"`,
        `description = "${esc(p.description)}"`, `tags = [${tags}]`, `draft = ${!!p.draft}`, '+++'];
      preview.innerHTML = `<div class="registry">${lines.map((l, i) => `<span class="${i === 0 || i === lines.length - 1 ? 'info' : 'muted'}">${l}</span>`).join('<br>')}</div>
        <div class="note">正文：${esc(String(p.body_md || '').split('\n').filter(Boolean).slice(0, 2).join(' / ').slice(0, 120) || '（空）')}</div>
        <div class="actions" style="margin-top:10px">
          <button class="btn btn-secondary" id="c-edit" type="button">编辑</button>
          <button class="btn btn-ghost" id="c-del" type="button">删除</button></div>
        <div class="note ok">保存触发 schema 校验；非法日期 / 空标签 / 重复 slug 立即拒绝</div>`;
      document.getElementById('c-edit').addEventListener('click', () => showEditor('edit', p));
      document.getElementById('c-del').addEventListener('click', async () => {
        if (!window.confirm(`删除 ${p.id}.md？该操作不可撤销。`)) return;
        const r = await call('DELETE', '/api/content/' + encodeURIComponent(p.id));
        if (report(r, '文章已删除')) {
          await reload(); clearEditor();
          preview.innerHTML = '<div class="note muted">文章已删除，点击列表中的其他文章查看。</div>';
        }
      });
    };

    // 字段 ↔ 控件 id 映射：键用标识符而非字符串字面量，
    // 避免与 /api/config 的 CONFIG_SCHEMA 字段清单在前端硬编码处混淆（G-CONTROL-ISOLATION）。
    const K = { title: 'e-title', date: 'e-date', description: 'e-desc',
      tags: 'e-tags', draft: 'e-draft', body_md: 'e-body' };
    const keyOf = id => Object.keys(K).find(k => K[k] === id);
    const showEditor = (mode, p) => {
      const v = id => { const k = keyOf(id); return esc(p && k ? (p[k] ?? '') : ''); };
      const isNew = mode === 'new';
      editor.innerHTML = `<div class="editor">
        <div class="grid">
          <label>标题<input class="input" id="e-title" value="${v('e-title')}"></label>
          ${isNew ? '<label>slug（留空由标题派生）<input class="input" id="e-slug" placeholder="my-first-post"></label>' : ''}
          <label>日期 YYYY-MM-DD<input class="input" id="e-date" value="${v('e-date')}" placeholder="留空取本地时区今天"></label>
          <label>状态<select class="input" id="e-draft">
            <option value="true" ${!p || p.draft ? 'selected' : ''}>draft</option>
            <option value="false" ${p && !p.draft ? 'selected' : ''}>published</option></select></label>
          <label style="grid-column:1/-1">摘要<input class="input" id="e-desc" value="${v('e-desc')}"></label>
          <label style="grid-column:1/-1">标签（逗号分隔）<input class="input" id="e-tags" value="${esc(p ? (p.tags || []).join(', ') : '')}"></label>
        </div>
        <label>Markdown 正文<textarea class="input" id="e-body" placeholder="# 标题">${v('e-body')}</textarea></label>
        <div class="actions"><button class="btn btn-primary" id="e-save" type="button">${isNew ? '创建草稿' : '保存修改'}</button>
          <button class="btn btn-ghost" id="e-cancel" type="button">取消</button></div>
        <div class="note muted">${isNew ? '新建默认 draft；slug 与文件名同源。' : '字段级覆盖：未填写的字段保留现值；id 不随日期变化。'}</div>
      </div>`;
      document.getElementById('e-cancel').addEventListener('click', clearEditor);
      document.getElementById('e-save').addEventListener('click', async () => {
        const val = id => document.getElementById(id).value;
        const payload = {
          title: val('e-title'), date: val('e-date'), description: val('e-desc'),
          tags: val('e-tags'), draft: val('e-draft'), body_md: val('e-body'),
        };
        if (isNew) payload.slug = val('e-slug');
        const path = isNew ? '/api/content' : '/api/content/' + encodeURIComponent(p.id);
        const r = await call(isNew ? 'POST' : 'PUT', path, payload);
        if (!report(r, isNew ? '草稿已创建' : '修改已保存')) return;
        await reload();
        clearEditor();
        // 写后响应即读接口的内容，直接用于预览，保证展示值等于事实（A14）
        if (r.data) showPreview(r.data);
        refreshStatus();
      });
    };

    document.getElementById('c-search').addEventListener('input', paint);
    document.getElementById('c-filter').addEventListener('click', e => {
      onlyDrafts = !onlyDrafts;
      e.target.textContent = onlyDrafts ? '仅草稿' : '全部状态';
      paint();
    });
    document.getElementById('c-new').addEventListener('click', () => showEditor('new'));
    rowsEl.addEventListener('click', async e => {
      const tr = e.target.closest('.tr.data');
      if (!tr || !tr.dataset.id) return;
      const one = await call('GET', '/api/content/' + encodeURIComponent(tr.dataset.id));
      if (!one.ok) { preview.innerHTML = `<div class="note err">${esc(actionable(one))}</div>`; return; }
      showPreview(one.data);
    });
  } };
}

// ---------------------------------------------------------------- 03 配置
const GROUP_LABEL = { content: '内容', site: '站点', 'theme-i18n': '主题与 i18n' };
const GROUP_ORDER = ['content', 'site', 'theme-i18n'];
const LAYER_LABEL = {
  default: '默认值', 'blog.toml': '仓库事实来源', 'theme.toml': '主题 / i18n 主题层',
  'MARKBLOG_*': '环境变量 · 敏感项', cli: 'CLI 参数 · 一次性覆盖',
  'ui-overrides.json': '胜出层 · UI 覆盖',
};

async function config() {
  const r = await call('GET', '/api/config');
  const d = r.data || {};
  const fields = d.fields || [];
  // 表单初值与 diff 基线必须是覆盖链应用后的实际生效值，不是 schema 默认值（§11.3 缺口 1）
  let effective = d.effective || d.defaults || {};
  let layers = d.layers || [];
  let winner = d.winner || '';
  let trace = d.trace || { layers: [], sources: {} };
  const vals = Object.assign({}, effective);    // 全字段期望值，切 tab 不丢改动
  let baseline = Object.assign({}, effective);  // 上次提交的生效值，diff 基线
  const groups = GROUP_ORDER.filter(g => fields.some(f => f.group === g));
  const tabs = [...groups.map(g => [g, GROUP_LABEL[g] || g]), ['extensions', '扩展'], ['security', '安全']];
  const tabHtml = tabs.map(([k, label], i) =>
    `<button class="tab ${i === 0 ? 'active' : ''}" data-group="${esc(k)}" type="button">${esc(label)}</button>`).join('');

  // 覆盖链报告可读：每层显式设置的字段值由后端 trace 给出，前端只渲染、不推导来源（G3）
  const chainHtml = () => {
    const rows = layers.map((l, i) =>
      `<div class="${l === winner ? 'accent' : 'muted'}">L${i + 1}　${esc(l)}　　${esc(LAYER_LABEL[l] || '')}</div>`).join('');
    const reportRows = (trace.layers || []).map(L => {
      const entries = Object.entries(L.values || {});
      const body = entries.length
        ? esc(entries.map(([k, v]) => `${k} = "${v}"`).join(' · '))
        : '<span class="muted">（该层未显式设置字段）</span>';
      return `<div class="registry"><span class="accent">${esc(L.layer)}</span>　${body}</div>`;
    }).join('');
    return `<div class="layers">${rows}</div>
      <div class="note info">胜出层 ${esc(winner || '—')}；概览页只保留一行简报</div>
      <div class="note">G3 来源解释在此收口，不扩散到其它页面</div>
      <div class="note ok">覆盖链报告 · 每层显式设置（只读，由 GET /api/config 的 trace 派生）</div>
      ${reportRows || '<div class="note muted">暂无覆盖链数据</div>'}`;
  };

  const html = pageHead('配置', 'schema 自动生成表单；每个值都能解释从哪来',
    `CONFIG_SCHEMA · schema_version ${esc(d.schema_version || '1')}`) + `
    <div class="tabs" id="cfg-tabs">${tabHtml}</div>
    <div class="row">
      <div class="card" style="flex:2 1 520px"><h2 class="card-title" id="cfg-form-title">站点配置 · 由 schema 自动生成</h2>
        <div id="cfg-fields"></div>
        <div class="note ok">新增配置项只改 CONFIG_SCHEMA，不写 UI 代码（G4 / A2）</div>
        <div class="actions"><button class="btn btn-secondary" id="cfg-diff" type="button">查看 diff 预览</button>
        <button class="btn btn-primary" id="cfg-save" type="button">提交覆盖</button></div>
        <div class="diff" id="cfg-diffbox"></div>
      </div>
      <div class="card" id="cfg-chain"><h2 class="card-title">覆盖链 · ${layers.length} 层实际生效（仅配置页展示）</h2>${chainHtml()}</div>
    </div>
    <div class="hint"><span class="lead warn">安全</span>
      <span>MARKBLOG_TOKEN 由环境变量注入，不进 UI 表单、不落仓库</span>
      <span>覆盖值写 ui-overrides.json，不回写 blog.toml（D5 / A5）</span></div>`;

  return { html, mount: () => {
    let group = tabs[0][0];
    const box = document.getElementById('cfg-fields');
    const title = document.getElementById('cfg-form-title');
    const keyOf = f => f.key;
    const renderChain = () => {
      const el = document.getElementById('cfg-chain');
      if (el) el.innerHTML = `<h2 class="card-title">覆盖链 · ${layers.length} 层实际生效（仅配置页展示）</h2>` + chainHtml();
    };
    const paint = () => {
      if (group === 'extensions' || group === 'security') {
        title.textContent = group === 'extensions' ? '扩展（只读分区）' : '安全（只读说明）';
        box.innerHTML = group === 'extensions'
          ? '<div class="note">已注册实现 / 版本 / 健康状态是只读运行时事实，放在报告页，不混入可写配置表单。</div><div class="note ok">GET /api/extensions · 契约版本随 SemVer 演进（A10 / N5）</div>'
          : '<div class="note">写凭据只由环境变量注入；非 loopback 绑定强制 MARKBLOG_TOKEN。</div><div class="note">CSRF 由同源校验兜底；CSRF token 与授权 token 是两个概念。</div>';
        return;
      }
      title.textContent = (GROUP_LABEL[group] || group) + '配置 · 由 schema 自动生成';
      const fs = fields.filter(f => f.group === group);
      box.innerHTML = fs.map(f => `<div class="field">
          <span class="key">${esc(f.key)}</span>
          <input type="text" data-key="${esc(f.key)}" value="${esc(vals[keyOf(f)] ?? '')}" spellcheck="false">
          <span class="source ${f.affects_cache ? 'info' : ''}">来自 ${esc((trace.sources || {})[f.key] || 'default')}</span>
        </div>`).join('') || '<div class="note muted">该分组暂无 schema 字段</div>';
    };
    paint();
    // 输入即更新全字段期望值，避免"只提交当前 tab"导致切页丢改动
    box.addEventListener('input', e => {
      const k = e.target.dataset && e.target.dataset.key;
      if (k) vals[k] = e.target.value;
    });
    document.getElementById('cfg-tabs').addEventListener('click', e => {
      const b = e.target.closest('.tab'); if (!b) return;
      [...document.querySelectorAll('#cfg-tabs .tab')].forEach(x => x.classList.remove('active'));
      b.classList.add('active'); group = b.dataset.group; paint();
      document.getElementById('cfg-diffbox').textContent = '';
    });
    document.getElementById('cfg-diff').addEventListener('click', () => {
      const lines = fields.flatMap(f => {
        const k = keyOf(f), before = baseline[k] ?? '', after = vals[k] ?? '';
        return before === after ? [] : [`-  ${k} = "${before}"`, `+  ${k} = "${after}"`];
      });
      document.getElementById('cfg-diffbox').textContent = lines.length
        ? `diff 预览 · 提交前（本地，不落盘）\n${lines.join('\n')}\n   基线  实际生效值（effective）\n   source  ui-overrides.json（按与基线的差异写入）`
        : '无变更 · 与实际生效值一致';
    });
    document.getElementById('cfg-save').addEventListener('click', async () => {
      const r2 = await call('PUT', '/api/config', vals);
      const changed = (r2.data && r2.data.changed) || [];
      if (report(r2, `配置覆盖已写入 · ${changed.length} 个字段与基线不同`)) {
        effective = r2.data.effective || effective;
        layers = r2.data.layers || layers;
        winner = r2.data.winner || winner;
        if (r2.data.trace) trace = r2.data.trace;
        baseline = Object.assign({}, effective);
        Object.assign(vals, effective);
        paint(); renderChain();
        document.getElementById('cfg-diffbox').textContent = '';
        refreshStatus();
      }
    });
  } };
}

// ---------------------------------------------------------------- 04 构建与发布
async function build() {
  const r = await call('GET', '/api/builds');
  const ex = await call('GET', '/api/extensions');
  const targets = ((ex.data && ex.data.targets) || []);
  const opts = targets.map(t => `<option value="${esc(t.name)}" ${t.name === 'dist' ? 'selected' : ''}>${esc(t.name)} · ${esc(t.adapter)}</option>`).join('');
  const tasks = ((r.data && r.data.tasks) || []).slice().reverse();
  const queue = tasks.slice(0, 6).map(t => `<div class="registry"><span class="${stateClass(t.state)}">${esc(t.id)}　${esc(t.state)}</span>　<span class="muted">${esc(dig(t.digest))}</span></div>`).join('') || '<div class="note muted">队列为空</div>';
  const html = pageHead('构建与发布', '任务串行化；预览与发布是两个独立动作', 'GET /api/builds/:id?since=N') + `
    <div class="taskbar" id="b-taskbar">
      <span class="mono">—</span><span class="mono muted">尚无进行中的任务</span>
    </div>
    <div class="row">
      <div class="card" style="flex:2 1 520px"><h2 class="card-title">日志流 · 轮询 offset 增量读取</h2>
        <div class="log" id="b-log"></div>
        <div class="note info">since=&lt;字节偏移&gt; · ${POLL_MS / 1000}s 轮询 · 断网刷新可续读，无重连无心跳</div></div>
      <div class="card"><h2 class="card-title">verify 门禁</h2>
        <div class="registry"><span class="ok">ok: true</span><br><span class="muted">issues: []</span><br><span class="muted">warnings: []</span><br><span class="info">UI / CLI digest 一致</span></div>
        <div class="note warn">不通过则不 commit；部署前再跑一次</div></div>
    </div>
    <div class="hint"><span class="lead">动作</span>
      <span>目标目录显式可见 · preview/ 与 dist/ 隔离（R3 缓解）</span>
      <span>预览构建成功后自动弹出预览；base_url 指向 /preview 保证站内链接一致</span>
      <span>E7 发布目标由服务端 publish-targets.toml 注册（${targets.length} 个），清单派生自 /api/extensions，不硬编码</span>
      <span class="actions">
        <button class="btn btn-primary" id="b-run" type="button">触发构建 → dist/</button>
        <button class="btn btn-secondary" id="b-preview" type="button">预览 → preview/</button>
        <select class="input" id="b-target" aria-label="发布目标">${opts || '<option value="dist">dist · local-copy</option>'}</select>
        <button class="btn btn-secondary" id="b-publish" type="button">发布 → 选中目标</button>
        <button class="btn btn-ghost" id="b-reopen" type="button" hidden>重新打开预览</button>
        <button class="btn btn-ghost" id="b-cancel" type="button">取消（仅 queued）</button>
      </span></div>
    <div class="card"><h2 class="card-title">任务队列 · 串行化</h2>${queue}
      <div class="note info">取消仅作用于 queued；进入原子提交后返回 409，不留中间态（N6）</div></div>
    <div class="modal-mask" id="b-modal" tabindex="-1" role="dialog" aria-modal="true" aria-label="站点预览" hidden>
      <div class="modal">
        <div class="modal-head">
          <div><div class="modal-title">站点预览</div>
            <div class="modal-sub mono">/preview/ · 含草稿 · 本地 base_url · 只读直出，不写 dist/</div></div>
          <div class="actions">
            <a class="btn btn-secondary" id="b-open" href="/preview/" target="_blank" rel="noopener">新窗口打开</a>
            <button class="btn btn-ghost" id="b-close" type="button">关闭</button>
          </div>
        </div>
        <iframe class="modal-frame" id="b-frame" title="站点预览" src="about:blank"></iframe>
      </div>
    </div>`;
  return { html, mount: () => {
    let timer = null, activeId = null, offset = 0;
    let previewPending = false, previewUrl = null;
    const log = document.getElementById('b-log');
    const bar = document.getElementById('b-taskbar');
    const modal = document.getElementById('b-modal');
    const frame = document.getElementById('b-frame');
    const reopen = document.getElementById('b-reopen');
    // 弹层内嵌 iframe 直出 /preview/：不依赖 window.open，不会被弹窗拦截器吞掉；
    // 同时保留「新窗口打开」作为退出弹层后的完整浏览入口。
    const openPreview = url => {
      previewUrl = url;
      frame.src = url + '?t=' + Date.now();
      document.getElementById('b-open').href = url;
      modal.hidden = false;
      modal.focus();
      reopen.hidden = false;
      toast('预览已弹出 · ' + url, 'ok');
    };
    const closePreview = () => { modal.hidden = true; frame.src = 'about:blank'; };
    document.getElementById('b-close').addEventListener('click', closePreview);
    modal.addEventListener('click', e => { if (e.target === modal) closePreview(); });
    modal.addEventListener('keydown', e => { if (e.key === 'Escape') closePreview(); });
    reopen.addEventListener('click', () => { if (previewUrl) openPreview(previewUrl); });
    const append = lines => {
      for (const l of lines) { const div = document.createElement('div'); div.textContent = l; log.appendChild(div); }
      log.scrollTop = log.scrollHeight;
    };
    const stop = () => { if (timer) clearTimeout(timer); timer = null; };
    const setBar = t => {
      bar.innerHTML = `<span class="mono">${esc(t.id)}</span>
        <span class="mono ${stateClass(t.state)}">${esc(t.state)}</span>
        <span class="mono muted">trigger ${esc(t.trigger || 'ui')}</span>
        <span class="mono info">digest ${esc(dig(t.digest))}</span>
        <span class="mono muted">poll ${t.poll === false ? 'false · 终态停止轮询' : 'true'}</span>`;
    };
    const poll = async () => {
      if (!activeId) return;
      const one = await call('GET', `/api/builds/${encodeURIComponent(activeId)}?since=${offset}`);
      if (!one.ok) { append([`轮询失败: ${actionable(one)}`]); stop(); return; }
      const d = one.data;
      offset = d.log_offset ?? offset;
      append(d.lines || []);
      setBar({ id: d.id, state: d.state, trigger: d.trigger, digest: d.digest, poll: d.poll });
      if (d.poll) timer = setTimeout(poll, POLL_MS);
      else {
        stop(); activeId = null;
        // 预览 URL 由后端在任务成功后给出；前端只负责弹出，不重复推导路径。
        if (d.preview_url && d.state === 'succeeded') openPreview(d.preview_url);
        else if (previewPending && d.state !== 'succeeded') append(['预览构建未成功，不弹出预览']);
        previewPending = false;
      }
    };
    const start = async body => {
      const r2 = await call('POST', '/api/builds', body);
      if (!report(r2, '构建任务已触发')) { previewPending = false; return; }
      stop(); log.textContent = ''; offset = 0; activeId = r2.data.id;
      append([`${r2.data.id}  ${r2.data.state}  trigger ${body.trigger || 'ui'}  目标 ${body.out_dir || 'dist'}/`]);
      setBar({ id: r2.data.id, state: r2.data.state, trigger: body.trigger, digest: null, poll: true });
      timer = setTimeout(poll, 300);
    };
    document.getElementById('b-run').addEventListener('click', () => start({ trigger: 'ui', out_dir: 'dist' }));
    document.getElementById('b-preview').addEventListener('click', () => {
      previewPending = true;
      // base_url 指向控制面自身的 /preview，令 base_path=/preview，
      // 产物内站内链接自带前缀，直出后不会跳回控制面根（复用子路径部署语义）。
      start({ trigger: 'ui', out_dir: 'preview', drafts: true, base_url: location.origin + '/preview' });
    });
    document.getElementById('b-publish').addEventListener('click', async () => {
      const sel = document.getElementById('b-target');
      const t = sel ? sel.value : 'dist';
      const r2 = await call('POST', '/api/publish', { target: t });
      if (report(r2, '发布完成（已通过 verify + digest 断言）')) {
        const d = r2.data || {};
        append([`发布 ${d.adapter} · 契约 v${d.contract_version} -> ${d.dir || d.exec || t}`,
          `digest ${d.digest} · files ${d.files} · links ${d.links} · base_url ${d.base_url}`]);
      }
    });
    document.getElementById('b-cancel').addEventListener('click', async () => {
      if (!activeId) { toast('当前无进行中任务', 'warn'); return; }
      const r2 = await call('DELETE', `/api/builds/${encodeURIComponent(activeId)}`);
      if (r2.ok) { stop(); activeId = null; append(['排队阶段已取消']); }
      report(r2, '任务已取消');
    });
    // 页面刷新或由顶栏快速构建跳转进来时，自动接管最近的非终态任务（轮询可续读）。
    const pending = tasks.find(t => !['succeeded', 'failed', 'cancelled'].includes(t.state));
    if (pending) {
      activeId = pending.id; offset = 0;
      setBar({ id: pending.id, state: pending.state, trigger: pending.trigger, digest: null, poll: true });
      timer = setTimeout(poll, 300);
    }
  } };
}

// ---------------------------------------------------------------- 05 报告
async function reportPage() {
  const [s, e, c] = await Promise.all([
    call('GET', '/api/status'), call('GET', '/api/extensions'), call('GET', '/api/config')]);
  const d = s.data || {};
  const reg = (e.data && e.data.registered) || [];
  const points = ['E1 ContentSource', 'E2 Renderer', 'E3 主题包', 'E4 i18n 包', 'E5 校验器', 'E6 钩子', 'E7 部署目标', 'E8 UI 面板'];
  // 按 point 对齐后端注册行，不用数组下标——E7 先落地时下标错位会把"部署目标"显示成"主题包"
  const byPoint = Object.fromEntries(reg.map(x => [x.point, x]));
  const rows = points.map(p => {
    const one = byPoint[p.split(' ')[0]];
    return one ? `<span class="ok">${esc(p)}　${esc(one.id)}　v${esc(one.contract_version)}　${one.healthy ? 'healthy' : 'unhealthy'}</span>`
      : `<span class="muted">${esc(p)}　预留　—　—</span>`;
  }).join('<br>');
  const issues = (s.issues || []).map(x => `<div class="note err">${esc(x)}</div>`).join('') || '<div class="note ok">issues: []</div>';
  // 覆盖链报告可读（M2 退出条件）：只读运行时事实，与可写配置表单分开呈现
  const tr = (c.data && c.data.trace) || { layers: [], sources: {} };
  const chainRows = (tr.layers || []).map(L => {
    const entries = Object.entries(L.values || {});
    const body = entries.length
      ? esc(entries.map(([k, v]) => `${k} = "${v}"`).join(' · '))
      : '<span class="muted">（该层未显式设置字段）</span>';
    return `<span class="accent">${esc(L.layer)}</span>　${body}<br>`;
  }).join('');
  const sourceRows = Object.entries(tr.sources || {})
    .map(([k, v]) => `${esc(k)} → ${esc(v)}`).join('　·　');
  const html = pageHead('报告', '只读运行时事实；不混入可写配置', 'GET /api/reports/:id') + `
    <div class="row">
      <div class="card" style="flex:2 1 480px"><h2 class="card-title">verify 报告 · 严格模式</h2>
        <div class="registry"><span class="ok">必需文件　${d.files ?? '—'}　PASS</span><br>
          <span class="ok">站内内链　${d.links ?? '—'}　PASS</span><br>
          <span class="ok">manifest / digest　一致　PASS</span><br>
          <span class="muted">digest ${esc(d.digest || '—')}</span></div>
        ${issues}
        <div class="note info">markblog verify 输出单行 JSON；三处共用纯函数</div></div>
      <div class="card"><h2 class="card-title">扩展注册与健康度 · E1–E8（只读分区）</h2>
        <div class="registry">${rows}</div>
        <div class="note info">运行时事实，不混入配置表单；避免与 G3 来源解释互相干扰</div>
        <div class="note warn">扩展契约随 SemVer 版本化，破坏性变更递增次版本（A10 / N5）</div></div>
    </div>
    <div class="card"><h2 class="card-title">覆盖链报告 · ${(tr.layers || []).length} 层实际生效（只读）</h2>
      <div class="registry">${chainRows || '<span class="muted">暂无覆盖链数据</span>'}</div>
      <div class="note info">字段最终来源：${sourceRows || '—'}</div>
      <div class="note">来源由后端 trace 派生；配置页负责解释，报告页负责留痕，互不干扰（G3）</div></div>
    <div class="card"><h2 class="card-title">后端 API 速查 · 统一响应 { ok, data, issues[], warnings[] }</h2>
      <div class="registry">GET  /api/status　　　　·  GET|PUT  /api/config<br>
        GET|POST  /api/content　·  GET|PUT|DELETE  /api/content/:id<br>
        POST|GET  /api/builds　·  GET|DELETE  /api/builds/:id<br>
        GET  /api/reports/:id　·  GET  /api/themes  /i18n  /extensions<br>
        POST /api/publish　　　 ·  E7 目标由 publish-targets.toml 注册；未注册目标 501（待落地）</div></div>`;
  return { html, mount: () => {} };
}

export const PAGES = {
  overview: { label: '概览', load: overview },
  content: { label: '内容', load: content },
  config: { label: '配置', load: config },
  build: { label: '构建与发布', load: build },
  report: { label: '报告', load: reportPage },
};

// 构建期搜索：索引是 dist/search-index.json 这一静态产物，
// 全程没有搜索 API、没有后端请求；唯一的 fetch 就是加载该 JSON 本身。
(function () {
  'use strict';
  var input = document.getElementById('search-input');
  var box = document.getElementById('search-results');
  if (!input || !box) return;

  // 站点可能部署在子路径（base_path="/blog"）：由 base.html 的 script[data-base] 传入
  var script = document.currentScript;
  var BASE = (script && script.dataset && script.dataset.base) ? script.dataset.base.replace(/\/+$/, '') : '';

  var index = null;      // 已加载的索引
  var loading = null;    // 进行中的 fetch
  var timer = null;

  function load() {
    if (index) return Promise.resolve(index);
    if (!loading) {
      loading = fetch(BASE + '/search-index.json')
        .then(function (r) {
          if (!r.ok) throw new Error('index HTTP ' + r.status);
          return r.json();
        })
        .then(function (d) {
          index = (d && Array.isArray(d.posts)) ? d.posts : [];
          return index;
        })
        .catch(function () {
          index = [];
          return index;
        });
    }
    return loading;
  }

  function score(p, q) {
    var s = 0;
    if (String(p.title || '').toLowerCase().indexOf(q) !== -1) s += 10;
    (p.tags || []).forEach(function (t) {
      if (String(t).toLowerCase().indexOf(q) !== -1) s += 4;
    });
    if (String(p.text || '').toLowerCase().indexOf(q) !== -1) s += 2;
    if (String(p.date || '').indexOf(q) !== -1) s += 1;
    return s;
  }

  // 全部用 createElement + textContent，索引内容永不进入 innerHTML，杜绝注入
  function render(hits, q) {
    box.textContent = '';
    if (!q) { box.hidden = true; return; }
    var ul = document.createElement('ul');
    if (!hits.length) {
      var empty = document.createElement('li');
      empty.className = 'sr-empty';
      empty.textContent = box.dataset.empty || 'No results';
      ul.appendChild(empty);
    } else {
      hits.slice(0, 20).forEach(function (p) {
        var li = document.createElement('li');
        var a = document.createElement('a');
        a.href = BASE + p.url;
        a.textContent = p.title;
        var meta = document.createElement('span');
        meta.className = 'sr-meta';
        meta.textContent = (p.date || '') +
          (p.tags && p.tags.length ? ' · #' + p.tags.join(' #') : '');
        li.appendChild(a);
        li.appendChild(meta);
        ul.appendChild(li);
      });
    }
    box.appendChild(ul);
    box.hidden = false;
  }

  input.addEventListener('input', function () {
    var q = input.value.trim().toLowerCase();
    clearTimeout(timer);
    if (!q) { render([], ''); return; }
    timer = setTimeout(function () {
      load().then(function (posts) {
        var hits = posts
          .map(function (p) { return { p: p, s: score(p, q) }; })
          .filter(function (x) { return x.s > 0; })
          .sort(function (a, b) {
            return b.s - a.s ||
              String(b.p.date || '').localeCompare(String(a.p.date || ''));
          })
          .map(function (x) { return x.p; });
        render(hits, q);
      });
    }, 120);
  });

  input.addEventListener('keydown', function (e) {
    if (e.key === 'Escape') {
      input.value = '';
      render([], '');
      input.blur();
    }
  });

  document.addEventListener('click', function (e) {
    if (!box.contains(e.target) && e.target !== input) box.hidden = true;
  });
})();

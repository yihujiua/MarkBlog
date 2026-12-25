/* markblog 文章 TOC 滚动高亮：根据阅读位置高亮当前章节。
   纯原生 JS，无外部依赖；页面没有 .toc 时静默退出。 */
(function () {
  'use strict';

  function init() {
    var toc = document.querySelector('.toc');
    if (!toc) return;
    var links = Array.prototype.slice.call(toc.querySelectorAll('a[href^="#"]'));
    var items = [];
    links.forEach(function (link) {
      var href = link.getAttribute('href') || '';
      var id = href.slice(1);
      if (!id) return;
      var target = document.getElementById(id);
      if (!target) {
        try { target = document.getElementById(decodeURIComponent(id)); } catch (e) { target = null; }
      }
      if (target) items.push({ link: link, target: target });
    });
    if (!items.length) return;

    var active = null;
    var ticking = false;
    var OFFSET = 110;

    function ensureVisible(link) {
      if (!toc.scrollHeight || toc.scrollHeight <= toc.clientHeight + 4) return;
      var r = link.getBoundingClientRect();
      var box = toc.getBoundingClientRect();
      if (r.top < box.top + 12 || r.bottom > box.bottom - 12) {
        link.scrollIntoView({ block: 'nearest' });
      }
    }

    function update() {
      var current = items[0];
      for (var i = 0; i < items.length; i++) {
        if (items[i].target.getBoundingClientRect().top <= OFFSET) {
          current = items[i];
        } else {
          break;
        }
      }
      if (current === active) return;
      if (active) {
        active.link.classList.remove('active');
        active.link.removeAttribute('aria-current');
      }
      active = current;
      active.link.classList.add('active');
      active.link.setAttribute('aria-current', 'location');
      ensureVisible(active.link);
    }

    function onScroll() {
      if (ticking) return;
      ticking = true;
      window.requestAnimationFrame(function () {
        ticking = false;
        update();
      });
    }

    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('resize', onScroll);
    update();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();

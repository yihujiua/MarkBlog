/* markblog 昼夜主题：默认按本地时间自动（06:00–18:00 白天，其余夜晚），
   右上角按钮循环 自动 → 白天 → 夜晚；选择保存在 localStorage。 */
(function () {
  'use strict';
  var KEY = 'markblog-theme';
  var MODES = ['auto', 'light', 'dark'];
  var LABELS = {
    auto: '主题：自动（按时间），点击切换',
    light: '主题：白天，点击切换',
    dark: '主题：夜晚，点击切换'
  };

  function autoTheme() {
    var h = new Date().getHours();
    return (h >= 6 && h < 18) ? 'light' : 'dark';
  }

  function effective(mode) {
    return mode === 'auto' ? autoTheme() : mode;
  }

  function readMode() {
    try {
      var v = localStorage.getItem(KEY);
      if (MODES.indexOf(v) !== -1) return v;
    } catch (e) { /* localStorage 不可用时退回自动模式 */ }
    return 'auto';
  }

  function apply(mode) {
    var root = document.documentElement;
    root.setAttribute('data-theme', effective(mode));
    root.setAttribute('data-theme-mode', mode);
    var btn = document.getElementById('theme-toggle');
    if (btn) {
      btn.setAttribute('aria-label', LABELS[mode]);
      btn.setAttribute('title', LABELS[mode]);
    }
  }

  var mode = readMode();
  // 在 <head> 中同步执行：先于首次绘制设置 data-theme，避免闪屏
  apply(mode);

  document.addEventListener('DOMContentLoaded', function () {
    apply(mode);
    var btn = document.getElementById('theme-toggle');
    if (!btn) return;
    btn.addEventListener('click', function () {
      mode = MODES[(MODES.indexOf(mode) + 1) % MODES.length];
      try { localStorage.setItem(KEY, mode); } catch (e) { /* 忽略 */ }
      apply(mode);
    });
  });

  // 标签页重新可见 / 跨过昼夜边界时，auto 模式重新计算
  document.addEventListener('visibilitychange', function () {
    if (!document.hidden && mode === 'auto') apply(mode);
  });
})();

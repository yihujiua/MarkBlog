/* markblog 代码块增强：轻量语法高亮 + 一键复制按钮。
   纯原生 JS、零外部依赖/CDN；用 textContent + createElement 生成 token，避免 innerHTML 注入。 */
(function () {
  'use strict';

  var KEYWORDS = {
    rust: ['as', 'async', 'await', 'break', 'const', 'continue', 'crate', 'dyn', 'else', 'enum',
      'extern', 'false', 'fn', 'for', 'if', 'impl', 'in', 'let', 'loop', 'match', 'mod', 'move',
      'mut', 'pub', 'ref', 'return', 'self', 'Self', 'static', 'struct', 'super', 'trait', 'true',
      'type', 'unsafe', 'use', 'where', 'while'],
    bash: ['if', 'then', 'else', 'elif', 'fi', 'for', 'do', 'done', 'while', 'until', 'case', 'esac',
      'function', 'in', 'return', 'exit', 'export', 'local', 'readonly', 'set', 'unset', 'cd',
      'echo', 'printf', 'read', 'source', 'alias', 'test', 'true', 'false'],
    python: ['and', 'as', 'assert', 'async', 'await', 'break', 'class', 'continue', 'def', 'del',
      'elif', 'else', 'except', 'False', 'finally', 'for', 'from', 'global', 'if', 'import', 'in',
      'is', 'lambda', 'None', 'nonlocal', 'not', 'or', 'pass', 'raise', 'return', 'True', 'try',
      'while', 'with', 'yield'],
    js: ['async', 'await', 'break', 'case', 'catch', 'class', 'const', 'continue', 'default', 'delete',
      'do', 'else', 'export', 'extends', 'false', 'finally', 'for', 'from', 'function', 'if', 'import',
      'in', 'instanceof', 'let', 'new', 'null', 'of', 'return', 'static', 'super', 'switch', 'this',
      'throw', 'true', 'try', 'typeof', 'undefined', 'var', 'void', 'while', 'with', 'yield'],
    elisp: ['defun', 'defvar', 'defcustom', 'defmacro', 'define-derived-mode', 'lambda', 'let', 'let*',
      'if', 'when', 'unless', 'cond', 'progn', 'setq', 'setq-default', 'require', 'provide',
      'interactive', 'message', 'cons', 'list', 'car', 'cdr', 't', 'nil', 'and', 'or', 'not',
      'eq', 'equal', 'mapcar', 'while', 'dolist', 'dotimes', 'catch', 'throw', 'condition-case',
      'unwind-protect', 'save-excursion', 'with-temp-buffer']
  };

  var LANG_ALIASES = {
    rust: 'rust', rs: 'rust',
    bash: 'bash', sh: 'bash', shell: 'bash', zsh: 'bash',
    elisp: 'elisp', 'emacs-lisp': 'elisp', lisp: 'elisp',
    markdown: 'markdown', md: 'markdown',
    toml: 'toml',
    python: 'python', py: 'python',
    js: 'js', javascript: 'js', json: 'json',
    text: '', txt: '', plaintext: '', '': ''
  };

  var C_COMMENT_LANGS = { rust: true, js: true };
  var HASH_COMMENT_LANGS = { bash: true, python: true, toml: true };
  var SEMI_COMMENT_LANGS = { elisp: true };

  function escLang(raw) {
    var k = String(raw || '').toLowerCase();
    return Object.prototype.hasOwnProperty.call(LANG_ALIASES, k) ? LANG_ALIASES[k] : '';
  }

  function isWordStart(c) {
    return /[A-Za-z_]/.test(c);
  }
  function isWordChar(c, allowDash) {
    return /[A-Za-z0-9_]/.test(c) || (allowDash && c === '-');
  }
  function isDigit(c) { return /[0-9]/.test(c); }

  function pushTok(tokens, type, text) {
    if (!text) return;
    var last = tokens[tokens.length - 1];
    if (last && last.type === type) { last.text += text; return; }
    tokens.push({ type: type, text: text });
  }

  function readQuoted(src, i, quote) {
    var j = i + 1;
    while (j < src.length) {
      var ch = src[j];
      if (ch === '\\') { j += 2; continue; }
      if (ch === quote) { j += 1; break; }
      j += 1;
    }
    return Math.min(j, src.length);
  }

  function tokenizeGeneric(src, lang) {
    var tokens = [];
    var kws = {};
    (KEYWORDS[lang] || []).forEach(function (k) { kws[k] = true; });
    var i = 0;
    var allowDashWord = lang === 'elisp';
    while (i < src.length) {
      var ch = src[i];
      var prev = i > 0 ? src[i - 1] : '\n';
      // comments
      if (C_COMMENT_LANGS[lang] && ch === '/' && src[i + 1] === '/') {
        var e = src.indexOf('\n', i);
        if (e === -1) e = src.length;
        pushTok(tokens, 'comment', src.slice(i, e));
        i = e;
        continue;
      }
      if (C_COMMENT_LANGS[lang] && ch === '/' && src[i + 1] === '*') {
        var end = src.indexOf('*/', i + 2);
        end = end === -1 ? src.length : end + 2;
        pushTok(tokens, 'comment', src.slice(i, end));
        i = end;
        continue;
      }
      if (HASH_COMMENT_LANGS[lang] && ch === '#') {
        var hashOk = lang !== 'bash' || i === 0 || prev === '\n' || /\s/.test(prev);
        if (hashOk) {
          var le = src.indexOf('\n', i);
          if (le === -1) le = src.length;
          pushTok(tokens, 'comment', src.slice(i, le));
          i = le;
          continue;
        }
      }
      if (SEMI_COMMENT_LANGS[lang] && ch === ';') {
        var se = src.indexOf('\n', i);
        if (se === -1) se = src.length;
        pushTok(tokens, 'comment', src.slice(i, se));
        i = se;
        continue;
      }
      // strings
      if (ch === '"' || (ch === "'" && lang !== 'rust' && lang !== 'elisp') || (ch === '`' && (lang === 'js' || lang === 'bash'))) {
        var qe = readQuoted(src, i, ch);
        pushTok(tokens, 'string', src.slice(i, qe));
        i = qe;
        continue;
      }
      if (lang === 'rust' && ch === "'") {
        // char literal like 'x' / '\n' vs lifetime 'a
        if (src[i + 1] === '\\') {
          var ce = readQuoted(src, i, "'");
          pushTok(tokens, 'string', src.slice(i, ce));
          i = ce;
          continue;
        }
        if (src[i + 2] === "'") {
          pushTok(tokens, 'string', src.slice(i, i + 3));
          i += 3;
          continue;
        }
      }
      // bash variables
      if (lang === 'bash' && ch === '$' && i + 1 < src.length) {
        var n1 = src[i + 1];
        if (n1 === '{') {
          var be = src.indexOf('}', i + 2);
          be = be === -1 ? i + 2 : be + 1;
          pushTok(tokens, 'variable', src.slice(i, be));
          i = be;
          continue;
        }
        if (n1 === '(') {
          var depth = 1, k = i + 2;
          while (k < src.length && depth > 0) {
            if (src[k] === '(') depth++;
            else if (src[k] === ')') depth--;
            k++;
          }
          pushTok(tokens, 'variable', src.slice(i, k));
          i = k;
          continue;
        }
        if (/[A-Za-z_]/.test(n1) || isDigit(n1)) {
          var ve = i + 1;
          while (ve < src.length && /[A-Za-z0-9_]/.test(src[ve])) ve++;
          pushTok(tokens, 'variable', src.slice(i, ve));
          i = ve;
          continue;
        }
      }
      // numbers
      if (isDigit(ch) || (ch === '.' && isDigit(src[i + 1] || ''))) {
        var ne = i;
        while (ne < src.length && /[0-9a-fA-FxXoObB_.]/.test(src[ne])) ne++;
        pushTok(tokens, 'number', src.slice(i, ne));
        i = ne;
        continue;
      }
      // words / keywords / function calls
      if (isWordStart(ch) || (allowDashWord && /[A-Za-z_*+!?]/.test(ch))) {
        var we = i + 1;
        while (we < src.length && isWordChar(src[we], allowDashWord)) we++;
        if (allowDashWord) {
          while (we < src.length && /[!?]/.test(src[we])) we++;
        }
        var word = src.slice(i, we);
        if (Object.prototype.hasOwnProperty.call(kws, word)) {
          pushTok(tokens, 'keyword', word);
        } else {
          var j = we;
          while (j < src.length && /\s/.test(src[j])) j++;
          if (src[j] === '(' && (lang === 'rust' || lang === 'python' || lang === 'js') && src[j - 1] !== undefined) {
            // function call style: only if no space between word and '('
            if (we === j) pushTok(tokens, 'function', word);
            else pushTok(tokens, '', word);
          } else if (lang === 'rust' && src[we] === '!') {
            pushTok(tokens, 'macro', word);
            pushTok(tokens, 'operator', '!');
            we += 1;
          } else {
            pushTok(tokens, '', word);
          }
        }
        i = we;
        continue;
      }
      // bash flags
      if (lang === 'bash' && ch === '-' && /[A-Za-z-]/.test(src[i + 1] || '')) {
        var fe = i + 1;
        while (fe < src.length && /[A-Za-z0-9_-]/.test(src[fe])) fe++;
        pushTok(tokens, 'attribute', src.slice(i, fe));
        i = fe;
        continue;
      }
      // operators
      if ('=+-*/<>!&|^~%?:'.indexOf(ch) !== -1) {
        var oe = i + 1;
        while (oe < src.length && '=+-*/<>!&|^~%?:'.indexOf(src[oe]) !== -1) oe++;
        pushTok(tokens, 'operator', src.slice(i, oe));
        i = oe;
        continue;
      }
      pushTok(tokens, '', ch);
      i += 1;
    }
    return tokens;
  }

  function tokenizeToml(src) {
    var tokens = [];
    var lines = src.split('\n');
    for (var li = 0; li < lines.length; li++) {
      var line = lines[li];
      if (li > 0) pushTok(tokens, '', '\n');
      var t = line;
      var inStr = null;
      var commentAt = -1;
      for (var ci = 0; ci < t.length; ci++) {
        var c = t[ci];
        if (inStr) {
          if (c === '\\' && inStr === '"') { ci++; continue; }
          if (c === inStr) inStr = null;
        } else if (c === '"' || c === "'") inStr = c;
        else if (c === '#') { commentAt = ci; break; }
      }
      var body = commentAt === -1 ? t : t.slice(0, commentAt);
      var comment = commentAt === -1 ? '' : t.slice(commentAt);
      var m = body.match(/^(\s*)(\[\[?[^\]]+\]\]?)(\s*)$/);
      if (m) {
        pushTok(tokens, '', m[1]);
        pushTok(tokens, 'section', m[2]);
        pushTok(tokens, '', m[3]);
      } else {
        var eq = -1;
        var q = null;
        for (var k = 0; k < body.length; k++) {
          if (q) { if (body[k] === q) q = null; }
          else if (body[k] === '"' || body[k] === "'") q = body[k];
          else if (body[k] === '=') { eq = k; break; }
        }
        if (eq !== -1) {
          var key = body.slice(0, eq);
          var rest = body.slice(eq + 1);
          pushTok(tokens, 'key', key);
          pushTok(tokens, 'operator', '=');
          var ri = 0;
          while (ri < rest.length) {
            var rc = rest[ri];
            if (rc === '"' || rc === "'") {
              var re = readQuoted(rest, ri, rc);
              pushTok(tokens, 'string', rest.slice(ri, re));
              ri = re;
            } else if (isDigit(rc)) {
              var rn = ri;
              while (rn < rest.length && /[0-9A-Za-z_.:-]/.test(rest[rn])) rn++;
              pushTok(tokens, 'number', rest.slice(ri, rn));
              ri = rn;
            } else if (/[A-Za-z_]/.test(rc)) {
              var rw = ri;
              while (rw < rest.length && /[A-Za-z0-9_]/.test(rest[rw])) rw++;
              var w = rest.slice(ri, rw);
              pushTok(tokens, (w === 'true' || w === 'false') ? 'keyword' : '', w);
              ri = rw;
            } else {
              pushTok(tokens, '', rc);
              ri++;
            }
          }
        } else {
          pushTok(tokens, '', body);
        }
      }
      if (comment) pushTok(tokens, 'comment', comment);
    }
    return tokens;
  }

  function tokenizeMarkdown(src) {
    var tokens = [];
    var lines = src.split('\n');
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i];
      if (i > 0) pushTok(tokens, '', '\n');
      if (/^\s*#{1,6}\s/.test(line) || /^\s*(\+\+\+|---)\s*$/.test(line)) {
        pushTok(tokens, 'heading', line);
        continue;
      }
      var j = 0;
      while (j < line.length) {
        if (line[j] === '`') {
          var e = line.indexOf('`', j + 1);
          if (e === -1) { pushTok(tokens, '', line.slice(j)); break; }
          pushTok(tokens, 'string', line.slice(j, e + 1));
          j = e + 1;
          continue;
        }
        if (line[j] === '[' && line.indexOf('](', j) !== -1) {
          var close = line.indexOf('](', j);
          var end = line.indexOf(')', close + 2);
          if (end !== -1) {
            pushTok(tokens, 'variable', line.slice(j, close + 1));
            pushTok(tokens, '', line.slice(close + 1, end + 1));
            j = end + 1;
            continue;
          }
        }
        pushTok(tokens, '', line[j]);
        j++;
      }
    }
    return tokens;
  }

  function tokenize(src, lang) {
    if (lang === 'toml') return tokenizeToml(src);
    if (lang === 'markdown') return tokenizeMarkdown(src);
    if (lang === 'json') return tokenizeGeneric(src, 'js');
    return tokenizeGeneric(src, lang);
  }

  function renderTokens(code, tokens) {
    var frag = document.createDocumentFragment();
    tokens.forEach(function (t) {
      if (!t.type) {
        frag.appendChild(document.createTextNode(t.text));
      } else {
        var span = document.createElement('span');
        span.className = 'tok-' + t.type;
        span.textContent = t.text;
        frag.appendChild(span);
      }
    });
    code.textContent = '';
    code.appendChild(frag);
  }

  function fallbackCopy(text) {
    var ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.top = '-1000px';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    var ok = false;
    try { ok = document.execCommand('copy'); } catch (e) { ok = false; }
    document.body.removeChild(ta);
    return ok ? Promise.resolve() : Promise.reject(new Error('copy failed'));
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).catch(function () { return fallbackCopy(text); });
    }
    return fallbackCopy(text);
  }

  function enhancePre(pre) {
    if (pre.getAttribute('data-code-enhanced') === '1') return;
    var code = pre.querySelector('code');
    if (!code) return;
    pre.setAttribute('data-code-enhanced', '1');
    pre.classList.add('code-block');

    var cls = code.className || '';
    var m = cls.match(/(?:^|\s)language-([A-Za-z0-9_+-]+)/);
    var rawLang = m ? m[1].toLowerCase() : '';
    var lang = escLang(rawLang);
    if (lang) {
      var raw = code.textContent;
      try { renderTokens(code, tokenize(raw, lang)); } catch (e) { /* 保留原文 */ }
    }

    var bar = document.createElement('div');
    bar.className = 'code-toolbar';
    if (rawLang) {
      var label = document.createElement('span');
      label.className = 'code-lang';
      label.textContent = rawLang;
      bar.appendChild(label);
    }
    var btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'code-copy';
    btn.textContent = '复制';
    btn.setAttribute('aria-label', '复制代码');
    btn.setAttribute('title', '复制代码');
    var timer = null;
    btn.addEventListener('click', function () {
      var text = code.textContent;
      copyText(text).then(function () {
        btn.textContent = '已复制';
        btn.classList.add('copied');
        btn.classList.remove('copy-failed');
        btn.setAttribute('aria-label', '已复制代码');
        if (timer) clearTimeout(timer);
        timer = setTimeout(function () {
          btn.textContent = '复制';
          btn.classList.remove('copied');
          btn.setAttribute('aria-label', '复制代码');
        }, 1600);
      }).catch(function () {
        btn.textContent = '复制失败';
        btn.classList.add('copy-failed');
        btn.classList.remove('copied');
        if (timer) clearTimeout(timer);
        timer = setTimeout(function () {
          btn.textContent = '复制';
          btn.classList.remove('copy-failed');
        }, 1600);
      });
    });
    bar.appendChild(btn);
    pre.classList.add('has-toolbar');
    pre.appendChild(bar);
  }

  function init() {
    var pres = document.querySelectorAll('.markdown-body pre');
    for (var i = 0; i < pres.length; i++) enhancePre(pres[i]);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();

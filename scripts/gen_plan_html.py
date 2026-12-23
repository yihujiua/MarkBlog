#!/usr/bin/env python3
"""Generate the single-file HTML edition of docs/PROJECT_PLAN.md.

Single source of truth: docs/PROJECT_PLAN.md (Markdown).
Output: docs/PROJECT_PLAN.html (self-contained, no external assets, no CDN).

Usage:
    python scripts/gen_plan_html.py
"""

from __future__ import annotations

import html
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "docs" / "PROJECT_PLAN.md"
OUT = ROOT / "docs" / "PROJECT_PLAN.html"

CSS = r"""
:root{
  --bg:#f6f7f9; --surface:#fff; --ink:#161b23; --ink-2:#39424f;
  --muted:#6b7686; --line:#e4e8ee; --line-2:#eef1f5;
  --accent:#22408f; --accent-soft:#eef2fb; --accent-ink:#1c3678;
  --warm:#a2601c; --warm-soft:#fbf3e8;
  --good:#1c6b52; --good-soft:#eaf5f0;
  --code-bg:#f4f6f9;
  --sidebar:290px; --content:980px;
  --sans:-apple-system,BlinkMacSystemFont,"Segoe UI","PingFang SC","Hiragino Sans GB","Microsoft YaHei",sans-serif;
  --mono:"Cascadia Code","SFMono-Regular",Consolas,"Liberation Mono",monospace;
}
*{box-sizing:border-box}
html{scroll-behavior:smooth}
body{margin:0;background:var(--bg);color:var(--ink);font-family:var(--sans);
  font-size:15px;line-height:1.78;-webkit-font-smoothing:antialiased}
a{color:var(--accent);text-decoration:none}
a:hover{text-decoration:underline}
.app{display:flex;min-height:100vh}

/* ---------- sidebar ---------- */
.sidebar{width:var(--sidebar);flex:0 0 var(--sidebar);background:var(--surface);
  border-right:1px solid var(--line);position:sticky;top:0;height:100vh;
  display:flex;flex-direction:column;z-index:20}
.brand{padding:26px 24px 18px;border-bottom:1px solid var(--line-2)}
.brand .mark{display:flex;align-items:center;gap:10px}
.brand .glyph{width:26px;height:26px;border-radius:6px;background:var(--accent);
  color:#fff;font:600 13px/26px var(--mono);text-align:center;letter-spacing:-1px}
.brand b{font-size:15px;letter-spacing:.02em}
.brand .sub{margin-top:6px;color:var(--muted);font-size:11.5px;letter-spacing:.08em;text-transform:uppercase}
.toc-filter{margin:16px 20px 8px;position:relative}
.toc-filter input{width:100%;padding:8px 10px 8px 30px;border:1px solid var(--line);
  border-radius:7px;background:var(--bg);font:13px var(--sans);color:var(--ink);outline:none}
.toc-filter input:focus{border-color:var(--accent);background:var(--surface)}
.toc-filter svg{position:absolute;left:9px;top:9px;opacity:.45}
nav.toc{flex:1;overflow-y:auto;padding:8px 12px 24px;scrollbar-width:thin}
nav.toc a{display:block;padding:5px 12px;border-radius:6px;color:var(--ink-2);
  font-size:13px;line-height:1.5;border-left:2px solid transparent}
nav.toc a.lvl2{font-weight:600;color:var(--ink);margin-top:6px;font-size:13.2px}
nav.toc a.lvl3{padding-left:24px;color:var(--muted);font-size:12.4px}
nav.toc a:hover{background:var(--bg);text-decoration:none}
nav.toc a.active{background:var(--accent-soft);border-left-color:var(--accent);color:var(--accent-ink)}
nav.toc a.hidden{display:none}
.side-foot{padding:14px 24px;border-top:1px solid var(--line-2);color:var(--muted);font-size:11.5px}
.side-foot code{font:11px var(--mono)}

/* ---------- main ---------- */
main{flex:1;min-width:0;display:flex;flex-direction:column;align-items:center}
.wrap{width:100%;max-width:var(--content);padding:0 56px}
.doc-head{padding:56px 0 34px;border-bottom:1px solid var(--line)}
.eyebrow{color:var(--accent);font:600 11.5px var(--mono);letter-spacing:.14em;text-transform:uppercase}
h1.title{margin:14px 0 12px;font-size:34px;line-height:1.3;letter-spacing:-.02em;font-weight:700}
.lede{color:var(--ink-2);font-size:16px;line-height:1.85;max-width:760px;margin:0}
.lede strong{color:var(--ink)}
.chips{display:flex;flex-wrap:wrap;gap:8px;margin-top:24px}
.chip{display:inline-flex;align-items:center;gap:6px;padding:5px 11px;border-radius:999px;
  border:1px solid var(--line);background:var(--surface);font-size:12px;color:var(--ink-2)}
.chip b{font-weight:600;color:var(--ink)}
.chip.pending{background:var(--warm-soft);border-color:#eddcc2;color:var(--warm)}
.chip.version{background:var(--accent-soft);border-color:#d6e0f5;color:var(--accent-ink)}
.chip.ok{background:var(--good-soft);border-color:#cfe6dc;color:var(--good)}

article{padding:8px 0 80px}
h2{margin:52px 0 20px;padding-bottom:12px;border-bottom:1px solid var(--line);
  font-size:23px;letter-spacing:-.01em;font-weight:700;scroll-margin-top:24px}
h2 .num{color:var(--accent);font:600 14px var(--mono);margin-right:12px;vertical-align:2px}
h3{margin:34px 0 12px;font-size:17px;font-weight:650;color:var(--ink);scroll-margin-top:24px}
h3 .num{color:var(--muted);font:500 12px var(--mono);margin-right:9px}
h2 .anchor,h3 .anchor{opacity:0;margin-left:10px;font:400 14px var(--mono);color:var(--muted)}
h2:hover .anchor,h3:hover .anchor{opacity:1}
p{margin:12px 0}
ul,ol{margin:12px 0;padding-left:24px}
li{margin:6px 0}
li::marker{color:var(--accent)}
hr{border:0;border-top:1px solid var(--line);margin:40px 0}
strong{font-weight:650;color:var(--ink)}
code{font:12.8px/1.6 var(--mono);background:var(--code-bg);border:1px solid var(--line-2);
  border-radius:4px;padding:1px 5px;color:var(--accent-ink);word-break:break-word}
pre{background:var(--code-bg);border:1px solid var(--line);border-left:3px solid var(--accent);
  border-radius:7px;padding:16px 18px;overflow-x:auto;margin:18px 0}
pre code{background:none;border:0;padding:0;font-size:12.6px;line-height:1.75;color:var(--ink-2);white-space:pre}
blockquote{margin:20px 0;padding:14px 20px;background:var(--accent-soft);
  border-left:3px solid var(--accent);border-radius:0 7px 7px 0;color:var(--accent-ink)}
blockquote p{margin:4px 0}
blockquote strong{color:var(--accent-ink)}
.table-wrap{overflow-x:auto;margin:18px 0;border:1px solid var(--line);border-radius:8px;background:var(--surface)}
table{border-collapse:collapse;width:100%;font-size:13.4px;line-height:1.65}
th,td{padding:10px 14px;text-align:left;border-bottom:1px solid var(--line-2);vertical-align:top}
th{background:#f9fafc;color:var(--ink-2);font-weight:650;font-size:12.4px;
  letter-spacing:.02em;white-space:nowrap;position:sticky;top:0}
tbody tr:last-child td{border-bottom:0}
tbody tr:hover{background:#fbfcfe}
td:first-child{color:var(--ink)}
td .id{display:inline-block;min-width:30px;font:600 12px var(--mono);color:var(--accent);
  background:var(--accent-soft);border-radius:4px;padding:1px 6px;text-align:center}
td code{font-size:12px;white-space:nowrap}
.meta-grid{display:grid;grid-template-columns:170px 1fr;gap:0;margin:18px 0;
  border:1px solid var(--line);border-radius:8px;overflow:hidden;background:var(--surface)}
.meta-grid dt,.meta-grid dd{margin:0;padding:10px 16px;border-bottom:1px solid var(--line-2);font-size:13.4px}
.meta-grid dt{background:#f9fafc;color:var(--muted);font-weight:600}
.meta-grid dd{color:var(--ink-2)}
.meta-grid dt:last-of-type,.meta-grid dd:last-of-type{border-bottom:0}
.doc-foot{padding:26px 0 48px;border-top:1px solid var(--line);color:var(--muted);font-size:12.5px;
  display:flex;justify-content:space-between;gap:16px;flex-wrap:wrap}

.menu-btn{display:none;position:fixed;left:14px;top:14px;z-index:40;width:38px;height:38px;
  border:1px solid var(--line);border-radius:8px;background:var(--surface);cursor:pointer;
  font-size:17px;color:var(--ink)}
.to-top{position:fixed;right:26px;bottom:26px;width:38px;height:38px;border:1px solid var(--line);
  border-radius:8px;background:var(--surface);color:var(--accent);cursor:pointer;
  box-shadow:0 4px 16px rgba(20,30,50,.08);opacity:0;pointer-events:none;transition:.2s}
.to-top.show{opacity:1;pointer-events:auto}

@media (max-width:1120px){
  .wrap{padding:0 32px}
  .sidebar{position:fixed;left:0;top:0;transform:translateX(-100%);transition:.22s;box-shadow:8px 0 30px rgba(20,30,50,.08)}
  .sidebar.open{transform:translateX(0)}
  .menu-btn{display:block}
  .doc-head{padding-top:64px}
}
@media (max-width:640px){
  .wrap{padding:0 20px}
  h1.title{font-size:27px}
  h2{font-size:20px}
  .meta-grid{grid-template-columns:1fr}
  .meta-grid dt{border-bottom:0;padding-bottom:2px}
}
@media print{
  body{background:#fff;font-size:11pt}
  .sidebar,.menu-btn,.to-top,.toc-filter,.doc-foot{display:none!important}
  main{display:block}
  .wrap{max-width:none;padding:0}
  .doc-head{padding:0 0 18px}
  h1.title{font-size:22pt}
  h2{page-break-after:avoid;margin-top:26px}
  h3{page-break-after:avoid}
  .table-wrap,pre,blockquote{page-break-inside:avoid}
  tr{page-break-inside:avoid}
  a{color:var(--ink)}
  .chip{border-color:#ccc}
}
"""

JS = r"""
(function(){
  var sidebar=document.getElementById('sidebar');
  var btn=document.getElementById('menuBtn');
  var top=document.getElementById('toTop');
  var links=[].slice.call(document.querySelectorAll('nav.toc a'));
  var filter=document.getElementById('tocFilter');

  btn.addEventListener('click',function(){sidebar.classList.toggle('open')});
  document.addEventListener('click',function(e){
    if(window.innerWidth<=1120 && sidebar.classList.contains('open') &&
       !sidebar.contains(e.target) && e.target!==btn){sidebar.classList.remove('open')}
  });
  links.forEach(function(a){a.addEventListener('click',function(){sidebar.classList.remove('open')})});

  filter.addEventListener('input',function(){
    var q=this.value.trim().toLowerCase();
    links.forEach(function(a){a.classList.toggle('hidden', q && a.textContent.toLowerCase().indexOf(q)<0)});
  });

  var targets=links.map(function(a){
    return {a:a, el:document.getElementById(a.getAttribute('href').slice(1))};
  }).filter(function(t){return t.el});

  function spy(){
    var y=window.scrollY+130, cur=null;
    targets.forEach(function(t){if(t.el.getBoundingClientRect().top+window.scrollY<=y) cur=t});
    links.forEach(function(a){a.classList.remove('active')});
    if(cur){
      cur.a.classList.add('active');
      var box=cur.a.getBoundingClientRect(), pane=document.querySelector('nav.toc').getBoundingClientRect();
      if(box.top<pane.top+20||box.bottom>pane.bottom-20){
        cur.a.scrollIntoView({block:'nearest'});
      }
    }
    top.classList.toggle('show',window.scrollY>500);
  }
  window.addEventListener('scroll',spy,{passive:true});
  window.addEventListener('resize',spy);
  top.addEventListener('click',function(){window.scrollTo({top:0,behavior:'smooth'})});
  spy();
})();
"""


def esc(s: str) -> str:
    return html.escape(s, quote=False)


def inline(s: str) -> str:
    """Inline markdown: **bold** and `code`, HTML-escaped."""
    out, i = [], 0
    pat = re.compile(r"(\*\*[^*]+\*\*|`[^`]+`)")
    for m in pat.finditer(s):
        out.append(esc(s[i:m.start()]))
        tok = m.group(0)
        if tok.startswith("**"):
            out.append("<strong>" + esc(tok[2:-2]) + "</strong>")
        else:
            out.append("<code>" + esc(tok[1:-1]) + "</code>")
        i = m.end()
    out.append(esc(s[i:]))
    return "".join(out)


def slugify(text: str, idx: int) -> str:
    clean = re.sub(r"[^\w\u4e00-\u9fff]+", "-", text).strip("-")
    return f"sec-{idx}-{clean[:36]}"


def is_sep(line: str) -> bool:
    return bool(re.fullmatch(r"\|[\s:|-]+\|", line.strip())) and "-" in line


def parse_table(lines: list[str], meta: bool = False) -> str:
    rows = []
    for ln in lines:
        cells = [c.strip() for c in ln.strip().strip("|").split("|")]
        rows.append(cells)
    if len(rows) < 2:
        return ""
    head, body = rows[0], rows[2:] if is_sep(lines[1]) else rows[1:]
    if meta:
        parts = ['<dl class="meta-grid">']
        for r in body:
            k = inline(r[0])
            v = inline(" / ".join(r[1:])) if len(r) > 1 else ""
            parts.append(f"<dt>{k}</dt><dd>{v}</dd>")
        parts.append("</dl>")
        return "".join(parts)
    parts = ['<div class="table-wrap"><table><thead><tr>']
    for c in head:
        parts.append(f"<th>{inline(c)}</th>")
    parts.append("</tr></thead><tbody>")
    for r in body:
        parts.append("<tr>")
        for j, c in enumerate(r):
            if j == 0 and re.fullmatch(r"[A-Z]\d{1,2}", c):
                parts.append(f'<td><span class="id">{esc(c)}</span></td>')
            else:
                parts.append(f"<td>{inline(c)}</td>")
        parts.append("</tr>")
    parts.append("</tbody></table></div>")
    return "".join(parts)


def convert(md: str) -> tuple[str, list[dict], str, str]:
    lines = md.splitlines()
    out: list[str] = []
    toc: list[dict] = []
    title, lede = "", ""
    hidx = 0
    i = 0
    in_section0 = False
    first_table_done = False
    para: list[str] = []

    def flush_para():
        nonlocal para
        if para:
            out.append("<p>" + inline(" ".join(x.strip() for x in para)) + "</p>")
            para = []

    while i < len(lines):
        ln = lines[i]
        s = ln.strip()

        # fenced code
        if s.startswith("```"):
            flush_para()
            lang = s[3:].strip()
            i += 1
            buf = []
            while i < len(lines) and not lines[i].strip().startswith("```"):
                buf.append(lines[i])
                i += 1
            i += 1
            out.append(f'<pre><code data-lang="{esc(lang)}">' + esc("\n".join(buf)) + "</code></pre>")
            continue

        # table
        if s.startswith("|"):
            flush_para()
            blk = []
            while i < len(lines) and lines[i].strip().startswith("|"):
                blk.append(lines[i])
                i += 1
            out.append(parse_table(blk, meta=(in_section0 and not first_table_done)))
            if in_section0:
                first_table_done = True
            continue

        # headings
        m = re.match(r"^(#{1,3})\s+(.*)$", s)
        if m:
            flush_para()
            level, text = len(m.group(1)), m.group(2).strip()
            if level == 1:
                title = text
                i += 1
                continue
            hidx += 1
            anchor = slugify(text, hidx)
            num = ""
            nm = re.match(r"^(\d+(?:\.\d+)?\.?)\s*(.*)$", text)
            if nm and level == 3:
                num, text = nm.group(1), nm.group(2)
            elif level == 2:
                nm2 = re.match(r"^(\d+)\.\s*(.*)$", text)
                if nm2:
                    num, text = nm2.group(1) + ".", nm2.group(2)
            label = text
            out.append(
                f'<h{level} id="{anchor}">'
                + (f'<span class="num">{esc(num)}</span>' if num else "")
                + esc(label)
                + f'<a class="anchor" href="#{anchor}" aria-label="链接">#</a></h{level}>'
            )
            toc.append({"level": level, "text": (num + " " if num else "") + label, "id": anchor})
            if level == 2:
                in_section0 = text.strip().startswith("文档控制")
            i += 1
            continue

        # blockquote
        if s.startswith(">"):
            flush_para()
            buf = []
            while i < len(lines) and lines[i].strip().startswith(">"):
                buf.append(lines[i].strip().lstrip(">").strip())
                i += 1
            body = "".join("<p>" + inline(x) + "</p>" for x in buf if x)
            if not lede and len(buf) <= 3:
                lede = body
            out.append(f"<blockquote>{body}</blockquote>")
            continue

        # hr
        if re.fullmatch(r"-{3,}", s):
            flush_para()
            out.append("<hr>")
            i += 1
            continue

        # lists
        if re.match(r"^([-*]|\d+\.)\s+", s):
            flush_para()
            ordered = bool(re.match(r"^\d+\.\s+", s))
            items = []
            while i < len(lines) and re.match(r"^([-*]|\d+\.)\s+", lines[i].strip()):
                items.append(re.sub(r"^([-*]|\d+\.)\s+", "", lines[i].strip()))
                i += 1
            tag = "ol" if ordered else "ul"
            out.append(f"<{tag}>" + "".join(f"<li>{inline(x)}</li>" for x in items) + f"</{tag}>")
            continue

        if not s:
            flush_para()
            i += 1
            continue

        para.append(s)
        i += 1

    flush_para()
    return "\n".join(out), toc, title, lede


def build_toc(toc: list[dict]) -> str:
    parts = []
    for t in toc:
        parts.append(
            f'<a class="lvl{t["level"]}" href="#{t["id"]}">{esc(t["text"])}</a>'
        )
    return "\n".join(parts)


def main() -> int:
    md = SRC.read_text(encoding="utf-8")
    body, toc, title, lede = convert(md)
    chips = [
        ("version", "文档版本", "v1.0 立项稿"),
        ("pending", "状态", "待批准 · 5 个决策点"),
        ("", "日期", "2026-12-23"),
        ("", "起始基线", "v0.1.0"),
        ("ok", "形态", "控制面 + 静态产物面"),
    ]
    chip_html = "\n".join(
        f'<span class="chip {c}"><b>{esc(k)}</b> {esc(v)}</span>' for c, k, v in chips
    )
    doc = f"""<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="generator" content="scripts/gen_plan_html.py">
<title>{esc(title)} · markblog</title>
<style>{CSS}</style>
</head>
<body>
<div class="app">
  <aside class="sidebar" id="sidebar">
    <div class="brand">
      <div class="mark"><span class="glyph">mb</span><b>markblog</b></div>
      <div class="sub">Product Specification</div>
    </div>
    <div class="toc-filter">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
      <input id="tocFilter" type="search" placeholder="筛选章节…" autocomplete="off">
    </div>
    <nav class="toc" aria-label="目录">
{build_toc(toc)}
    </nav>
    <div class="side-foot">生成自 <code>docs/PROJECT_PLAN.md</code><br>单文件 · 零外部依赖 · 可打印</div>
  </aside>
  <main>
    <div class="wrap">
      <header class="doc-head">
        <div class="eyebrow">Project Plan / 立项规格</div>
        <h1 class="title">{esc(title)}</h1>
        <div class="lede">{lede}</div>
        <div class="chips">{chip_html}</div>
      </header>
      <article>
{body}
      </article>
      <footer class="doc-foot">
        <span>markblog · 产品计划书 v1.0（立项稿） · 事实来源效力顺序以 §0 文档控制为准</span>
        <span>由 <code>scripts/gen_plan_html.py</code> 自 Markdown 生成</span>
      </footer>
    </div>
  </main>
</div>
<button class="menu-btn" id="menuBtn" aria-label="目录">☰</button>
<button class="to-top" id="toTop" aria-label="回到顶部">↑</button>
<script>{JS}</script>
</body>
</html>
"""
    OUT.write_text(doc, encoding="utf-8", newline="\n")
    print(f"OK: {OUT}  ({len(doc):,} bytes, {len(toc)} headings)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

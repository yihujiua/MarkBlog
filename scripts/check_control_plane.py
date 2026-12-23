#!/usr/bin/env python3
"""G-CONTROL-ISOLATION：控制面防漂移门禁，由 ci.sh 与 ci.yml 共用同一份实现。

抽成独立脚本是为了让两个 CI 入口真正等价；内联 Python 复制一份就会再次漂移（A16）。
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
assets = ["index.html", "style.css", "app.js", "api.js", "views.js"]
for a in assets:
    assert (ROOT / "control" / a).is_file(), "控制面资产缺失: control/" + a
texts = {a: (ROOT / "control" / a).read_text(encoding="utf-8") for a in assets}
src = "\n".join(texts.values())

# A2/A3/G6：零 node 构建链、零 CDN 外链（SVG 命名空间不算外链）
assert not (ROOT / "package.json").exists(), "控制面不得引入 node 工具链"
assert "node_modules" not in src
for pat in [r'<script[^>]+src=["\']https?://', r'<link[^>]+href=["\']https?://',
            r'@import\s+url\(["\']?https?://', r'from\s+["\']https?://']:
    assert not re.search(pat, src, re.I), "控制面出现外部依赖: " + pat

# 防漂移门禁：前端不硬编码配置字段清单，字段一律由 /api/config 的 schema 派生（A2/G2/G4）
cfg = (ROOT / "src/config.rs").read_text(encoding="utf-8")
seg = cfg.split("CONFIG_SCHEMA:")[1].split("];")[0]
keys = re.findall(r'ConfigField\s*\{\s*key\s*:\s*"([^"]+)"', seg)
assert keys, "CONFIG_SCHEMA 未解析到字段"
for k in keys:
    assert ('"' + k + '"') not in texts["views.js"] and ("'" + k + "'") not in texts["views.js"], \
        "前端硬编码了配置字段，schema 会漂移: " + k

# A9/R3：产物面零控制面代码
dist = ROOT / "dist"
assert dist.is_dir()
for f in dist.rglob("*"):
    if f.is_file():
        assert f.name not in ("app.js", "api.js", "views.js", "control"), "产物含控制面资产: " + str(f)
        t = f.read_text(encoding="utf-8", errors="ignore")
        assert "markblog 控制面" not in t and 'src="/app.js"' not in t, "产物混入控制面代码: " + str(f)

# A15：前端预览 base_url 前缀必须与后端 PREVIEW_PATH 一致，否则直出后站内链接全坏
api_src = (ROOT / "src/api.rs").read_text(encoding="utf-8")
m = re.search(r'pub const PREVIEW_PATH:\s*&str\s*=\s*"([^"]+)"', api_src)
assert m, "src/api.rs 缺少 PREVIEW_PATH 常量"
pv = m.group(1)
assert ("location.origin + '" + pv + "'") in texts["views.js"], \
    "前端预览 base_url 前缀与后端 PREVIEW_PATH 不一致: " + pv
print("control assets: %d | schema fields: %d | preview path: %s | dist clean"
      % (len(assets), len(keys), pv))

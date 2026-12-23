#!/usr/bin/env bash
# 与 .github/workflows/ci.yml 等价的本地流水线：测试 -> 构建候选 -> 部署前校验 -> 身份断言
set -euo pipefail
cd "$(dirname "$0")/.."
BASE="${BASE_URL:-https://example.com}"

# 本机 Rust 装在 ~/.cargo/bin 且未加入 PATH；发布门禁由 release.sh 间接调用时
# 不会带上交互式 shell 的 PATH，因此在此自举，保证"CI 能过的本机也能过"。
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
command -v cargo >/dev/null 2>&1 || { echo "ci: cargo 不在 PATH" >&2; exit 1; }

CARGO=(cargo)
if command -v rustup >/dev/null 2>&1 && rustup toolchain list 2>/dev/null | grep -q 'stable-x86_64-pc-windows-gnu'; then
  CARGO=(cargo +stable-x86_64-pc-windows-gnu)
fi

echo "[1/6] cargo test"
"${CARGO[@]}" test

echo "[2/6] build -> dist/"
"${CARGO[@]}" run --quiet -- build --base-url "$BASE" --json > build-report.json

echo "[3/6] verify dist/"
"${CARGO[@]}" run --quiet -- verify --base-url "$BASE" > verify-report.json

echo "[4/6] assert identity"
python - <<'PY'
import json
b = json.load(open('build-report.json'))
v = json.load(open('verify-report.json'))
assert v['ok'], v['issues']
assert b['digest'] == v['digest'], (b['digest'], v['digest'])
print('digest:', v['digest'], '| files:', v['files'], '| links:', v['links'])
PY

echo "[5/6] assert control-plane isolation"
python - <<'PY'
from pathlib import Path
import re
root = Path('.')
assets = ['index.html', 'style.css', 'app.js', 'api.js', 'views.js']
for a in assets:
    assert (root / 'control' / a).is_file(), '控制面资产缺失: control/' + a
texts = {a: (root / 'control' / a).read_text(encoding='utf-8') for a in assets}
src = '\n'.join(texts.values())

# A2/A3/G6：零 node 构建链、零 CDN 外链（SVG 命名空间不算外链）
assert not (root / 'package.json').exists(), '控制面不得引入 node 工具链'
assert 'node_modules' not in src
for pat in [r'<script[^>]+src=["\']https?://', r'<link[^>]+href=["\']https?://',
            r'@import\s+url\(["\']?https?://', r'from\s+["\']https?://']:
    assert not re.search(pat, src, re.I), '控制面出现外部依赖: ' + pat

# 防漂移门禁：前端不硬编码配置字段清单，字段一律由 /api/config 的 schema 派生（A2/G2/G4）
cfg = (root / 'src/config.rs').read_text(encoding='utf-8')
seg = cfg.split('CONFIG_SCHEMA:')[1].split('];')[0]
keys = re.findall(r'ConfigField\s*\{\s*key\s*:\s*"([^"]+)"', seg)
assert keys, 'CONFIG_SCHEMA 未解析到字段'
for k in keys:
    assert ('"' + k + '"') not in texts['views.js'] and ("'" + k + "'") not in texts['views.js'], \
        '前端硬编码了配置字段，schema 会漂移: ' + k

# A9/R3：产物面零控制面代码
dist = root / 'dist'
assert dist.is_dir()
for f in dist.rglob('*'):
    if f.is_file():
        assert f.name not in ('app.js', 'api.js', 'views.js', 'control'), '产物含控制面资产: ' + str(f)
        t = f.read_text(encoding='utf-8', errors='ignore')
        assert 'markblog 控制面' not in t and 'src="/app.js"' not in t, '产物混入控制面代码: ' + str(f)
# A15：前端预览 base_url 前缀必须与后端 PREVIEW_PATH 一致，否则直出后站内链接全坏
api_src = (root / 'src/api.rs').read_text(encoding='utf-8')
m = re.search(r'pub const PREVIEW_PATH:\s*&str\s*=\s*"([^"]+)"', api_src)
assert m, 'src/api.rs 缺少 PREVIEW_PATH 常量'
pv = m.group(1)
assert ("location.origin + '" + pv + "'") in texts['views.js'], \
    '前端预览 base_url 前缀与后端 PREVIEW_PATH 不一致: ' + pv
print('control assets:', len(assets), '| schema fields:', len(keys), '| preview path:', pv, '| dist clean')
PY

# G7 第三条入口：CI 入口自身也要与 CLI/UI 共用同一 digest 定义。
# 门禁只断言"产物身份"，不断言"长驻预览进程如何退出"——进程生命周期与身份链必须解耦，
# 否则一次正常清理就会制造红灯，团队会学会忽略门禁。
echo "[6/6] assert CI entry identity (G7)"
BASE="$BASE" python - <<'PY'
import json, os
from pathlib import Path
BASE = os.environ['BASE']
b = json.load(open('build-report.json'))
v = json.load(open('verify-report.json'))
m = json.loads(Path('dist/manifest.json').read_text(encoding='utf-8'))
ids = {'build-report': b['digest'], 'verify-report': v['digest'], 'manifest': m['digest']}
assert len(set(ids.values())) == 1, ('CI 入口身份链断裂', ids)
d = b['digest']
assert m['base_url'] == BASE, ('产物 base_url 与 CI 入口不一致', m['base_url'], BASE)
assert v['ok'] and not v['issues'], v['issues']
# §6.2 兼容承诺：默认部署地址下，v0.2.0 产物字节必须与 v0.1.0 基线一致
if BASE == 'https://example.com':
    assert d == 'd06d4ef239722d21bcd99c931e82f8cc8f76a34025e6cd00f129b218397294c2', \
        'v0.1.0 digest 兼容承诺被打破: ' + d
print('entry=ci | digest:', d, '| base:', BASE, '| G7 三入口同一身份定义')
PY

echo "CI OK"

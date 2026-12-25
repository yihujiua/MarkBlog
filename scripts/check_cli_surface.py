#!/usr/bin/env python3
"""G-CLI-SURFACE：纯 CLI 表面门禁（A23）。

断言：控制面（API 服务 / 网页 UI / 覆盖层 / 任务模型）已从产品代码与脚本中移除；
help 的命令表覆盖约定的纯 CLI 命令；无 node/npm 构建链或 CDN 外链。
由 scripts/ci.sh 与 .github/workflows/ci.yml 共用同一份实现（A16）。
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"

# 1) 控制面痕迹必须彻底清除
assert not (ROOT / "control").exists(), "control/ 控制面前端资产应已删除（A23）"
assert not (ROOT / "src" / "api.rs").exists(), "src/api.rs 应已删除（A23）"
assert not (ROOT / "scripts" / "check_control_plane.py").exists(), "旧控制面门禁脚本应已删除"
assert not (ROOT / "package.json").exists(), "不得引入 node 工具链"

for f in sorted(SRC.glob("*.rs")):
    text = f.read_text(encoding="utf-8")
    for pat, why in [
        (r"/api/", "控制面 API 路由残留"),
        (r"serve_api", "控制面服务入口残留"),
        (r"ui-overrides", "UI 覆盖层残留"),
        (r"X-Markblog-Token", "控制面 token 鉴权残留"),
        (r"markblog 控制面", "控制面页面文案残留"),
    ]:
        assert not re.search(pat, text), f"{f.name} 仍有{why}: {pat}"

# 2) help/usage 必须覆盖纯 CLI 命令面
main = (SRC / "main.rs").read_text(encoding="utf-8")
assert "fn usage" in main, "src/main.rs 缺少 usage()"
required = ["init", "new", "list", "show", "edit", "delete", "validate", "assets", "config",
            "build", "verify", "serve", "publish", "doctor", "clean", "help", "--version"]
for cmd in required:
    assert f"markblog {cmd}" in main, f"usage() 未列出命令: markblog {cmd}"
assert "api --port" not in main and "markblog api " not in main, "usage() 仍残留 api 子命令"
assert not re.search(r'"api"\s*=>', main), "main.rs 仍有 api 子命令分支"

# 3) 零 CDN / 零外部脚本（产物侧静态脚本保持本地）
for f in (ROOT / "static").glob("*"):
    if f.is_file():
        t = f.read_text(encoding="utf-8", errors="ignore")
        # SVG 的 xmlns / xlink 命名空间声明不算外链资源
        t = t.replace("http://www.w3.org/2000/svg", "").replace("http://www.w3.org/1999/xlink", "")
        assert not re.search(r'https?://', t), f"static/{f.name} 出现外链"

print("cli surface: pure CLI | commands: %d | no control-plane residue" % len(required))

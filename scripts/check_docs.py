#!/usr/bin/env python3
"""G-DOCS：文档防漂移门禁（A23）。

断言：用户文档齐全；README 覆盖完整 CLI 命令面；无过期控制面/旧版本声明；
README 与 docs/user/*.md 中的相对链接都指向真实存在的文件。
由 scripts/ci.sh 与 .github/workflows/ci.yml 共用同一份实现（A16）。
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REQUIRED = [
    "README.md",
    "docs/README.md",
    "docs/user/INSTALL.md",
    "docs/user/QUICKSTART.md",
    "docs/user/CONTENT.md",
    "docs/user/CONFIG.md",
    "docs/user/DEPLOY.md",
    "docs/user/DOCKER.md",
    "docs/user/EMACS.md",
    "docs/user/PUBLISH.md",
]
for rel in REQUIRED:
    assert (ROOT / rel).is_file(), "缺少文档: " + rel

README = (ROOT / "README.md").read_text(encoding="utf-8")
QUICK = (ROOT / "docs/user/QUICKSTART.md").read_text(encoding="utf-8")

# 1) README 覆盖完整纯 CLI 命令面（与 scripts/check_cli_surface.py 的清单对齐）
commands = ["init", "new", "list", "show", "edit", "delete", "validate", "assets", "config",
            "build", "verify", "serve", "publish", "doctor", "clean", "--version"]
for cmd in commands:
    assert f"markblog {cmd}" in README, f"README 缺少命令说明: markblog {cmd}"
assert "init ." in QUICK, "QUICKSTART 缺少 init 步骤"

# 2) 过期声明不得出现在面向用户的文档里
STALE = [
    "M1 骨架",
    "控制面后端（v0.2.0",
    "返回结构化 501",
    "ui-overrides.json",
    "8090",
    "api --port",
    "markblog api",
    "Docker Desktop 菜单",
]
user_docs = [ROOT / "README.md"] + sorted((ROOT / "docs" / "user").glob("*.md"))
for f in user_docs:
    text = f.read_text(encoding="utf-8")
    for bad in STALE:
        assert bad not in text, f"{f.relative_to(ROOT)} 含过期/控制面声明: {bad}"

# 3) 相对链接必须有效
link_re = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
for f in user_docs:
    text = f.read_text(encoding="utf-8")
    # 忽略代码块/行内代码里的示例链接，只校验真实 Markdown 链接
    scan = re.sub(r"```.*?```", "", text, flags=re.S)
    scan = re.sub(r"`[^`\n]*`", "", scan)
    for raw in link_re.findall(scan):
        target = raw.strip().strip("<>").split()[0]
        if re.match(r"^[a-z]+:", target, re.I) or target.startswith("#"):
            continue
        path_part = target.split("#", 1)[0]
        if not path_part:
            continue
        resolved = (f.parent / path_part).resolve()
        assert resolved.exists(), f"{f.relative_to(ROOT)} 的相对链接不存在: {target}"

print("docs: required=%d | commands=%d | links ok | stale claims=0" % (len(REQUIRED), len(commands)))

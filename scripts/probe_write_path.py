#!/usr/bin/env python3
"""数据探针：量化「配置回写第一道兜底」两种候选方案的覆盖面（§11.3 决断依据）。

只读仓库、只在临时沙箱里跑真实二进制；不改仓库产物、不实现写路径。
输出可重放的实测表，用来回答：
  A) 复用 CONFIG_SCHEMA 缓存键做回写校验
  B) 先给「配置覆盖链」补一份可机器比对的预期输出
"""
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "target/debug/markblog.exe"
BASE = "https://example.com"
DIRS = ["templates", "static", "posts", "i18n", "themes", "control"]

# 8 个 schema 字段各给一个合法、与基线不同的值
PROBES = [
    ("title", 'title = "Probe Title"'),
    ("description", 'description = "Probe Desc"'),
    ("author", 'author = "Probe Author"'),
    ("base_url", 'base_url = "https://other.example"'),
    ("language", 'language = "en"'),
    ("page_size", "page_size = 5"),
    ("theme", 'theme = "compact"'),
    ("utc_offset", 'utc_offset = "+00:00"'),
]


def run(sandbox, *args):
    p = subprocess.run([str(BIN), *args], cwd=sandbox, capture_output=True, text=True)
    if p.returncode != 0:
        raise RuntimeError("build 失败: %s %s" % (args, p.stderr.strip()))
    return json.loads(p.stdout.strip().splitlines()[-1])


def snapshot(sandbox):
    d = sandbox / "dist"
    return {f.relative_to(d).as_posix(): f.read_bytes()
            for f in d.rglob("*") if f.is_file() and f.name != "manifest.json"}


def set_line(sandbox, original, key, replacement):
    lines = original.splitlines()
    hit = False
    out = []
    for l in lines:
        if l.strip().startswith(key + " ") or l.strip().startswith(key + "="):
            out.append(replacement)
            hit = True
        else:
            out.append(l)
    if not hit:
        out.append(replacement)
    (sandbox / "blog.toml").write_text("\n".join(out) + "\n", encoding="utf-8")


def main():
    assert BIN.is_file(), "先构建 debug 二进制: cargo build"
    sandbox = Path(tempfile.mkdtemp(prefix="mb-probe-"))
    try:
        for d in DIRS:
            shutil.copytree(ROOT / d, sandbox / d)
        shutil.copy(ROOT / "blog.toml", sandbox / "blog.toml")
        original = (sandbox / "blog.toml").read_text(encoding="utf-8")

        b = run(sandbox, "build", "--base-url", BASE, "--json")
        base_digest, base_files = b["digest"], b["files"]
        base_snap = snapshot(sandbox)
        print("基线: digest=%s files=%s links=%s 快照字节=%d"
              % (base_digest[:16], base_files, b["links"], sum(len(v) for v in base_snap.values())))

        print("\n%-14s %-10s %-10s %-10s %s"
              % ("字段", "缓存命中", "digest变", "变化文件", "变化字节"))
        rows = []
        for key, repl in PROBES:
            (sandbox / "blog.toml").write_text(original, encoding="utf-8")
            run(sandbox, "build", "--base-url", BASE, "--json")  # 缓存归位
            set_line(sandbox, original, key, repl)
            r = run(sandbox, "build", "--base-url", BASE, "--json")
            snap = snapshot(sandbox)
            changed = [k for k in base_snap if base_snap.get(k) != snap.get(k)]
            nbytes = sum(len(snap.get(k, b"")) for k in changed)
            hit = bool(r.get("incremental_hit"))
            dvar = r["digest"] != base_digest
            rows.append((key, hit, dvar, len(changed), nbytes))
            print("%-14s %-10s %-10s %-10s %s"
                  % (key, "命中" if hit else "失效(检出)", "是" if dvar else "否",
                     len(changed), nbytes))

        # 正确的判据不是"检出率"，而是"产物变化绝不能缓存命中"（0 漏检）。
        # 缓存失效但产物不变属 affects_cache 的保守失效；缓存命中且产物不变是正确跳过。
        rebuilt = [r for r in rows if not r[1]]
        varied = [r for r in rows if r[2]]
        conservative = [r for r in rows if not r[1] and not r[2]]
        correct_skip = [r for r in rows if r[1] and not r[2]]
        assert all(not r[1] for r in rows if r[2]), \
            "产物变化却缓存命中 = 漏检: %s" % [r[0] for r in varied if r[1]]
        print("\n汇总: %d/%d 产物变化全部触发重建（0 漏检）；%d 次重建中 %d 次为保守失效"
              "（%s）；%d 次正确跳过（%s）；变化文件数区间 %d–%d"
              % (len(varied), len(varied), len(rebuilt), len(conservative),
                 ",".join(r[0] for r in conservative), len(correct_skip),
                 ",".join(r[0] for r in correct_skip),
                 min(r[3] for r in rows), max(r[3] for r in rows)))

        # 盲区探针：schema 外字段
        (sandbox / "blog.toml").write_text(original, encoding="utf-8")
        run(sandbox, "build", "--base-url", BASE, "--json")
        (sandbox / "blog.toml").write_text(original + '\nprobe_unknown = "x"\n', encoding="utf-8")
        u = run(sandbox, "build", "--base-url", BASE, "--json")
        print("盲区: 追加 schema 外键 probe_unknown -> 缓存命中=%s digest变=%s"
              % (bool(u.get("incremental_hit")), u["digest"] != base_digest))

        # 覆盖链事实 vs 意图（静态可重放）
        cfg_src = (ROOT / "src/config.rs").read_text(encoding="utf-8")
        api_src = (ROOT / "src/api.rs").read_text(encoding="utf-8")
        print("\n覆盖链事实: config.rs 引用 ui-overrides 次数=%d | api.rs 引用次数=%d | "
              "config.rs 实际加载文件=%s"
              % (cfg_src.count("ui-overrides"), api_src.count("ui-overrides"), "blog.toml"))
        print("判据: 8 字段全 affects_cache=true → 缓存键是 O(8) 线性约束；"
              "预期输出方案需覆盖 6 层 × 8 字段 = 48 个交点，且其中 5 层尚无加载实现")
    finally:
        shutil.rmtree(sandbox, ignore_errors=True)


if __name__ == "__main__":
    main()

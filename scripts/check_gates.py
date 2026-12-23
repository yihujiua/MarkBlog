#!/usr/bin/env python3
"""元门禁：校验「CI 入口标记 ↔ 注册表 ↔ 回归测试 ↔ 文档锚点」四方一致（A16 / G-META）。

信任根：本脚本 + scripts/gates.json + 两个 CI 入口中的调用行。
元门禁到此终止，不再向下递归；谁检查检查者的问题由 src/tests.rs 的
gate_registry_is_wired_and_unique 薄层兜底（断言两个入口都调用本脚本）。
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REG = ROOT / "scripts/gates.json"
ENTRIES = ["scripts/ci.sh", ".github/workflows/ci.yml"]
TEST_SRC = ["src/tests.rs", "tests/cli.rs"]
PLAN = "docs/PROJECT_PLAN.md"
MARK = re.compile(r"#\s*GATE:\s*([A-Z0-9-]+)")


def fail(msg):
    print("GATE REGISTRY FAIL: " + msg, file=sys.stderr)
    raise SystemExit(1)


def main():
    reg = json.loads(REG.read_text(encoding="utf-8"))
    if reg.get("version") != 1:
        fail("gates.json version 不匹配")
    if list(reg.get("entries", [])) != ENTRIES:
        fail("gates.json entries 与实际 CI 入口不一致")
    if not reg.get("trust_root"):
        fail("必须显式声明信任根，禁止无限递归")

    gates = reg["gates"]
    ids = [g["id"] for g in gates]
    if not ids or len(ids) != len(set(ids)):
        fail("门禁 id 为空或重复")
    for g in gates:
        for k in ("id", "desc", "tests", "doc"):
            if not g.get(k):
                fail("门禁 %s 缺少 %s" % (g.get("id"), k))
        if not re.fullmatch(r"[A-Z0-9-]+", g["id"]):
            fail("门禁 id 格式不合法: " + g["id"])

    # 1) 三方标记精确相等：抓「某入口漏实现」与「新增门禁未登记」两类漂移
    expected = set(ids)
    found = {}
    for e in ENTRIES:
        text = (ROOT / e).read_text(encoding="utf-8")
        found[e] = set(MARK.findall(text))
        if found[e] != expected:
            miss = sorted(expected - found[e])
            extra = sorted(found[e] - expected)
            fail("%s 门禁标记与注册表不一致 (缺少 %s / 未登记 %s)" % (e, miss, extra))
        # 2) META 自校验：两个入口都必须真的调用本脚本，防止删掉元门禁
        if "check_gates.py" not in text:
            fail("%s 未调用 check_gates.py，元门禁被绕过" % e)

    # 3) 每个门禁都要有真实存在的回归测试
    test_src = "\n".join((ROOT / f).read_text(encoding="utf-8") for f in TEST_SRC)
    test_names = set(re.findall(r"\bfn\s+([A-Za-z0-9_]+)", test_src))
    n_tests = 0
    for g in gates:
        for t in g["tests"]:
            n_tests += 1
            if t not in test_names:
                fail("门禁 %s 的回归测试不存在: %s" % (g["id"], t))

    # 4) 每个门禁都要在计划书留下可检索的锚点
    plan = (ROOT / PLAN).read_text(encoding="utf-8")
    for g in gates:
        if g["doc"] not in plan:
            fail("门禁 %s 的文档锚点缺失: %s" % (g["id"], g["doc"]))

    # 5) ci.sh 的 [x/N] 步数自洽，防止加步漏改编号
    sh = (ROOT / "scripts/ci.sh").read_text(encoding="utf-8")
    steps = re.findall(r'^echo "\[(\d+)/(\d+)\]', sh, re.M)
    if not steps or any(int(a) != i + 1 or int(b) != len(steps) for i, (a, b) in enumerate(steps)):
        fail("ci.sh 步骤编号不自洽: %s" % steps)

    for g in gates:
        print("  %-22s %s" % (g["id"], g["desc"]))
    print("gates: %d | entries: %d | tests: %d | ci.sh steps: %d | trust root declared"
          % (len(gates), len(ENTRIES), n_tests, len(steps)))


if __name__ == "__main__":
    main()

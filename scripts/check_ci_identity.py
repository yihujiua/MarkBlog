#!/usr/bin/env python3
"""G-IDENTITY + G-CI-IDENTITY：CI 入口身份链校验，由 ci.sh 与 ci.yml 共用同一份实现。

BASE 由 ci.sh 注入（默认 https://example.com，与 ci.yml 一致）。
只锁产物身份，不断言长驻预览进程生命周期（A14）。
"""
import json
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = os.environ.get("BASE", "https://example.com")
b = json.loads((ROOT / "build-report.json").read_text(encoding="utf-8"))
v = json.loads((ROOT / "verify-report.json").read_text(encoding="utf-8"))
m = json.loads((ROOT / "dist/manifest.json").read_text(encoding="utf-8"))

assert v["ok"] and not v["issues"], v["issues"]
assert b["digest"] == v["digest"], (b["digest"], v["digest"])
ids = {"build-report": b["digest"], "verify-report": v["digest"], "manifest": m["digest"]}
assert len(set(ids.values())) == 1, ("CI 入口身份链断裂", ids)
d = b["digest"]
assert m["base_url"] == BASE, ("产物 base_url 与 CI 入口不一致", m["base_url"], BASE)
# §6.2 兼容承诺（d06d4ef2…）由 G-TEST 的 v010_digest_is_preserved 在
# tests/fixtures/v010-site 固定夹具上断言；这里只校验 CI 入口自身身份链一致。
print("entry=ci | digest: %s | files: %s | links: %s | base: %s"
      % (d, v["files"], v["links"], BASE))

# 上手度量基线

由 `scripts/onboarding_measure.sh` 在只装 Docker Engine + Compose v2 的宿主机上生成（容器内执行 init → new → build → verify）。

| 日期 | 冷/热缓存 | init_s | new_s | build_s | verify_s | total_s | digest | 备注 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-12-25 | 热缓存（env_smoke 后） | 1 | 1 | 0 | 1 | 3 | `e7159a842dc17d1c46be4ab8fcdda3ab3f01fc3a4e2946266cbf96e9d912a416` | Docker 29.10.1 + Compose 5.8.1，`bash scripts/onboarding_measure.sh` 实测 |

+++
title = "Docker 零安装环境"
date = "2026-12-22"
description = "宿主机只需 Docker Engine + Compose v2"
tags = ["docker", "环境"]
draft = false
+++

# Docker 零安装环境

不需要在宿主机安装 Rust / Python / Node。镜像负责工具链，工作区只挂载站点内容。

```bash
./scripts/markblog.sh build --base-url https://example.com
./scripts/markblog.sh verify --base-url https://example.com
```

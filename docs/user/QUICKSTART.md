# 快速开始（10 分钟上线）

前提：已按 [INSTALL.md](INSTALL.md) 准备好 Docker Engine + Compose v2 CLI，且在 MarkBlog 仓库根目录（或已把 `scripts/markblog.sh` 与 `compose.yaml` 放到一起）。

```bash
# 1) 准备一个空的站点目录
export MARKBLOG_WORKSPACE="$HOME/myblog"
mkdir -p "$MARKBLOG_WORKSPACE"

# 2) 初始化站点（写出 blog.toml、示例文章、模板、主题、i18n）
./scripts/markblog.sh init .

# 3) 新建一篇文章（默认 draft = true，编辑完把 draft 改为 false）
./scripts/markblog.sh new hello-world
ls "$MARKBLOG_WORKSPACE/posts/"

# 4) 用你喜欢的编辑器修改文章（也可以 markblog edit <id>）
#    把 frontmatter 里 draft = true 改成 draft = false

# 5) 本地预览（含草稿；不动 dist/）
./scripts/markblog.sh serve
# 浏览器打开 http://127.0.0.1:8080/ ，Ctrl+C 停止

# 6) 构建部署候选并校验（上线必传 --base-url）
./scripts/markblog.sh build --base-url https://your.domain
./scripts/markblog.sh verify --base-url https://your.domain
# 输出应包含 "ok":true

# 7) 把 dist/ 整个目录上传到任意静态托管
```

不想用封装脚本时，每一步等价于：

```bash
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm cli build --base-url https://your.domain
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm cli verify --base-url https://your.domain
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm -p 127.0.0.1:8080:8080 serve
```

## 用完清理

```bash
./scripts/env.sh clean   # 删除容器与 markblog 镜像，只保留缓存卷与工作区
./scripts/env.sh purge   # 连缓存卷一起清空
./scripts/env.sh status  # 查看容器/镜像/卷占用
```

## 10 分钟人工验收清单

- [ ] 宿主机只安装了 Docker Engine + Compose v2（未安装 rust/cargo/python/node）
- [ ] `init` 生成完整目录，`build --base-url` 成功
- [ ] `verify --base-url` 输出 `"ok":true`
- [ ] `serve` 能看到文章首页，Ctrl+C 后容器无残留
- [ ] `env.sh clean` 后只保留缓存卷与工作区，再次运行 `markblog.sh --version` 自动恢复

+++
title = "SSH 密钥 vs GPG 密钥：有什么区别？GitHub 到底该用哪个？"
date = "2026-12-21"
description = "SSH 密钥负责认证身份，GPG 密钥负责签名提交；从密码学与协议层面拆解两者区别，并给出 GitHub 配置建议。"
tags = ["git", "github", "安全"]
draft = false
+++

# SSH 密钥 vs GPG 密钥：有什么区别？GitHub 到底该用哪个？

每个配置 GitHub 的人都会遇到两种密钥：**SSH key** 和 **GPG key**。它们都是非对称密钥对，都有公钥和私钥，都出现在设置页的 "Keys" 下面——但它们解决的问题完全不同。

一句话概括：

> **SSH 密钥回答的是"你是谁"（认证）；GPG 密钥回答的是"这个提交是不是你做的"（签名）。**

本文从密码学与协议层面拆解两者的区别，给出对比，并结合 GitHub 官方文档给出具体建议。

## 一分钟结论（TL;DR）

| 你想做的事 | 该用什么 |
| --- | --- |
| 用 `git push` / `git pull` 和 GitHub 通信 | **SSH key**（或 HTTPS + Token） |
| 让 commit 显示绿色 **Verified** 徽标 | **SSH 签名**（推荐复用 SSH key）或 **GPG 签名** |
| 给邮件签名/加密，或需要密钥过期、吊销信息 | **GPG** |
| 企业统一管理的 X.509 证书签名 | **S/MIME**（个人一般用不到） |

## 1. 共同基础：非对称密码学

两套系统都建立在公钥密码学之上。一个密钥对包含：

- **私钥**：永远不离开你的机器（最好永远不离开硬件令牌）；
- **公钥**：可以公开，也是你上传给 GitHub 的那一半。

用私钥签名或解密的数据，任何人都能用公钥验证。不同之处在于：**签的是什么、由哪个协议签、验证方能得出什么结论**。

两套系统里，上传到 GitHub 的公钥都不是秘密，**私钥才是凭据**。私钥一旦泄露，攻击者就能冒充你，直到密钥被吊销。

## 2. SSH 密钥：传输层的认证

### 2.1 SSH 认证到底在做什么

SSH（Secure Shell）是一个传输与认证协议。当你运行：

```bash
git clone git@github.com:user/repo.git
```

Git 会调用 `ssh` 连接到 `github.com:22`，先完成密钥交换、建立加密通道，再用 `publickey` 方法认证客户端。客户端**不会发送私钥**，而是对包含会话标识符在内的会话相关数据生成一次签名——只有私钥持有者才能做出这个签名。GitHub 的 SSH 前端会在已登记的 GitHub 账号公钥里查找这把公钥、验证签名，匹配后就把你认证为该账号。

这个流程的关键性质：

- 签名覆盖的是**临时会话数据**，不是仓库内容——它认证的是一次连接，而不是某个提交。
- 认证是**账号级**的，不是仓库级的：能使用这把密钥的人，就能以你的身份操作你账号有写权限的所有仓库。
- 当出站 22 端口被封时，GitHub 支持通过 `ssh.github.com` 的 443 端口走 SSH。

### 2.2 密钥类型

当前推荐 **Ed25519**（`ssh-ed25519`）：一种椭圆曲线签名方案（Edwards25519），速度快、体积小，并且能避免好几类实现层面的坑。RSA 出于兼容性仍然受支持；ECDSA 也支持，但通常不优先推荐，因为它很容易被误用（nonce 复用会直接泄露私钥）。硬件密钥（`sk-ssh-ed25519@openssh.com`，FIDO2 安全密钥）同样受支持，并且会强制要求物理接触。

生成密钥：

```bash
ssh-keygen -t ed25519 -a 100 -C "you@example.com"
```

`-a 100` 提高用口令加密私钥时的 KDF 轮数。私钥写到 `~/.ssh/id_ed25519`（权限 `0600`），公钥写到 `~/.ssh/id_ed25519.pub`。

### 2.3 在 GitHub 上使用

```bash
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop" --type authentication
ssh -T git@github.com   # 应输出 "Hi <user>! You've successfully authenticated..."
```

也可以把 `.pub` 内容粘贴到 GitHub → Settings → SSH and GPG keys。`ssh-agent` 可以缓存解密后的密钥，让每个会话只需输入一次口令：

```bash
eval "$(ssh-agent -s)"
ssh-add ~/.ssh/id_ed25519
```

如果你不想管理 SSH 密钥，HTTPS + 个人访问令牌（或 `gh` CLI 的凭据助手，它把令牌存进系统 keyring）也完全受 GitHub 支持。两者差别在凭据传输方式，而不在能做什么操作。

### 2.4 使用 GitHub CLI 将 SSH 密钥添加到账户

`gh` CLI 把添加密钥变成一条命令，不用打开浏览器。完整流程如下：

```bash
# 确认已登录
gh auth status

# 补齐管理公钥所需的 scope（已有权限可跳过）
gh auth refresh -h github.com -s admin:public_key -s admin:ssh_signing_key

# 生成密钥（已有可跳过）
ssh-keygen -t ed25519 -a 100 -C "you@example.com"

# 添加为认证密钥（--type 默认就是 authentication）
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop" --type authentication

# 如需 SSH 签名，把同一把公钥再加为签名密钥
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop (signing)" --type signing

# 查看已添加的密钥；删除时用列表里的 ID
gh ssh-key list
gh ssh-key delete <KEY_ID> --yes

# 验证连接
ssh -T git@github.com
```

说明：

- `--type` 取值为 `authentication`（认证，默认）或 `signing`（签名）；同一把公钥需要上传两次才能同时用于两件事。
- `gh ssh-key` 的认证密钥操作需要 `admin:public_key` scope，签名密钥操作需要 `admin:ssh_signing_key` scope；缺少时命令会返回 404 并提示执行 `gh auth refresh` 补权限。
- `--title` 只是给自己看的备注名，方便在 `gh ssh-key list` 里辨认不同机器。

### 2.5 SSH 密钥也能签名（Git 版本要够新）

从 Git 2.34 开始，Git 可以生成 **SSH 签名**，格式就是 `ssh-keygen -Y sign` 使用的 SSHSIG。GitHub 可以验证它，所以一把 SSH 密钥可以身兼两职：认证 + 提交签名。只需把同一把公钥再作为签名密钥上传一次：

```bash
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop (signing)" --type signing

git config --global gpg.format ssh
git config --global user.signingkey ~/.ssh/id_ed25519.pub
git config --global commit.gpgsign true
```

注意这些配置在做什么：`gpg.format` 选择签名后端（SSH 而非 OpenPGP）；`user.signingkey` 指向公钥（Git 通过 `ssh-agent` 或同目录下的私钥完成签名）；`commit.gpgsign` 默认开启提交签名。想在本地验证，还需要一个 `allowedSignersFile`：

```bash
echo "you@example.com $(cat ~/.ssh/id_ed25519.pub)" >> ~/.ssh/allowed_signers
git config --global gpg.ssh.allowedSignersFile ~/.ssh/allowed_signers
git log --show-signature -1
```

## 3. GPG 密钥：数据层的签名

### 3.1 OpenPGP 做什么

GPG 实现 OpenPGP（RFC 4880，以及更新的 crypto-refresh 工作 RFC 9580）。它定义了密钥与签名的包格式、web-of-trust 模型，以及存放在 `~/.gnupg` 下的 keyring。一把 GPG 密钥不只是一个密钥对："主密钥"（通常只做认证/签名）加上一个或多个子密钥（通常做加密），每个都有各自的创建时间、过期时间和吊销状态。

GPG 可以：

- 给任意数据签名（detached signature、clearsigned 文档）；
- 通过 `git commit -S` / `commit.gpgsign` 给 Git commit 和 tag 签名；
- 加密、解密文件与邮件；
- 在密钥材料里携带**过期时间戳与吊销证书**，让验证方知道这把密钥已经不再有效。

最后一点是 GPG 相比 SSH 签名的主要实际优势：一个 GPG 签名可以告诉你"签名时这把密钥有效，但现在已经过期或被吊销"。SSH 密钥没有内置的吊销与过期元数据。

### 3.2 Git 如何用 GPG 签名

Git 把签名写进 commit 对象本身，放在 `gpgsig` 头里（SHA-256 仓库则是 `gpgsig-sha256`）。头里是 ASCII-armored 的 OpenPGP 签名，覆盖 commit 的规范头与提交信息内容。验证签名需要签名者的公钥：GitHub 保存着上传到账号的公钥，本地 `git log --show-signature` 则查询你的 GnuPG keyring。

### 3.3 配置

```bash
# 交互式生成密钥（RSA 4096 或 ECC/Ed25519）
gpg --full-generate-key

# 查看 key id / 指纹
gpg --list-secret-keys --keyid-format=long

# 导出公钥并登记到 GitHub
gpg --armor --export <KEY_ID> > gpg-pubkey.asc
gh gpg-key add gpg-pubkey.asc --title "laptop"

# 配置 Git 使用它签名
git config --global user.signingkey <KEY_ID>
git config --global commit.gpgsign true
git config --global tag.gpgsign true   # 可选：给 annotated tag 也签名
```

如果使用 GitHub 的 `noreply` 邮箱，记得把 `user.email` 设成对应地址，并确保 GPG key 的 UID 匹配账号上一个已验证邮箱，否则 GitHub 会判定签名未验证（unverified）。

## 4. 核心区别对比

| | **SSH key** | **GPG key** |
| --- | --- | --- |
| 主要目的 | 传输层认证 | 数据签名 / 加密 |
| 是否用于 `git push` / `pull` | 是（SSH remote） | 否 |
| 是否用于 commit/tag 签名 | 是（Git ≥ 2.34，SSHSIG） | 是（OpenPGP 包写入 commit 对象） |
| 密钥存放 | `~/.ssh/`、`ssh-agent` | `~/.gnupg/`、`gpg-agent` |
| 密钥类型 | Ed25519、RSA、ECDSA、FIDO2 SK 密钥 | RSA、ECC/Ed25519（OpenPGP）、智能卡 |
| 签名中是否携带过期/吊销 | 否 | 是 |
| 多身份 / UID | 只有一个 comment 字符串，实质按账号 | 多 UID、子密钥、web of trust |
| 配置复杂度 | 低 | 中 |
| 能否同时用于认证与签名 | 能（上传两次） | 否（仅签名） |
| 硬件令牌支持 | 是（FIDO2、SSH cert） | 是（OpenPGP 智能卡、YubiKey） |

## 5. GitHub 官方怎么推荐

GitHub 文档在两点上都很明确：

1. **连接仓库**：GitHub 的 "About SSH" 页面推荐使用 SSH key 连接并认证 GitHub——"不必在每次访问时都提供用户名和访问令牌"。HTTPS + PAT 或 `gh` 凭据助手同样完全受支持。
2. **提交签名**：来自 "About commit signature verification" 的原文：

   > "For most individual users, GPG or SSH will be the best choice for signing commits. S/MIME signatures are usually required in the context of a larger organization. **SSH signatures are the simplest to generate. You can even upload your existing authentication key to GitHub to also use as a signing key.** Generating a GPG signing key is more involved than generating an SSH key, but GPG has features that SSH does not. A GPG key can expire or be revoked when no longer used."

   翻译：对大多数个人用户来说，GPG 或 SSH 都是给提交签名的最佳选择；S/MIME 一般用于大型组织；**SSH 签名最容易生成，甚至可以把已有的认证密钥直接复用为签名密钥**；GPG 签名密钥配置更繁琐，但拥有 SSH 没有的特性——密钥可以过期或被吊销。

所以对个人开发者的实际建议是：

- **用 SSH key 做认证**；
- 想要 verified 提交，就**把同一把 SSH key 再加为签名密钥**；
- 只有**需要 OpenPGP 特性**（邮件、过期/吊销语义、智能卡/PGP 生态）或政策要求时，才用 **GPG**。

### 5.1 验证细节值得知道

- GitHub 验证 **GPG、SSH、S/MIME** 三种签名；结果显示为 *Verified*、*Partially verified*（严格模式下）或 *Unverified*。
- 验证结果在仓库网络内是**持久记录**的：一次提交在推送时被验证通过后，即使密钥之后轮换或吊销，它仍然保持 verified；GitHub 不会追溯重验历史。
- **网页端提交由 GitHub 自动签名**，用的是 GitHub 的 web-flow GPG 公钥。这只能证明提交是在网页上创建的，不代表你的本地密钥签了它。
- PR 上使用 **Rebase and merge** 会重写提交，因此 PR 分支上的签名不会被保留/验证；重视签名的话，请在本地 rebase 后再推送。
- **Vigilant mode（严格模式）** 会让未签名提交在开启它的维护者眼中显示为 *Unverified*，作者与提交者不一致的签名显示为 *Partially verified*。
- **SSH key 超过一年不活跃会被 GitHub 自动删除**。建议定期做密钥清理。
- SSH 签名本地需要 **Git 2.34+**；GPG 签名没有这个版本下限。

## 6. 选择一套方案

### 方案 A — 最简：只做认证

一把 Ed25519 密钥，走 SSH。仅此而已。

```bash
ssh-keygen -t ed25519 -a 100 -C "you@example.com"
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop"
ssh -T git@github.com
```

### 方案 B — 个人用户推荐：SSH 认证 + SSH 签名

复用同一把密钥，把它加为签名密钥（命令见 §2.5）。这是拿到 verified 提交最省力的方式。

### 方案 C — GPG 签名

当你需要 OpenPGP 工具链、密钥过期/吊销语义，或要对接邮件/已有 PGP 工作流时选它。

## 7. 常见误区

- **"加了 SSH key 就有 Verified"**——不会。SSH key 默认只用于认证；你还需要把它上传为签名密钥并配置 Git 签名。
- **"SSH key 对 HTTPS remote 也有效"**——不会。SSH key 只作用于 `git@github.com:...` 或 `ssh://` 地址；HTTPS remote 用的是 Token。
- **"GitHub 上 GPG 是必须的"**——不是。GitHub 接受 GPG、SSH、S/MIME 三种签名。
- **"签名就证明了作者"**——它证明签名时持有那把签名密钥。`user.name` / `user.email` 谁都能设，本身什么都证明不了；真正难以伪造的是密码学签名。
- **"私钥只有被黑才会泄露"**——备份、dotfiles 仓库、CI 日志也可能泄露。请设置口令，泄露后立刻吊销。

## 8. 结论

SSH key 和 GPG key 不是竞争关系，而是处在不同层次：

- **SSH key** —— 认证传输连接，并可通过 SSHSIG 给提交签名；
- **SSH 签名** —— 个人用户拿到 verified 提交摩擦最小的路径；
- **GPG** —— 完整的 OpenPGP 身份体系，适用于邮件、过期/吊销以及组织要求。

配一把 SSH key 做认证；在意 Verified 徽标就复用它做签名；只有在确实需要它的额外能力时才引入 GPG。

## 附录：Shell 命令速查（可直接复制）

### A. SSH 认证

```bash
# 生成 Ed25519 密钥（-a 提高私钥加密 KDF 轮数）
ssh-keygen -t ed25519 -a 100 -C "you@example.com"

# 确认已登录并补齐管理公钥的 scope
gh auth status
gh auth refresh -h github.com -s admin:public_key -s admin:ssh_signing_key

# 登记为认证密钥
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop" --type authentication

# 登记为签名密钥（如需 SSH 签名）
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop (signing)" --type signing

# 用 ssh-agent 缓存口令（可选）
eval "$(ssh-agent -s)"
ssh-add ~/.ssh/id_ed25519

# 测试连接
ssh -T git@github.com

# 查看 / 删除已登记的 SSH key
gh ssh-key list
gh ssh-key delete <KEY_ID> --yes
```

### B. SSH 签名（Git ≥ 2.34）

```bash
# 同一把公钥登记为签名密钥
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop (signing)" --type signing

# Git 全局配置
git config --global gpg.format ssh
git config --global user.signingkey ~/.ssh/id_ed25519.pub
git config --global commit.gpgsign true
git config --global tag.gpgsign true

# 本地验证用的 allowed signers
echo "you@example.com $(cat ~/.ssh/id_ed25519.pub)" >> ~/.ssh/allowed_signers
git config --global gpg.ssh.allowedSignersFile ~/.ssh/allowed_signers

# 验证签名
git log --show-signature -1
```

### C. GPG 签名

```bash
# 生成 GPG 密钥（交互式）
gpg --full-generate-key

# 查看 key id / 指纹
gpg --list-secret-keys --keyid-format=long

# 导出公钥并登记到 GitHub
gpg --armor --export <KEY_ID> > gpg-pubkey.asc
gh gpg-key add gpg-pubkey.asc --title "laptop"
gh gpg-key list

# Git 全局配置
git config --global user.signingkey <KEY_ID>
git config --global commit.gpgsign true
git config --global tag.gpgsign true

# 验证签名
git log --show-signature -1
```

### D. 测试提交

```bash
# 空提交并推送，在 GitHub 上检查 Verified 徽标
git commit --allow-empty -m "test: signed commit"
git push
```

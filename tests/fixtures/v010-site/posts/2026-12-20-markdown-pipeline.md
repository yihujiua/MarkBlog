+++
title = "Rust 里的 Markdown 渲染管线"
date = "2026-12-20"
description = "从 frontmatter 到 HTML，一次解析过程中的四个关键决策。"
tags = ["rust", "markdown"]
draft = false
+++

# 一条短到能读完的管线

`pulldown-cmark` 用的是**事件流（pull parser）**而不是一次性构造 AST[^ast]。解析器吐出 `Start(Heading)`、`Text`、`End(Heading)` 这样的事件，`html::push_html` 直接消费并写出字符串。中途想改标题、抽摘要、收集链接，只要插一层迭代器适配器即可。

## 四个决策点

- [x] frontmatter 用 `+++` 包 TOML，与正文分隔清晰
- [x] 只用 `Options` 打开需要的 CommonMark 扩展
- [x] 所有外部字符串统一过一次 HTML 转义
- [ ] 接入代码高亮（留给读者）

```rust
let mut opts = Options::empty();
opts.insert(Options::ENABLE_TABLES);
opts.insert(Options::ENABLE_FOOTNOTES);
opts.insert(Options::ENABLE_TASKLISTS);
let parser = Parser::new_ext(md, opts);
let mut out = String::new();
html::push_html(&mut out, parser);
```

## 为什么转义放在边界上

Markdown 渲染器会**原样保留** HTML 标签，这意味着正文里的 `<script>` 会直接进入页面。这里的取舍很清楚：要么相信作者（个人博客通常成立），要么在解析后过滤事件。重点不是选哪个，而是**知道这个决定发生在哪一层**——它是渲染策略，不是模板问题。

模板层同样只做一件事：`{{key}}` 替换。循环和分支在 Rust 里生成好 HTML 再注入，于是模板文件永远不需要学一门模板语言。

[^ast]: 无 AST 意味着零次中间树分配，长文渲染的内存占用几乎与输出长度线性相关。

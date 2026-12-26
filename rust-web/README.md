# F-Nav Rust/WASM UI

`rust-edgeone` 分支的活动前端，使用 Rust + Leptos CSR 编译为 WebAssembly。服务端继续复用仓库根目录 `functions/api/` 下的 EdgeOne Functions、KV 数据结构、鉴权 Token、分类解锁令牌和备份格式。

完整部署、环境变量、目录结构和发布流程见根目录 [README](../README.md)。

## 本地开发

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk --locked

cd rust-web
trunk serve --address 127.0.0.1 --port 5200
```

将 `/api/*` 代理到线上站点：

```bash
trunk serve \
  --address 127.0.0.1 \
  --port 5200 \
  --proxy-backend=https://fo.os.kg/
```

## 构建

在仓库根目录执行：

```bash
npm run build:rust
```

Trunk 的输出目录由 `Trunk.toml` 配置为 `../dist-rust`。构建后还会执行 `scripts/prepare-rust-dist.mjs`，复制公共图标、抽取内联 bootstrap，并注入内容哈希脚本。

EdgeOne 云端入口为：

```bash
npm run build:edgeone:rust
```

云端不重新编译 Rust，因此修改本目录后必须本地构建，并提交更新后的 `dist-rust/` 产物。

## 配置读取

Rust 端使用聚合配置接口：

```text
/api/storage?getConfig=true,ai,website,ui,search&readOnly=true
```

单独的 `getConfig=true` 只返回书签和分类，不返回 `configs`。站点名称与图标优先读取 `website.title`、`website.faviconUrl`，旧 `ai.websiteTitle`、`ai.faviconUrl` 仅作为兼容回退。

## CSP

WASM 需要在 `script-src` 中允许 `wasm-unsafe-eval`。安全头配置位于根目录 `edgeone.json`；构建后的 bootstrap 已抽成同源哈希脚本，不需要允许 `unsafe-inline`。

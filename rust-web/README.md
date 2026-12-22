# F-Nav Rust/WASM UI

这是 `rust-edgeone` 分支的前端重写目录，使用 Rust + Leptos CSR 编译为 WASM。现有 `functions/` 下的 EdgeOne API 函数继续保留，避免一次性改动 KV、鉴权、WebDAV、图标和上传等服务端契约。

## 本地开发

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk --locked

cd rust-web
trunk serve --address 127.0.0.1 --port 5200
```

如需把 `/api/*` 代理到线上或本地 Functions：

```bash
trunk serve --proxy-backend=https://fo.os.kg/
```

## 生产构建

```bash
cd rust-web
trunk build --release
```

产物输出到仓库根目录的 `dist-rust/`。EdgeOne 构建入口为：

```bash
node scripts/build-rust-edgeone.mjs
```

EdgeOne 云端构建不再安装 Rust/Trunk，而是校验并使用仓库中已提交的 `dist-rust/` 产物，然后复制 EdgeOne Functions。`build:rust` 还会把 Trunk 生成的内联 module bootstrap 抽成同源哈希文件，以兼容严格 CSP。修改 Rust 代码后，需要在本地重新执行生产构建，并把更新后的 `dist-rust/` 文件一起提交：

```bash
pnpm run build:rust
git add dist-rust
```

## 已打通的最小闭环

- 读取 `cloudnav_data_cache` 本地缓存，并补齐 `common` 分类、回收无效分类书签。
- 通过 `/api/storage?checkAuth=true` 检查登录状态。
- 通过 `/api/storage?getConfig=true&readOnly=true` 读取云端书签和分类，并携带分类解锁 token。
- 密码 + TOTP 登录，token 仍存入 `cloudnav_auth_token`。
- 分类筛选、标题/URL/描述搜索。
- 新增、编辑、删除书签；先写本地缓存，登录后以整快照 `POST /api/storage` 同步。
- 移动端窄屏分类横向滚动、搜索框换行和双列书签布局。

## 尚未迁移的模块

当前版本是可部署的 Rust 纵向切片，还没有达到原 React 版的完整功能面。后续应按以下顺序迁移：

1. 分类新增、编辑、排序、层级、密码和图标。
2. 拖拽排序、置顶、权重和视图模式。
3. 设置中心、搜索引擎、天气/Ticker、AI、网站配置。
4. JSON/HTML 导入导出、加密备份、WebDAV。
5. 图标抓取、上传、Blob/R2 地址和 favicon 缓存。
6. 浏览器扩展、调试页和高级同步冲突处理。

迁移期间继续复用原有 `/api/*` 数据结构、KV key、token 和加密格式，不修改已有备份格式。

## EdgeOne CSP

WASM 需要在 `script-src` 中允许 `wasm-unsafe-eval`。根目录 `edgeone.json` 已加入该指令；其余安全头保持不变。

# F-Nav · Rust/WASM 个人导航

> 当前说明对应 `rust-edgeone` 分支。前端使用 **Rust + Leptos CSR + WebAssembly** 渐进重写，线上部署目标为 EdgeOne Pages / EdgeOne Makers；`functions/api/` 下的 EdgeOne Functions、KV 数据结构和鉴权契约继续复用。

![F-Nav 预览](screenshots/preview.png)

## 功能概览

- 书签新增、编辑、删除、搜索、置顶与分类筛选。
- 多级分类、子分类页签、分类排序、分类密码和私人书签。
- List 长方形卡片 / Card 正方形图标卡片视图，以及卡片切换过渡动画。
- PC、平板和手机窄屏适配；移动端分类使用抽屉导航。
- 分类预设图标、图片 URL、`data:image/*` 和图片上传。
- 站点名称、站点图标、主题、子分类排布和默认搜索引擎等设置同步。
- 管理员密码、TOTP、恢复码、单设备/扩展会话隔离。
- JSON/HTML 数据导入导出、加密备份、WebDAV、浏览器扩展等能力继续通过原有 `/api/*` 接口接入。

## 技术栈

| 层 | 技术 |
| --- | --- |
| Rust UI | Rust 2021、Leptos 0.8 CSR、wasm-bindgen、web-sys、js-sys |
| 构建 | Trunk、Cargo release（`opt-level="z"` + LTO） |
| 静态产物 | 仓库根目录 `dist-rust/` |
| 服务端 | EdgeOne Functions（JavaScript） |
| 存储 | EdgeOne KV；图标/上传使用 EdgeOne Blob，兼容 Cloudflare R2 分支 |
| 浏览器扩展 | 复用现有扩展与 Token 登录接口 |

> 仓库中的 `src/`、`components/`、`hooks/` 等目录是旧 React 版源码，保留用于对照交互和接口实现。**`rust-edgeone` 分支的线上构建入口不是 `vite build`，而是 Rust/WASM 构建脚本。**

## 目录结构

```text
.
├── rust-web/                    # Rust + Leptos 前端源码
│   ├── src/
│   │   ├── app.rs               # 主要页面、状态、设置与交互
│   │   ├── api.rs               # /api/storage、登录、上传等请求
│   │   ├── types.rs             # 前后端共享数据结构
│   │   └── features/            # 备份、扩展、安全设置等模块
│   ├── styles.css               # Rust 版全部样式
│   ├── index.html
│   ├── Cargo.toml
│   └── Trunk.toml                # 构建产物输出到 ../dist-rust
├── dist-rust/                   # Rust 构建产物（已提交，EdgeOne 直接使用）
├── functions/api/               # EdgeOne Functions
├── scripts/
│   ├── prepare-rust-dist.mjs    # 抽取内联 bootstrap、注入哈希脚本和静态图标
│   ├── build-rust-edgeone.mjs   # EdgeOne 云端构建入口
│   └── prepare-edgeone.mjs      # 复制 functions/ 到 cloud-functions/
├── public/                      # favicon、PWA 图标等公共静态资源
├── edgeone.json                 # EdgeOne 构建目录、函数目录和安全响应头
└── package.json
```

## 本地开发

### 1. 安装 Rust/WASM 工具链

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
```

### 2. 启动 Rust 开发服务器

```bash
cd rust-web
trunk serve --address 127.0.0.1 --port 5200
```

如果需要把 `/api/*` 代理到线上站点：

```bash
cd rust-web
trunk serve \
  --address 127.0.0.1 \
  --port 5200 \
  --proxy-backend=https://fo.os.kg/
```

### 3. 编译检查

```bash
cd rust-web
cargo check --target wasm32-unknown-unknown
```

## 生产构建

在仓库根目录执行：

```bash
npm install
npm run build:rust
```

该命令会：

1. 在 `rust-web/` 中执行 `trunk build --release`。
2. 将 WASM、JS 和 CSS 输出到根目录 `dist-rust/`。
3. 执行 `scripts/prepare-rust-dist.mjs`：
   - 复制 `favicon.ico`、PWA 图标和 manifest；
   - 将 Trunk 内联 module bootstrap 抽成带内容哈希的同源 JS 文件；
   - 注入 boot watchdog 和布局动画脚本；
   - 保持严格 CSP 下不需要 `unsafe-inline` 脚本。

也可以直接运行 EdgeOne 构建入口：

```bash
npm run build:edgeone:rust
```

它会校验 `dist-rust/` 中是否存在 `index.html` 和 `.wasm` 文件，然后准备 `dist-rust/` 与 `cloud-functions/`。

> **重要：** EdgeOne 云端构建镜像不保证可安装 Rust/Trunk，因此修改 `rust-web/` 后，必须在本地重新执行 `npm run build:rust`，并把更新后的 `dist-rust/` 哈希文件、`index.html`、WASM 和 CSS 一起提交。不要只提交 Rust 源码而遗漏构建产物。

## EdgeOne 部署

在 EdgeOne 控制台连接 GitHub 仓库并选择 `rust-edgeone` 分支，构建配置如下：

| 配置项 | 值 |
| --- | --- |
| 安装命令 | `pnpm install`（或 `npm install`） |
| 构建命令 | `node scripts/build-rust-edgeone.mjs` |
| 输出目录 | `dist-rust` |
| Functions 目录 | `functions` |
| Node 版本 | `22.11.0` |

`edgeone.json` 已包含上述配置和安全响应头。构建脚本还会把 `functions/` 复制为 EdgeOne Makers 使用的 `cloud-functions/`，该目录是生成产物，不需要手动编辑。

### KV 绑定

在 EdgeOne 项目中创建 KV 命名空间，并绑定为：

```text
CLOUDNAV_KV
```

主要 KV 结构：

- `links:{category_id}`：分类书签。
- `cate_config`：分类配置。
- `config:{section}`：按段存储的站点配置，例如 `config:website`、`config:ui`、`config:search`、`config:ai`。
- `favicon:*`：图标缓存。
- 认证 Token、分类解锁 Token、TOTP 密钥等安全键。

### 环境变量

| 变量 | 必填 | 说明 |
| --- | --- | --- |
| `PASSWORD` | 是 | 管理员密码；未设置时站点以公开只读模式运行。 |
| `CATEGORY_UNLOCK_SECRET` | 否 | 分类解锁 HMAC 令牌密钥；未设置时回退使用 `PASSWORD`。 |
| `ALLOWED_ORIGIN` | 否 | 允许跨源访问的 Origin，多个用逗号分隔，必须带协议；默认仅同源。 |
| `ALLOWED_EXTENSION_IDS` | 否 | 允许访问 API 的浏览器扩展 ID；多个用逗号分隔。设为 `*`、`off` 或 `all` 会临时放行所有扩展，仅建议调试时使用。 |
| `UPLOAD_PLATFORM` | 否 | 非 EdgeOne 环境使用对象存储时可设为 `cloudflare`。 |
| `CLOUDNAV_R2` | 否 | Cloudflare R2 绑定名；EdgeOne 环境使用平台 Blob。 |

图标上传和抓取缓存在 EdgeOne 下使用 Pages Blob，首次调用时自动创建存储，不需要额外配置 R2。

## 配置同步约定

Rust 端通过聚合接口读取公开配置：

```text
GET /api/storage?getConfig=true,ai,website,ui,search&readOnly=true
```

注意：单独的 `getConfig=true` 在当前 Functions 中只返回 `links` 和 `categories`，不会返回 `configs`；需要配置时必须走逗号分隔的聚合配置路径。匿名请求会由服务端剔除敏感的 `ai` 配置段。

站点名称和图标使用 `website` 配置段：

```json
{
  "title": "F-Nav",
  "faviconUrl": "data:image/png;base64,..."
}
```

- `website.title` 为空字符串表示恢复默认名称 `F-Nav`。
- `website.faviconUrl` 为空字符串表示恢复默认图标。
- 旧 React 配置中的 `ai.websiteTitle`、`ai.navigationName` 和 `ai.faviconUrl` 仅作为兼容回退；新逻辑优先读取 `website`。

管理员登录 Token 保存在浏览器 `localStorage` 的 `cloudnav_auth_token` 中，请求时使用：

```http
Authorization: Bearer <token>
```

## 发布检查清单

1. 修改 `rust-web/src/` 或 `rust-web/styles.css`。
2. 执行 `cargo check --target wasm32-unknown-unknown`。
3. 执行 `npm run build:rust`。
4. 在桌面宽度和手机窄屏（建议 390px）下检查布局、弹窗、表单和滚动。
5. 涉及云端数据时，使用无旧本地缓存的新会话或清空对应站点存储验证，避免把 `localStorage` 回显误判为跨设备同步。
6. 提交源码与 `dist-rust/` 中新增、修改、删除的哈希产物。
7. 推送 `rust-edgeone` 后，在 EdgeOne 确认部署提交版本，再进行线上验收。

## 浏览器扩展

扩展服务地址填写当前站点 Origin，例如：

```text
https://fo.os.kg
```

扩展使用独立登录会话，与网页登录态隔离。若浏览器拦截扩展跨源请求，请在 EdgeOne 环境变量中配置 `ALLOWED_EXTENSION_IDS`。

## 安全说明

- 书签、分类和配置写接口需要管理员 Token。
- 分类密码校验后签发短期 HMAC 解锁令牌，服务端不信任前端传入的“已解锁”状态。
- `ai` 配置段包含 API Key 等敏感信息，匿名读取时会被剔除。
- 图标上传限制 MIME、大小和图片内容；SVG 使用独立 CSP sandbox 响应。
- Rust/WASM 的 CSP 已允许 `script-src 'self' 'wasm-unsafe-eval'`，不要为了开发方便直接放宽为 `unsafe-eval` 或 `unsafe-inline`。

## 致谢与许可

本项目基于 [eallion/favorite](https://github.com/eallion/favorite) 二次定制，并参考 [CloudNav-abcd](https://github.com/aabacada/CloudNav-abcd)。

代码许可见仓库内 LICENSE 与原项目声明。

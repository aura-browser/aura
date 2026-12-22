# 架构

Aura 由 **三个独立组件仓库** 与 **一个组合仓库（umbrella）** 组成，上游 TypeLua 仍是独立仓库（只新增一个桥接命令）。没有 V8/QuickJS/WebKit/Chromium 代码，没有 HTML 解析器或 CSS 引擎，也不支持 JavaScript。

```text
                       ┌────────────────────────── 本组合仓库 (umbrella) ──────────────────────────┐
                       │  crates/aura-ui  (bin: aura)        crates/aura-demo (服务器)            │
                       │  Vintage 1999 档案馆外壳 · 查找/切换器 /api/* + site/ 静态 AuraUI           │
                       │  PageHost: impl AuiHost ──┐         scripts/make_site_art.py             │
                       └───────────────────────────┼──────────────────────────────────────────────┘
                                                   │ AuiHost 契约（图片/回调/链接）
        ┌──────────────────────────────────────────┼──────────────────────────────────────────┐
        │  repos/aui — AuraUI 渲染引擎              ▼                                          │
        │  crates/aura-aui        语法前端: AST/解析/代码生成/组件 schema/主题令牌/Widget 类型     │
        │  crates/aura-aui-render 约束布局 · egui 绘制与交互 · 滚动/文本编辑/图片纹理 · 图标/字体  │
        └─────────────────────────────────────────────────────────────────────────────────────┘
                 ▲ 依赖 aura-aui                                ▲ 依赖 aura-aui
        ┌────────┴───────────────────────────┐    ┌─────────────┴───────────────────────────────┐
        │  repos/logic — TypeLua 逻辑引擎     │    │  repos/browser — 浏览器引擎与网络层          │
        │  crates/aura-tlua   FFI → Go 桥     │    │  crates/aura-browser  状态机/动作队列/线程池  │
        │  crates/aura-logic  TypeLua→Lua、   │───▶│                       内置 aura:// 页面/持久化│
        │                     Lua 5.4 沙箱、   │    │  crates/aura-net      HTTP(S)/DNS 固定/CORS/ │
        │                     Widget 校验、    │    │                       SSRF/Cookie/图片解码    │
        │                     HostAction 队列  │    └──────────────────────────────────────────────┘
        └────────┬───────────────────────────┘
                 │ vendor/tlua/libtlua.a（静态链接）
        ┌────────▼───────────────────────────┐
        │  repos/TypeLua — 上游 TypeLua 仓库  │
        │  cmd/aura-tlua-bridge/main.go      │
        └────────────────────────────────────┘
```

各仓库的详细文档：

- [aui README](https://github.com/aura-browser/aui#readme) 与 [AuraUI 语言文档](https://github.com/aura-browser/aui/blob/main/docs/aui-language.md)
- [logic README](https://github.com/aura-browser/logic#readme) 与 [TypeLua 脚本与 API](https://github.com/aura-browser/logic/blob/main/docs/scripting.md)
- [browser README](https://github.com/aura-browser/browser#readme) 与 [浏览器引擎架构](https://github.com/aura-browser/browser/blob/main/docs/architecture.md)

## 1. 仓库边界与依赖方向

- **`repos/aui`** 不依赖浏览器或脚本引擎。`aura-aui-render` 只通过 `AuiHost` trait 与宿主交互：

  ```rust
  pub trait AuiHost {
      fn lookup_image(&mut self, src: &str) -> ImageInfo;
      fn image_state(&mut self, key: &str) -> HostImage;
      fn invoke_callback(&mut self, widget_id: u64, prop: &str, args: &[CallbackArg], gesture: bool) -> bool;
      fn activate_link(&mut self, href: &str, new_tab: bool) -> bool;
  }
  ```

  因此它可以被任何宿主嵌入（组合仓库的外壳、测试、其他应用）。

- **`repos/logic`** 依赖 `aui` 的 `aura-aui`（前端 + Widget 契约 + 主题令牌），不依赖浏览器引擎、网络或 egui。它产出经过校验的 `WidgetNode` 树与 `HostAction` 副作用队列。TypeLua 编译器通过 `aura-tlua` 进程内 FFI 调用静态链接的 Go c-archive；Go 桥本身提交在 TypeLua 仓库的 `cmd/aura-tlua-bridge`。

- **`repos/browser`** 依赖 `aui`（`WidgetNode` 类型）与 `logic`（`PageRuntime`、`HostAction`），不依赖 UI 外壳。它负责浏览器状态、网络、线程池、内置页面与持久化；渲染与交互完全交给外部宿主。

- **组合仓库** 只包含 `crates/aura-ui`（Vintage 1999 档案馆风格外壳 + `impl AuiHost for PageHost`）与 `crates/aura-demo`（演示服务器），以及 `site/`、`examples/`、`scripts/`、文档与 `repos/*` submodules。根 `Cargo.toml` 的 `exclude = ["repos"]` 让三个组件仓库保持各自独立的 workspace 与 `Cargo.lock`，同时以 path dependency 被组合构建读取。

依赖关系是单向的：`aui ← logic ← browser ← aura-ui`；`TypeLua` 只被 `logic` 的构建脚本读取并静态链接。

## 2. 编译管线（AuraUI → TypeLua → Lua）

1. **AuraUI 前端**（`aura-aui`）：
   - 递归下降解析 `.aui`：参数（位置/命名）、字面量（字符串/插值/原始三引号/数字/颜色/标识符/列表/`@(expr)`）、组件（29 个）与 `If`/`ForEach`、`script { ... }`；Lua 片段用词法感知的平衡扫描器截取。
   - 降级为单个 TypeLua chunk：`__aui_render()` 通过 `__aui_node(tag, props, children)` 构造树，保留 `line_map`（生成 Lua 行 → `.aui` 行）。
   - 静态结构校验：根必须是 `Page`、组件/属性是否存在、重复属性、叶子组件不能有子项、`Positioned`/`Expanded` 位置等。
2. **TypeLua 编译器**（`aura-tlua` → `repos/TypeLua`）：通过 C ABI 调用 Go 桥；桥注入 `browser`/`theme`/`json`/`__aui_node` 环境声明（`aura.d.tl`），执行 `LoadSources` → 类型检查 → 类型擦除 → 输出 Lua 5.4。诊断（`TLxxxx`）按 `line_map` 映射回 `.aui` 行号。Rust 侧按内容哈希做有界缓存（96 条）。
3. **逻辑引擎**（`aura-logic::compile_document`）合并前端与 TypeLua 诊断，返回 `CompiledPage { lua, tlua_source }` 或 `PageDiag`。

## 3. 沙箱 VM 与 Widget 校验（`aura-logic`）

- 每个页面一个 `PageRuntime`：独立 Lua 5.4（`mlua` vendored），`Lua::new_with(STRING | TABLE | MATH | UTF8 | COROUTINE)`，48 MiB 内存上限。
- 删除 `io/os/debug/package`、`load/loadfile/dofile/require/collectgarbage/string.dump`；`print` 静默。
- 所有入口（加载/onLoad/渲染/回调/定时器/fetch 回调）使用墙钟预算，指令 hook + 协程 hook + `pcall`/`xpcall`/`coroutine.resume`/`coroutine.wrap` 包装层阻止预算错误被吞掉（含 `__close` 元方法绕过）。
- 脚本的写操作只进入 `HostAction` 队列；`browser.internal.*` 仅对内置页安装。
- Lua 返回的树在 Rust 侧逐节点校验并转换为 `aura_aui::widget::WidgetNode`：属性名/类型/范围/枚举/图标白名单/颜色、节点数 ≤ 5000、深度 ≤ 48、单节点子项 ≤ 2000、总文本 ≤ 700 KB；函数属性注册为不透明 `CallbackRef`，失败渲染会回滚新回调。

安全细节与绕过测试索引见 [docs/security.md](security.md)。

## 4. 浏览器引擎与网络层（`aura-browser`、`aura-net`）

- **状态模型**：`Browser` 持有 Space（各自标签列表与激活标签）、Tab（标题/URL/状态/每标签导航栈 ≤200）、全局历史（≤2000）、书签（≤1000）、按 origin 隔离的站点存储（≤100 个 origin，每 origin ≤128 键 / 256 KiB）、设置与内存中的网络会话。每个标签最多一个活跃 `PageRuntime`。
- **加载管道**：`navigate` → 递增 `generation` 使旧请求/回调失效 → 内置页同步编译渲染，远程页交给 6 线程有界工作池 → 仅接受 `application/aui`（UTF-8，≤2 MiB）→ `compile_document` → `PageRuntime` 执行 + 渲染 → `Ready` 或可恢复错误页。
- **动作队列**：脚本产生的 `HostAction` 标记来源标签/`generation`，由 `settle()` 在 Lua 返回后应用（导航/打开标签/后退/标题/fetch/存储/toast/内部管理动作）；陈旧动作被丢弃；弹窗需用户手势回调。
- **图片**：工作线程抓取并解码，按 URL 缓存（≤48 项、RGBA 总量 ≤96 MiB、`images_version` 驱动重新布局）；渲染器经 `AuiHost` 取得像素。
- **网络策略**：仅 `http/https`、逐跳重定向校验、DNS 解析后校验并 `resolve_to_addrs` 固定、禁用系统代理、公网来源禁止访问私有/回环/链路本地等网段、CORS 全流程、跨源不带 Cookie、Cookie 仅内存、硬性响应上限与图片解码限制。
- **持久化**：`state.json` 读取白名单清洗，写入用临时文件 + `sync_all` + `rename` 原子替换（0700/0600）；`--private` 完全不触碰磁盘。

细节见 [浏览器引擎架构](https://github.com/aura-browser/browser/blob/main/docs/architecture.md)。

### 4.1 企业策略与网络守卫（`policy.rs` + `aura-net` guard）

- 浏览器启动时按 `AURA_POLICY_FILE` → `<profile>/policy.json` → `/etc/aura/policy.json` 读取严格 JSON 策略（`deny_unknown_fields`、≤128 KiB、常规文件、拒绝符号链接、主机模式/枚举/主页校验）；桌面外壳对错误 fail-closed，`Browser::new_with_policy` 供嵌入方与测试显式传入。
- 策略在 `begin_load`（导航）、`handle_fetch_action`（脚本 fetch）、`image_for`（图片）与设置 setter 中执行；强制外观/氛围/主页在恢复会话后覆盖并锁定。
- worker 线程通过 `Arc<Policy>` 对 `Net::fetch_document_guarded` / `fetch_api_guarded` / `fetch_image_guarded` 传入 `UrlGuard`，在连接前检查初始 URL 与每一跳重定向；`PageContext::is_mixed_content` 在 HTTPS 页请求 HTTP 资源时直接拒绝。
- 策略快照（`managed`、`policySummary`、`locks`）经 `InternalData` 传到内置 Settings 页，页面显示受管横幅并禁用锁定控件。
- 其他企业/安全特性：地址栏 Punycode 警示；`Ctrl+P` 快速切换器；`Ctrl+Shift+T` 重新打开关闭标签（会话栈 ≤20）；历史逐条删除（`RemoveHistory` 内部动作）。

## 5. 桌面外壳（本仓库 `crates/aura-ui`）

- **主题/样式**：`ChromeTheme::new_styled` / `LayoutTheme::new_styled` 由 `ThemeTokens::for_style(theme, UiStyle, RegionStyle)` 生成；默认是 **Light × Vintage 1999**（`UiStyle::default() == Vintage`），即墨绿阅览桌 + 深墨绿悬浮账本侧栏 + 羊皮纸手稿页面；暗色模式为深夜墨绿 + 羊皮纸文字与黄铜细线。`UiStyle` 支持 `Vintage` / `Material` / `Glass`；`RegionStyle`（和風 / Classic / 新中式 / British）用于 Material/Glass 调色板，Vintage 始终使用专属档案色（纸面 `#EFE4CC`、墨色 `#20261F`、朱砂 `#A43A28`、黄铜 `#AD8647`，暗色对应 `#111917` / `#EFE4CC` / `#D15E43` / `#CBA35E`）。外壳的 `paint_canvas_backdrop`、`paint_brand_orb`、`paint_panel`、`sidebar_theme`（为亮色 Vintage 侧栏提供暗色调色板克隆）与渲染器的 `motifs.rs`（`paint_glass_rim`、`paint_rounded_gradient`、`paint_soft_glow`、`paint_watermark`、`paint_archive_frame`、`paint_paper_grain`）共同实现纸面、玻璃、票券面板、双线框/四角菱形、星盘/半调/卷须水印与纤维颗粒；`apply_style` 同步映射 egui `Visuals`。主题/设计语言/地域切换时引擎更新所有 VM 的 `theme` 并重渲染，外壳重建 `ChromeTheme` 并跳过一次页面布局重建，等字体/主题稳定后再构建缓存（避免 egui 字形图集失效）。
- **主区域**：`CentralPanel` 填充；深墨绿画布底色 + 黄铜/朱砂/铜绿柔光、星图刻度网格、尘埃与旧化颗粒；286 px 悬浮账本侧栏（Vintage 下向内缩进 10px 露出画布，黄铜双线框 + 水印）或 64 px 折叠轨道；主区 = 纸面票券工具栏（返回/前进/刷新 + 衬线地址票券 + 方形星标票券）+ 羊皮纸页面卡片（双线边框、四角黄铜菱形、旧化暗角、水渍级粒度纸纤维、水印与圆角遮罩）；长页顶部以黄铜细线显示阅读进度，滚动条为极细黄铜线。
- **Vintage 控件语言**（`page.rs`）：按钮为矩形凸版（primary 朱砂 + 内嵌细线 + 上/下高光阴影，secondary/outline/soft 纸面与朱砂描边）；输入框为票券式双线、焦点朱砂描边 + 柔光；开关为矩形墨绿/朱砂轨道 + 米色旋钮；复选框方形；进度条为带刻度量规 + 朱砂/黄铜渐变填充与刻度指针；Badge/Chip 为方形印章，按钮/标签使用 Cinzel 大写体；分隔线为黄铜细线 + 中央菱形；代码块为墨绿墨块 + 黄铜内框 + 左上朱砂书签条；卡片 `Card` 使用小圆角（`card_radius` 2–10px）、纸面渐变、纤维颗粒、双线内框与四角菱形。
- **生产力与安全 UX**：`Ctrl+F` 页内查找（`find_widgets` + 高亮/当前匹配朱砂描边 + `reveal_widget` 滚动定位，切换标签/URL 自动关闭）；`Ctrl+P` 快速切换器（全屏模态遮罩、相关度排序的 10 项上限、标签/空间/页面/动作，策略锁定动作自动隐藏）；`Ctrl+/`/`F1` 快捷键手册；地址栏建议 `↑/↓/Enter`；`--private` 显示 PRIVATE 印章与标题后缀；`F11` 全屏；Punycode 警示；History 逐条删除。
- **页面缓存**：`PageCache { tab_id, epoch, dark, images_version, viewport, tree, layout }`；任一键变化才通过 `build_page_cache(ctx, &mut PageHost, ...)` 重新布局。`PageHost` 将 `lookup_image/image_state/invoke_callback/activate_link` 转给 `Browser`。
- **交互**：`draw_page` 的点击/输入/切换通过 widget id 回调 `invoke_callback_by_id`，总能命中最新树；滚动偏移按滚动节点 id 存在 `PageState`；`TextField` 用 egui 原生编辑控件（IME/选择/密码模式），Enter 保持焦点。图片经 `ImageEntry::Loaded(Arc<DecodedImage>)` 的共享 RGBA 上传纹理（最近 72 个，`cover`/`contain`/`fill` + 圆角）。
- **错误/加载页面**：原生绘制在卡片内；错误类型着色、衬线标题、编译诊断代码块（最多 6 条），按情况显示 Try again / Go back / Start page。
- **地址栏**：非编辑态隐藏 `http(s)://` 前缀但内置页显示完整 `aura://...`，安全图标区分 `aura://`/HTTPS/HTTP/Punycode；点击/`Ctrl+L`/`Ctrl+K` 进入编辑并全选，输入时在下方浮出书签/历史建议（最多 6 条）与搜索/打开行（Vintage 纸面双线面板 + 墨绿选中行）；支持 `↑/↓` 键盘选择、点击直接导航、Enter 打开选中项或提交、Esc 取消。
- **Space 弹窗 / Toast**：`Area` 前景层；Vintage 下弹窗使用侧栏同款墨绿面板（羊皮纸文字、黄铜边框、选中行深青绿 + 黄铜线），包含颜色徽章、名称、标签数、勾选与 New space（最多 12 个 Space）；Toast 底部居中的墨绿票券（黄铜边框、朱砂菱形、衬线文字），淡入淡出、最多 3 条。
- **氛围引擎（`ambient.rs`）**：读取设备本地时钟与设置中的 `ambient` / `weather`，按 `Mood`（黎明/白天/黄昏/夜晚权重）和天气绘制。Vintage：Archive Dust 金色尘埃上浮、暖灯扫光、带轨道环的日/月与星盘刻度，暗色雨夜的雨丝/水珠/滑落水滴、雪天散景、流云与薄雾；页面卡片边缘叠加极轻金色尘埃、暖光与雨雾/雪景。Material/Glass：和風晴日飘落少量五瓣樱花瓣。所有粒子由确定性哈希动画驱动、无状态且平滑循环；不联网、不读位置。环境关闭时跳过动画与重绘调度。
- **重绘调度**：仅在忙碌、图片版本变化、toast、Spinner、下一个定时器到期或氛围动画需要下一帧（雨/雪 33ms、云/雾 55ms、晴夜 110ms、晴昼 240ms）时 `request_repaint_after`，否则空闲不重绘。
- **纸面、档案与玻璃**：Vintage 页面为羊皮纸底（`EFE4CC`）叠加纸面渐变、旧化暗角、纸纤维颗粒、星盘/罗盘/星图/半调/新艺术卷须水印与纸边黄铜内框；卡片为浅色纸面渐变 + 纤维颗粒 + 双线内框/四角菱形；暗色为墨绿黑板 + 黄铜线 + 星图。Material 页面以干净的色调纸面为主，仅保留地域水印（和風为五瓣樱花、青海波、粉日与圆相；新中式为月洞窗/祥云/印章；British 为细格纹与双线框）；Glass 页面背景以半透明填充，使天气/昼夜氛围透过整页与卡片，侧栏/工具栏/弹窗与卡片使用玻璃高光边缘、圆角渐变、平滑径向光晕与柔和分层阴影。
- **字体/图标**：捆绑 Plus Jakarta Sans 5 字重 + Instrument Serif + **Cormorant Garamond**（SemiBold/Bold/Medium Italic，数字映射为等高 `.lf` 字形）+ **Cinzel**（SemiBold/Bold 铭文大写）+ Liberation Serif（英国地域衬线），均 SIL OFL 1.1（`repos/aui/assets/fonts/`），系统 CJK 回退；**46 个** 24×24 手绘矢量图标（新增 `play`, `pause`, `rotate`, `eye-off`, `keyboard`），无图标字体/网络资源。

## 6. 演示站点与示例

- `crates/aura-demo`：小型本地 HTTP 服务器（默认 `127.0.0.1:8787`），提供 `site/` 下的 `.aui`（干净 URL 如 `/notes` → `notes.aui`）、JSON API（`/api/plants.json`、`/api/echo`、`/api/health`）与自定义 `404.aui`；限制路径穿越、符号链接逃逸、请求大小。
- 内置页面（`repos/browser/crates/aura-browser/src/pages/*.aui`）：New Tab（档案馆报头 + Marginalia 副刊卡）、Focus、History、Bookmarks、Settings、Guide、Search。
- 示例（`examples/`）：`counter.aui`、`fetch.aui`、`tour.aui`。

## 7. 测试与组合验证

每个仓库独立测试，组合仓库再测站点与示例：

```bash
(cd repos/aui && cargo test)       # 28
(cd repos/logic && cargo test)     # 37
(cd repos/browser && cargo test)   # 61
cargo test --workspace             # 5（3 个氛围/时钟单元测试 + demo 站点 4 页 + 3 个示例编译/加载/渲染）
```

各组件的关键安全测试见 [docs/security.md](security.md)。UI 在外壳层通过 Xvfb + 软件 OpenGL + `xdotool` 实际驱动并截图（`docs/screenshots/`）。

# Aura

**一个从 0 到 1 用 Rust 实现的浏览器：Arc 风格的清新界面，不运行 JavaScript，不渲染 HTML/CSS —— 页面的界面用全新的声明式语言 AuraUI 描述，逻辑用 TypeLua 编写。**

> Aura 不包含 V8、不包含 JS 引擎，也不解析任何 HTML/CSS。  
> 它只渲染 `application/aui` 文档：Flutter 风格的控件树 + TypeLua 脚本。TypeLua 由真正的 TypeLua 编译器（Go 实现）在进程内完成类型擦除，随后运行在沙箱化的 Lua 5.4 虚拟机中。

![New Tab · 和風 Sakura 默认主题](docs/screenshots/newtab-sakura.png)

| 暗色 · 和風 Sakura | Liquid Glass · 雨 |
| --- | --- |
| ![New Tab dark](docs/screenshots/newtab-sakura-dark.png) | ![Liquid Glass rain](docs/screenshots/ambient-rain-glass.png) |

| The Garden · 暗色 | 新中式 · Material |
| --- | --- |
| ![The Garden dark](docs/screenshots/garden-dark.png) | ![Chinese Material](docs/screenshots/design-chinese-material.png) |

| Field Notes（TypeLua 状态 + 存储） | Plant Explorer（异步 fetch + JSON） |
| --- | --- |
| ![Notes](docs/screenshots/notes-light.png) | ![Explore](docs/screenshots/explore-light.png) |

| 设置 · 和風 Sakura | 设置 · 暗色 |
| --- | --- |
| ![Settings](docs/screenshots/settings-sakura.png) | ![Settings dark](docs/screenshots/settings-dark.png) |

---

## 目录

- [仓库组成](#仓库组成)
- [亮点](#亮点)
- [设计语言与氛围](#设计语言与氛围)
- [快速开始](#快速开始)
- [演示站点 The Garden](#演示站点-the-garden)
- [AuraUI 语言](#auraui-语言)
- [TypeLua 脚本环境](#typelua-脚本环境)
- [浏览器外壳与快捷键](#浏览器外壳与快捷键)
- [架构](#架构)
- [安全模型](#安全模型)
- [持久化与隐私](#持久化与隐私)
- [测试](#测试)
- [项目结构](#项目结构)
- [设计边界与已知限制](#设计边界与已知限制)
- [致谢与许可](#致谢与许可)

---

## 仓库组成

Aura 被拆分为 **3 个独立组件仓库**（各自可独立构建与测试），外加 **1 个组合仓库（本仓库）**；上游 TypeLua 本身也是独立仓库，只增加了一个桥接命令：

| 仓库（本仓库中的位置） | 内容 | 测试数 |
| --- | --- | --- |
| **aui** — AuraUI 渲染引擎（`repos/aui/`） | `crates/aura-aui`：AuraUI 语法前端（AST/解析/代码生成/组件 schema/主题令牌/设计语言与地域调色板）；`crates/aura-aui-render`：约束布局、egui 绘制与交互、图片/文本编辑、41 个矢量图标、捆绑字体、玻璃/地域装饰模块 | 26 |
| **logic** — TypeLua 逻辑引擎（`repos/logic/`） | `crates/aura-tlua`：TypeLua Go 编译器 FFI 桥与缓存；`crates/aura-logic`：TypeLua→Lua 编译、Lua 5.4 沙箱、预算护栏、`browser.*` API、Widget 校验、`HostAction` 队列 | 35 |
| **browser** — 浏览器引擎与网络层（`repos/browser/`） | `crates/aura-browser`：Space/标签/历史/书签/存储、设计语言/地域/氛围设置、**企业策略引擎**、工作线程池、内置页面、原子持久化；`crates/aura-net`：HTTP(S)、DNS 固定、CORS、SSRF 防护、**混合内容拦截**、**UrlGuard 策略守卫**、Cookie、图片解码 | 59 |
| **TypeLua**（`repos/TypeLua/`） | 上游 TypeLua 编译器仓库 + 新增的 `cmd/aura-tlua-bridge`（Go c-archive 桥，已提交在其 `main` 分支） | 上游 |
| **本组合仓库**（umbrella） | `crates/aura-ui`（Arc 风格桌面外壳，binary `aura`）、`crates/aura-demo`（演示站点服务器）、`site/`、`examples/`、文档与截图；`repos/*` 用 git submodule 固定各组件提交 | 5 |

组件之间只通过窄接口交互：`aura-aui-render` 定义 [`AuiHost`](https://github.com/aura-browser/aui/blob/main/crates/aura-aui-render/src/host.rs) trait（宿主提供图片、回调、链接点击），`aura-logic` 产出经过校验的 `WidgetNode` 与 `HostAction` 队列，`aura-browser` 消费它们并由组合仓库的外壳渲染。各组件仓库的文档：

- AuraUI 渲染引擎：[aui README](https://github.com/aura-browser/aui#readme)、[AuraUI 语言文档](https://github.com/aura-browser/aui/blob/main/docs/aui-language.md)
- TypeLua 逻辑引擎：[logic README](https://github.com/aura-browser/logic#readme)、[TypeLua 脚本与 API](https://github.com/aura-browser/logic/blob/main/docs/scripting.md)
- 浏览器引擎与网络层：[browser README](https://github.com/aura-browser/browser#readme)、[引擎架构](https://github.com/aura-browser/browser/blob/main/docs/architecture.md)

---

## 亮点

- **和風 Sakura · 日式少女心默认配色**：以淡粉樱色、奶油纸面、薰衣草霞光与玫瑰墨色为默认外观（Material 3 × 和風），配以五瓣樱花、轻青海波、柔粉朝日与细腻的衬线标题；界面干净、留白克制，不使用墨绿色作为默认色。仍可随时切换到 Classic（鼠尾草与暖纸）、新中式或 British。
- **双设计语言 × 四地域审美（设置中自由切换）**：
  - **Material 3**（Google / Android）：色调表面、胶囊按钮/输入框/导航指示器、平面层级、圆形图标按钮、低阴影与 Material You 柔和色块。
  - **Liquid Glass**（Apple 液态玻璃）：悬浮半透明玻璃侧栏/工具栏/弹窗/卡片、平滑网格渐变与高光边缘、柔和光晕与深度阴影、玻璃质感的开关/按钮/输入框。
  - **地域审美**：**和風 · 淡粉桜（默认）**（淡粉樱花、奶油纸面、薰衣草霞光、玫瑰墨色；五瓣樱花、青海波、粉日与「和」印章）、**Classic**（鼠尾草与暖纸）、**新中式**（宣纸、朱砂印章「雅」、月洞窗、祥云、墨色远山、鎏金细线）、**British**（赛车绿、羊皮纸、黄铜、细格纹、双线框与王冠徽章）；同时切换调色板、标题字形、侧栏与页面装饰纹理以及品牌徽记。
  - 位于 Settings 的「Design language」与「Regional palette」卡片，带简洁的实时色样与说明；界面文案与徽标克制，不使用过量胶囊徽章或装饰色块。
- **艺术化的本地时间与天气氛围（默认开启，可关闭）**：
  - 本地时钟驱动昼夜：清晨暖光、白天日光弧、黄昏琥珀、夜晚冷蓝月光与闪烁星辰；不联网、不读取位置。
  - 天气氛围可选：**Auto / Clear / Rain / Snow / Cloudy / Mist**。雨天在外层玻璃上有细密雨丝、凝结水珠与带拖尾/高光的水滴沿玻璃缓缓下滑；雪天有随风回旋的飘雪与 Liquid Glass 下的散景光斑；多云有缓慢漂移的云层；薄雾有低回流动的雾带与露珠；Clear 展示日月轨迹与星空。
  - 效果在画布、半透明侧栏与（Liquid Glass 模式下）页面玻璃背景上分层呈现；所有粒子为确定性、无状态、平滑循环动画，低透明度保证可读性。Settings 提供开关、天气选择、本地时钟徽标与说明，偏好写入 `state.json`。

- **多 Space / 多标签页**：每个 Space 维护自己的标签页列表与自己的激活标签；支持新增 Space、切换、关闭标签、后台标签延迟加载（会话恢复时按需加载）。
- **全新声明式界面语言 AuraUI（`.aui`）**：
  - Flutter 式组件：`Page / Column / Row / Stack / Positioned / Card / Scroll / Wrap / Center / SizedBox / Expanded / Spacer / Divider` 以及 `Text / Code / Icon / Image / Button / IconButton / Link / TextField / Checkbox / Switch / Spinner / ProgressBar / Badge / Chip`。
  - 所有样式都是组件属性，**没有 CSS**：`color`、`radius`、`shadow`、`padding`、`gap`、`gradient` 等。
  - 动态值：字符串插值 `${expr}`、任意属性表达式 `@(expr)`；`If(when: ...)` 与 `ForEach(items: ..., as: "...")` 控制子组件。
  - 布局使用约束模型（min/max constraints），`width: fill`、`Expanded`、`Spacer` 等与 Flutter 语义一致。
- **真正的 TypeLua 支持**：
  - 页面脚本就是 TypeLua（Lua 的超集：类型标注、`class`、`enum`、`interface`、泛型、别名、`as`、宏、`defer`、`async/await`、`spawn`、`chan<T>` 等）。
  - 通过链接进浏览器的 **TypeLua 官方 Go 编译器**（logic 仓库的 `vendor/tlua/libtlua.a`，Go c-archive）完成类型检查与类型擦除，产出标准 Lua 5.4。
  - 编译诊断（`TLxxxx`）会从生成的 Lua 行号映射回 `.aui` 原文行号，在错误页/类型错误中展示。
- **沙箱化的 Lua 5.4 运行时**：
  - `mlua`（vendored Lua 5.4），只加载安全的 base/string/table/math/utf8/coroutine 库；移除 `io / os / debug / package / load / require / dofile / collectgarbage / string.dump`。
  - 每个页面独立 VM：48 MiB 内存上限、每次入口（加载 / 渲染 / 回调 / 定时器 / fetch 回调）都有墙钟时间预算。
  - 预算错误不可被 `pcall / xpcall / coroutine.resume / coroutine.wrap / __close` 吞掉（协程同样安装 hook，包装层会强制复查截止时间）。
- **受控的浏览器 API**：
  - `browser.fetch`（同源策略 + 完整 CORS 预检/暴露头规则 + 私有网段隔离）、`browser.storage`（按 origin 隔离、配额限制）、`browser.after`、`browser.navigate / open / back / setTitle / url / query / now / time / encode`。
  - 仅内置的 `aura://` 页面可使用受信任的 `browser.internal.*`（管理标签、历史、书签、主题、清理数据、toast 等）。
- **网络层安全性**：
  - 仅允许 `http` / `https`；没有任何 `file:` / `data:` / `javascript:` 抓取路径。
  - **DNS 固定（pinning）**：解析 → 校验 → `resolve_to_addrs` 固定连接地址，缓解 DNS rebinding；禁用系统代理避免绕过。
  - 公共来源页面不能访问 localhost / 私有网段 / 链路本地地址；跨源请求不带 Cookie；Cookie 仅保存在内存。
  - 响应体硬上限（文档 2 MiB、API 2 MiB、图片 12 MiB，解压后同样受限）；重定向逐跳校验；图片解码限制尺寸/像素/分配。
- **完整内置页面**（全部用 AuraUI + TypeLua 写成，和普通页面跑在同一运行时中）：`aura://newtab`、`aura://history`、`aura://bookmarks`、`aura://settings`、`aura://guide`、`aura://search`。
  - 内置搜索页在运行时并行请求 Wikipedia 与 DuckDuckGo API，由 TypeLua 解析 JSON 并渲染为原生 AuraUI 结果页 —— 无需 HTML。
- **会话与数据持久化**：Space、标签页、历史、书签、站点存储、设置原子写入（0600 权限、防损坏/防注入清洗）；`--private` 模式完全不落盘。
- **演示站点 The Garden**：内置 `aura-demo` 服务器，提供首页、Field Notes（笔记 + `browser.storage` + 持久化）、Plant Explorer（`browser.fetch("/api/plants.json")` + 搜索/过滤）、自定义 404 页面与 JSON API；插画由 `scripts/make_site_art.py` 程序化生成。
- **企业级能力与安全加固**：
  - **企业策略（Enterprise Policy）**：严格校验的 JSON 策略文件（`AURA_POLICY_FILE` → `<profile>/policy.json` → `/etc/aura/policy.json`）可设置域名黑/白名单（支持 `*.` 通配）、`https_only`、禁用隐私模式、强制主题/设计语言/地域/氛围/天气与 `homepage`；强制在导航、`browser.fetch`、图片、**每一跳重定向**与设置 setter 层生效；非法策略使桌面外壳 fail-closed 拒绝启动。内置 Settings 显示「Managed by your organization」并禁用被锁控件。详见 [docs/enterprise.md](docs/enterprise.md)。
  - **混合内容拦截**：HTTPS 页面无法通过 fetch 或图片请求明文 HTTP 资源（含重定向），在连接前拒绝。
  - **浏览器特性**：`Ctrl+P` 快速切换器（搜索并跳转标签页/空间/内置页）、`Ctrl+Shift+T` 重新打开最近关闭标签、历史页逐条删除、地址栏 Punycode 国际化域名警示。
- **测试与文档**：共 125 个单元/集成测试（组件仓库 120 + 本仓库 5）覆盖语言编译、沙箱绕过、企业策略、混合内容、安全策略、引擎生命周期、持久化、设计系统与氛围动画调度；各组件仓库及本仓库均提供相应文档。

---

## 设计语言与氛围

默认外观为 **Light × Material 3 × 和風（淡粉桜）× 本地时间/天气氛围开启**。在 Settings 中可自由组合 **Light / Dark × Material 3 / Liquid Glass × 和風 / Classic / 新中式 / British**，并开关 **Time & weather** 氛围：本地时钟驱动晨昏与月夜星空，和風晴日有缓缓飘落的花瓣；雨天雨滴在玻璃上凝结、拖尾下滑，雪天回旋飘雪，多云与薄雾缓慢流动。氛围只读取设备时钟，不联网、不读取位置。

| 和風 · 雨（Material 3） | Liquid Glass · 雨（暗色） |
| --- | --- |
| ![Sakura rain material](docs/screenshots/garden-rain-sakura.png) | ![Liquid Glass rain dark](docs/screenshots/ambient-rain-glass-dark.png) |
| Liquid Glass · 夜 | 和風 · Liquid Glass |
| ![Liquid Glass night](docs/screenshots/ambient-night-glass.png) | ![Japanese Liquid Glass](docs/screenshots/design-japanese-glass.png) |
| 和風 Sakura · 暗色 New Tab | Settings · Time & weather |
| ![Sakura dark](docs/screenshots/newtab-sakura-dark.png) | ![Settings ambient](docs/screenshots/settings-ambient.png) |

---

## 快速开始

环境要求：现代稳定版 Rust（本仓库在 Rust 1.99 / Linux aarch64 上开发验证）、Linux 图形环境（X11/Wayland + OpenGL，或 Mesa 软件渲染；`eframe` 使用 glow 后端）。构建 `aura-ui` 需要系统有 C 编译器（`mlua` vendored Lua 5.4 与 Go 静态库链接使用）。

本仓库通过 git submodule 组合三个组件仓库（`repos/aui`、`repos/logic`、`repos/browser`）与上游 TypeLua 的 fork（`repos/TypeLua`，含 `cmd/aura-tlua-bridge`）。克隆时请带上 submodules：

```bash
git clone --recurse-submodules https://github.com/aura-browser/aura.git
# 或已有克隆：
git submodule update --init --recursive
```

```bash
# 1) 启动演示站点（默认 http://127.0.0.1:8787）
cargo run --release -p aura-demo

# 2) 另开一个终端，启动浏览器
cargo run --release -p aura-ui -- http://127.0.0.1:8787/

# 或者打开一个干净的隐私会话（不写任何磁盘数据）
cargo run --release -p aura-ui -- --private
```

其他启动参数：

```text
aura [OPTIONS] [TARGET]

  TARGET              启动时打开的地址或搜索词
  -p, --private       隐私会话：不读写磁盘
      --data-dir DIR  指定配置目录（默认 $AURA_DATA_DIR 或 ~/.local/share/aura）
      --url TARGET    等价于 TARGET
  -h, --help / -V, --version
```

没有显示器时可在 Xvfb 下运行（本仓库的截图即如此生成）：

```bash
Xvfb :99 -screen 0 1440x920x24 &
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 cargo run --release -p aura-ui -- --private
```

> **关于 TypeLua 编译器静态库**：logic 仓库的 `repos/logic/vendor/tlua/libtlua.a` 已针对当前环境（Linux aarch64）预构建。在其它架构/平台上请用 TypeLua 源码重新生成：
> ```bash
> repos/logic/scripts/build-tlua-bridge.sh
> # 默认使用 ../TypeLua（即 repos/TypeLua）；也可指定 TYPELUA_SRC=/path/to/TypeLua
> ```
> 需要 Go ≥ 1.27。Go 桥接命令已直接提交在 TypeLua 仓库的 `cmd/aura-tlua-bridge/main.go`，不再需要向 TypeLua 源码树临时复制文件。

---

## 演示站点 The Garden

```bash
cargo run --release -p aura-demo            # 可加 --port 9000 / --dir site
```

- `http://127.0.0.1:8787/` — 首页：品牌导航、Hero、三张特性卡片、四幅程序化生成的插画、引文与页脚。
- `/notes` — **Field Notes**：TypeLua 局部状态 + `browser.storage` 持久化 + JSON 序列化；支持新增、完成、删除、过滤、清除已完成；刷新页面后笔记仍在。
- `/explore` — **Plant Explorer**：`browser.fetch("/api/plants.json")` → `json.decode` → 搜索与光照过滤；卡片以 `Wrap` 自适应换行。
- `/api/plants.json`、`/api/echo`（POST）、`/api/health` — JSON API。
- 任意未知路径 → 404 状态 + 自定义 AuraUI 页面 `404.aui`。
- 插画位于 `site/assets/`，可以用 `python3 scripts/make_site_art.py` 重新生成。

服务器只监听 `127.0.0.1`，严格限制路径穿越/空字节/符号链接逃逸、请求头与请求体大小，适合本地演示；不应作为公网生产服务器使用。

---

## AuraUI 语言

一个 `.aui` 文件由 **视图块**（单个 `Page(...) { ... }`）和可选的 **`script { ... }`** 块组成。文件扩展名 `.aui`，HTTP 媒体类型 `application/aui`。

```aui
Page(title: "Counter", padding: 36, gap: 16, maxWidth: 720) {
  Column(gap: 12) {
    Text("Count: ${count}", family: serif, size: 44)
    Row(gap: 10) {
      Button("Add one", icon: "plus", onTap: add)
      Button("Reset", variant: "ghost", onTap: reset)
    }
  }
}

script {
  local count: integer = 0
  function add(): void count = count + 1 end
  function reset(): void count = 0 end
}
```

### 值的写法

| 写法 | 含义 |
| --- | --- |
| `"text"` / `'text'` | 字符串；支持 `\n \t \" \\ \u{1F331}` 转义与 `${expression}` 插值 |
| `"""raw text"""` | 原始多行文本，**不**转义、**不**插值（适合 `Code` 代码块） |
| `42`, `3.14`, `-2` | 数字 |
| `true` / `false` / `nil` | 布尔 / 空 |
| `#2F6F5B`, `#abc`, `#RRGGBBAA` | 颜色字面量（编译为十六进制字符串） |
| `center`, `outline`, `bold` | 裸标识符作为枚举/关键字字符串（如 `variant: outline`） |
| `[a, b, 1]` | 列表字面量（如 `gradient: [#DCFCE7, "#E0F2FE"]`，注意颜色字面量不需要引号） |
| `@(expr)` | 任意 TypeLua 表达式：`width: @(220 + offset)`、`gradient: @({theme.accentSoft, theme.surface})` |
| 位置参数 | 每个组件的“主属性”可省略属性名：`Text("Hi")` → `text`，`Button("Save")` → `label` |

事件属性（`onTap`、`onChange`、`onSubmit`）接受裸函数名：`onTap: add`（其他属性中的裸标识符是字符串）。

### 控制流

```aui
If(when: @(items ~= nil and #items > 0)) {
  ForEach(items: @(items), as: "item") {
    Row(gap: 10) {
      Text(@(item.title), maxLines: 1)
      IconButton(icon: "arrow-up-right", onTap: @(function() openItem(item) end))
    }
  }
}
```

- `If(when: value) { ... }`：条件为真时把子组件插入父组件。
- `ForEach(items: list, as: "name") { ... }`：对列表每一项重复生成子组件；`as` 默认 `"item"`，必须是非保留的 Lua 标识符。
- 两者可以任意嵌套，也可以写在 `Wrap`、`Card` 等任何接收子组件的组件里。

### 组件速查

**布局**

| 组件 | 主要属性 | 说明 |
| --- | --- | --- |
| `Page` | `title`, `background`, `gradient`, `padding=36`, `gap=24`, `maxWidth=960`, `scroll=true`, `align=start|center` | 文档根组件；内容居中并按 `maxWidth` 约束；`scroll: true` 时整页可滚动 |
| `Column` | `gap`, `padding`, `align=start|center|end|stretch`, `justify=start|center|end|spaceBetween|spaceAround|spaceEvenly`, `width`, `height` | 纵向排列；`stretch` 让子组件撑满宽度；`Expanded`/`Spacer` 分配主轴剩余空间 |
| `Row` | `gap`, `padding`, `align`（交叉轴）, `justify`（主轴）, `width`, `height` | 横向排列 |
| `Stack` | `width`, `height`, `padding`, `align=topStart|...|bottomEnd`, `clip` | 层叠布局；子组件可为 `Positioned(left/top/right/bottom/width/height)` |
| `Card` | `padding=20`, `gap=0`, `width`, `height`, `background`, `gradient`, `border`, `borderWidth`, `radius=16`, `shadow=soft|strong|none`, `align`, `justify`, `clip` | 带背景/边框/圆角/阴影的纵向容器 |
| `Scroll` | `gap`, `padding`, `width`, `height` | 局部纵向滚动区域（带滚动条；嵌套滚动时优先最内层） |
| `Wrap` | `gap=8`, `runGap=8`, `width`, `height`, `align=start|center|end` | 自动换行的流式布局 |
| `Center` / `SizedBox` / `Expanded` / `Spacer` | `width`, `height` / `flex=1` | 居中 / 固定尺寸或占位 / 弹性填充 |
| `Divider` | `color`, `thickness=1` | 分隔线 |

`width` / `height` 取数字、`"fill"` 或 `"auto"`。`padding`、`gap` 等是数字（单位：逻辑像素/点）。

**内容与交互**

| 组件 | 主要属性 |
| --- | --- |
| `Text` | `text`（必填，支持位置参数）, `size=16`, `weight=400` 或 `regular/medium/semibold/bold/extrabold`, `color`, `align=start|center|end`, `lineHeight=1.35`, `maxLines`, `italic`, `family=sans|serif|mono`, `letterSpacing` |
| `Code` | `text`（必填）, `size=13`, `background`, `color`, `radius=12`, `padding=16`；等宽字体、可换行 |
| `Icon` | `name`（必填，41 个内置矢量图标）, `size=20`, `color` |
| `Image` | `src`（必填，相对页面或绝对 http/https）, `width`, `height`, `fit=cover|contain|fill`, `radius`, `alt` |
| `Button` | `label`, `icon`, `variant=primary|secondary|outline|ghost|soft|danger`, `size=sm|md|lg`, `width`, `disabled`, `onTap` |
| `IconButton` | `icon`（必填）, `variant=ghost`, `size`, `tooltip`, `disabled`, `selected`, `onTap` |
| `Link` | `text`, `href`, `target=self|new`, `size`, `weight`, `color` |
| `TextField` | `value`, `placeholder`, `onChange(v: string)`, `onSubmit(v: string)`, `width`, `icon`, `secure`, `disabled`, `size=15`, `autofocus` |
| `Checkbox` | `checked`, `label`, `onChange(v: boolean)`, `disabled` |
| `Switch` | `checked`, `label`, `onChange(v: boolean)`, `disabled` |
| `Spinner` | `size=22`, `color` |
| `ProgressBar` | `value` (0..1), `color`, `height=6`, `width` |
| `Badge` | `text`（必填）, `background`, `color`, `size=12` |
| `Chip` | `text`（必填）, `icon`, `active`, `onTap` |

所有组件还接受 `key` 字符串用于在动态列表中保持节点身份（滚动位置、输入焦点等以节点 id 为键）。图标名清单见 `repos/aui/crates/aura-aui/src/widget.rs` 的 `ICONS`。

### 主题

每个页面渲染时都能读取 Lua 全局 `theme` 表（颜色为十六进制字符串）：

```aui
Text("Hello", color: @(theme.text))
Card(gradient: @({theme.accentSoft, theme.surface})) { ... }
```

可用键：`bg`, `surface`, `surface2`, `text`, `muted`, `border`, `accent`, `accentSoft`, `accentInk`, `warm`, `danger`, `onAccent`, `sky`。内置的 Settings 页面可在亮/暗主题间切换，所有页面（包括远程页面）会自动用新主题重新渲染。

完整参考见 [AuraUI 语言文档](https://github.com/aura-browser/aui/blob/main/docs/aui-language.md)。

---

## TypeLua 脚本环境

`script { ... }` 里是**真正的 TypeLua**，由官方 TypeLua 编译器做类型检查后擦除类型，产出 Lua 5.4 再进入沙箱 VM。编译错误会带 `TLxxxx` 错误码映射回 `.aui` 行号；类型错误会像下面这样被拦截（不会运行任何脚本）：

```text
line 9:9  type '42' is not assignable to type 'string'  [TL3010]
```

### 可用的全局

- Lua 5.4 安全标准库：`string`、`table`、`math`、`utf8`、`coroutine` 与基础函数（`pairs`、`ipairs`、`tostring`、`tonumber`、`type`、`select`、`pcall`、`xpcall`、`setmetatable` 等）。
- `print` 被替换为静默空操作；`load`、`loadfile`、`dofile`、`require`、`collectgarbage`、`string.dump` 不存在。
- `theme`：主题颜色表（见上）。
- `json.encode(value) -> string` / `json.decode(text) -> value`（深度/大小受限；空表编码为 `[]`）。
- `browser`：页面 API（以下均为 camelCase 方法）：
  - `browser.url()`, `browser.origin()`, `browser.query(key?)`
  - `browser.navigate(url)`, `browser.open(url, newTab?)`, `browser.back()`, `browser.setTitle(title)`
  - `browser.fetch(url, options?, callback?)` — `options`: `{ method = "GET"|"POST"|"PUT"|"PATCH"|"DELETE"|"HEAD", headers = { [name] = value }, body = "..." }`；回调收到 `{ ok, status, body, url, headers, error }`。相对 URL 以当前页面为基准解析。
  - `browser.storage.get(key)` / `.set(key, value)` / `.remove(key)` / `.keys()` / `.clear()` — 同步、按 origin 隔离、每 origin 最多 128 键 / 单值 64 KiB / 总量 256 KiB。
  - `browser.after(ms, callback)` — 定时器（最小 16ms，最多 64 个待触发；回调后会重新渲染）。
  - `browser.time()`, `browser.now()`（`{ timestamp, year, month, day, hour, minute, second, weekday, date }`）, `browser.encode(text)`（URL 百分号编码）。
  - 仅有内置 `aura://` 页面才会获得 `browser.internal.*` 与 `browser.toast(text)`。

`browser.internal`（仅内置页面）：`tabs()`, `spaces()`, `history(query?)`, `bookmarks()`, `settings()`, `stats()`, `open(url, newTab?)`, `closeTab(id)`, `activateTab(id)`, `switchSpace(id)`, `addBookmark(title, url)`, `removeBookmark(id)`, `clearHistory()`, `clearCookies()`, `clearStorage()`, `setTheme("light"|"dark")`。

> TypeLua 的 `import` / 跨文件模块在当前的单文件页面模型下不可用（编译器会报 `TL4002`）；每个页面是自包含的 `.aui` 文档。TypeLua 的语言特性（类型、泛型、类、枚举、接口、宏、`defer`、`async/await`、`spawn`、`chan<T>`、`select` 等）仍然可用（并发调度器在沙箱内工作，且同样受时间/内存预算约束）。

详细说明与示例见 [TypeLua 脚本与 API](https://github.com/aura-browser/logic/blob/main/docs/scripting.md)。

---

## 浏览器外壳与快捷键

![Space 弹窗](docs/screenshots/space-popup.png)
![折叠后的侧栏](docs/screenshots/collapsed-rail.png)

- 左侧栏：地域品牌徽记（Classic 叶形光球 / 新中式「雅」印章 / 和風「和」印章 / British 王冠徽章）、Space 切换卡片与弹窗、当前 Space 的标签页列表（支持滚动、加载中旋转指示、关闭按钮）、New Tab、底部 History / Bookmarks / Settings 入口；外观随 Material / Liquid Glass 与地域审美变化。
- 外观设置：默认 Light / Material 3 / 和風（淡粉桜）；Settings 中可切换 Light/Dark、Design language（Material / Liquid Glass）、Regional palette（和風 / Classic / 新中式 / British），持久化到 `state.json` 并即时重渲染所有页面与外壳。
- 氛围设置：Settings 的「Time & weather」卡片可开关本地时间/天气氛围（默认开启）并选择 Auto / Clear / Rain / Snow / Cloudy / Mist 天气心情；和風晴日会飘落少量樱花瓣；本地时钟只取设备时间，不发起网络请求也不读取位置。
- 快速切换器（`Ctrl+P`）：居中的搜索面板，实时过滤打开的标签页（含其他 Space）、Space、内置页面与「新建标签」动作；支持方向键选择、Enter 打开、Esc/点击外部关闭。
- 受管策略：Settings 顶部显示「Managed by your organization」及策略摘要；被策略锁定的按钮/开关显示禁用状态；地址栏对被策略拦截的页面显示专门错误页；Punycode 国际化域名显示警示图标与提示。
- 历史页：支持逐条删除记录（垃圾桶按钮，经 TypeLua 内部动作进入引擎队列），同时保留搜索与两步确认清空全部。
- 折叠后变为 64px 的图标轨道：Space 圆点、标签页徽标、新建 Space / 新建标签、底部入口与展开按钮。
- 顶部工具栏：后退 / 前进 / 刷新（加载时显示旋转环）组成胶囊、地址栏（HTTPS 锁 / HTTP 提示 / `aura://` 星标、输入时高亮焦点环与历史/书签建议）、书签星标。
- 地址栏行为：像 Arc 一样去掉 `https://` 显示；输入支持裸域名（`example.com`）、本地地址（`127.0.0.1:8787`、`localhost:8787` 自动 `http://`）、显式 `http(s)://`、`aura://...`，其余视为搜索（`aura://search?q=...`）；`file:`、`javascript:` 等协议会被明确拒绝。
- 页面状态：加载中卡片（旋转环 + 目标主机）、错误卡片（网络 / 超时 / 非 AuraUI 内容 / 编码 / 编译 / 脚本 / 渲染 / 受限地址，编译错误显示诊断代码块）、正常页面卡片（圆角、阴影、裁剪、滚动条、无边框沉浸感）。
- Toast 提示（书签、清理数据、脚本错误等，自动淡出）。
- 启动时自动恢复上次会话（Space、标签页、激活页），只加载当前激活标签，其余后台标签在首次切换时加载。

| 快捷键 | 功能 |
| --- | --- |
| `Ctrl+L` / `Ctrl+K` | 聚焦并全选地址栏 |
| `Ctrl+T` | 新建标签页 |
| `Ctrl+Shift+T` | 重新打开最近关闭的标签页（本会话最多记住 20 个） |
| `Ctrl+P` | 打开快速切换器：搜索并跳转标签页 / Space / 内置页面 |
| `Ctrl+W` | 关闭当前标签页 |
| `Ctrl+R` / `F5` | 刷新 |
| `Ctrl+D` | 收藏 / 取消收藏当前页 |
| `Ctrl+B` | 折叠 / 展开侧栏 |
| `Alt+←` / `Alt+→` | 后退 / 前进 |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | 在当前 Space 的标签页间循环 |
| `Ctrl+1..9` | 跳到当前 Space 的第 N 个标签页 |
| `Esc` | 关闭弹窗 / 取消地址栏编辑 |
| 滚轮 / `PageUp` `PageDown` `Space` `Home` `End` `↑` `↓` | 滚动页面（指针悬停的滚动区域优先，最内层优先） |

---

## 架构

Aura 由三个组件仓库 + 组合外壳构成（详见 [docs/architecture.md](docs/architecture.md) 与各组件仓库文档）：

```text
本组合仓库（umbrella）: crates/aura-ui (binary: aura) + crates/aura-demo
        │  AuiHost (images / callbacks / links)     │ navigate / poll / invoke_callback
        ▼                                            ▼
┌──────────────────────┐   ┌───────────────────────┐   ┌───────────────────────────┐
│ repos/aui            │   │ repos/logic           │   │ repos/browser             │
│ aura-aui (frontend)  │──▶│ aura-tlua             │   │ aura-browser (状态机/页面) │
│ aura-aui-render      │   │ aura-logic (Lua VM)   │──▶│ aura-net (HTTP/CORS/SSRF)  │
│ 布局/绘制/图标/字体   │   │ Widget 校验/HostAction│   │ 工作线程/持久化            │
└──────────────────────┘   └───────────────────────┘   └───────────────────────────┘
              ▲                        ▲                            │
              └──── 依赖 aura-aui ─────┴──── 依赖 aura-aui/logic ────┘
                         repos/TypeLua (upstream + cmd/aura-tlua-bridge)
```

页面加载管线：

1. **网络**：`aura-net::fetch_document`（仅 `http/https`，逐跳重定向、DNS 固定、大小限制）取回响应。只接受 `application/aui`（UTF-8）；其他 MIME（如 `text/html`）永远不会被解析，而是显示友好的“不是 AuraUI 页面”错误。
2. **编译**：`aura_aui::compile` 把 `.aui` 解析为 AST，并降级为一个 TypeLua chunk（符号 `__aui_render`、`__aui_node` 辅助函数、原样嵌入用户脚本并维护行号映射）。随后 `aura_logic::compile_document` 经 `aura-tlua` 调用 TypeLua 仓库中的 Go 桥（c-archive）执行真正的 TypeLua 检查与类型擦除，诊断按行映射回 `.aui`。
3. **沙箱 VM**：`aura_logic::PageRuntime` 创建 Lua 5.4（无 io/os/debug/package，48 MiB 上限，指令 hook 截止时间 + 协程/`pcall`/`__close` 预算护栏），注入 `browser`、`json`、`theme`，执行 chunk 与 `onLoad`，再调用生成的渲染函数得到标记树。
4. **Widget 树**：`aura-logic` 把 Lua 返回的树转换为强类型的 `aura_aui::widget::WidgetNode`：校验组件名、属性名、类型、范围、字符串大小、节点总数/深度；函数属性注册为回调并返回不透明 `CallbackRef`，任何非法内容都会成为页面错误而不是未定义行为。
5. **布局/绘制**：`aura-aui-render` 的 `build_page_cache` 在树、视口、主题或图片版本变化时重新布局（约束求解），`draw_page` 每帧按控件树 + 布局树同步遍历绘制、处理点击/输入/滚动/图片纹理；图片和回调经由 `AuiHost` 转给 `aura-browser`。
6. **交互**：外壳通过 `invoke_callback_by_id(tab_id, widget_id, prop, args, gesture)` 调用最新树上的回调；引擎在回调后重新渲染受影响的页面（含内置页面，当其 `InternalData` 快照变化时）。
7. **动作**：脚本只能排队 `HostAction`（导航、新标签、取标题、fetch、存储、内部管理动作、toast），由 `aura-browser` 在 Lua 返回后于主线程顺序应用 —— 脚本无法重入或直接触碰浏览器状态。

更多细节见 [docs/architecture.md](docs/architecture.md)。

---

## 安全模型

| 风险 | 缓解措施 |
| --- | --- |
| 恶意脚本无限循环 / 协程逃逸 / `pcall` 吞异常 | 每次入口设墙钟截止时间；主线程与所有 `coroutine.create` 线程都安装指令 hook；`pcall`/`xpcall`/`coroutine.resume`/`coroutine.wrap` 包装层在返回后复查截止时间并重抛带内嵌标记的 userdata 错误，`__close` 等也无法掩盖。有专门测试覆盖这些绕过。 |
| 内存炸弹 | Lua 分配器级 48 MiB 上限；Widget 树节点数 ≤ 5000、深度 ≤ 48、文本总量 ≤ 700 KB、单属性范围受限；响应体解压后硬上限。 |
| 任意文件/进程/原生代码访问 | 不加载 `io`/`os`/`debug`/`package`；移除 `load`/`require`/`string.dump`；无 FFI；无法写磁盘（`browser.storage` 只能通过引擎按配额写入配置目录或内存）。 |
| SSRF / 私有网段探测 / DNS rebinding | 网络层解析后校验所有地址并对公网来源页面拦截 loopback/私有/链路本地/多播/文档网段；校验后的地址通过 `resolve_to_addrs` 固定到连接；重定向逐跳重新校验；禁用系统代理；顶层导航（用户主动）才允许访问本地地址。 |
| 跨站数据泄漏 | `browser.fetch` 同源策略 + CORS（简单请求、预检、`Access-Control-Expose-Headers` 过滤、逐跳 CORS 校验、跨源不发送 Cookie、跨源重定向不携带 `Authorization`、禁止设置 `Host/Cookie/Origin/...` 等请求头）。图片同样不带跨源 Cookie。 |
| 追踪 / 持久化隐私 | Cookie 仅存内存且不落盘，可在设置中一键清除；外部 `file:`/`data:`/`javascript:` 一律拒绝；不渲染 HTML/CSS/JS、不加载远程字体/样式；`--private` 完全无磁盘写入。 |
| 内容欺骗与 MIME 混淆 | 只接受 `application/aui` + UTF-8；错误页与页面内容隔离在原生外壳内；拒绝在 URL 中嵌入用户名/密码；页面不能修改地址栏/工具栏外观。 |
| 弹窗滥用 | 远程页面 `browser.open(url, true)` 仅允许在用户手势回调（点击等）中生效，`onLoad`/定时器/fetch 回调里的弹窗会被阻止并提示。远程页面不能导航或打开 `aura://` 内部页面。 |
| 企业策略绕过 / 重定向逃逸 | 策略在导航、fetch、图片与设置 setter 引擎层强制执行；`aura-net` 的 `UrlGuard` 在初始请求与**每一跳重定向发出前**复查；非法策略使桌面外壳拒绝启动；策略文件大小/常规文件/符号链接/字段/主机模式/主页全部严格校验 | 策略单元测试与 `enterprise_policy_*`、`url_guard_blocks_*` |
| 混合内容（HTTPS 页面请求 HTTP） | `PageContext::is_mixed_content` 在 fetch/API 与图片请求及其重定向中连接前拦截，不读取响应体 | `mixed_content_is_blocked_for_https_pages` |
| IDN 同形异义欺骗 | 地址栏对 `xn--` Punycode 主机显示警示图标与 tooltip（HTTP + Punycode 叠加提示） | 地址栏渲染逻辑 |
| 状态文件损坏/被篡改 | 读取持久化状态时逐项白名单清洗（只允许 `http/https/已知 aura` URL，清理控制字符，限制历史/书签/存储配额，校验 ID 与激活关系）；损坏 JSON 直接忽略并回到初始状态；原子写入（临时文件 + `rename`，0600/0700 权限）。 |
| 图片解码漏洞/炸弹 | 仅 PNG/JPEG/WebP/GIF；`image` 解码器设置最大宽高 8192、最大 1600 万像素、分配上限 96 MiB；编码响应 ≤ 12 MiB；SVG 等不支持。 |
| 浏览器外壳崩溃/挂起 | 所有 Lua 错误（解析/加载/渲染/回调/定时器/fetch/JSON/网络）都转为可恢复的页面错误或 toast；陈旧会话/回调/网络结果通过 generation 与 `CallbackRef` 失效安全丢弃；动作队列与渲染循环有轮次上限。 |

安全细节与边界条件见 [docs/security.md](docs/security.md)。如果你发现遗漏，请把它当作 bug 对待并补充测试。

---

## 持久化与隐私

- 数据目录（除非 `--private`）：`$AURA_DATA_DIR` → `$XDG_DATA_HOME/aura` → `~/.local/share/aura`（macOS/Windows 使用系统应用数据目录）。
- `state.json` 保存：Space、标签页（URL/标题/每个标签的导航历史与位置）、激活 Space/标签、全局历史（≤ 2000 条）、书签（≤ 1000 条）、按 origin 的站点存储、设置（主题、侧栏折叠）。
- 写入策略：状态变更后约 1.2 秒防抖保存；退出时 `flush`；原子替换；目录 0700、文件 0600（Unix）。
- **不落盘的内容**：Cookie（仅会话内存）、页面 DOM/VM/滚动位置、回调、图片缓存、当前打开的远程页面状态（恢复时重新加载）。
- 搜索词/历史/书签不会发送到除搜索请求目标（Wikipedia / DuckDuckGo API）以外的任何服务；搜索请求本身不附带 Cookie。

---

## 测试

每个仓库都可以独立测试；组合仓库另验证演示站点与示例页面：

```bash
# 组件仓库（各自是独立的 Cargo workspace，共 120 个测试）
(cd repos/aui && cargo test)      # 26：解析器、代码生成、组件 schema、约束布局、主题/地域调色板
(cd repos/logic && cargo test)    # 35：TypeLua 类型擦除/诊断、沙箱与预算绕过、运行时/引擎契约
(cd repos/browser && cargo test)  # 59：企业策略、混合内容、URL/Cookie/CORS/私有网段、本地 HTTP、页面/浏览器引擎/设置持久化

# 组合仓库（5 个测试：3 个氛围/时钟单元测试 + 演示站点与示例的 2 个测试）
cargo test --workspace
```

- `repos/aui`：解析器（参数/列表/颜色/字符串插值/Lua 感知扫描/`If`/`ForEach`/`script` 行号）、代码生成（主属性映射、控制器、错误位置等）、Widget schema（41 图标、属性表）、约束布局引擎（Page 居中/滚动范围、Row/Expanded/Spacer、Wrap 换行、Stack/Positioned）。
- `repos/logic`：`aura-tlua` 的类型擦除、类型错误诊断、类/枚举输出、NUL 拒绝、缓存；`aura-logic` 的 AuraUI→TypeLua→Lua 管线与行号映射、渲染状态、`If`/`ForEach`、回调、fetch 队列与结果投递、JSON 往返、沙箱删减、属性/树校验、内存炸弹、无限循环（加载/渲染/回调）、协程逃逸、`pcall`/`xpcall`/`__close` 绕过、TypeLua 并发预算、定时器上限、存储配额、内部 API 隔离、策略快照与 `removeHistory` 动作。
- `repos/browser`：`aura-net` 的私有 IP 分类、URL 策略、MIME、请求头规则、Cookie 作用域/过期/配额、**混合内容拦截**、**UrlGuard 初始请求/重定向阻断**，本地 HTTP 测试服务器验证重定向循环与非法协议、响应上限、凭据 URL 拒绝、私有网段阻断（请求不发出）、CORS 同源/跨源/预检/暴露头、跨源不带 Cookie、图片解码与限制、网络错误路径；`aura-browser` 的无头浏览器集成测试（本地 AuraUI 测试站点）：标签页渲染与输入/点击回调、重定向、类型错误行映射、非 AuraUI 内容拒绝、脚本错误页、异步 fetch、存储作用域与重载持久化、远程页面不能导航到内部页面、弹窗手势限制、定时器、图片加载缓存、Space/标签生命周期、会话持久化与恢复、损坏与恶意 `state.json` 清洗、历史/书签内置页实时数据、前进/后退、**企业策略强制设置/锁定、导航与 fetch/图片阻断、受管 Settings 横幅、配置文件加载与非法策略拒绝、重新打开关闭标签、逐条删除历史**。
- 组合仓库 `aura-demo`：站点所有 `.aui` 页面编译/加载/渲染，完成 Plant Explorer 的 fetch 结果状态渲染验证，全部示例页面编译/渲染。
- UI 外壳在 Xvfb（`LIBGL_ALWAYS_SOFTWARE=1`）下实际启动，通过 `xdotool` 驱动点击/输入/滚轮/快捷键进行人工与截图验证（`docs/screenshots/`）。

---

## 项目结构

```text
.
├── Cargo.toml                     # 组合工作区（成员仅 app crates；exclude = ["repos"]）
├── crates/
│   ├── aura-ui/                   # eframe/egui Arc 风格桌面外壳（binary: aura）
│   │   ├── src/main.rs            # CLI、窗口、应用图标
│   │   └── src/app.rs             # 侧栏/轨道、工具栏、地址建议、Space 弹窗、错误/加载视图、toast、PageHost
│   └── aura-demo/                 # `aura-demo` 静态 + JSON API 演示服务器；tests/site_pages.rs
├── repos/                         # git submodules（各组件仓库的固定提交）
│   ├── aui/                       # 仓库 1：AuraUI 渲染引擎
│   │   ├── crates/aura-aui/       # 语言前端：AST、解析器、代码生成、组件 schema、主题令牌
│   │   ├── crates/aura-aui-render/ # 布局/绘制/交互、图标、字体、AuiHost 契约
│   │   ├── assets/fonts/          # Plus Jakarta Sans + Instrument Serif + OFL
│   │   └── docs/aui-language.md
│   ├── logic/                     # 仓库 2：TypeLua 逻辑引擎
│   │   ├── crates/aura-tlua/      # TypeLua Go 编译器 FFI 桥 + 缓存
│   │   ├── crates/aura-logic/     # compile_document、Lua 5.4 沙箱 VM、Widget 校验、HostAction
│   │   ├── scripts/build-tlua-bridge.sh
│   │   ├── vendor/tlua/           # 预构建 libtlua.a + 头文件（Linux aarch64）
│   │   └── docs/scripting.md
│   ├── browser/                   # 仓库 3：浏览器引擎 + 网络层
│   │   ├── crates/aura-browser/   # 状态机、Space/标签/历史/书签/存储、工作线程、内置页面、持久化
│   │   │   └── src/pages/*.aui    # newtab / history / bookmarks / settings / guide / search
│   │   ├── crates/aura-net/       # HTTP(S)、DNS 固定、CORS、SSRF/私有网段、Cookie、图片解码
│   │   └── docs/architecture.md
│   └── TypeLua/                   # 上游 TypeLua + 已提交的 cmd/aura-tlua-bridge/main.go
├── site/                          # The Garden 演示站点（.aui、data/plants.json、assets/ 插画）
├── examples/                      # 额外的 AuraUI 示例文档
├── scripts/make_site_art.py       # 程序化生成站点插画
└── docs/                          # 组合架构、安全模型与截图
    ├── architecture.md
    ├── security.md
    └── screenshots/
```

进一步阅读：

- [AuraUI 语言文档](https://github.com/aura-browser/aui/blob/main/docs/aui-language.md) — AuraUI 语法、组件属性、布局规则、主题令牌
- [TypeLua 脚本与 API](https://github.com/aura-browser/logic/blob/main/docs/scripting.md) — TypeLua 执行模型、sandbox、`browser.*` API、fetch/CORS 语义
- [浏览器引擎架构](https://github.com/aura-browser/browser/blob/main/docs/architecture.md) — 浏览器引擎状态机、网络策略与线程模型
- [docs/architecture.md](docs/architecture.md) — 三仓库组合方式、端到端管线、外壳实现
- [docs/security.md](docs/security.md) — 信任边界、威胁与缓解、测试索引、已知限制
- [docs/enterprise.md](docs/enterprise.md) — 企业策略文件、强制执行位置、混合内容/重定向安全、隐私与验证

---

## 设计边界与已知限制

Aura 是一个有明确取舍的“新平台浏览器”，以下限制是有意为之：

- **不渲染 HTML/CSS/JavaScript**。访问普通网站会得到“This isn't an AuraUI page”的说明页。没有搜索代理时，普通 Web 内容不可读；Aura 自带基于公开 JSON API 的原生搜索页作为替代体验。
- **单文件 TypeLua 页面**：不支持 `import`/跨文件模块（会给出明确编译错误）；没有 `io`/`os` 时钟（`browser.time()` / `browser.now()` 可用）。TypeLua 并发原语可用，但只应在页面自己的 VM 中运行。
- **没有下载/上传/表单文件选择、开发者工具、扩展、密码管理、书签文件夹、标签拖拽排序、历史逐条删除**（可清空历史/存储/Cookie/书签/单条书签）；`Ctrl+F` 页内查找未实现。
- **网络代理**被有意禁用（`no_proxy`）以保证 DNS 固定与私有网段策略；TLS 使用 rustls + webpki 根证书。
- **跨平台**：代码为可移植的 Rust，但在本环境（Linux arm64）验证；`repos/logic/vendor/tlua/libtlua.a` 需在目标平台重建；CJK 回退字体会尝试常见系统路径（可用 `AURA_CJK_FONT` 指定）。
- 文本均使用 egui 的字体栈渲染；`sans` 斜体没有单独捆绑斜体字重（`serif` 与 `mono` 支持 `italic`）。
- 某些罕见布局组合（例如在没有确定尺寸的 `Stack` 中大量使用 `Positioned` 的四边约束）可能需要显式 `width`/`height`。

---

## 致谢与许可

- 本项目代码以 MIT 许可发布（见 `LICENSE`）。
- [TypeLua](https://github.com/types-lua/TypeLua)（MIT）：类型化 Lua 语言与编译器（Go）。logic 仓库的 `vendor/tlua/libtlua.a` 由其中 `scripts/build-tlua-bridge.sh` 构建上游 TypeLua 仓库中的 `cmd/aura-tlua-bridge/main.go`（链接其 `internal/compiler`）生成。
- [mlua](https://github.com/mlua-rs/mlua)（MIT）与 Lua 5.4（MIT）。
- [egui / eframe / epaint](https://github.com/emilk/egui)（MIT/Apache-2.0）、[reqwest](https://github.com/seanmonstar/reqwest)（MIT/Apache-2.0）、[rustls](https://github.com/rustls/rustls)、[image](https://github.com/image-rs/image)、[url](https://github.com/servo/rust-url)、[serde](https://serde.rs)、[chrono](https://github.com/chronotope/chrono)、[crossbeam](https://github.com/crossbeam-rs/crossbeam) 等。
- 字体：[Plus Jakarta Sans](https://github.com/tokotype/PlusJakartaSans)（SIL OFL 1.1）、[Instrument Serif](https://github.com/Instrument/instrument-serif)（SIL OFL 1.1）；许可证文本位于 `repos/aui/assets/fonts/`。
- 图标全部是在 24×24 网格上手写的矢量笔画（`repos/aui/crates/aura-aui-render/src/icons.rs`），没有使用图标字体或远程图标资源。
- 演示站点插画由 `scripts/make_site_art.py`（Pillow）程序化绘制生成。

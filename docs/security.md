# 安全模型

Aura 的目标是：**在沙箱中运行来自网络的 AuraUI 文档与 TypeLua 脚本，同时让脚本无法突破页面、网络策略或浏览器状态机。** 本文档列出信任边界、已实施的缓解措施、对应的测试以及仍然存在的限制。

## 1. 信任边界

| 组件 | 信任级别 | 说明 |
| --- | --- | --- |
| 浏览器外壳（`crates/aura-ui`）与浏览器引擎（`repos/browser/crates/aura-browser`） | 受信任 | 直接访问窗口、文件与系统资源；不执行页面提供的任意原生代码 |
| 内置 `aura://` 页面（`repos/browser/crates/aura-browser/src/pages/*.aui`） | 受信任（编译进二进制） | 可调用 `browser.internal.*` 管理标签/历史/书签/存储/主题；仍运行在相同 Lua 沙箱与预算限制中 |
| 远程 `application/aui` 文档与 TypeLua 脚本 | **不可信** | 运行在独立 Lua VM 沙箱；只能通过受限的 `HostAction` 队列与 `browser.*` API 影响浏览器；没有 `internal` / `toast` |
| 网络响应（经 HTTP/HTTPS 返回） | **不可信** | 文档只按 `application/aui` + UTF-8 处理；MIME 不符的 HTML/CSS/JS 永不解析；所有响应有字节上限与超时；重定向逐跳校验 |
| 磁盘上的 `state.json` | **不可信输入** | 启动时逐字段清洗；损坏文件被忽略；恶意 URL/协议/超大存储条目被丢弃 |
| 图片字节 | **不可信** | 只允许 4 种位图格式；解码器设置尺寸/像素/分配上限；SVG 不支持 |
| TypeLua 编译器（`repos/TypeLua` + `repos/logic/vendor/tlua/libtlua.a`） | 受信任的构建产物 | 只做解析/检查/代码生成，不执行页面内容；Go 侧 recover 防止 panic 跨 C ABI；内存缓存有界 |
| 浏览器配置目录 | 受保护的本机数据 | 目录 0700 / 文件 0600（Unix），原子写入；`--private` 不触碰磁盘 |
| 企业策略文件（`AURA_POLICY_FILE` / profile / `/etc/aura/policy.json`） | 受信任的管理员配置（不可由页面写入） | 严格 JSON schema（拒绝未知字段/错误枚举/非法主机模式）、128 KiB 上限、拒绝符号链接与非普通文件；桌面外壳对非法策略 fail-closed；`Browser::new` 对嵌入方发出警告并回退默认策略 |

**非目标**：Aura 不防御能读你本地进程内存的本机攻击者、不试图做进程级多租户隔离（页面脚本没有原生代码执行能力，因而不会被当作原生沙箱边界之外的东西）、不是匿名网络（Tor）客户端；它也**不会**试图让任意 HTML 网站可用 —— 不支持就是安全边界的一部分。

## 2. 脚本执行沙箱

| 威胁 | 缓解措施 | 测试 |
| --- | --- | --- |
| 访问文件/进程/环境 | 只使用安全标准库子集（string/table/math/utf8/coroutine）；`io`、`os`、`debug`、`package`、`ffi` 从不加载；`load`/`loadfile`/`dofile`/`require`/`collectgarbage`/`string.dump` 被删除；`print` 被静默替换 | `sandbox_removes_unsafe_globals` |
| 无限循环 / 递归 / 长任务 | 每个入口设置墙钟预算（加载/onLoad 250 ms、渲染 120 ms、事件/fetch 100 ms、定时器 80 ms）；Lua VM 每 2000 条指令触发 hook 检查截止时间 | `infinite_loop_is_stopped_by_budget`, `render_infinite_loop_is_bounded`, `infinite_loop_in_callback_is_stopped` |
| 用协程逃避 hook | Lua 不会把 hook 继承到新协程；Rust 侧包装 `coroutine.create`，对每个创建的 `Thread` 安装相同 hook；`coroutine.wrap` 用被挂钩的 create 重建 | `coroutine_infinite_loop_is_stopped`, `coroutine_wrap_loop_is_stopped` |
| `pcall` 循环吞掉预算错误 | 预算错误是带内部标记（`AURA_BUDGET_EXCEEDED_…`）的 Lua **userdata** 错误对象；`pcall`/`xpcall`/`coroutine.resume` 包装层每次返回后调用并检查截止时间（`__aura_check_budget`），并重抛带标记的错误；包装层捕获的原始函数保存在局部变量中，页面无法取回未包装版本 | `pcall_loop_cannot_swallow_the_budget_error`, `xpcall_and_close_metamethods_cannot_mask_the_budget_error` |
| `__close` 元方法把预算错误替换成普通错误 | 同上：包装层在每次返回后按**墙钟**重新检查截止时间，即使错误身份被替换也会重新抛出预算错误 | 同上 |
| 内存炸弹 | Lua 分配器级 48 MiB 上限；字符串/表分配失败会产生 Lua 内存错误并终止当前入口；响应/属性文本大小限制；JSON 深度限制 | `memory_bomb_is_stopped` |
| 定时器滥用 | 最多 64 个待触发；延迟下限 16 ms、上限 1 小时；触发时按预算 80 ms 执行；出错只影响该回调 | `timers_fire_once_and_can_be_capped` |
| 存储配额滥用 | 键 ≤128 B，单值 ≤64 KiB，每个 origin ≤128 键 / 256 KiB，最多 100 个 origin；超限的 `set` 抛错并回滚；引擎侧再次强制配额 | `storage_respects_quota_and_is_origin_scoped_in_engine` |
| 恶意/错误 Widget 树 | Rust 侧逐节点白名单校验（组件/属性/类型/范围/枚举/图标/颜色）；节点 ≤5000、深度 ≤48、总文本 ≤700 KB、单节点子项 ≤2000；错误带路径并回滚新回调 | `rejects_unknown_widget_and_bad_props`, `rejects_out_of_range_and_wrong_types` |
| 回调重入/陈旧回调 | 所有副作用进入队列，由引擎在 Lua 返回后应用；回调按最新树 `(widget id, prop)` 解析；旧 generation 的 `SetTitle`/存储/fetch 被丢弃；被移除组件的回调安全忽略 | `navigates_renders_and_handles_callbacks` 及引擎测试 |
| 读取内部浏览器状态 | `browser.internal` 与 `browser.toast` 只在 `internal=true` 的 VM 中安装（远程页为 `nil`）；`InternalAction` 还要求来源页 `internal=true` 才执行 | `internal_api_is_absent_on_remote_pages` |
| 弹窗/标签轰炸 | 远程页面 `browser.open(url, true)` 只在用户手势回调（`onTap`/`onChange`/`onSubmit`）中允许；`onLoad`/定时器/fetch 回调中的新标签请求被拒绝并 toast；最多 100 个标签、12 个 Space；远程页不能导航/打开 `aura://` | `popups_need_a_user_gesture`, `remote_pages_cannot_navigate_to_internal_pages` |
| 远程页面对自身类型系统/API 撒谎 | 环境声明由 TypeLua 编译器注入，`browser.nope()`/错误参数类型在编译期报错；运行时 API 仍会二次校验参数 | `fetch_validates_arguments` 等 |

### 2.1 预算错误标记为什么不能被伪造

hook 返回 mlua `RuntimeError`，mlua 在 Lua 侧将其表示为 **userdata** 错误对象（`type(err) == "userdata"`），其 `tostring` 包含标记文本。纯 Lua 代码只能抛出字符串/数字/表等普通值，无法构造带该标记的 userdata；即使页面用普通错误字符串冒充标记，包装层先检查 `type(err) == "userdata"`，同时无论如何都会复查**墙钟**（`__aura_check_budget`），伪造成本无法绕过时间检查。

### 2.2 已知的沙箱边界

- C 函数内部的长计算（如超大字符串上的模式匹配）不会触发指令 hook；但字符串/内存受上限约束，且请求/文档/存储输入均有大小限制，因此最坏情况是毫秒到秒级的单次 C 调用而非无限挂起。后续可在 C 函数调用前后增加截止时间检查（当前每次 Lua 入口前后已各检查一次）。
- `pcall` 包装层只对“已超过截止时间”的调用强制报错；它不会干扰正常的错误捕获语义（见 `budget_guards_do_not_break_normal_pcall_and_coroutines`）。
- 页面脚本可以在自己的 VM 内修改 `pcall`/`coroutine` 等全局绑定（只影响它自己）；包装层持有的原始函数是上值，不可被页面恢复或篡改。页面改写自己的 `pcall` 不能获得未包装的原始 `pcall`。
- TypeLua 的 `async`/`spawn` 调度器在沙箱内运行，受相同预算约束（`type_lua_async_concurrency_gets_the_same_budget`）。

## 3. 网络与隐私

| 威胁 | 缓解措施 | 测试 |
| --- | --- | --- |
| 非 HTTP 协议访问（`file:`、`data:`、`javascript:` 等） | 网络层入口 `validate_http_url` 只允许 `http/https`；重定向的每一跳重新校验；导航地址同样拒绝其他 scheme 并显示明确错误 | `validates_urls_strictly`, `document_fetch_stops_redirect_loops_and_rejects_bad_schemes`, `parses_address_bar_inputs` |
| SSRF / 访问 localhost 与内网服务 | 公共来源页面（来源主机不是 localhost、`*.localhost`、`*.local` 或私有 IP 字面量；且不是 `aura://`）的**跨源**请求与图片请求：解析目标主机，若任一地址属于回环、私有、CGNAT、链路本地、多播、文档/保留网段则在发出前阻断；直连 IP 字面量同样检查；校验后的地址列表用 `resolve_to_addrs` 固定；重定向逐跳重复检查；`no_proxy` 禁用代理防绕过 | `api_fetch_blocks_public_pages_from_reaching_localhost`, `image_fetch_decodes_png_and_respects_limits`（断言被阻断的请求不命中服务器） |
| DNS rebinding | 解析在发送前完成，校验后的全部地址被 `resolve_to_addrs` 固定到该请求的 Client；Client 缓存 30 秒且按地址集合区分；不会“先校验公网 IP 再解析到内网 IP” | 代码路径 + `api_fetch_blocks_public_pages_from_reaching_localhost` |
| 跨站读取受保护数据 | 远程页面 `browser.fetch` 跨源必须通过 CORS：预检（非简单方法/头）、逐跳 `Access-Control-Allow-Origin` 校验、`Access-Control-Expose-Headers` 过滤；策略失败不返回响应体/头；跨源请求禁止设置 `Cookie/Host/Origin/...` | `api_fetch_enforces_same_origin_and_cors` |
| 跨源 Cookie 泄漏 | 跨源 fetch 与跨源图片永不附加 Cookie、也不接受 `Set-Cookie`；仅同源请求带凭据；跨源重定向移除 `Authorization`；重定向到同源时重新判定凭据 | `api_fetch_same_origin_sends_cookies_and_cross_origin_does_not` |
| Cookie 作用域错误 / 持久追踪 | 内存 CookieJar 不写磁盘；拒绝不匹配请求主机的 `Domain`（整条丢弃而非回退为 host-only）与单标签 Domain；`Secure` 仅 HTTPS；`Max-Age` 封顶 400 天；最多 512 条/每域 64 条；设置页可一键清除；`--private` 进程结束即消失 | `rejects_foreign_and_single_label_domains`, `stores_and_sends_basic_cookie`, `path_scoping_and_domain_rules`, `caps_cookie_count_per_domain`, `max_age_zero_deletes_and_small_age_expires` |
| 响应体炸弹 / 无限流 | 每个请求有超时；读取用上限 + `take`，解压后的字节同样受限；文档（2 MiB）、API（2 MiB）、图片（12 MiB）、非 AUI 嗅探（64 KiB）分别限制；超限提前基于 Content-Length 拒绝 | `document_fetch_caps_non_aui_peek_and_aui_body`, `network_error_paths_are_clean` |
| 重定向循环 / 跳转到禁止协议 | 手动重定向，最多 5 次（图片 3 次）；每跳只允许 `http/https` 且拒绝内嵌凭据 | `document_fetch_stops_redirect_loops_and_rejects_bad_schemes` |
| URL 凭据泄漏 | 拒绝包含 `username`/`password` 的 URL（导航与 fetch 均如此） | `document_rejects_credentials_in_url` |
| 恶意图片 | 只允许 PNG/JPEG/WebP/GIF；`image` 解码器限制宽高（8192）、总像素（1600 万）、分配上限（96 MiB）；响应 Content-Type 必须是 `image/*` | `image_fetch_decodes_png_and_respects_limits` |
| MIME 混淆 / 内容嗅探 | 顶层文档必须 `application/aui`，否则不作为内容解析；永远不会把 HTML 当 AuraUI 解析；响应带 `X-Content-Type-Options: nosniff`（演示服务器） | `unsupported_content_is_never_interpreted`, `aui_mime_detection` |
| 混合内容 / HTTPS 降级 | HTTPS 页面通过 `browser.fetch` 或图片请求 HTTP 资源（含重定向）时在连接前被 `is_mixed_content` 拒绝 | `mixed_content_is_blocked_for_https_pages` |
| 企业策略绕过 / 重定向逃逸 | 策略在导航、fetch、图片、设置 setter 强制；`UrlGuard` 在初始请求与每一跳重定向发出前复查（文档/API/图片全部覆盖）；非本地明文 HTTP 可由 `https_only` 拦截 | `url_guard_blocks_before_network_and_on_redirects`、`enterprise_policy_*` |
| IDN 欺骗 | 地址栏检测 `xn--` 标签显示警示图标与说明（HTTP + Punycode 叠加提示） | 地址栏渲染 |
| TLS 校验 | rustls + webpki-roots（Mozilla 根），不提供跳过证书校验的选项 | — |
| 通过页面伪造浏览器 UI/提示 | 页面只能绘制在内容卡片内部；toast 仅内置页可调用；内部页的 toast/动作由引擎写文案；没有全屏 API 或覆盖工具栏的能力 | 引擎动作来源校验 |

### 3.1 私有网段判定

IPv4 被归类为私有/本地/保留的网段：`0.0.0.0/8`、`10/8`、`100.64/10`、`127/8`、`169.254/16`、`172.16/12`、`192.0.0/24`、`192.0.2/24`、`192.168/16`、`198.18/15`、`198.51.100/24`、`203.0.113/24`、`224/4`、`240/4`（含广播）。IPv6：`::`、`::1`、`fc00::/7`、`fe80::/10`、`ff00::/8`、`2001:db8::/32`、以及 IPv4-mapped / IPv4-compatible 形式按内嵌 IPv4 判定。`localhost`、`*.localhost`、`*.local` 被视为本地来源（页面本身来自这些主机时允许跨源访问本地资源，用于本地开发）；**不**用 DNS 结果来判断一个公网域名是否属于“本地来源”（否则解析到内网 IP 的公网域名会获得本地权限）。

## 4. 浏览器状态与动作

- **氛围与时间**：环境效果只使用设备本地时钟与白名单内的 `ambient`（bool）与 `weather`（`auto`/`clear`/`rain`/`snow`/`cloudy`/`mist`）设置；不发起任何网络请求，不请求地理位置权限，粒子状态为纯确定性函数（无外部输入）。
- **动作队列**：每个动作携带来源标签与来源 generation。`Navigate`/`Open`/`Back` 在来源页存在时处理；`SetTitle`/存储/fetch 要求 generation 与当前一致（页面已经跳走或重载后，旧动作自动失效）；`Toast`/`Internal` 还要求来源页是内置页。队列上限 1024，`settle` 有轮次上限，避免脚本制造无限动作/渲染循环（画面错误/超时仍会被捕获）。
- **标签页标题**：清理控制字符、折叠空白、截断 200 字符；URL 进入历史/书签/存储前校验协议与长度；站点存储按 origin 隔离。
- **会话恢复输入**：`state.json` 的解析结果通过 `restore_state` 清洗：只接受 `http/https` 或已知 `aura://` URL；丢弃非法/重复 ID；修复 Space/标签关系；过滤 `file:`/`javascript:` 历史与书签；丢弃非法 origin 的存储；限制所有数量与字节；主题、界面风格（`vintage`/`material`/`glass`）、地域、氛围开关与天气白名单；未知天气回退 `auto`、未知风格回退 `vintage`、氛围默认开启。`malicious_state_file_is_sanitized`、`design_style_and_region_persist_and_rerender_internal_pages` 与 `ambient_weather_settings_default_on_and_persist` 测试覆盖（默认 `ui_style = vintage`；未知值回退；Vintage 不读取地域调色板但仍校验/锁定区域设置以兼容 Material/Glass 切换）。
- **状态文件 I/O**：大小上限 32 MiB；写入先写同目录临时文件并 `sync_all`，再 `rename` 原子替换；Unix 权限 0700/0600；路径固定为 `<data-dir>/state.json`（`--data-dir` 由本机用户提供）。

## 5. 构建与依赖

- TypeLua 编译器桥（Go）被编译为静态库链接进 Rust 二进制；Go 导出函数包裹 `recover()`，异常转为 `TL9000` 诊断而不是让进程崩溃；输入为 C 字符串（NUL 提前拒绝）；桥不执行页面脚本，只解析/检查/输出 Lua 源码。
- Rust 侧对 `source`/`lua_source` 大小设限；编译结果缓存有界（96 条）。
- 依赖树以 `Cargo.lock` 锁定（如用于发布请检查 `cargo audit`）。关键依赖：`mlua`（vendored Lua 5.4）、`rustls`（经 reqwest）、`image`、`eframe/egui`、`serde`、`url`。

## 6. 安全测试索引

自动化测试（`cargo test --workspace`）之外，可用 `rg` 快速找到对应测试：

```bash
rg -n "budget|memory_bomb|coroutine|pcall|cors|private|forbidden|redirect|quota|sanitiz|popup" \
  repos/aui/crates repos/logic/crates repos/browser/crates crates

# 组件仓库测试（各仓库独立 workspace）
(cd repos/aui && cargo test)       # 语言前端 + 约束布局
(cd repos/logic && cargo test)     # 沙箱/预算/TypeLua/运行时
(cd repos/browser && cargo test)   # 网络策略 + 浏览器引擎
# 组合仓库（站点/示例页面渲染）
cargo test --workspace
```

已覆盖的安全相关用例包括：

- 沙箱与预算：`sandbox_removes_unsafe_globals`、`infinite_loop_is_stopped_by_budget`、`infinite_loop_in_callback_is_stopped`、`render_infinite_loop_is_bounded`、`memory_bomb_is_stopped`、`coroutine_infinite_loop_is_stopped`、`coroutine_wrap_loop_is_stopped`、`pcall_loop_cannot_swallow_the_budget_error`、`xpcall_and_close_metamethods_cannot_mask_the_budget_error`、`budget_guards_do_not_break_normal_pcall_and_coroutines`、`type_lua_async_concurrency_gets_the_same_budget`、`timers_fire_once_and_can_be_capped`。
- 属性/树校验：`rejects_unknown_widget_and_bad_props`、`rejects_out_of_range_and_wrong_types`、`fetch_validates_arguments`。
- 隔离与配额：`internal_api_is_absent_on_remote_pages`、`storage_respects_quota_and_is_origin_scoped_in_engine`、`remote_pages_cannot_navigate_to_internal_pages`、`popups_need_a_user_gesture`。
- 网络：`private_ip_classification_is_conservative`、`local_origin_uses_literal_names_not_dns`、`validates_urls_strictly`、`header_rules`、`cors_headers_are_filtered`、`api_fetch_blocks_public_pages_from_reaching_localhost`、`api_fetch_enforces_same_origin_and_cors`、`api_fetch_same_origin_sends_cookies_and_cross_origin_does_not`、`image_fetch_decodes_png_and_respects_limits`、`document_fetch_follows_redirects_and_sets_cookies`、`document_fetch_stops_redirect_loops_and_rejects_bad_schemes`、`document_fetch_caps_non_aui_peek_and_aui_body`、`document_rejects_credentials_in_url`、`network_error_paths_are_clean`、Cookie 单元测试 5 个。
- 状态/持久化：`corrupt_state_file_is_ignored_safely`、`malicious_state_file_is_sanitized`、`session_persists_tabs_history_bookmarks_and_storage`、`design_style_and_region_persist_and_rerender_internal_pages`、`ambient_weather_settings_default_on_and_persist`、`reopen_closed_tab_and_remove_history_entry`。
- 企业策略与混合内容：`policy::tests::*`（默认值、主机模式、严格 schema/枚举、`vintage` 风格策略值与摘要、https_only、主页冲突、符号链接/超大文件）、`enterprise_policy_forces_settings_blocks_navigation_and_shows_managed_banner`、`enterprise_policy_allows_listed_hosts_and_blocks_fetches_and_images`、`profile_policy_file_is_loaded_and_bad_files_are_reported`、`mixed_content_is_blocked_for_https_pages`、`url_guard_blocks_before_network_and_on_redirects`、`internal_policy_snapshot_is_exposed`。
- 界面与主题：`region_palettes_are_distinct_and_well_formed`、`style_names_round_trip`（Vintage 默认/回环、未知回退）、`all_internal_pages_compile_and_render`、`focus_page_renders_and_runs_a_countdown_timer`、`design_style_and_region_persist_and_rerender_internal_pages`。

## 7. 已知限制与未来工作

- **只读公开接口的单文件脚本**：没有 `require`/模块，页面不能加载第三方 TypeLua 库；这同时消除了供应链脚本风险，也限制了可复用性。
- **图片/字体**：远程页面只能加载位图（PNG/JPEG/WebP/GIF），不能加载 SVG（潜在脚本向量）或远程字体。字体只能使用内置字体（编译进二进制的 OFL 字体）或系统 CJK 回退；Vintage 的纸纹、星盘、半调、卷须与边框全部是本地矢量绘制，不增加任何网络或文件读取面。
- **CORS 细节**：凭据模式永远为“省略”；不支持 `Access-Control-Allow-Credentials` 或私有网络访问（PNA）预检的完整语义；跨源非简单请求不允许跟随重定向（更严格但更安全）。
- **DNS 固定缓存**：同一 `(host, port, addrs)` 的 Client 最多复用 30 秒；若 DNS 记录变化，最长 30 秒后生效（不会在校验后悄悄换地址）。
- **系统代理**被禁用；需要代理的用户目前无法联网。
- **无 CSP/权限提示框架**：页面可发起的操作被静态限制在 API 白名单与策略内；没有对应远程摄像头/麦克风/定位等能力（也不存在这些 API）。
- **演示服务器**仅用于本地演示，未按公网生产级 HTTP 服务器加固（无 TLS、无限连接数、每连接一线程）。

如要报告安全问题，请附带最小 `.aui`/脚本或复现步骤；优先把它转化为一个失败的安全测试。

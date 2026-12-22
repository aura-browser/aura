# 企业部署与管理策略（Enterprise Policy）

Aura 内置一个**严格校验、启动时读取**的企业策略层，适合由组织统一下发外观、主页、网络访问边界与隐私开关。策略文件不联网获取，也不由页面脚本修改；桌面外壳在启动前读取策略，非法策略会**拒绝启动**（fail-closed），而不是悄悄忽略。

## 1. 策略文件位置与优先级

按以下顺序查找（越靠前优先级越高）：

1. 环境变量 `AURA_POLICY_FILE` 指定的路径；
2. `<profile>/policy.json`（例如 `~/.local/share/aura/policy.json` 或 `--data-dir` 指定目录）；
3. 系统级 `/etc/aura/policy.json`（建议由管理员以 `root:root`、`0644` 放置）。

安全读取规则：

- 必须是**常规文件**（拒绝符号链接、目录、设备文件）；
- 文件大小上限 **128 KiB**；
- UTF-8 JSON，**拒绝未知字段**（`deny_unknown_fields`），`version` 必须为 `1`；
- 所有主机模式、枚举值、主页 URL 都做规范化与校验；任何一项非法都会让整个策略无效：
  - 桌面外壳（`aura`）打印错误并以退出码 1 退出；
  - 库嵌入方 `Browser::new` 会记录警告并使用无策略默认值（可改用 `new_with_policy` 显式传入已验证策略）。

示例文件见 [`examples/policy.example.json`](../examples/policy.example.json)。

## 2. Schema

```json
{
  "version": 1,
  "blocked_hosts": ["*.tracker.example", "bad.example", "127.0.0.1"],
  "allowed_hosts": ["docs.example", "*.corp.example"],
  "https_only": true,
  "disable_private_mode": true,
  "force_theme": "dark",
  "force_ui_style": "glass",
  "force_region": "chinese",
  "force_ambient": false,
  "force_weather": "rain",
  "homepage": "aura://history"
}
```

所有字段除 `version` 外均可省略：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `version` | 整数，必须为 `1` | 模式版本 |
| `blocked_hosts` | 字符串数组（≤1000，单条 ≤253 字节） | 禁止导航、脚本 `fetch`、图片与重定向访问的主机；`example.com` 仅匹配 exact，`*.example.com` 匹配 `example.com` 及其所有子域；支持 IPv4 与 `[IPv6]`，不允许对 IP 使用通配；只接受 ASCII/Punycode，禁止 scheme、路径、端口、空白、控制字符及多余通配。 |
| `allowed_hosts` | 同上 | 非空时**只允许**这些主机（白名单）；与 `blocked_hosts` 同时存在时，先匹配黑名单，再要求命中白名单。`aura://` 内置页面不受主机名单限制。 |
| `https_only` | 布尔 | 拒绝访问非本地目标的明文 `http://`；`localhost`、`*.localhost`、`*.local` 与私有 IP 字面量保留用于本地开发/内网；仍受 `blocked_hosts`/`allowed_hosts` 约束。 |
| `disable_private_mode` | 布尔 | 禁止 `--private`；桌面外壳启动时检测到该策略会报错退出，不进入隐私会话。 |
| `force_theme` | `"light"` / `"dark"` | 强制明暗主题并锁定 `setTheme` |
| `force_ui_style` | `"vintage"` / `"material"` / `"glass"` | 强制 Vintage 1999 / Material 3 / Liquid Glass 并锁定 `setUiStyle`；摘要中分别显示 Vintage 1999 / Material 3 / Liquid Glass |
| `force_region` | `"japanese"` / `"classic"` / `"chinese"` / `"british"` | 强制地域审美并锁定 `setRegion` |
| `force_ambient` | 布尔 | 强制环境氛围开关并锁定 `setAmbient` |
| `force_weather` | `"auto"` / `"clear"` / `"rain"` / `"snow"` / `"cloudy"` / `"mist"` | 强制天气心情并锁定 `setWeather` |
| `homepage` | 字符串 | 新标签页/首次启动打开的页面：已知 `aura://` 内置页（`newtab`/`focus`/`history`/`bookmarks`/`settings`/`guide`/`search`）或合法 `http(s)` URL；禁止 URL 内嵌凭据，且必须同时满足本策略的主机与 HTTPS 规则。 |

## 3. 强制执行位置

策略在**引擎层**强制执行，不依赖 UI 配合：

- **导航**：`begin_load` 对 http/https URL 检查策略；被拒绝的地址显示「Blocked by organization policy」原生错误页（`PageErrorKind::Policy`）。
- **脚本 fetch**：`handle_fetch_action` 检查目标 URL；拒绝时不投递网络任务，页面 `fetch` 回调收到 `{ ok = false, error = "Blocked by policy: …" }`。
- **图片**：`image_for` 立即返回失败占位（不缓存、不发起请求）。
- **重定向逐跳**：worker 通过 `aura-net` 的 `fetch_document_guarded` / `fetch_api_guarded` / `fetch_image_guarded` 把策略作为 `UrlGuard` 传入，**每一跳重定向在发出请求前都会重新校验**，因此允许域跳转到被禁止域也会被拦截。CORS 预检同样在策略校验之后。
- **设置**：强制项覆盖恢复出的 `state.json` 值；对应 `set_*` 方法直接变为无操作。`ui_style` 可被强制为 `vintage`（默认）、`material` 或 `glass`；`internal_data_now()` 把 `managed`、`policySummary` 与 `locks` 暴露给内置页面，`aura://settings` 显示「Managed by your organization」印章横幅与策略摘要（例如 `design language fixed to Vintage 1999`）并禁用被锁定控件。
- **主页**：`homepage` 在新建标签与全新配置首次打开时使用；在策略加载阶段就校验它必须符合主机/HTTPS 规则，避免管理员配置出立即被自己策略拦截的主页。

## 4. 混合内容与重定向安全

- **HTTPS 页面的混合内容**：HTTPS 页面通过 `browser.fetch` 请求 HTTP API 或加载 HTTP 图片时，`aura-net` 在连接前直接拒绝（包括重定向后的 HTTP 跳转）；页面不会收到响应体，也不会发出请求。
- **重定向**：所有重定向在 `aura-net` 中手动逐跳解析与校验（既有 `validate_http_url` + 私有网段规则 + 新增 `UrlGuard`），并限制跳转次数（文档 5 次、图片 3 次）。
- **IDN 欺骗提示**：地址栏检测到 `xn--` Punycode 标签时显示警示图标与 tooltip，提醒核对拼写；HTTP + Punycode 会组合提示风险。

## 5. 隐私与数据

- 策略只影响本机运行时，不联网、不采集遥测。
- 被强制覆盖的设置保存在进程内有效设置中；正常退出/防抖保存时写入 `state.json`（与普通设置相同的 0600/0700 原子写入与白名单清洗）。如果管理员会临时下发策略，建议结合只读系统级 `/etc/aura/policy.json` 管理。
- Cookie 仍然只保存在内存；关闭/清除即消失。
- 历史页面每条记录可单独删除（`browser.internal.removeHistory(url, visitedAt)`），清空历史/存储/Cookie 的入口保持不变。

## 6. 验证测试

- `aura-browser::policy::tests`：默认策略、模式验证（未知字段、版本、枚举、`force_ui_style: "vintage"` 与摘要、主机模式、IP 通配、非 ASCII、凭据主页）、HTTPS-only 本地例外、主页与策略冲突、符号链接/超大文件拒绝。
- `crates/aura-browser/tests/browser.rs`：
  - `enterprise_policy_forces_settings_blocks_navigation_and_shows_managed_banner`
  - `enterprise_policy_allows_listed_hosts_and_blocks_fetches_and_images`
  - `profile_policy_file_is_loaded_and_bad_files_are_reported`
  - `reopen_closed_tab_and_remove_history_entry`
- `crates/aura-net/tests/http.rs`：`mixed_content_is_blocked_for_https_pages`、`url_guard_blocks_before_network_and_on_redirects`。
- `aura-logic`：`internal_actions_are_queued`（含 `removeHistory`）与 `internal_policy_snapshot_is_exposed`。
- 手工冒烟：`AURA_POLICY_FILE=... aura --private` 被拒绝并退出（exit 1）；策略强制项覆盖配置文件、Settings 显示 managed 横幅且按钮禁用。

## 7. 已知边界

- 策略在启动时读取一次；修改策略文件需重启浏览器生效。
- 策略用于组织内部受管设备/受管配置目录，不试图防御能修改进程内存或替换二进制文件的本机管理员级攻击者。
- 策略不能禁用 `aura://` 内置页面（它们运行在更严格的沙箱中且只提供本地功能）；可用 `homepage` 引导默认入口。
- `https_only` 对本地回环/私有 IP 保留 HTTP 例外，方便本地开发；如需禁止本地目标，请显式把对应主机或 IP 加入 `blocked_hosts`。

## 8. 界面示例

| Vintage 快速切换器（Ctrl+P） | 受管策略下的 Settings（Vintage 1999） |
| --- | --- |
| ![Quick switcher](screenshots/vintage-switcher.png) | ![Managed policy settings](screenshots/vintage-managed-policy.png) |

策略可强制 `force_ui_style: "vintage"`（或切换 Material/Glass），受管 Settings 会显示策略摘要并禁用被锁定控件。

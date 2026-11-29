# Roadmap

## 当前阶段

Agent 面板已支持 Codex 与 Claude Code 双后端（含独立会话保留、模型选择、流式回复、文档引用与工具审批），尚未提交。

## 已完成

- 2026-11-29 22:03 重绘 AI 助手图标：新增符合 `docs/ICONS.md` Nucleo UI Outline 18 规格的自绘双星芒矢量图标 `assets/icons/sparkles.svg`（18×18 网格、1.5 px 描边、MIT），并登记至 `THIRD_PARTY.md` 与 `docs/ICONS.md`（自绘共 21 枚）；`src/agent.rs` 将右下角 44 px 悬浮触发按钮、面板头部 28 px 标识及 AI 回复 28 px 头像统一替换为 `color::primary()` 实心圆底配 `color::primary_foreground()` 双星芒图标（悬浮按钮另加 `color::primary_hover()` 悬停态），不再借用应用图标。

- 2026-11-29 15:54 Agent 面板接入 Claude Code CLI 并支持双后端切换：`src/agent/backend.rs` 抽取共享 `Control`/`Event`/`Client`/`Backend` 分发；`src/agent/claude.rs` 接入 `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --permission-prompt-tool stdio --permission-mode default`，实现握手与模型目录读取（过滤 `default` 与重复项）、`set_model` 切换与恢复默认、忽略 `thinking_delta` 的流式文本输出、`can_use_tool` 审批（允许时回传 `updatedInput`）及 `interrupt` 中断抑制报错；`src/agent.rs` 头部改为 `Codex` / `Claude Code` 切换下拉并各自保留独立会话上下文（`+` 仅重置当前后端，切换目录重置全部会话）；`crates/core/src/store.rs` 的 `Settings` 新增 `agent_backend` 持久化字段。同步更新 `docs/ARCHITECTURE.md`、`README.md`、`CONTRIBUTING.md` 及 `tools/harness/agent_panel.py`。

- 2026-11-28 22:06 Agent 面板改为右下角浮动卡片：宽 420（窄窗自动收窄至下限 240）、高最多 580（矮窗随可用高度裁剪），覆盖在正文上；头部为头像、标题、「已连接」标签、新会话（`+`）和收起（`−`）；用户消息为右侧灰色气泡，AI 回复带头像；输入框为圆角 `Textarea`，下方同一行为工作目录、模型选择和 28 px 圆角发送／停止图标按钮（空输入禁用）；右下角 44 px 头像按钮负责展开收起并拦截穿透点击。去掉面板拖拽宽度、顶栏右上角入口和正文宽度避让；专注模式、画板和版本历史打开时自动隐藏入口和卡片并保留会话；全部组件迁至 `design` token 与滚动条；新增并按 `docs/ICONS.md` 规范修正自绘 `arrow-up` 图标。头像暂用应用图标；标题无会话下拉，因后端尚无多会话；左下为工作目录而非「添加上下文」。修正主合并遗留的 `new_document_window` 调用参数。`agent_width` 设置项保留以兼容旧配置但不再写入。
- 2026-11-26 解决 main（`4a2158a`）合并冲突：`src/app.rs` 顶栏在专注模式下改用 `focus_bar`，否则用保留 Agent 面板宽度避让的 `top_bar`；窗口控件随专注条淡出并保留 Agent 面板拖拽把手；专注模式下隐藏浮在页面上的 Agent 展开按钮。`src/agent.rs` 的界面回放 `home` 阶段适配被移除的主页，改用 `View::Default`。Release workspace 测试、两种配置 Clippy、中英文指南往返及 Agent 面板界面回放通过，尚未创建合并提交。
- 2026-11-25 解决 main（`10a6306`）合并冲突：保留 Agent 工作目录、面板宽度及两侧存储回归测试；外观设置测试适配 `FolderLook`／`look_at`，Markdown 防闪退回归适配 `refresh_external`。Release workspace 测试、三种配置 Clippy、中英文指南往返及 Agent／Markdown 界面回归通过，尚未创建合并提交。
- 2026-11-24 解决 main（`6102152`）合并冲突：主页搜索使用新版 `Field` 并保留 Agent 面板宽度避让；Agent 模型菜单及操作／代码复制按钮适配 main 的设计组件；设置回归适配应用级设置与 FORMAT 5 根目录外观分离。Release workspace 测试、三种配置 Clippy、指南及 Agent／Markdown 界面回归通过，尚未创建合并提交。
- 2026-11-23 解决 main（`47e203d`）合并冲突：`Settings` 同时保留 Agent 工作目录、面板宽度和每个文件夹的外观设置，新增旧配置兼容及保存不丢字段回归；Markdown 刷新回归适配多文件夹存储的 `with` 接口。Release workspace 测试、三种配置 Clippy、指南及 Agent／Markdown 界面回归通过，尚未创建合并提交。
- 2026-11-22 解决 main（`0f408c4`，0.1.14）合并冲突：保留 main 的新版 README 结构并迁入 Local Codex 说明；主页搜索同时为三个操作按钮及 AI 入口留位。AI 回复改用可配置界面字体接口，Markdown 刷新回归按新签名传入当前窗口 ID，移除被 main 的窗口枚举实现替代的冗余字段。Release 测试、三种配置 Clippy、指南及界面回归通过，尚未创建合并提交。
- 2026-11-19 修复恢复 Markdown 文档后窗口激活闪退：`Workspace` 保存所属窗口 ID，刷新、接收外部版本及保存后的兄弟窗口同步均在读取实体前排除当前窗口，避免 GPUI 的窗口重入 panic。新增 `tools/harness/markdown_refresh.py`，不激活窗口，仅操作临时文档库。
- 2026-11-19 按当前源码 `11fcd6e` 重新构建 0.1.13 本地 Apple Silicon DMG：`dist-release.local-wrf3kk5d/quiet-md-0.1.13-release-macos-arm64.dmg`。使用 dist 优化及 `gpui_platform/runtime_shaders`，关闭 `devtools`；临时签名、未公证，未公开发布，保留旧包、已安装应用和真实文档库。
- 2026-11-18 合并 main（`159e3d4`）：解决 CONTRIBUTING.md 冲突，保留 AI 面板使用说明及 main 的 `vendor/zed` 维护流程；适配新版 GPUI 的焦点、滚动边界、菜单锚点和异步测试回调 API。构建说明改用 `gpui_platform/runtime_shaders`，未修改 vendor 源码。
- 2026-11-15 合并 main（`672a1ad`）：解决 README 功能列表与窗口渲染冲突，保留版本历史、拖拽导入和 AI 面板；标题栏／搜索按实际 AI 面板宽度布局。历史预览期间，当前及其他窗口的 AI 引用仍读取当前版本的正文和标题。
- 可折叠面板、目录选择与重启后的目录记忆；折叠保留会话。
- 仅 AI 回复使用只读 Markdown 渲染，用户问题保留原文；支持标题、行内样式、链接、嵌套列表、引用、分隔线、代码块和表格。代码可复制并横向滚动，宽表格可横向滚动，流式未闭合围栏可显示；复用现有解析器，无新增依赖，不创建编辑器或笔记记录。
- 工作目录入口、模型选择与发送／停止位于输入框下方同一行：工作目录在左侧，显示文件夹图标和目录名，长名称截断，悬停显示完整路径；模型选择读取本机模型列表并支持分页，保留跟随配置，切换对下一条消息生效且沿用当前线程；生成期间目录和模型均不可切换，新会话恢复默认选择。
- 展开 Agent 浮动卡片时自动引用当前打开的文档，按文档 ID 去重，输入框上方可移除；切换文档、新会话和选择目录保留引用。发送时导出最新 Markdown 正文，优先读取当前及其他窗口的未保存缓冲区，未打开的文档从文档库读取；读取失败保留输入并阻止发送。添加引用本身不发送内容，首页／设置不自动引用，图片和附件不随正文发送。
- Codex 多轮会话、流式消息、停止、新会话、命令和文件修改审批；未知交互明确拒绝。
- 新会话、切换目录、窗口关闭及应用退出时清理本面板的 Codex 子进程。
- `src/agent.rs` 负责 GPUI 面板，`src/agent/codex.rs` 负责子进程与协议；文档内核不承载 Agent 逻辑。
- 补充使用说明、架构说明、协议回归测试和模拟 Agent 的界面回放。
- 上一轮本地 Apple Silicon DMG：`dist-release.local-233b3_rl/quiet-md-0.1.11-agent-preview-macos-arm64.dmg`，应用名为 Quiet.md Preview，临时签名、未公证，关闭 `devtools`；尚不含右上角入口调整。

## 进行中

- 无。

## 待办

- 接入 Pi，保留各后端独立会话上下文。
- Agent 修改当前笔记时的保存与外部变更协调，待单独设计。
- Windows、Linux 实机验证；跨重启恢复聊天记录尚未实现，当前只记忆工作目录。
- 重拍指南桌面截图：`shared-mock/guides/shots/shots.sh` 本机运行失败，现有截图未修改。

## 阻塞

- 本机仅有 Command Line Tools，缺少 `metal` 编译器，默认预编译着色器的构建检查受阻。已使用 GPUI 平台层的 `gpui_platform/runtime_shaders` 完成构建与验证，不改变默认构建配置。
- 指南重拍脚本的桌面捕获返回 `CGWindowListCreateImage returned null`，且系统返回的壁纸路径已失效；需要可用的系统屏幕捕获环境。面板本身已使用应用内部截图回放验证。

## 最近验证

- 2026-11-29 22:03 AI 双星芒图标与悬浮按钮验证：普通与 `devtools` 两种配置 Release Clippy（`MACOSX_DEPLOYMENT_TARGET=13.0`、`--workspace --all-targets --features gpui_platform/runtime_shaders`、`-- -D warnings`）零警告；`fdl_core` 单测 1 项通过及 `quiet_md` agent 单测 18 项通过（2 项在线测试按原约定忽略）；沙箱外运行 `python3 tools/harness/agent_panel.py` 全套界面回归通过（含 `focus-mode` 按钮显隐断言），并调取浅色与深色模式渲染截图放大核对 44 px 悬浮按钮与 28 px 头部／消息头像的居中、描边锐度与对比度。`git diff --check` 无空白错误。

- 2026-11-29 15:54 Claude Code 接入与双后端完整检查：Release workspace 测试（`MACOSX_DEPLOYMENT_TARGET=13.0`、`gpui_platform/runtime_shaders`，沙箱外）1407 项通过、0 项失败、11 项忽略（含 6 项新增 `agent::claude::tests` 单测与 `settings_keep_agent_and_folder_look`、`l10n` 检查）；普通与 `devtools` 两种配置 Release Clippy（`--workspace --all-targets --features gpui_platform/runtime_shaders -- -D warnings`）零警告；`python3 tools/harness/agent_panel.py`（沙箱外）全套场景通过，覆盖 `Claude Code` 响应、模型切换、`can_use_tool` 允许／拒绝、`interrupt` 中断、切回 `Codex` 保持同一线程及 `agent_backend` 持久化并核对截图；`agent::claude::tests::live_claude_round_trip -- --ignored`（沙箱外，本机 `claude 2.1.332`）两轮引用文档往返通过（11.92 s）。`git diff --check` 无空白错误，无残留 `quiet_md` 进程。

- 2026-11-28 22:48 本地 Apple Silicon DMG：`dist-release.local.VwWdTG/quiet-md-0.2.0-macos-arm64-unsigned.dmg`（20,098,940 字节，SHA-256 `945a8d2236e7cc6b2044af41f8d644abae0abac9fe6fd9f11a1f172bdcee0311`），使用 `dist` profile、关闭 `devtools`、启用 `gpui_platform/runtime_shaders`、ad-hoc 临时签名（未公证）。`plutil -lint`、`codesign --verify --deep --strict`、`hdiutil verify`、只读挂载验证与 `/Applications` 软链、`quiet --version`（`quiet 0.2.0`）及独立临时 `QUIET_MD_HOME` 启动存活 3 秒冒烟测试均通过，随后清理临时库并确认无残留 `quiet_md` 进程。

- 2026-11-28 22:28 浮动面板样式与完整检查：Release workspace 测试（`gpui_platform/runtime_shaders`、`MACOSX_DEPLOYMENT_TARGET=13.0`）1401 项通过、0 项失败、10 项忽略（沙箱外完整跑通，含本地 HTTP 与恢复目录用例）；普通与 `devtools` 两种配置 Release Clippy（`--workspace --all-targets --features gpui_platform/runtime_shaders -- -D warnings`）均零警告；`tools/vendor-sync` 测试 9 项通过、1 项忽略；中英文指南 XML 往返及 6 个指南资源字节一致性检查通过；沙箱外运行更新后的 `tools/harness/agent_panel.py` 全部通过，并通过截图核对浅色、深色、小窗口（500×340）及专注模式隐藏／恢复效果。`git diff --check` 无空白错误。
- 2026-11-26 合并验证：Release workspace 测试（`devtools`）1288 项通过、10 项忽略；普通、`devtools` 两种配置 Release Clippy（`--workspace --all-targets -- -D warnings`）通过，均使用 `gpui_platform/runtime_shaders` 和 `MACOSX_DEPLOYMENT_TARGET=13.0`。中英文指南 XML 往返、6 个指南资源一致性及模拟 Agent 面板回放通过。冲突标记与 `git diff --check` 检查通过。
- 2026-11-25 合并验证：Release workspace 测试（`devtools`）1247 项通过、10 项忽略；普通、`devtools`、`devtools,datatable` 三种配置 Release Clippy（`--workspace --all-targets -- -D warnings`）通过，均使用 `gpui_platform/runtime_shaders` 和 `MACOSX_DEPLOYMENT_TARGET=13.0`。中英文指南 XML 往返、6 个指南资源一致性、完整模拟 Agent 面板回放及 Markdown 刷新防闪退回归通过。测试使用临时文档库；沙箱内恢复目录及本地 HTTP 用例因权限失败，沙箱外完整重跑通过。无未解决索引项，本次修复文件空白检查通过；全量暂存的 5 处空白提示来自与 main 完全一致的 4 个 vendor 补丁，保留原样。
- 2026-11-24 合并验证：Release workspace 测试（`devtools`）1046 项通过、8 项忽略；普通、`devtools`、`devtools,datatable` 三种配置 Release Clippy（`--all-targets -- -D warnings`）通过，均使用 `gpui_platform/runtime_shaders` 和 `MACOSX_DEPLOYMENT_TARGET=13.0`。中英文指南 XML 往返、6 个指南资源一致性、完整模拟 Agent 面板回放及 Markdown 刷新防闪退回归通过；截图确认主页搜索与右侧按钮无重叠、模型菜单正常。测试使用临时文档库、独立 `QUIET_MD_ROOTS` 和英文测试配置；恢复及本地 HTTP 用例在沙箱外验证通过。旧设置回归已适配新存储职责；未配置多根目录／英文时分别触发根目录改名限制／字体英文断言。无未解决索引项，本次修复文件空白检查通过；全量暂存空白提示涉及四个文件，内容均与 main 完全一致，保留原样。
- 2026-11-23 合并验证：Release workspace 测试（`devtools`）1121 项通过、8 项忽略；普通、`devtools`、`devtools,datatable` 三种配置 Release Clippy（`--all-targets -- -D warnings`）通过，均使用 `gpui_platform/runtime_shaders` 和 `MACOSX_DEPLOYMENT_TARGET=13.0`。指南 XML 往返、6 个指南资源一致性、完整 Agent 面板回放及 Markdown 刷新防闪退回归通过。测试仅使用临时文档库；首轮恢复副本用例因沙箱权限失败，沙箱外完整重跑通过。无未解决索引项，本次修改文件空白检查通过；全量暂存 diff 的 10 处空白提示来自与 main 完全一致的两个 vendor 补丁，保留原样。
- 2026-11-22 合并验证：Release workspace 测试（`devtools`）972 项通过、8 项忽略；普通、`devtools`、`devtools,datatable` 三种配置 Release Clippy（`--all-targets -- -D warnings`）通过；本机均启用 `gpui_platform/runtime_shaders`，设置 `MACOSX_DEPLOYMENT_TARGET=13.0`。指南 XML 往返及 6 个指南资源一致性通过。完整模拟 Agent 面板回放和 Markdown 刷新防闪退回归通过；主页截图确认搜索、三个操作按钮及 AI 入口无重叠。测试仅使用临时文档库，恢复用例与图形回放在获得沙箱外权限后通过。本次修改文件空白检查通过；完整暂存 diff 的 9 处空白提示来自与 main 完全一致的两个 vendor 补丁，保留原样。
- 2026-11-19 修复版 DMG：`dist-release.local-prz7w6rp/quiet-md-0.1.13-release-macos-arm64.dmg`，30,586,936 字节，SHA-256 `15487d7b044af9ff8b2334f039f8169506516d13fc0aff51b4df760462ccdb3e`。dist 构建、镜像 CRC、只读挂载、签名、arm64、包内二进制及 dSYM UUID 匹配通过，验证挂载已卸载。成品在临时库启动 15 秒无 panic，核对本机打开记录确认实际打开已有 `Startup.md`，随后仅结束本次测试进程。临时签名、未公证，关闭 `devtools`，未公开发布或替换已安装应用；验证文件与调试符号保留在产物目录。
- 2026-11-19 Markdown 闪退回归：修复前在窗口回调栈内刷新稳定复现 `attempted to read a window that is already on the stack`；修复后，同一回归覆盖回调内刷新、外部版本同步到两个窗口、未保存内容保护及镜像保存状态，全部通过。Release workspace 测试 852 项通过、6 项忽略，普通／devtools 两种 Release Clippy（`--all-targets -- -D warnings`）、指南 XML 往返、指南资源一致性及 `git diff --check` 通过；本机均使用 `gpui_platform/runtime_shaders`，未修改文档内核或用户数据。
- 2026-11-19 本地 DMG 重建：dist 构建、Release workspace 测试（852 项通过、6 项忽略）、普通／devtools 两种 Release Clippy（`--all-targets -- -D warnings`）、指南 XML 原样往返及 6 个指南资源一致性通过。恢复文件测试首轮受沙箱权限阻止，沙箱外完整重跑通过。DMG CRC、只读挂载、Applications 入口、版本、签名、thin arm64、包内二进制一致性及 dSYM UUID 检查通过，验证挂载已卸载。新包在临时文档库启动 15 秒仍存活、无 panic，随后仅结束本次测试进程；不代表已定位或修复此前报告的闪退。DMG 为 30,586,334 字节，SHA-256 `147a17ca29cb4cf9b527ac4a6677e6ad29898ca013b0f07b980e0b9e0a6d4865`，验证记录和调试符号位于产物目录。
- 2026-11-18 合并验证：普通／devtools Release workspace 测试均为 847 项通过、6 项忽略，两种配置的 Clippy（`--all-targets -- -D warnings`）通过；本机命令均设置 `MACOSX_DEPLOYMENT_TARGET=13.0` 并启用 `gpui_platform/runtime_shaders`。2000 个随机种子的编辑测试、指南 XML 往返和 6 个指南资源一致性通过。完整 Agent 界面回放及模型菜单截图检查通过，覆盖对话、折叠、审批、停止、模型／目录切换、目录及宽度记忆、Markdown／代码复制和滚动、跨窗口与历史预览引用、读取失败保留输入及子进程清理。
- 本轮冲突标记及未解决索引项已清除，本次修改的 6 个文件空白检查通过。全量暂存 diff 有 95 处上游空白提示，涉及 30 个 vendor／许可证文件；逐个核对内容哈希均与 `MERGE_HEAD` 一致，未修改第三方源码或补丁上下文。
- 2026-11-15 合并验证：普通／devtools Release workspace 测试均为 239 项通过、5 项忽略；两种配置的 Clippy（`--all-targets -- -D warnings`）通过，均附加 `gpui/runtime_shaders`。2000 个随机种子的编辑测试、指南 XML 往返、6 个指南资源一致性及完整 AI 面板界面回放通过；回放新增本窗口和其他窗口历史预览时读取当前正文、预览标题与当前标题隔离的场景，测试配置从 Cargo.toml 读取当前版本以避免更新弹窗干扰。冲突标记、未解决索引项及 diff 空白检查通过。
- 本机 Codex CLI 为 `0.169.0`，支持 App Server 和协议 schema 导出。
- `cargo test --release --locked --workspace --features gpui/runtime_shaders,devtools`：210 项通过，5 项按原约定忽略，含需要单独运行的真实 Agent 测试；覆盖模型分页、过滤、恢复配置模型、失败重试、文档引用 Markdown 导出和消息边界，以及回复 Markdown 结构／样式、有序编号和逐字符流式前缀。
- `live_codex_round_trip -- --ignored`：本机已登录 Codex 读取合成文档并在下一轮保留上下文，两轮真实对话通过，未发送用户笔记。
- `python3 tools/harness/agent_panel.py`：多轮对话、折叠保留、审批允许/拒绝、停止、新会话、含空格目录、目录切换、重启记忆及子进程清理通过。
- Release Clippy：普通和 `devtools` 两种配置均通过 `-D warnings`，均附加 `gpui/runtime_shaders`；`vendor/xattr` 保留原有 5 条依赖弃用警告。
- 内置指南 XML 原样往返通过，6 个指南资源与源文件一致，`git diff --check` 通过。
- 本地 DMG：20,377,171 字节；完整性校验、只读挂载、Applications 入口、Info.plist、应用签名、thin arm64 架构及挂载后二进制与签名源逐字节一致性验证通过。校验摘要和详细结果保存在产物目录的 `.sha256` 与 `verification.json`。

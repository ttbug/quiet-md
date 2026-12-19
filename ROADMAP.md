# Roadmap

## 当前阶段

已解决 main（`a7b07ab7`）合并冲突，沿用上游应用设置模块拆分并保留 Agent 设置字段与兼容性回归；未创建合并提交。设置回归及核心库测试通过（1326 项通过、21 项忽略）；完整检查受架构依赖检查及本机缺少 Metal 编译工具阻塞。AI 对话与 Memos 功能保留，真实实例联调待确认。

## 已完成

- 2026-12-19 修复 Agent 与上游版本历史重构的编译不兼容：改用 `Versions` 保存的预览和历史状态，保留历史预览时读取实时正文及禁止写入的行为，并适配回放入口。`devtools` 编译检查与完整模拟 Agent 界面回放通过。基于当前未提交的合并结果构建 0.2.13 arm64 本地测试包 `dist-release.vOmIGC/quiet-md-0.2.13-macos-arm64-unsigned.dmg`，启用 `runtime_shaders`，ad-hoc 签名、未公证；镜像校验、只读挂载、签名、架构及 CLI 版本检查通过，尚未启动包内应用。SHA-256：`d69a28341a654cd262e64b978ebc481bdb655c32a942eee6e8b8f8ac5a55f0ac`。

- 2026-12-19 解决 main（`a7b07ab7`）的 `store.rs` 冲突：沿用 `app_settings.rs` 的类型定义与 Store 重导出，把 `agent_directory`、`agent_backend`、`agent_width` 迁至新 Settings，保留旧配置读取、外观独立和保存不丢字段的回归。设置回归通过；核心库测试在沙箱内的 9 项权限失败经沙箱外重跑消除，最终 1326 项通过、21 项忽略。完整检查未通过：Agent／Memos 直接依赖 Workspace 触发上游新增 DSM 规则，本机缺少 `metal` 导致 GPUI 构建失败；暂存内容另有上游 `.git-blame-ignore-revs` 第 38 行尾随空格。本次冲突文件空白检查通过，未进行桌面回放，未创建合并提交。

- 2026-12-17 解决 main（`92e90e6a`）的三份文档冲突：`CONTRIBUTING.md` 保留本地 AI 对话说明并采用上游 GPUI 0.3.0／`vendor/gpui` 维护说明；图标许可文档合并 AI 图标与上游全部折叠图标，实际为 86 个 Nucleo 界面图标、30 个自绘界面图标及 177 个编辑器图标。`src/agent.rs`、`src/memos.rs` 和 `src/devtools.rs` 等待异步开窗及回归完成，保留原有断言；AI 回放改为按锚点点击审批、按名称切换后端，校准代码复制／滚动位置，并补齐专注模式必须先打开文档的前置条件。workspace 测试 2567 项通过、37 项忽略，两种配置的全目标 Clippy、中英文指南往返、Memos 多窗口及完整 AI 回放通过；未调用真实模型或 Memos，未创建合并提交。

- 2026-12-13 解决 main（`41f15388`）的两份图标许可文档冲突，保留双方新增图标；界面图标为 86 个 Nucleo 和 29 个自绘，编辑器图标为 30 个 Nucleo、58 个 Lucide 和 89 个自绘。SVG 清单逐项核对、workspace 测试及冲突文件空白检查通过；未运行桌面回放或真实服务联调，未创建合并提交。

- 2026-12-11 解决 main（`366d03b8`）的 5 个文件冲突：同步页与组件预览采用上游新增的自托管输入参数，保留 Memos 卡片、目标目录更新及打开笔记保护；中文 README 同时保留本地 AI 写作与上游插件说明。图标文档按实际清单统一为 86 个 Nucleo 界面图标、27 个自绘界面图标、178 个编辑器图标（30 个 Nucleo、58 个 Lucide、90 个自绘）及 113 个 Excalidraw 图标。Memos 测试数据补齐上游 `Entry::props`。临时库 workspace 测试 2404 项通过、34 项忽略，devtools 全目标 Clippy 零警告，图标清单、冲突标记与暂存内容空白检查通过；未运行桌面回放、未连接真实 Memos，未创建合并提交。

- 2026-12-10 解决 main（`c3d64c05`）合并冲突：以 main 为基准恢复无关历史差异，包括版本号、CI、CLI、云服务、指南和 vendor 文件；从 `c8c82359` 迁回 Agent／Memos 的模块声明、Workspace 生命周期、持久化设置、选区「问 AI」、同步设置页、组件预览及回归入口，修复源码存在但功能未接入的问题。Memos 测试适配 main 新增的 Entry 别名和标签字段。workspace 编译、2078 项测试、普通／devtools 全目标 Clippy、中英文指南往返及 Agent／Memos 界面回归通过；34 项测试按项目配置忽略，未调用真实 Agent 或 Memos，未创建合并提交。

- 2026-12-10 解决 main（`c86bed5e`）合并冲突并恢复异常删除的本机对象库链路：保留 Home Screen「新建文档」快捷入口及其 iOS／Android 打包资源、文档信息行默认仅显示修改时间、移动端长按拼写菜单；`b8543992` 曾以单父提交带入大幅精简树并删除 `objects.rs` 等功能，已从 main 恢复本机对象库、版本历史、文件夹表、JSON 格式化及其调用链，并保留当前分支 Agent／Memos 功能。Clippy、对象库 20 项（1 项忽略）、云同步 69 项（1 项忽略）和历史相关回归通过；未创建合并提交。

- 2026-12-09 Memos 新增同步范围选择：设置页可在「仅我的笔记」和「可见的全部笔记」间切换并立即保存；默认保持仅当前账号，可见范围会同步其他创建者的顶层 Memo，同步状态按范围隔离。列表筛选兼容不支持 `parent` 的旧实例并自动重试；HTTP 错误带服务端首行详情且忽略 HTML。目标文件夹列表改为顶层库及一级子目录，不再把嵌套目录、普通笔记或带斜杠路径列为目标。13 项核心测试、2 项 UI 目标列表测试和相关主程序 Clippy 通过；未连接真实实例，未重建 DMG。

- 2026-12-09 Memos 支持库内子文件夹目标：设置按库名／相对路径列出顶层库及子目录，切换立即保存本机配置，无需连接成功；保存失败提示错误并保留原选择。引擎使用所属顶层库的 Store、锁和资源目录，通过 `create_markdown_in` 写入子目录，状态按目标路径隔离，不创建嵌套库元数据。中英文 README、架构、设计说明及回归文档已更新；9 项核心测试、Release devtools 构建、零警告 Clippy 和配置／双窗口图形回归通过，未重建 DMG。

- 2026-12-09 修复 Memos 按钮点击崩溃：`src/memos.rs` 从当前 `Window` 直接获取 Workspace，只通过句柄读取其他窗口，避免 `attempted to read a window that is already on the stack`；三个操作按钮共用修复路径，保留当前窗口、其他窗口及原有笔记保护列表。Release devtools 构建、零警告 Clippy 与临时库双窗口图形回归通过；未重建 DMG。

- 2026-12-08 Memos 手动单向增量导入：设置 › 同步新增实例地址、系统凭据库令牌、目标顶层文件夹、测试连接及立即同步；通过当前 `/api` 协议下载当前账号的普通及归档 Memo，一条一篇 Markdown，附件和内嵌图片落盘。按实例／账号／目录保存映射、远端指纹、本地基线及重叠水位；分页完整成功才推进水位，失败可重试，重复同步不重复创建，本地已打开、修改或缺失的笔记跳过，远端删除不影响本地。沿用 Store 锁与保存机制，组件库同步页加入不联网的可操作预览；中英文 README、架构与协议设计文档已补齐。8 项核心回归、workspace 编译、普通和 devtools 全目标 Clippy、设置页与组件库深浅色截图及空地址错误提示回放通过；未连接真实 Memos，未提交或发布。

- 2026-12-07 解决 main（`1db094b2`）合并冲突：保留 Agent 面板自动引用当前文档的订阅，接入窗口恢复可见时的统一磁盘轮询；图标文档保留双方新增内容，并按实际文件统一为 177 个编辑器图标（29 个 Nucleo、58 个 Lucide、90 个自绘）。workspace 编译、Agent Release 测试（28 项通过、2 项忽略）及暂存内容空白检查通过；未进行桌面回放，未创建合并提交。

- 2026-12-06 解决 main（`9a5a6143`）的图标文档冲突：保留 Agent 与上游新增图标，核对实际 SVG 清单，统一为 86 个 Nucleo 界面图标、26 个自绘界面图标及 173 个编辑器图标（25 个 Nucleo、58 个 Lucide、90 个自绘）；图标清单、冲突标记及 workspace 编译检查（`gpui_platform/runtime_shaders`）通过，未创建合并提交。

- 2026-12-05 解决 main（`70662a42`）的三处文档与忽略规则冲突：`.gitignore` 保留临时目录、Cloud 依赖及生成的 Xcode 工程忽略项；`THIRD_PARTY.md` 和 `docs/ICONS.md` 合并 Agent 与同步功能的自绘图标说明，并按实际 SVG 清单统一为 86 个 Nucleo 界面图标、23 个自绘界面图标及 171 个编辑器图标。图标清单、忽略规则及冲突检查通过，冲突文件已暂存，未创建合并提交。

- 2026-12-05 解决 main（`31d0a795`）合并冲突：`src/app.rs` 同时保留 Agent 文档引用订阅与窗口可见性监听、Agent 面板显示条件与鼠标后退／前进监听。Release workspace 测试和普通／devtools 两种配置 Clippy 通过，未创建合并提交。

- 2026-12-03 解决 main（`6034b27e`）合并冲突：`src/app.rs` 保留 Agent 面板的显示条件，并接入 main 的窗口根焦点管理与侧栏键盘分区。Release workspace 测试和普通／devtools 两种配置 Clippy 通过，未创建合并提交。

- 2026-12-02 解决 main（`9124e41a`）合并冲突：`src/app.rs` 同时保留当前分支的 Agent 面板和 main 的快速笔记路径／名称字段初始化与事件订阅。未解决索引项与冲突标记已清除，完整检查通过，尚未创建合并提交。

- 2026-11-30 修复超长引用指向旧磁盘正文：`src/agent/context.rs` 在准备 `read_via_cli` 指针时记录对应引用；`src/agent.rs` 发送前重新加载这些文档并比较标题与导出的 Markdown，磁盘版本不同或读取失败时保留输入、阻止发送并提示先保存。未降级的正文引用不增加磁盘读取；保存后仍可发送指针。同步中英文 README、架构说明与 Agent 回放。

- 2026-11-30 超限文档引用自动降级为 CLI 按需读取：`src/agent/context.rs` 与 `src/agent.rs` 保留单篇 2 万、总内联 4 万字符预算，并在读取文档引用时附带磁盘文件路径（`file_path`）与非本地文件的所属笔记库根目录（`library`）。当磁盘文档引用超过单篇或总内联预算时不再阻断发送，自动降级为仅发送 `id`、`title`、`read_via_cli: true`、`library`、`path`、`chars` 的指针条目，省略 `markdown` 且不占用后续小文档的内联预算，会话 hash 缓存记为 `None` 以便后续缩短时恢复内联；`document_role` 说明 `read_via_cli=true` 时不得复用旧正文，应通过 `quiet` CLI 或直接读取路径获取内容。纯文本选区引用（无磁盘路径）超限仍保持报错并保留输入，不做截断。同步更新中英文 README、`docs/ARCHITECTURE.md` 与 `tools/harness/README.md`。

- 2026-11-29 Agent 流式处理与空闲唤醒优化：每个后端一次 `poll` 最多应用 256 个事件，Delta 仅更新文本并标记变更，批次结束后每条变更消息解析一次 Markdown；仍使用全文解析，不视为增量解析器。UI 通过容量为 1 的异步通知通道按需唤醒，两个后端将 stdout 行与控制命令合并到同一阻塞接收通道，移除空闲时的 50 ms／15 ms 定时轮询；仅事件批次达到上限时延迟 16 ms 继续处理。显式声明已有依赖树中的 `async-channel`，并补齐在线测试所需的 `Duration` 导入。

- 2026-11-29 面板接入笔记库 CLI 上下文：新增 `src/agent/tools.rs`，通过共用的 `agent_connect::bundled_cli` 定位应用旁的 CLI，向每个后端首次发送的提示词注入绝对 CLI 路径、可用库名称／路径、当前文档所属库和按需执行 `quiet guide` 的简短指引。检索通过显式 `--library` 指定库，工作目录保持独立，不依赖全局 PATH／skill，不自动安装或附加整库正文；CLI 或库元数据变化时更新，重连、新会话、错误与中断后补发，未变化时不重复注入。CLI 缺失／无可用库时上下文明示不可用，普通聊天仍可使用；未保存正文以文档引用为准，指引要求通过回复操作处理当前未保存内容。同步 README、架构和回放说明，无新增依赖。

- 2026-11-29 引用正文去重与大小限制：新增 `src/agent/context.rs`，复用已有 `sha2`，以文档 ID 和标题／Markdown 的 SHA-256 判断正文是否变化；每个后端会话独立缓存 hash，首次或变化时发送正文，其他轮次只发送当前引用 ID／标题清单，移除时显式更新清单。缓存仅在控制通道接受发送后更新；错误和中断使 hash 失效以便重试补发，退出、重连、新会话与目录切换清空缓存。单篇引用标题与 Markdown 上限 2 万字符、全部活动引用合计上限 4 万字符，选区与未变化引用同样计入；超限保留输入并阻止发送，不截断正文、不启动后端。缓存不保留正文，未增加依赖。同步中英文 README、架构和界面回放说明。

- 2026-11-29 AI 写作闭环：正文选区右键「问 AI」开启当前后端的新会话并清除全文引用，仅发送捕获的选中文字；面板新增「润色／总结／续写」快捷指令，填入提示词后由用户发送；回复提供「插入到文档／替换选区」，绑定发送时的文档 ID、弱编辑器实体、版本和选区，移动光标不会改变目标，原文变化、切换／重开文档、只读和历史视图时拒绝回写。复用 Core 粘贴与 `Editor::changed()`，保留 Markdown 格式、正常保存／同步和一次撤销；暂不支持标题、整块和单元格区域选择。新增 `src/agent/document.rs` 与临时库回放断言，同步中英文 README、架构和回放说明。补齐已有轮询优化改动遗漏的两处测试 `Duration` 导入。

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

- Memos：使用实际实例地址与个人访问令牌验证当前 `/api` 协议及真实附件下载；系统凭据库写入、Windows／Linux 实机行为待确认。当前只接受 HTTPS 地址，不兼容旧版 `/api/v1`。

- 接入 Pi，保留各后端独立会话上下文。
- Agent 修改当前笔记时的保存与外部变更协调，待单独设计。
- Windows、Linux 实机验证；跨重启恢复聊天记录尚未实现，当前只记忆工作目录。
- 重拍指南桌面截图：`shared-mock/guides/shots/shots.sh` 本机运行失败，现有截图未修改。

## 阻塞

- 本机仅有 Command Line Tools，缺少 `metal` 编译器，默认预编译着色器的构建检查受阻。已使用 GPUI 平台层的 `gpui_platform/runtime_shaders` 完成构建与验证，不改变默认构建配置。
- 指南重拍脚本的桌面捕获返回 `CGWindowListCreateImage returned null`，且系统返回的壁纸路径已失效；需要可用的系统屏幕捕获环境。面板本身已使用应用内部截图回放验证。

## 最近验证

- 2026-12-16 至 17 main 合并：Rust 1.100.1，`MACOSX_DEPLOYMENT_TARGET=13.0`，quick profile，`gpui_platform/runtime_shaders,devtools`。workspace 全目标编译和测试通过（2567 项成功、0 项失败、37 项忽略），最终 Agent 定向复验 28 项成功、2 项忽略；最终普通／devtools 两种配置的 workspace 全目标 Clippy（`-D warnings`）通过，中英文指南 `library_round_trips -- --ignored` 通过。`memos_windows.py` 及 `agent_panel.py` 在临时库中通过，覆盖多窗口保护、目标设置、双后端、审批／停止、文档引用与写回、超限降级和真实 CLI 的模拟检索；无本仓库测试应用进程残留。验证日志位于 `/private/tmp/quiet-merge-verify-92e90e6-3_ku22fe/`，完整 AI 回放产物位于 `/private/var/folders/8g/txzbcbr15ds16kk4dwlthj9h0000gn/T/quiet-agent-panel-pvt1tqpw/`。回放中曾一次以退出码 0 提前退出、未生成最终截图，同版本全新临时库复跑通过，原因待确认；未调用真实 Agent 或 Memos。全量暂存 diff 的 39 处空白提示来自 14 个上游夹具／vendor 补丁文件，索引内容哈希均与 `MERGE_HEAD` 一致，保留原样。

- 2026-12-13 本地 Apple Silicon DMG：`dist-release.nCjAnF/quiet-md-0.2.11-macos-arm64-unsigned.dmg`，23,928,297 字节，SHA-256 `af7e70e31cb5fbbfeae180c689a5d8824bba2b040b6c2d42a5d0aa045f289419`。使用 dist profile、`gpui_platform/runtime_shaders`，ad-hoc 签名、未公证；镜像、签名和 arm64 检查通过，临时笔记库的 10 项应用自检通过。未内置 Web 面板，首次使用需联网获取；未验证真实服务登录。

- 2026-12-11 main 合并：`MACOSX_DEPLOYMENT_TARGET=13.0 cargo test --profile quick --workspace --locked --offline --no-fail-fast --features gpui_platform/runtime_shaders,devtools` 在沙箱外独立临时 `QUIET_MD_HOME` 下完成，2404 项通过、0 项失败、34 项忽略；同 profile、features 的 workspace 全目标 Clippy（`-D warnings`）通过。图标文档与实际 SVG 清单、无未解决索引项、源码与文档无冲突标记、暂存内容空白检查通过。依赖下载后离线完成验证；本次未运行桌面界面回放或真实服务联调。

- 2026-12-10 main 合并：`cargo check --workspace --locked --features gpui_platform/runtime_shaders,devtools`、`cargo build --profile quick --workspace --locked --features gpui_platform/runtime_shaders,devtools --offline` 通过；quick profile 下普通／devtools 两种配置的 workspace 全目标 Clippy（`-D warnings`）通过。沙箱内全量测试的本地端口、系统 API 和部分文件操作被拒绝，使用独立临时 `QUIET_MD_HOME` 在沙箱外复跑同一 workspace 测试，2078 项通过、34 项忽略；两套内置指南的 `library_round_trips -- --ignored` 分别通过。`memos_windows.py` 与 `agent_panel.py` 使用临时库和模拟后端通过，覆盖双窗口保护、设置持久化、双后端独立会话、折叠／停止／审批、文档引用与写回、引用预算和笔记库 CLI 上下文。相对 main 的差异空白检查通过，CI／vendor／指南／云服务／CLI 等范围与 main 一致；未进行真实服务联调及跨平台实机验证。

- 2026-12-09 Memos 范围与目标列表：`cargo test --profile quick --locked -p fdl_core memos` 13 项通过；`cargo test --profile quick --locked -p quiet_md memos --features gpui_platform/runtime_shaders,quiet_md/devtools` 2 项通过；主程序 Clippy（`gpui_platform/runtime_shaders,quiet_md/devtools`，`-D warnings`）通过。默认 `scripts/check.sh --dev memos` 因当前环境找不到 `metal` 在 `gpui_apple` 构建阶段失败，改用项目既定 runtime shaders 配置复验。未联网或访问真实笔记库／凭据；空白检查通过。

- 2026-12-09 Memos 子目录与即时保存：`cargo test --release --locked -p fdl_core memos::tests` 9 项通过；覆盖子目录写入所属库索引、目标状态隔离、重复同步、更新和越界目标拒绝。Release devtools 构建与主程序 Clippy（`gpui_platform/runtime_shaders,devtools`，`-D warnings`）通过；沙箱外临时库 `memos_windows.py` 验证即时保存、新面板恢复、保存失败保留原选择及双窗口保护，进程正常退出。未联网或访问真实笔记库／凭据；空白检查通过。

- 2026-12-09 Memos 窗口读取回归：`cargo build --release --locked --features gpui_platform/runtime_shaders,devtools`、对应主程序 Clippy（`-D warnings`）及 `python3 tools/harness/memos_windows.py` 通过。图形回归沙箱内启动超时，沙箱外通过，覆盖当前窗口在回调栈中、其他窗口及已有保护列表；使用临时笔记库，不联网、不访问凭据，测试进程正常退出。

- 2026-12-08 Memos：临时 `QUIET_MD_HOME` 下 `cargo test -p fdl_core --lib memos::tests --offline` 8 项通过，覆盖分页、账号隔离、时间类型筛选与一秒重叠、去重更新、本地修改／打开保护、附件失败重试、内嵌图片、空格目录、外部附件不带令牌、重复分页拒绝及状态丢失去重。workspace `cargo check` 与普通／devtools 的 `cargo clippy --workspace --all-targets -- -D warnings` 通过，均启用 `gpui_platform/runtime_shaders`；devtools Debug 构建通过，链接器提示 `__eh_frame` 超过 compact unwind 编码上限。设置页深浅色及空地址错误提示、组件库可操作预览及深色切换已截图检查，产物位于 `/private/tmp/quiet-memos-ui-zkpu5mfc`。真实实例和真实凭据库写入未测，未运行提交前完整 Release 检查。

- 2026-12-05 main（`70662a42`）合并验证：沙箱外 Release workspace 测试 1839 项通过、0 项失败、27 项忽略，启用 `gpui_platform/runtime_shaders`，设置 `MACOSX_DEPLOYMENT_TARGET=13.0`，使用临时 `QUIET_MD_HOME`。沙箱内首次运行因 crates.io DNS 解析失败未启动测试；沙箱外下载依赖后完整重跑通过。界面与编辑器图标清单逐项覆盖全部 SVG，文档计数一致；三项忽略规则、未解决索引项、冲突标记及本次四个文件的空白检查通过。全量暂存区的空白提示涉及 13 个文件，内容哈希均与 `MERGE_HEAD` 一致，保留原样。本次未运行 Clippy 或桌面界面回放，未创建合并提交。

- 2026-12-05 合并验证：沙箱外 Release workspace 测试（`devtools`）1733 项通过、0 项失败、14 项忽略；普通与 `devtools` 两种配置 Release Clippy（`--workspace --all-targets -- -D warnings`）通过。均启用 `gpui_platform/runtime_shaders`，设置 `MACOSX_DEPLOYMENT_TARGET=13.0`；测试使用临时 `QUIET_MD_HOME`。未解决索引项、源码冲突标记及本次修改文件空白检查均通过。未进行桌面界面回放。

- 2026-12-03 合并验证：沙箱外 Release workspace 测试（`devtools`）1555 项通过、0 项失败、12 项忽略；普通与 `devtools` 两种配置 Release Clippy（`--workspace --all-targets -- -D warnings`）通过。均启用 `gpui_platform/runtime_shaders`，设置 `MACOSX_DEPLOYMENT_TARGET=13.0`；测试使用临时 `QUIET_MD_HOME`／`QUIET_MD_ROOTS`。沙箱内存储与本地 HTTP 用例失败，沙箱外完整重跑通过。本次修改文件空白检查通过；暂存区 6 处空白提示来自与 `MERGE_HEAD` 完全一致的两个 vendor 补丁，保持原样。未进行桌面界面回放。

- 2026-12-02 合并验证：沙箱外 `scripts/check.sh` 全部通过；Release workspace 测试 1508 项通过、0 项失败、12 项按原约定忽略，vendor-sync 测试 9 项通过、1 项忽略，中英文指南往返及资源一致性检查通过，普通与 `devtools` 两种配置 Release Clippy 均零警告。仅通过临时 Cargo 包装器为 workspace 检查启用 `gpui_platform/runtime_shaders`，设置 `MACOSX_DEPLOYMENT_TARGET=13.0`，使用临时 `QUIET_MD_HOME`／`QUIET_MD_ROOTS`，未修改检查脚本、CI 或真实笔记库。沙箱内两项存储测试因权限失败，沙箱外复跑通过。本次修改文件空白检查通过；全量暂存的两处空白提示来自与 `MERGE_HEAD` 内容哈希相同的 `vendor/zed/patches/0038-windows-rtl.patch`，保留原样。

- 2026-12-01 本地 Apple Silicon DMG：`dist-release.YUoAsW/quiet-md-0.2.1-macos-arm64-unsigned.dmg`，18,915,269 字节，SHA-256 `9fe1334bfc920ca31066ebdd63d307a7fe08a45282db1fbec7a13227bcdd4a77`。使用 `dist` profile、关闭 `devtools`、启用 `gpui_platform/runtime_shaders`；ad-hoc 签名、未公证，仅供本地验收。脚本完成签名、镜像完整性和只读挂载验证；SHA-256、主程序及 CLI 的 arm64 架构、`quiet --version` 与临时笔记库中的 9 项应用自检通过。

- 2026-11-30 本地 Apple Silicon DMG：`dist-release.vVwQFF/quiet-md-0.2.0-macos-arm64-unsigned.dmg`（18,995,798 字节，SHA-256 `bdbe5e58c4b8b1fb2fdbdb92e06b6f1e9066dd18def0cb02f9865d677cc8b84c`）。按用户确认使用 `dist` profile、关闭 `devtools`、启用 `gpui_platform/runtime_shaders`，ad-hoc 临时签名、未公证，仅供本地验收。`scripts/release.sh` 完成 Info.plist、应用与 DMG 签名、镜像完整性、只读挂载及 Applications 入口验证；DMG／更新 ZIP 的 SHA-256、主程序与 CLI 的 arm64 架构、`quiet --version` 均通过。`scripts/self-test-macos.sh` 在本次临时库中运行的 9 项应用自检全部通过，报告保存在产物目录 `self-test/report.json`；保留旧包、已安装应用和真实文档库，未公开发布。

- 2026-11-30 提交前完整检查：沙箱外 `scripts/check.sh` 全部通过；使用临时 Cargo 包装器仅为 workspace 检查启用 `gpui_platform/runtime_shaders`，测试文档库为 `/private/tmp` 下的临时目录，未修改脚本或构建配置。Release workspace 测试、vendor-sync 测试、中英文指南往返与资源一致性检查、普通及 `devtools` Release Clippy 均通过。沙箱内同一脚本的存储目录和本地 HTTP 用例因 `Operation not permitted` 失败，沙箱外复跑通过。

- 2026-11-30 超长引用磁盘一致性验证：Release `agent::` 单测 28 项通过、0 项失败、2 项在线测试按原约定忽略；`devtools` 配置 Release workspace 全 targets Clippy 零警告；重建 Release 应用后，沙箱外 `python3 tools/harness/agent_panel.py` 全套回放通过，新增场景确认未保存的超限正文阻止发送、保留输入且不启动后端，保存后同一输入发送 `read_via_cli` 指针，原有总量超限降级仍通过。`git diff --check` 通过，无残留测试应用进程。首次沙箱内 GUI 回放启动超时；首次沙箱外回放运行了旧二进制，重建后的第一次回放在原有对话场景出现一次请求计数不符，复跑完整通过。

- 2026-11-30 超限文档引用自动降级 CLI 读取验证：Release `agent::` 单测（`MACOSX_DEPLOYMENT_TARGET=13.0`、`gpui_platform/runtime_shaders`）28 项通过、0 项失败、2 项在线测试按原约定忽略（新增单篇超限降级且不挤占后续小文档预算、总量超限降级第 3 篇、内联/降级/恢复/移除多轮切换及库外本地文件用例）；默认与 `devtools` 两种配置 Release Clippy（`--workspace --all-targets -- -D warnings`）均零警告；带 `devtools` 构建并运行 `python3 tools/harness/agent_panel.py` 全套回归通过，核对 `oversize` 与 `total-limit` 实际协议包含 `read_via_cli: true`、`library`、`path`、`chars` 且无 `markdown`，无残留 `quiet_md` 进程；`git diff --check` 通过。

- 2026-11-29 23:32 提交前完整检查：`scripts/check.sh` 全部通过。本机通过临时 Cargo 包装器仅为 workspace 命令补上已验证的 `gpui_platform/runtime_shaders`，独立 core 与 vendor-sync 按原配置运行，未修改检查脚本或 CI。Release workspace 测试 1416 项通过、0 项失败、11 项忽略；vendor-sync 9 项通过、1 项忽略；中英文指南往返各 1 项通过，指南资源字节一致性通过，普通与 `devtools` 两种 workspace 全 targets Release Clippy 均零警告。测试使用临时 `QUIET_MD_HOME`，未修改真实笔记。`git diff --check` 通过。

- 2026-11-29 23:24 笔记库工具上下文验证：Release `agent::` 单测 25 项通过、0 项失败、2 项在线测试按原约定忽略，覆盖 CLI 缺失、带空格／中文路径、字面 JSON 问题保留与会话隔离／失效。Release workspace app／CLI 构建通过；普通和 `devtools` 两种 workspace 全 targets Release Clippy 均零警告（`gpui_platform/runtime_shaders`、`MACOSX_DEPLOYMENT_TARGET=13.0`）。`python3 tools/harness/agent_panel.py` 完整回放通过；新增 `library-tools` 场景由模拟 Codex／Claude 根据实际提示词调用真实 `quiet guide` 和 `quiet find --library`，跨独立工作目录查到未引用笔记，验证第二个库加入后的元数据更新、重复请求省略 bootstrap 和后端独立初始化。所有笔记库、工作目录和模拟后端均为临时数据，CLI 禁用遥测，未调用真实模型；`git diff --check` 通过。

- 2026-11-29 23:08 引用去重与限制验证：Release `agent::` 单测 23 项通过、0 项失败、2 项在线测试按原约定忽略；新增回归覆盖 hash 变化、同名不同 ID、改名、移除／重加、空清单、缓存隔离／重置／错误失效及中文／emoji 字符边界。普通和 `devtools` 两种 Release workspace 全 targets Clippy 均零警告（`gpui_platform/runtime_shaders`、`MACOSX_DEPLOYMENT_TARGET=13.0`）。`python3 tools/harness/agent_panel.py` 完整回放通过，核对实际模拟协议的未变正文省略、修改后补发、错误重试、断线重连、Codex／Claude 独立缓存及移除后的空清单；新增单篇／总量超限界面场景确认保留输入、未启动后端，截图核对错误提示与布局。测试均使用临时笔记库和模拟后端，未调用真实模型。`git diff --check` 通过。

- 2026-11-29 22:54 AI 写作与回写验证：Release workspace 测试（`MACOSX_DEPLOYMENT_TARGET=13.0`、`gpui_platform/runtime_shaders`，临时 `QUIET_MD_HOME`，沙箱外）1409 项通过、0 项失败、11 项忽略；普通与 `devtools` 两种配置 Release Clippy（`--workspace --all-targets -- -D warnings`）零警告。`python3 tools/harness/agent_panel.py` 完整回放通过，覆盖已有双后端功能及真实选区菜单／回复替换按钮、移动光标后替换原选区、一次撤销／重做、Markdown 插入、只读／历史／原文修改／切换与重开保护；核对模拟协议确认旧全文会话被清除，选区请求只带所选文字。另以独立临时库单独复验新增回写场景，核对浅色／深色与选区菜单截图。`git diff --check` 通过。首轮全量测试的两项沙箱权限失败已在沙箱外重跑通过。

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

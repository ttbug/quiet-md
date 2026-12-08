# Memos 手动同步

## 范围与结构

桌面端设置 › 同步提供 Memos 地址、访问令牌、目标文件夹、测试连接和手动同步。目标可选已打开的顶层笔记库及其子文件夹，按库名和相对路径区分；切换时立即保存配置，保存失败提示错误并保留原选择，无需先连接 Memos。只读取远端当前用户的顶层 Memo（包含归档），不写回、不传播删除。令牌只保存在系统凭据库，配置和同步状态保存在本机应用数据目录，不进入笔记库。

`crates/core/src/memos.rs` 管理协议、账号隔离、分页、增量水位、附件、文档映射与本地修改保护；`src/memos.rs` 使用已有设计组件提供配置界面与后台任务。沿用 Store 的锁、Markdown 创建、保存和历史机制，不改笔记库格式。

选择子文件夹时仍打开所属顶层笔记库的 Store，通过 `create_markdown_in` 写入目标目录，资源保存在该库的资源目录；不在子目录创建独立笔记库元数据。引擎验证目标目录在库内且可在库索引中解析。同步状态继续按最终目标目录隔离，切换目录不移动之前导入的笔记。

## 协议依据

- [认证](https://usememos.com/docs/api/latest/authservice/GetCurrentUser)：GET `/api/auth/me`，Bearer PAT，响应 `user.name`。
- [列表](https://usememos.com/docs/api/latest/memoservice/ListMemos)：GET `/api/memos`，`pageSize`、`pageToken`、`filter`、`orderBy`、`state`；筛选使用 `updated_ts`，排序使用 `update_time`。
- [时间筛选](https://usememos.com/docs/usage/views)：`updated_ts >= timestamp(epoch_seconds)`，不直接与整数比较。
- [附件参考实现](https://github.com/usememos/memos/blob/main/web/src/utils/attachment.ts)：`externalLink` 优先，否则 `/file/{attachment.name}/{attachment.filename}`。

针对当前 `/api` 协议；不猜测旧版路径。认证和列表结构不匹配时明确失败。

## 数据规则与验证

实例地址、用户资源名、目标目录共同隔离状态。每条记录保存 Quiet 文档 ID、远端内容指纹和成功写入的本地文件指纹。重复同步不创建副本；本地文件变化或缺失时跳过，不覆盖或重建。失败及跳过时保留旧水位，下次重试；成功记录可重复读取但不重复写入。水位重叠一秒，避免同秒更新遗漏；只在完整分页成功后推进，且不超过本次开始时间。

附件以内容哈希命名，避免远端更新覆盖本地旧附件；第三方地址不发送 Memos 凭据。正文保留 Markdown 与标签，远端时间写入 front matter。验证覆盖分页、账号过滤、去重、更新、本地改动、失败重试、附件和异常响应；测试只使用临时库。

# 写一个听澜插件

先试运行 [会议主题示例](../plugins/meeting.rhai)。点击「插件 → 导入插件」，选择 `meeting.rhai`，检查脚本和权限后启用。也可以运行 `echotide import /path/to/meeting.rhai`，然后在插件页面点击刷新。导入只复制文件，不覆盖同名脚本，不自动执行。

要自己编写插件，打开「插件 → 新建插件」，在弹出的目录中找到 `my-1.rhai` 或更新编号的文件。用下面两行替换内容，保存为 UTF-8。回到插件页刷新列表，打开开关，再点「试一试」。内置的三个示例由程序首次创建，新增文件默认关闭。

```rhai
// {"name":"会议标题","trigger":"会议","about":"输入带前缀的会议主题","permissions":["type","answer"]}
if arg == "" { [answer("请说出会议主题")] } else { [write("【会议】" + arg)] }
```

输入「会议 项目例会」会生成「输入【会议】项目例会」的预览。使用 `echotide plan "会议 项目例会"` 也能检查 JSON 结果，不会执行操作。

第一行必须是 `//` 加一行 JSON。`name` 和 `trigger` 各最多 24 字，`about` 最多 84 字。`arg` 为移除触发词和两端空白后的文字。触发词按前缀匹配。若多个已启用插件同时匹配，听澜会提示解决冲突。本地内置指令优先。插件仅在「语音指令」模式下匹配。启用记录同时包含文件名和内容的 SHA-256 摘要。编辑脚本后点击刷新，内容改变会暂停插件，需再次核对权限并启用。此校验用于发现更改，无法确认作者身份。

| 用法 | 清单权限 | 范围 |
| --- | --- | --- |
| `answer("文本")` | `answer` | 单独返回简短答复，不执行系统操作 |
| `write(arg)` | `type` | 单行 1 到 240 字 |
| `key("find")` | `key` | 仅限下列键名 |
| `scroll(4)` | `scroll` | 正数向下，负数向上，幅度 1 到 12 |
| `open_url("https://example.com/?q=" + encode(arg))` | `open` | 单独打开一个 HTTPS 网址。`encode` 对查询参数编码 |

允许的键名为 `copy`、`paste`、`select_all`、`undo`、`find`、`new_tab`、`next_tab`、`prev_tab`、`reload`、`zoom_in`、`zoom_out`、`page_up`、`page_down`、`home`、`end`、`escape`、`tab`、`left`、`right`、`up`、`down`、`space`、`backspace`、`enter`。回车可能提交内容，请谨慎使用。

导入时检查 UTF-8、清单、权限和语法，运行时再次校验返回的动作。每个脚本最多 16 KiB，单次求值限制 12,000 次操作。结果须为 1 到 5 个动作组成的数组。没有脚本侧截图、单击、读写文件、网络或进程接口。插件在面板进程内求值，有运行限制但没有独立的操作系统沙箱。请核对脚本内容、权限及预览中的实际网址。只有用户确认后才会打开外部网页或发出键鼠输入。

示例文件可参考 [页内查找](../plugins/01-find.rhai)、[网页搜索](../plugins/02-search.rhai)、[英文大写](../plugins/03-format.rhai)。实际使用的目录请通过「插件 → 打开目录」进入。删除对应文件后刷新即可卸载。

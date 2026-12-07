<p align="center">
  <img src="src/assets/skill-studio.png" width="96" alt="Skill Studio Logo" />
</p>

<h1 align="center">Skill Studio</h1>

<p align="center">集中管理 Claude Code、Codex、OpenCode、Pi 和 Grok Build 的 Skills，从本机到远程 Linux 服务器。</p>

<p align="center">
  <a href="https://github.com/tarnish233/skill-studio/releases/latest">下载安装</a> ·
  <a href="CHANGELOG.md">更新日志</a> ·
  <a href="https://github.com/tarnish233/skill-studio/issues">反馈问题</a>
</p>

## 安装

### macOS

从 v0.6.19 起，macOS 新版本仅支持 Apple Silicon（M 系列），需 macOS 12 或更高版本。Intel Mac 可使用 [v0.6.18 通用版](https://github.com/tarnish233/skill-studio/releases/tag/v0.6.18)，不再提供后续 Intel 构建。

```sh
brew install --cask tarnish233/tap/skill-studio
```

也可以下载 `.dmg`，打开后将 Skill Studio 拖入「应用程序」。

### Windows / Linux

前往 [最新版本](https://github.com/tarnish233/skill-studio/releases/latest) 下载安装包：

| 系统        | 安装包                |
| ----------- | --------------------- |
| Windows x64 | `.exe` 或 `.msi`      |
| Linux x64   | `.AppImage` 或 `.deb` |

AppImage 需先在文件属性中允许作为程序执行，再双击打开。

## 功能

- **Skill Hub**：集中查看、搜索和托管 Skills，预览内容与 Token 估算；支持在线搜索安装和本地目录导入。
- **Plugin Hub**：本机只读识别原生与 Agent Plugins v1 包，关联展示包内 Skill/MCP；明确开启管理后可对已验证版本的 Claude Code、OpenCode、Pi 个人插件做安装、启用、更新、卸载，Codex、Grok、DeepSeek Harness 只读。不运行插件、不转换格式、不迁移或拆包。[使用说明](docs/plugins.md)
- **MCP Hub**：自动扫描 Claude Code、Codex、OpenCode v2、Pi（原生 MCP，0.99.0+）与 Grok Build 配置，支持表单、JSON／TOML 和模板添加，一次同步多个 Agent；直连管理与共享授权网关可独立使用。[使用说明](docs/mcp.md)
- **Agent 管理**：为 Claude Code、Codex、OpenCode、Pi、Grok Build 和 DeepSeek Harness 配置 Skills，按使用场景分组，一键启用或停用。
- **项目 Skill**：为每个项目选一组 Skills，统一启停，供在该项目工作的 Agent 共享。
- **远程服务器**：读取 SSH config，选择 Linux 服务器后管理它的 Skills、分组、项目与备份；MCP Hub 只读展示服务器已有 MCP，在名称后标注所属 Agent。支持密钥、密码和跳板机连接。
- **备份与恢复**：支持配置备份和已删除 Skill 的恢复；提供浅色、深色与跟随系统外观。
- **命令行**：随应用一起安装命令行程序（Homebrew 安装时链接为 `skill-studio`），Agent 和脚本可以查看、管理 Skill 与 MCP 的 Hub、分组与项目，改动实时出现在应用里；连接过的服务器上也能直接用。[用法](#命令行)

## 支持的 Skill 目录

| Agent            | 全局安装目录                 |
| ---------------- | ---------------------------- |
| Claude Code      | `~/.claude/skills`            |
| Codex            | `~/.codex/skills`             |
| OpenCode         | `~/.config/opencode/skills`   |
| Pi               | `~/.pi/agent/skills`          |
| Grok Build       | `~/.grok/skills`              |
| DeepSeek Harness | `~/.dsh/skills`               |

默认配置下，Codex、OpenCode、Pi、Grok Build 和 DeepSeek Harness 同时扫描共享目录 `~/.agents/skills`，写入时使用各自的专属目录。支持环境变量指定路径，以及「设置 → 目录」中的手动覆盖。OpenCode 遵循 `XDG_CONFIG_HOME`，额外扫描 `OPENCODE_CONFIG_DIR/skills`；Pi 使用 `PI_CODING_AGENT_DIR`，Grok Build 使用 `GROK_HOME`。

**项目 Skill** 不按 Agent 隔离。Studio 将同一套成员写入项目的 `.agents/skills`，并给不扫描它的 Claude Code 写入 `.claude/skills` 兼容入口，默认复制，便于提交到 Git。多变体 Skill 使用通用版。已收录原件在项目内保留的软链会复用，不会接管；停用只撤下 Studio 部署且未改动的文件，不影响手工 Skill、全局 Skill 或 MCP。

本版为 OpenCode、Pi 和 Grok Build 接入标准目录中的 `SKILL.md` Skill 管理，包括托管、安装、移除、备份恢复、分组和项目部署；Skill 管理不读取或修改它们的原生启停／权限配置。MCP 接入方式见 [MCP Hub](docs/mcp.md)。分组停用只撤回 Studio 部署的副本，手动 Skill 始终保留。修改后在对应 Agent 中重新加载 Skill 或重启会话。新 Agent 的跨厂商兼容加载、配置中额外声明的资源和插件目录不在本次接入范围内。

DeepSeek Harness（`dsh`）按官方 `0.2.1-rc.5` 的 filesystem provider 接入标准目录包 `<名称>/SKILL.md`，支持桌面与 CLI 的扫描、托管还原、删除备份、分组和项目部署；Agent ID 为 `deepseek-harness`，CLI 可简写为 `dsh`。`DSH_HOME` 覆盖专属配置根，`DSH_AGENTS_HOME` 独立覆盖共享根，支持当前用户 `~` 展开；Studio 的目录设置优先覆盖专属根。全局共享目录只扫描、不部署，面向 Harness 的全局部署会校验 `name`、`description` 和调用标志。使用项目共享 Skill 时，Harness 只扫描最近的 Git 仓库根（没有 `.git` 时是启动目录），并按自身规则识别 Skill。平铺 `.md` 文件、Profile 自定义 Provider／关闭默认根的配置，以及 MCP 均不在本次接入范围；`.system` 目录不扫描。

## 界面预览

以下为当前界面的示例数据截图。

**Skill Hub · 集中查看与托管**

![Skill Hub：来源筛选、托管状态与 Skill 内容概览](docs/images/skill-hub.png)

**Agent · 按场景组织分组**

![Agent 管理：Skill 分组与启用状态](docs/images/agent-groups.png)

**项目 · 独立配置 Skills**

![项目管理：为不同项目选择 Skills](docs/images/projects.png)

## 开始使用

1. 打开应用，在 Hub 查看已有 Skills，或点击右上角 `+` 安装、导入。
2. 进入对应 Agent 页面，创建并启用需要的分组。
3. 进入「项目」添加目录，选择并保存成员，然后点击「启用」。

远程管理可在「设置 → 服务器」中启用并添加连接。切换到服务器后，Skills、项目、目录和备份均属于该服务器；切回「本机」即可继续本地管理。

服务器上的 MCP 与本机一样管理：Hub、托管与还原、分组、项目、备份都可用，连接测试在服务器上进行。服务器上只支持 Agent 直连，Studio 网关和浏览器授权仍只在本机运行。更新应用后，已有服务器连接需重新连接以加载新组件。

## 命令行

用 Homebrew 安装或升级时会同时装好 `skill-studio` 命令；Linux 的 deb 装好后是 `skill-studio-cli`，Windows 在安装目录里有 `skill-studio-cli.exe`，其他情况可在「设置 → 关于 → 命令行工具」查看位置。它和应用共用同一份配置，适合交给 Agent 或脚本：

```sh
skill-studio status                                   # 总览：Agent、分组与启用情况、项目、MCP、需要检查的问题
skill-studio groups create 笔记 --skills obsidian-markdown,json-canvas
skill-studio groups enable 笔记 --agent codex          # 为 Codex 启用，与它已启用的其他分组叠加
skill-studio projects add . --skills pdf-tools         # 「.」表示当前目录所在的项目，保存即写入已启用的 Agent
skill-studio --json skills list --agent claude-code    # 输出 JSON
skill-studio skills adopt ~/.claude/skills/my-skill --yes # 原件迁入 Hub，原位置仅留软链接
skill-studio skills import ~/my-skill --yes             # 本地收录与托管相同，不保留独立原件
skill-studio skills delete ~/.claude/skills/my-skill --yes # 只删所选来源，普通目录保留备份
skill-studio backups list skill
skill-studio backups restore skill <备份ID> --yes
skill-studio settings show
skill-studio settings set --preserve-manual-skills false --yes
skill-studio projects skills list .                  # 项目原件的单项启停/收录/删除
skill-studio projects set . --link-mode copy
skill-studio projects gitignore .

skill-studio mcp add github --env GITHUB_TOKEN=xxx -- npx -y @modelcontextprotocol/server-github
skill-studio mcp add context7 --url https://mcp.context7.com/mcp
skill-studio mcp groups create 常用 --mcp github,context7
skill-studio mcp groups enable 常用 --agent claude,codex
skill-studio mcp projects add . --mcp context7 --claude local   # Claude Code 写到只给自己用的项目配置
skill-studio mcp set github --env GITHUB_TOKEN=新的令牌            # 改完用 mcp groups apply 写进已启用的 Agent
skill-studio mcp set github --cwd ~/work/app                   # 完整定义可用 --config 替换
skill-studio plugins list --json                             # 原生插件声明、作用域与只读组件
skill-studio plugins inspect /absolute/plugin --agent pi     # 不安装或执行代码
skill-studio settings set --manage-plugins true --yes         # 只允许后续明确操作，不自动启用
skill-studio plugins install npm:@example/pi-tools --agent pi --yes # 调用原生 CLI 安装到个人配置
skill-studio plugins disable <列表中的ID> --yes                # 个人配置停用，保留原生包
skill-studio plugins recover --yes                           # 只核对并完成管理记录

skill-studio mcp search context7 --json                       # 官方 Registry，支持 --cursor
skill-studio mcp test context7 --timeout 30 --json             # 一次性握手与工具列表验证
```

查看类命令只读，不写任何文件，在只允许读的 Agent 沙箱里也能用；输出里的 MCP 定义会隐藏密钥（环境变量、请求头、网址参数）。收录/托管/还原、文件删除、备份恢复/删除和管理策略变更要加 `--yes` 确认。托管和收录统一迁移唯一真身到 Hub，原位置仅留软链接，链接失败则回滚；部署副本和备份不受此规则影响。远程收录只选择服务器上的目录，不再复制上传本机原件。备份分为 `config`、`skill`、`hub`、`mcp`；使用中的完整快照不可删，恢复不会覆盖外部修改。和应用同时修改时会等对方写完，不会互相覆盖。退出码：0 成功，1 操作失败，2 用法错误，3 找不到或名称有歧义，4 别的程序正在修改（重试即可），5 需要 `--yes` 确认。运行 `skill-studio --help` 查看全部命令。

MCP 连接测试可由 CLI 执行，超时会取消；只验证 Studio 能握手和列出工具，不代表 Agent 已重新加载或完成登录。网关测试须已有运行中的本机网关，CLI 不自动启动网关或授权；网关启停与浏览器授权仍在应用里做，网关模式的 MCP 要在装有应用的电脑上才能写进 Agent。设置的管理开关需单独保存，CLI 被关闭后必须在桌面重新开启。配置损坏时只放行明确的配置备份查看/恢复，不放行其他管理命令。应用连接过的服务器上，同一个命令行在 `~/.skill-studio/bin/skill-studio`，可以把这个目录加进 `PATH`。

## 许可证

[MIT License](LICENSE) © 2026 tarnish233

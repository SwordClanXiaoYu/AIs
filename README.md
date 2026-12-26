# AIs

**五个智能体在工作，一条咸鱼在巡视。**

AIs 是一组住在 Windows 任务栏上方的像素桌宠。小白龙开始写字时，你就知道 Codex 最近有了动静。想知道它在用哪个模型，把鼠标停在它身上就行。至于 SaltyFish，它没有工作指标，偶尔翻个肚皮。

[下载 Windows x64 版](https://github.com/SwordClanXiaoYu/AIs/releases/latest) · [角色与操作](#角色与操作) · [从源码构建](#从源码构建) · [来源与许可](#来源与许可)

![六只桌宠的待机、睡眠、工作和开心动作](docs/mascots.png)

*从上到下依次为待机、睡眠、工作和开心。图中展示的是动作帧，咸鱼不参与智能体状态检测。*

## 第一次见面

1. 在发布页下载 **AIs.exe**，放到常用目录，双击运行。只想养桌宠的话，无需安装 CC Switch 或 Zhongshu。
2. 在 Windows 通知区域找到 **AIs**，图标可能收在小箭头里。点击图标，选择 **专属动作秀**，看看谁会喷火、谁又在摸鱼。
3. 在同一菜单勾选想留下的角色。默认开启 **智能置顶**，主屏全屏或系统进入演示模式时，桌宠会退到后面并暂停动画。窗口化游戏和网页内视频可能不会触发避让，可以手动切换到 **不置顶**。

## 角色与操作

| 角色 | 对应应用 | 专属动作 |
| --- | --- | --- |
| ChatGPT · 小白龙 | Codex | 喷出一团火焰 |
| Claude · Clawd | Claude Code | 捧杯喝热饮 |
| Gemini · 哈基猫 | Antigravity | 追激光点 |
| DeepSeek · 鲸鱼 | DSH | 喷出水柱 |
| WorkBuddy · 绿色小豆苗 | WorkBuddy | 照料小植物 |
| SaltyFish · 淡蓝咸鱼 | 独立陪伴 | 翻肚皮、吹泡泡 |

**左键**戳一下，**右键**喂食。按住左键可以拖动，甩出去再松手，它们会弹跳落地。试着把一只轻轻放到另一只头上。

**悬停约 0.8 秒**会弹出信息卡。接入 CC Switch 后，可以看到最近一次代理请求使用的模型、延迟，以及今天的请求数、异常次数和输入输出 Token。今日统计按本机日期汇总，每 30 秒更新一次，只计算经过代理的请求。

## 它怎么知道谁在忙？

AIs 每 2 秒以只读方式查看 CC Switch 的代理记录，按应用分别判断。没有近期代理记录时，每 8 秒检查本机会话文件的修改时间。多个角色可以同时工作。

**“近期活跃”表示过去 45 秒内有信号。** 智能体可能还在运行工具，也可能在等待确认。角色放下笔，不代表任务已经完成。没有代理记录或本地会话文件的应用仍可作为普通桌宠使用。

### 可选联动 · Zhongshu 中书省

配合接入了通知接口的 Zhongshu，WorkBuddy 开始提交或 Antigravity 确认发送时，对应角色会拆信，咸鱼会挥手。中书收到完成结果后，接单角色会开心地跳起来。异常或未确认的结果会提示核查。

<details>
<summary>给其他本地调度器接入派单动画</summary>

调度器单独安装。通过 Win32 的 `FindWindowW("AiWinPetLayeredV2", "AI Pets Tray")` 找到托盘窗口，用 `PostMessageW` 发送消息 `0x806E`。窗口名沿用早期版本，便于兼容已有接入。

| 参数 | 可选值 |
| --- | --- |
| `wParam` | 0 Claude · 1 Antigravity · 2 Codex · 3 DSH · 4 WorkBuddy |
| `lParam` | 1 派单 · 2 完成 · 3 待核查 |

接口只接收数字，不传任务正文。派单状态最多保留 270 秒。桌宠未启动时跳过通知即可，切勿因此重发任务。其他本机程序也能模拟通知，不能把动画当作授权或执行凭证。

</details>

## 隐私与设置

AIs 不读取会话正文，不上传统计信息，不另存请求日志。**全部隐藏**会保留托盘和后台检测，选择 **退出桌宠** 即可停止。也可以按住 Shift 或 Ctrl 右键点击角色退出。

- 角色选择和图层模式保存在 `HKCU\Software\FisH\AiPets` 下的 `Visible` 和 `LayerMode`。删除对应值后，下次启动恢复默认设置。
- 开机启动默认关闭。手动勾选后，AIs 会在 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下写入 `AiPetsWin32`。移动或删除程序前，先在托盘菜单取消勾选。

## 从源码构建

使用 Windows x64、Rust MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。程序通过 Win32 绘制透明窗口，无第三方 Cargo 依赖。

```powershell
cd win-pet
cargo test --locked --offline
cargo build --release --locked --offline
```

构建产物为 `win-pet/target/release/AIs.exe`。如需测试真实托盘和数据库连接，请先退出运行中的 AIs，确认本机已有 CC Switch 数据库，再在同一目录执行 `cargo test --locked --offline -- --include-ignored --test-threads=1`。

## 开发历程与 AI 辅助说明

项目由 **FisH** 发起，负责产品方向、角色设定和体验取舍。最早的想法是把 Obsidian Prism 里的四只小家伙请到 Windows 桌面上，让它们陪着不同的智能体工作。

- **早期原型**由 FisH 在 **Antigravity** 中借助 **Gemini Helium** 完成，探索了网页、Tauri 和原生 Windows 三种实现。
- **后续开发**由 **OpenAI Codex** 辅助完成，包括性能对比、Rust / Win32 优化、豆苗和咸鱼的像素绘制、托盘交互、信息卡、派单动画、测试与发布。

## 来源与许可

**ChatGPT（小龙）、Claude（Clawd）、DeepSeek（鲸鱼）、Gemini（猫咪）** 的像素图集和动作系统来自 [RMvdesi / Obsidian Prism（黑曜棱镜）](https://github.com/RMvdesi/obsidian-prism) 的 [dual-mascot-rig.js](https://github.com/RMvdesi/obsidian-prism/blob/716cf900f12f462e56bac4162a1169fc9b0d473f/dual-mascot-rig.js)。Copyright (C) 2026 RMvdesi。

AIs 是独立移植版，未经上游官方背书。2026-12-26，AIs 将图集和动画逻辑适配至 Rust / Win32，新增 WorkBuddy 豆苗和 SaltyFish 小鱼，两者沿用上游表情与动作系统。感谢 0DNANCY 的像素动画基础、wp3171216237 的 Deepy 鲸鱼设计参考及其他上游贡献者。

AIs 整体按 [GPL-3.0-only](LICENSE) 授权，不提供担保。保留上游 [NOTICE](NOTICE) 和 [第三方声明](THIRD_PARTY_NOTICES.md) 全文，其中列出的其他 Obsidian Prism 模块不一定包含在 AIs 中。

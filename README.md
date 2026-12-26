<h1 align="center">
  <img src="docs/ais.svg" width="372" alt="AIs">
</h1>

<p align="center">
  <strong>五个智能体在工作，一条咸鱼在巡视。</strong><br>
  住在 Windows 任务栏上的像素桌宠，陪你看谁在写代码，谁在摸鱼。
</p>

<p align="center">
  <a href="https://github.com/SwordClanXiaoYu/AIs/releases/latest"><img alt="最新版本" src="https://img.shields.io/github/v/release/SwordClanXiaoYu/AIs?color=78c4ff"></a>
  <a href="https://github.com/SwordClanXiaoYu/AIs/releases"><img alt="发布附件下载量" src="https://img.shields.io/github/downloads/SwordClanXiaoYu/AIs/total?color=72d6a0"></a>
  <a href="#从源码构建"><img alt="Rust · Win32" src="https://img.shields.io/badge/Rust-Win32-f38d6b?logo=rust&amp;logoColor=white"></a>
  <a href="LICENSE"><img alt="GPL-3.0-only" src="https://img.shields.io/badge/license-GPL--3.0--only-ab8ce5"></a>
</p>

<p align="center">
  <a href="https://github.com/SwordClanXiaoYu/AIs/releases/latest"><strong>下载 Windows x64 版</strong></a>　·　<a href="#角色与操作">认识六只桌宠</a>　·　<a href="#从源码构建">源码构建</a>　·　<a href="#来源与许可">致谢与许可</a>
</p>

<p align="center">
  <img src="docs/demo.gif" width="768" alt="五只桌宠陆续醒来写字，咸鱼在一旁游，最后大家依次跳起来"><br>
  <sub>动作演示经过编排。平时五只各忙各的，SaltyFish 永远自由活动。</sub>
</p>

## 第一次见面

1. 在[发布页](https://github.com/SwordClanXiaoYu/AIs/releases/latest)下载 名称以 `Windows-x64.zip` 结尾的压缩包，解压后找到 **AIs.exe**，放到常用目录，双击就能跑。只想养桌宠的话，不用装 CC Switch 或 Zhongshu。
2. 在 Windows 通知区域找到 **AIs**（图标可能收在小箭头里）。点开菜单，选 **专属动作秀**，看看谁会喷火、谁在摸鱼。
3. 勾选想留下的角色。默认开着 **智能置顶**，主屏全屏或系统进入演示模式时，桌宠会自动退到后面并暂停动画。窗口化游戏和网页视频不一定能触发避让，那时候手动切到 **不置顶** 就行。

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

**悬停约 0.8 秒**会弹出信息卡。接了 CC Switch 的话，能看到最近一次代理请求的模型和延迟，还有今天的请求数、异常次数、输入输出 Token。今日统计按本机日期汇总，每 30 秒刷一次，只算走代理的请求。

## 它怎么知道谁在忙？

AIs 每 2 秒只读查看一次 CC Switch 的代理记录，各应用分开判断。如果最近没有代理记录，就每 8 秒看一眼本机会话文件的修改时间。多个角色可以一起干活。

**“近期活跃”说的是过去 45 秒内有动静。** 智能体这时候可能在跑工具，也可能在等你确认；角色放下笔，不代表任务已经做完。没接代理、也没本地会话文件的应用，照样可以当普通桌宠养着。

### 可选联动 · Zhongshu 中书省

配合接入了通知接口的 Zhongshu，WorkBuddy 开始提交或 Antigravity 确认发送时，对应角色会拆信，咸鱼会挥手。中书收到完成结果后，接单角色会开心地跳起来。异常或未确认的结果会提示核查。

<details>
<summary>给其他本地调度器接入派单动画</summary>

调度器单独安装。通过 Win32 的 `FindWindowW("AiWinPetLayeredV2", "AI Pets Tray")` 找到托盘窗口，用 `PostMessageW` 发送消息 `0x806E`。窗口名沿用早期版本，便于兼容已有接入。

| 参数 | 可选值 |
| --- | --- |
| `wParam` | 0 Claude · 1 Antigravity · 2 Codex · 3 DSH · 4 WorkBuddy |
| `lParam` | 1 派单 · 2 完成 · 3 待核查 |

接口只收数字，不传任务正文。派单状态最多保留 270 秒。桌宠没开时跳过通知就行，别因此重发任务。其他本机程序也能模拟这个消息，动画本身不能当作授权或执行凭证。

</details>

## 隐私与设置

AIs 不读会话正文，不上传数据，也不另外存请求日志。点 **全部隐藏** 会保留托盘和后台检测，点 **退出桌宠** 才会真正停掉（也可以按住 Shift 或 Ctrl 右键点角色退出）。

- 角色选择和图层模式存在 `HKCU\Software\FisH\AiPets` 下的 `Visible` 和 `LayerMode`。删掉对应值，下次启动就恢复默认。
- 开机启动默认关着。手动勾选后，AIs 会在 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下写入 `AiPetsWin32`。搬走或删掉程序前，记得先在托盘菜单里取消勾选。

## 从源码构建

使用 Windows x64、Rust MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。程序通过 Win32 绘制透明窗口，无第三方 Cargo 依赖。

```powershell
cd win-pet
cargo test --locked --offline
cargo build --release --locked --offline
```

构建产物为 `win-pet/target/release/AIs.exe`。如需测试真实托盘和数据库连接，请先退出运行中的 AIs，确认本机已有 CC Switch 数据库，再在同一目录执行 `cargo test --locked --offline -- --include-ignored --test-threads=1`。

## 开发历程与 AI 辅助说明

项目由 **FisH** 发起，负责产品方向、角色设定和体验取舍。最初就是想把 Obsidian Prism 里的四只小家伙请到 Windows 桌面上，让它们各自陪着不同的智能体干活。

- **早期原型**：FisH 在 **Antigravity** 里配合 **Gemini Helium** 试过网页、Tauri 和原生 Windows 三种做法。
- **后续开发**：由 **OpenAI Codex** 协助完成，把性能对比、Rust / Win32 调优、豆苗和咸鱼的像素绘制、托盘交互、信息卡、派单动画、测试和发布一路做完。

图标由 FisH 使用 Gemini 生成。托盘菜单中的「关于 AIs 与开源许可」也提供项目和上游信息。

## 来源与许可

**ChatGPT（小龙）、Claude（Clawd）、DeepSeek（鲸鱼）、Gemini（猫咪）** 的像素图集和动作系统来自 [RMvdesi / Obsidian Prism（黑曜棱镜）](https://github.com/RMvdesi/obsidian-prism) 的 [dual-mascot-rig.js](https://github.com/RMvdesi/obsidian-prism/blob/716cf900f12f462e56bac4162a1169fc9b0d473f/dual-mascot-rig.js)。Copyright (C) 2026 RMvdesi。

AIs 是独立移植版，未经上游官方背书。2026-12-26，AIs 将图集和动画逻辑适配至 Rust / Win32，新增 WorkBuddy 豆苗和 SaltyFish 小鱼，两者沿用上游表情与动作系统。感谢 0DNANCY 的像素动画基础、wp3171216237 的 Deepy 鲸鱼设计参考及其他上游贡献者。

AIs 整体按 [GPL-3.0-only](LICENSE) 授权，不提供担保。保留上游 [NOTICE](NOTICE) 和 [第三方声明](THIRD_PARTY_NOTICES.md) 全文，其中列出的其他 Obsidian Prism 模块不一定包含在 AIs 中。

<h1 align="center">
  <img src="docs/ais.svg" width="340" alt="AIs">
</h1>

<p align="center">
  <strong>五个智能体在干活，一条咸鱼在巡视。</strong><br>
  在 Windows 任务栏边，养一群各有作息的像素小家伙。
</p>

<p align="center">
  <a href="update.md"><img alt="本版更新 0.4.0" src="https://img.shields.io/badge/AIs-v0.4.0-98d7ff?style=flat-square"></a>
  <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-86dac4?style=flat-square">
  <a href="#从源码构建"><img alt="Rust 和 Win32" src="https://img.shields.io/badge/Rust-Win32-f5a582?style=flat-square"></a>
  <a href="LICENSE"><img alt="GPL 3.0 only" src="https://img.shields.io/badge/license-GPL--3.0--only-b4a6ed?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/SwordClanXiaoYu/AIs/releases/latest"><strong>GitHub 发布版</strong></a>　·　<a href="update.md"><strong>本版更新</strong></a>　·　<a href="#把它们请到桌面上">开始养宠</a>　·　<a href="#谁在忙谁在摸鱼">智能体联动</a>　·　<a href="#来源与许可">致谢</a>
</p>

<p align="center">
  <img src="docs/neighbours.gif" width="768" alt="猫咪在看书，Claude 凑过来蹭读。小白龙和鲸鱼在打球，豆苗和咸鱼碰掌后开始说悄悄话。"><br>
  <sub>左边共看一本书，中间的球还没落地。右边在聊什么……</sub>
</p>

## 把它们请到桌面上

1. 解压 Windows x64 包，把 **AIs.exe** 放进常用目录，双击运行。不用另装 Rust、CC Switch 或 Zhongshu。
2. 点 Windows 通知区域的 **AIs** 图标，没看见就翻翻小箭头。勾选想见的角色，试试「专属动作秀」。
3. **左键点任务栏右边的小装饰品**，把手套、锤子或食物拖到角色身上，松在空处就取消。

> 从 v0.3.2 升级的话，喂食改到左键打开的道具栏里了。[看看 v0.4.0 的变化](update.md) · [从源码构建](#从源码构建)

## 认识六只桌宠

<p align="center">
  <img src="docs/demo.gif" width="768" alt="智能体陆续开始工作，对应桌宠提笔，咸鱼独自在一旁游"><br>
  <sub>开工回右侧工位，休息时各有各的爱好。</sub>
</p>

| 角色 | 对应应用 | 最拿手的事 |
| --- | --- | --- |
| ChatGPT · 小白龙 | Codex | 喷出一团火焰 |
| Claude · Clawd | Claude Code | 捧杯喝热饮 |
| Gemini · 哈基猫 | Antigravity | 追激光点 |
| DeepSeek · 鲸鱼 | DSH | 喷出水柱 |
| WorkBuddy · 小豆苗 | WorkBuddy | 照顾小植物 |
| SaltyFish · 小咸鱼 | 独立陪伴 | 翻肚皮、吹泡泡 |

## 挨着一起玩

站得够近，两只才可能搭上话。路过的豆苗兴许会伸出小手，咸鱼也可能只是游过去。谁想读书就多翻几页，旁边那只可以蹭读，也可以先走。

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/pat.gif" width="360" alt="手套轻揉豆苗和咸鱼，它们被压扁后软软地弹回来"><br><strong>再摸一下</strong><br><sub>拖过去松手就自动摸头，按住稍停再左右揉揉。</sub></td>
    <td align="center" width="50%"><img src="docs/share.gif" width="360" alt="猫咪和鲸鱼把苹果和饼干分给对方"><br><strong>分你一口</strong><br><sub>旁边刚好有闲着的朋友，零食偶尔会飞过去一小块。</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/snacks.gif" width="360" alt="道具栏轮流出现饼干、米饭、烤肉、苹果和鱼干，咸鱼逐口吃掉"><br><strong>是啊，今天吃什么</strong><br><sub>每次打开道具栏，饼干、米饭、烤肉、苹果或鱼干随机出一样。</sub></td>
    <td align="center"><img src="docs/mallet.gif" width="360" alt="气球锤一落下，桌宠立刻压扁。小白龙摊开晃了晃，又弹回原样。"><br><strong>啵！</strong><br><sub>一锤下去先压扁，晃两下弹回来，之后可能摊成饼、冒金星或闹脾气。</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/naptime.gif" width="360" alt="Claude 先睡着，猫咪打了个哈欠，咸鱼也慢慢靠拢"><br><strong>困意会传染</strong><br><sub>一只先打盹，旁边的跟着打哈欠，没一会儿也睡着了。</sub></td>
    <td align="center"><img src="docs/pile.gif" width="360" alt="从六只叠成的小山中抽走底层的咸鱼，其余五只轻轻滑下继续睡"><br><strong>抽走最底下那只</strong><br><sub>上面的同伴轻轻落下来，闭着眼接着睡。</sub></td>
  </tr>
</table>

<p align="center"><sub>动图使用程序实际绘制的角色和道具。演示编排了站位和触发时机，星空是演示背景。桌面上只有透明的角色和装饰品。</sub></p>

### 叠个罗汉

<p align="center">
  <img src="docs/towers.gif" width="768" alt="咸鱼被抱到猫咪头上，猫咪被轻揉。鲸鱼挨了气球锤，小豆苗走回来接住咸鱼。"><br>
  <sub>小咸鱼出去串了个门，回来的时候，小豆苗刚好路过。</sub>
</p>

**还能这样玩**

- **戳一下，或抛出去。** 左键点它会有回应。按住拖动再快速甩出去，它会弹跳、碰撞。轻轻放到熟睡的同伴旁边，兴许就留下一起睡了。
- **轻轻放下。** 把一只放到同伴头上，正在走路的那只会先停稳。叠好后揉揉下面或中间那只，上面的伙伴会跟着一沉一弹。[看看 30 种叠法](docs/contacts.png)
- **想看邻居互动。** 把两只放到隔壁，在托盘「休闲动作」里选「说悄悄话」「一起打球」或「邻居击掌」。三四只挨着还能接力跳。菜单变灰时，看看是不是隔太远或正在忙。
- **留点安静时间。** 看书约 90～210 秒，读报约 55～125 秒。白天一觉约 2.5～6 分钟，深夜约 5～12 分钟。来活时，对应角色会提前醒。
- **想睡成一团。** 在「午睡时间」选「独自打盹」。睡熟后再选「再来一只挨着睡」。也能指定排排睡或叠睡，附近的伙伴会陆续靠过来。

## 谁在忙，谁在摸鱼

AIs 以只读方式查看 CC Switch 的代理记录，每 2 秒检查一次，分别判断各个应用的状态。近期无代理记录时，每 8 秒查一次本机会话文件的修改时间。多个角色能同时干活。

**“近期活跃”** 指过去 45 秒内有动静，智能体可能在跑工具，也可能在等你确认。桌宠放下笔不代表任务完成。没有代理记录或会话文件，也能当普通桌宠养。

鼠标停在角色上约 0.8 秒，能看到当前状态。接入 CC Switch 后，信息卡还会显示最近使用的模型、延迟，以及当天请求数、异常数和输入输出 Token。统计按本机日期算，每 30 秒刷新，只算经过代理的请求。

### 可选联动 · Zhongshu 中书省

Zhongshu 接入通知接口后，WorkBuddy 开始提交或 Antigravity 确认发送时，对应角色会拆信，闲着的咸鱼会挥手。Zhongshu 收到完成结果后，接单角色会开心地跳起来。异常或未确认的结果会让对应角色露出担忧表情并冒汗，信息卡也会显示“派单结果待核查”。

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

托盘里的 **活动范围** 默认为整个主屏，也能限在右半屏或右侧三分之一。散步时能从彼此身后经过。扔到左边也没事，落地后会自己走回来。

**智能置顶** 默认开启。应用占满主屏或系统进入演示模式时，桌宠会退到后面并暂停动画。窗口化游戏和网页视频有时不触发避让，改成「不置顶」就行。想暂时清空桌面，选「全部隐藏」。

**防遮挡模式（鼠标穿透）** 默认关闭。在托盘里勾上它，桌宠和装饰品照常显示，点击、拖选和滚轮操作都交给身后的窗口，悬浮信息卡暂时收起。想摸摸它们，再点一次托盘里的同一项就能恢复。这个开关会记住上次的选择。

AIs 不读会话正文，不上传数据，也不另外存请求日志。点 **全部隐藏** 会保留托盘和后台检测，点 **退出桌宠** 才会真正停掉（也可以按住 Shift 或 Ctrl 右键点角色退出）。

- 角色选择、图层模式、活动范围和防遮挡模式存在 `HKCU\Software\FisH\AiPets` 下的 `Visible`、`LayerMode`、`Roam` 和 `ClickThrough`。删掉对应值，下次启动就恢复默认。
- 开机启动默认关着。手动勾选后，AIs 会在 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下写入 `AiPetsWin32`。搬走或删掉程序前，记得先在托盘菜单里取消勾选。

## 从源码构建

使用 Windows x64、Rust MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。程序通过 Win32 绘制透明窗口，无第三方 Cargo 依赖。

```powershell
cd win-pet
cargo test --locked --offline
cargo build --release --locked --offline
```

构建产物为 `win-pet/target/release/AIs.exe`。如需测试真实托盘和数据库连接，请先退出运行中的 AIs，确认本机已有 CC Switch 数据库，再在同一目录执行 `cargo test --locked --offline -- --include-ignored --test-threads=1`。

<details>
<summary>给桌宠加新动作的源码入口</summary>

| 想改的部分 | 入口 |
| --- | --- |
| 什么时候想出去玩、会玩多久 | [日常行为](win-pet/src/world/behavior.rs) |
| 找谁玩、谁可以中途离开 | [邻居互动](win-pet/src/world/social.rs) |
| 谁先睡、底下少了一只怎么办 | [独立睡眠](win-pet/src/world/sleep.rs) · [托盘指定的睡姿](win-pet/src/world/sleep/planner.rs) |
| 点击、投喂、抚摸和投掷 | [道具拖拽](win-pet/src/props.rs) · [反应](win-pet/src/world/gestures.rs) · [物理](win-pet/src/world/physics.rs) |
| 叠放与鼠标穿透 | [轮廓接触](win-pet/src/world/contact.rs) · [防遮挡模式](win-pet/src/passthrough.rs) |
| 姿势、图层和像素素材 | [渲染](win-pet/src/world/render.rs) · [日常动作](win-pet/src/leisure.rs) · [食物与锤子](win-pet/src/leisure/goodies.rs) · [压扁与回弹](win-pet/src/leisure/impact.rs) · [小手套](win-pet/src/leisure/pat.rs) |
| 桌宠与智能体的联系 | [本地检测](win-pet/src/detector.rs) · [托盘](win-pet/src/tray.rs) · [信息卡](win-pet/src/card.rs) |

</details>

## 开发历程与 AI 辅助说明

**FisH** 发起项目，负责产品方向、角色设定和体验取舍。最初就是想把 Obsidian Prism 里的四只小家伙请到 Windows 桌面上，让它们各自陪着不同的智能体干活。

- **早期原型**　FisH 在 **Antigravity** 里配合 **Gemini Helium** 试过网页、Tauri 和原生 Windows 三种做法。
- **后续开发**　由 **OpenAI Codex** 协助推进性能对比、Rust / Win32 调优、豆苗和咸鱼的像素绘制，以及托盘交互、信息卡、派单动画、测试和发布。
- **文档**　这版 README 由 Antigravity 中的 Gemini Helium 协助润色，Codex 核对操作说明和技术细节。

图标由 FisH 使用 Gemini 生成。托盘菜单中的「关于 AIs 与开源许可」也提供项目和上游信息。

## 来源与许可

**ChatGPT（小龙）、Claude（Clawd）、DeepSeek（鲸鱼）、Gemini（猫咪）** 的像素图集和动作系统来自 [RMvdesi / Obsidian Prism（黑曜棱镜）](https://github.com/RMvdesi/obsidian-prism) 的 [dual-mascot-rig.js](https://github.com/RMvdesi/obsidian-prism/blob/716cf900f12f462e56bac4162a1169fc9b0d473f/dual-mascot-rig.js)。Copyright (C) 2026 RMvdesi。

AIs 是独立移植版，未经上游官方背书。2026-12-26，AIs 将图集和动画逻辑适配至 Rust / Win32，新增 WorkBuddy 豆苗和 SaltyFish 小鱼，两者沿用上游表情与动作系统。感谢 0DNANCY 的像素动画基础、wp3171216237 的 Deepy 鲸鱼设计参考及其他上游贡献者。

AIs 整体按 [GPL-3.0-only](LICENSE) 授权，不提供担保。保留上游 [NOTICE](NOTICE) 和 [第三方声明](THIRD_PARTY_NOTICES.md) 全文，其中列出的其他 Obsidian Prism 模块不一定包含在 AIs 中。

# AIs · Windows AI 桌宠

## 来源与许可

**ChatGPT（小龙）、Claude（Clawd）、DeepSeek（鲸鱼）、Gemini（猫咪）** 的像素图集和动作系统来自 [RMvdesi / Obsidian Prism（黑曜棱镜）](https://github.com/RMvdesi/obsidian-prism) 的 [dual-mascot-rig.js](https://github.com/RMvdesi/obsidian-prism/blob/716cf900f12f462e56bac4162a1169fc9b0d473f/dual-mascot-rig.js)。Copyright (C) 2026 RMvdesi。

AIs 是独立移植版，未经上游官方背书。2026-12-26，AIs 将图集和动画逻辑适配至 Rust / Win32，新增 WorkBuddy 豆苗和 SaltyFish 小鱼，两者沿用上游表情与动作系统。感谢 0DNANCY 的像素动画基础、wp3171216237 的 Deepy 鲸鱼设计参考及其他上游贡献者。

AIs 整体按 [GPL-3.0-only](LICENSE) 授权，不提供担保。保留上游 [NOTICE](NOTICE) 和 [第三方声明](THIRD_PARTY_NOTICES.md) 全文，其中列出的其他 Obsidian Prism 模块不一定包含在 AIs 中。

## 使用

双击 AIs.exe 启动。Windows 通知区域里有 AIs 图标，可能在折叠菜单中。左键或右键点它，即可查看状态、勾选角色、全部隐藏或归位、切换开机启动、退出。再次启动不会创建第二组桌宠。切换角色会重排当前队伍。

左键点角色互动，按住拖动，松手投掷。右键喂食。按住 Shift 或 Ctrl 右键可退出。

|角色|信号源|形象|
|-|-|-|
|ChatGPT|Codex|小白龙|
|Claude|Claude Code|Clawd|
|Gemini|Antigravity|哈基猫|
|DeepSeek|DSH|鲸|
|WorkBuddy|WorkBuddy|绿色小豆苗|
|SaltyFish|独立陪伴|淡蓝咸鱼|

## 活动判定与隐私

每 2 秒通过 Windows 内置 SQLite 只读查询 CC Switch 的 proxy\_request\_logs，按应用分别取近期请求的时间、错误标记和推理强度。无近期代理请求时，每 8 秒检查对应本地会话目录下 JSONL 文件的修改时间。不会读取对话正文，不上传数据，也不保存请求记录。DSH 未接入代理且没有 JSONL 时可能没有信号。

45 秒内有信号会显示近期活跃，角色轻跳后进入工作动作。近期代理错误会显示请求异常。超过窗口就回到暂无活动。长时间无新日志、工具执行、等待确认、任务完成无法仅由这些信号准确区分。菜单显示打开时的快照。隐藏角色后仍可在菜单看状态。

## 设置

* 默认智能置顶，主屏全屏、独占游戏或演示时自动退后并暂停动画。窗口化游戏和网页内视频可手动选择不置顶。LayerMode 独立记录三档选择。
* 当前用户注册表 HKCU\\Software\\FisH\\AiPets 下的 Visible 数字记录显示组合。删除该值后下次启动恢复全员显示。
* 开机启动默认关闭。手动勾选后，在 HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run 下写入 AiPetsWin32，指向当前运行的程序。再次点击即删除。移动程序前建议先关闭，移动后再开启。
* 全部隐藏时保留托盘与后台检测。彻底关闭请选退出。

## 开发

原生 Rust / Win32，Windows x64，需 MSVC 和 Windows SDK，无第三方 Cargo 依赖。在 win-pet 目录执行 cargo test --offline 和 cargo build --release --offline。发布文件来自 target/release/AIs.exe，退出桌宠后可复制到根目录替换 AIs.exe。集成测试需先退出应用，并在有 CC Switch 的桌面环境执行 cargo test --offline -- --include-ignored --test-threads=1。




## 0.3.0 · 悬停信息卡与中书派单

鼠标停在角色身体约 0.8 秒显示 Windows 信息卡。最近模型和延迟来自此应用最近一次 CC Switch 代理请求。今天请求数、异常次数和输入输出 Token 按本机日期统计，每 30 秒刷新，不含未经过代理的操作。无数据时不推测。托盘「专属动作秀」让地面上可活动的角色表演。

本机 Zhongshu 的 scripts/dispatch.py 在 WorkBuddy 开始提交或 agy 返回 sent 后发送动画通知，完成且有正文时报告结果，其余终态提示核查。派单状态最多保留 270 秒。桌宠不运行时通知直接丢弃，不重发任务。独立旧版 harness-manager 未修改。

本地接口为 PostMessageW，通过 FindWindowW("AiWinPetLayeredV2", "AI Pets Tray") 找到托盘窗口。消息 0x806E，wParam 依次为 0 Claude、1 agy、2 Codex、3 DSH、4 WorkBuddy，lParam 为 1 派单、2 完成、3 待核查。只处理数字，不接受命令或正文。此通知可由其他本机应用模拟，只用于展示，不能作为执行或授权凭证。


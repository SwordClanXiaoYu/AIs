use super::*;
type Ptr = *mut c_void;
pub const CALLBACK: u32 = 0x8009;
const USER: Ptr = (-2147483647isize) as Ptr;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const KEY: &str = r"Software\FisH\AiPets";
const APP_NAME: &str = "AiPetsWin32";
#[repr(C)]
struct IconData {
    size: u32,
    owner: Hwnd,
    id: u32,
    flags: u32,
    message: u32,
    icon: Hicon,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    title: [u16; 64],
    info_flags: u32,
    guid: [u8; 16],
    balloon: Hicon,
}
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(op: u32, data: *const IconData) -> i32;
}
#[link(name = "user32")]
extern "system" {
    pub fn LoadIconW(instance: Hinstance, resource: *const u16) -> Hicon;
    fn CreatePopupMenu() -> Ptr;
    fn AppendMenuW(menu: Ptr, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: Ptr,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        owner: Hwnd,
        rect: Ptr,
    ) -> u32;
    fn DestroyMenu(menu: Ptr) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn PostMessageW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> i32;
    pub fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, title: *const u16, kind: u32) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        key: Ptr,
        sub: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: Ptr,
        size: *mut u32,
    ) -> i32;
    fn RegSetKeyValueW(
        key: Ptr,
        sub: *const u16,
        name: *const u16,
        kind: u32,
        data: *const c_void,
        size: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(key: Ptr, sub: *const u16, name: *const u16) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attr: Ptr, own: i32, name: *const u16) -> Ptr;
    fn GetLastError() -> u32;
}
pub unsafe fn first() -> bool {
    let handle = CreateMutexW(null_mut(), 0, wide(r"Local\FisH.AiPets.Win32").as_ptr());
    let error = GetLastError();
    !handle.is_null() && error != 183
}
pub unsafe fn warn(s: &str) {
    MessageBoxW(null_mut(), wide(s).as_ptr(), wide("AIs").as_ptr(), 0x40030);
}
pub unsafe fn read_option(name: &str, default: u32) -> u32 {
    let mut value = default;
    if RegGetValueW(
        USER,
        wide(KEY).as_ptr(),
        wide(name).as_ptr(),
        16,
        null_mut(),
        (&mut value as *mut u32).cast(),
        &mut 4,
    ) == 0
    {
        value
    } else {
        default
    }
}
pub unsafe fn save_option(name: &str, value: u32) -> bool {
    RegSetKeyValueW(
        USER,
        wide(KEY).as_ptr(),
        wide(name).as_ptr(),
        4,
        (&value as *const u32).cast(),
        4,
    ) == 0
}
unsafe fn startup() -> bool {
    RegGetValueW(
        USER,
        wide(RUN).as_ptr(),
        wide(APP_NAME).as_ptr(),
        2,
        null_mut(),
        null_mut(),
        &mut 0,
    ) == 0
}
pub unsafe fn toggle_startup() {
    let run = wide(RUN);
    let name = wide(APP_NAME);
    let rc = if startup() {
        RegDeleteKeyValueW(USER, run.as_ptr(), name.as_ptr())
    } else {
        let Ok(path) = std::env::current_exe() else {
            return warn("无法定位程序。");
        };
        let value = wide(&format!("\"{}\"", path.display()));
        RegSetKeyValueW(
            USER,
            run.as_ptr(),
            name.as_ptr(),
            1,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    };
    if rc != 0 {
        warn("启动设置保存失败，请检查当前用户的注册表权限。");
    }
}
pub struct Tray {
    data: IconData,
    pub restart: u32,
}
impl Tray {
    pub unsafe fn new(owner: Hwnd) -> Self {
        let mut d: IconData = zeroed();
        d.size = size_of::<IconData>() as u32;
        d.owner = owner;
        d.id = 1;
        d.flags = 7;
        d.message = CALLBACK;
        d.icon = LoadIconW(GetModuleHandleW(null()), 101 as *const u16);
        debug_assert!(!d.icon.is_null());
        let tip = wide("AIs · 点击查看状态与设置");
        d.tip[..tip.len()].copy_from_slice(&tip);
        Self {
            data: d,
            restart: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        }
    }
    pub unsafe fn add(&self) -> bool {
        Shell_NotifyIconW(0, &self.data) != 0
    }
    pub unsafe fn remove(&self) {
        Shell_NotifyIconW(2, &self.data);
    }
}
pub struct MenuState {
    pub mask: u8,
    pub mode: u32,
    pub roam: u32,
    pub click_through: bool,
    pub can_join: bool,
    pub nearby: usize,
    pub snap: detector::AiSnapshot,
}

pub unsafe fn menu(owner: Hwnd, state: MenuState) -> u32 {
    let MenuState {
        mask,
        mode,
        roam,
        click_through,
        can_join,
        nearby,
        snap,
    } = state;
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return 0;
    }
    let item = |flags, id, label: &str| {
        AppendMenuW(menu, flags, id, wide(label).as_ptr());
    };
    item(
        3,
        0,
        if snap.connected {
            "AIs    ·    CC Switch 已连接"
        } else {
            "AIs    ·    本地会话检测"
        },
    );
    item(0x800, 0, "");
    item(3, 0, "设置    ·    勾选显示角色");
    for (i, name) in [
        "Claude   /   Claude Code",
        "Gemini   /   Antigravity",
        "ChatGPT   /   Codex",
        "DeepSeek   /   DSH",
        "WorkBuddy",
        "SaltyFish",
    ]
    .iter()
    .enumerate()
    {
        let label = if i == 5 {
            "陪伴"
        } else {
            match snap.status[i] {
                detector::Activity::Idle => "暂无活动",
                detector::Activity::Recent => "近期活跃",
                detector::Activity::Error => "请求异常",
            }
        };
        item(
            if mask & (1 << i) != 0 { 8 } else { 0 },
            i + 1,
            &format!("{name}\t{label}"),
        );
    }
    item(0x800, 0, "");
    item(0, 7, "全部显示并归位");
    item(0, 8, "全部隐藏");
    item(0, 14, "专属动作秀");
    let submenu = |label: &str, entries: &[&str], first: usize, checked: Option<u32>| {
        let sub = CreatePopupMenu();
        if sub.is_null() {
            return;
        }
        for (i, name) in entries.iter().enumerate() {
            AppendMenuW(
                sub,
                match first + i {
                    20 | 21 | 23 if nearby < 2 => 3,
                    30 if !can_join => 3,
                    31 if nearby < 3 => 3,
                    32 if nearby < 4 => 3,
                    _ if checked == Some(i as u32) => 8,
                    _ => 0,
                },
                first + i,
                wide(name).as_ptr(),
            );
        }
        item(0x10, sub as usize, label);
    };
    submenu(
        "休闲动作",
        &["单人动作秀", "说悄悄话", "一起打球", "抱抱入睡", "邻居击掌"],
        19,
        None,
    );
    submenu("接力跳", &["三只接力", "四只接力"], 31, None);
    submenu(
        "午睡时间",
        &[
            "独自打盹",
            "两只靠着睡",
            "三只叠睡",
            "四只叠睡",
            "一起排排睡",
            "挤成一团睡",
            "再来一只挨着睡",
        ],
        24,
        None,
    );
    submenu(
        "活动范围",
        &["整个屏幕", "右半屏", "右侧三分之一"],
        16,
        Some(roam),
    );
    item(0x800, 0, "");
    for (i, label) in ["智能置顶（全屏时避让）", "始终置顶", "不置顶"]
        .iter()
        .enumerate()
    {
        item(if mode == i as u32 { 8 } else { 0 }, 11 + i, label);
    }
    item(
        if click_through { 8 } else { 0 },
        33,
        "防遮挡模式（鼠标穿透）",
    );
    item(0x800, 0, "");
    item(if startup() { 8 } else { 0 }, 9, "开机自动启动");
    item(0x800, 0, "");
    item(0, 15, "关于 AIs 与开源许可");
    item(0, 10, "退出桌宠");
    let mut pt = Point::default();
    GetCursorPos(&mut pt);
    SetForegroundWindow(owner);
    let id = TrackPopupMenu(menu, 0x182, pt.x, pt.y, 0, owner, null_mut());
    PostMessageW(owner, 0, 0, 0);
    DestroyMenu(menu);
    id
}

pub unsafe fn about() {
    let text = concat!(
        "AIs  v",
        env!("CARGO_PKG_VERSION"),
        "   ·   Windows 像素桌宠\n",
        "项目与源码   https://github.com/SwordClanXiaoYu/AIs\n\n",
        "四只初始角色、像素图集与动作系统\n",
        "Obsidian Prism  © 2026 RMvdesi\n",
        "https://github.com/RMvdesi/obsidian-prism\n",
        "感谢 0DNANCY、wp3171216237 及其他上游贡献者。\n\n",
        "2026-12-26 独立移植至 Rust / Win32，新增豆苗和咸鱼。\n",
        "本项目未经上游官方背书。图标使用 Gemini 生成。\n",
        "依据 GPL-3.0-only 可修改、再分发，不提供担保。\n",
        "详见随附 LICENSE、NOTICE 和 THIRD_PARTY_NOTICES.md。"
    );
    MessageBoxW(
        null_mut(),
        wide(text).as_ptr(),
        wide("关于 AIs").as_ptr(),
        0x40040,
    );
}

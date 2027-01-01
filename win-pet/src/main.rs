#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[rustfmt::skip]
mod atlas_data;
mod card;
mod detector;
mod friends;
mod leisure;
mod passthrough;
mod props;
mod quota;
mod rig;
mod status;
mod tray;
mod updater;
mod world;

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use world::World;

// ── Minimal Win32 FFI (zero external crates!) ──
type Hwnd = *mut c_void;
type Hdc = *mut c_void;
type Hbitmap = *mut c_void;
type Hgdiobj = *mut c_void;
type Hinstance = *mut c_void;
type Hicon = *mut c_void;
type Hcursor = *mut c_void;
type Hbrush = *mut c_void;
type Hmenu = *mut c_void;
type Atom = u16;
type Bool = i32;
type Lresult = isize;
type Wparam = usize;
type Lparam = isize;

const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;

const WM_DESTROY: u32 = 0x0002;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_NCHITTEST: u32 = 0x0084;
const HTCLIENT: Lresult = 1;
const HTTRANSPARENT: Lresult = -1;
const PM_REMOVE: u32 = 0x0001;
const WM_QUIT: u32 = 0x0012;

const MK_SHIFT: Wparam = 0x0004;
const MK_CONTROL: Wparam = 0x0008;

const SPI_GETWORKAREA: u32 = 0x0030;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;
const ULW_ALPHA: u32 = 0x02;
const AC_SRC_OVER: u8 = 0x00;
const AC_SRC_ALPHA: u8 = 0x01;
const IDC_HAND: *const u16 = 32649 as *const u16;

// Per-Monitor DPI Awareness V2 — fixes ALL Windows bitmap scaling blurriness!
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Size {
    cx: i32,
    cy: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct SystemTimeWin {
    w_year: u16,
    w_month: u16,
    w_day_of_week: u16,
    w_day: u16,
    w_hour: u16,
    w_minute: u16,
    w_second: u16,
    w_milliseconds: u16,
}

#[repr(C)]
struct BlendFunction {
    blend_op: u8,
    blend_flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    bmi_header: BitmapInfoHeader,
    bmi_colors: [u32; 1],
}

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: Hicon,
    h_cursor: Hcursor,
    hbr_background: Hbrush,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: Hicon,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: Wparam,
    l_param: Lparam,
    time: u32,
    pt: Point,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmFlush() -> i32;
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(u_period: u32) -> u32;
    fn timeEndPeriod(u_period: u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
}

#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> Bool;
    fn GetDpiForSystem() -> u32;
    fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
    fn RegisterClassExW(wc: *const WndClassExW) -> Atom;
    fn CreateWindowExW(
        dw_ex_style: u32,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: u32,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: Hwnd,
        h_menu: Hmenu,
        h_instance: Hinstance,
        lp_param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w_param: Wparam, l_param: Lparam) -> Lresult;
    fn PostQuitMessage(n_exit_code: i32);
    fn MsgWaitForMultipleObjectsEx(
        count: u32,
        handles: *const *mut c_void,
        ms: u32,
        mask: u32,
        flags: u32,
    ) -> u32;
    fn PeekMessageW(lp_msg: *mut Msg, h_wnd: Hwnd, min: u32, max: u32, remove_msg: u32) -> Bool;
    fn TranslateMessage(lp_msg: *const Msg) -> Bool;
    fn DispatchMessageW(lp_msg: *const Msg) -> Lresult;
    fn SetCapture(h_wnd: Hwnd) -> Hwnd;
    fn ReleaseCapture() -> Bool;
    fn LoadCursorW(h_instance: Hinstance, lp_cursor_name: *const u16) -> Hcursor;
    fn SystemParametersInfoW(action: u32, param: u32, pv_param: *mut Rect, win_ini: u32) -> Bool;
    fn GetDC(h_wnd: Hwnd) -> Hdc;
    fn ReleaseDC(h_wnd: Hwnd, h_dc: Hdc) -> i32;
    fn ScreenToClient(h_wnd: Hwnd, lp_point: *mut Point) -> Bool;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn GetWindowLongW(hwnd: Hwnd, index: i32) -> i32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetCursorPos(lp_point: *mut Point) -> Bool;
    fn UpdateLayeredWindow(
        h_wnd: Hwnd,
        hdc_dst: Hdc,
        ppt_dst: *const Point,
        psize: *const Size,
        hdc_src: Hdc,
        ppt_src: *const Point,
        cr_key: u32,
        pblend: *const BlendFunction,
        dw_flags: u32,
    ) -> Bool;

}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    fn DeleteDC(hdc: Hdc) -> Bool;
    fn SelectObject(hdc: Hdc, h: Hgdiobj) -> Hgdiobj;
    fn DeleteObject(ho: Hgdiobj) -> Bool;
    fn CreateDIBSection(
        hdc: Hdc,
        lpbmi: *const BitmapInfo,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: *mut c_void,
        offset: u32,
    ) -> Hbitmap;
}

struct LayeredSurface {
    hwnd: Hwnd,
    w: i32,
    h: i32,
    mem_dc: Hdc,
    bitmap: Hbitmap,
    old_obj: Hgdiobj,
    bits: *mut u32,
}

impl LayeredSurface {
    unsafe fn new(
        class_name: *const u16,
        title: *const u16,
        h_inst: Hinstance,
        w: i32,
        h: i32,
        click_through_all: bool,
    ) -> Self {
        let screen_dc = GetDC(null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: size_of::<BitmapInfoHeader>() as u32,
                bi_width: w,
                bi_height: -h, // top-down DIB
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut raw_bits: *mut c_void = null_mut();
        let bitmap = CreateDIBSection(
            screen_dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut raw_bits,
            null_mut(),
            0,
        );
        let old_obj = SelectObject(mem_dc, bitmap);
        ReleaseDC(null_mut(), screen_dc);

        let ex = WS_EX_LAYERED
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | if click_through_all {
                WS_EX_TRANSPARENT
            } else {
                0
            };
        let hwnd = CreateWindowExW(
            ex,
            class_name,
            title,
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            w,
            h,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        Self {
            hwnd,
            w,
            h,
            mem_dc,
            bitmap,
            old_obj,
            bits: raw_bits as *mut u32,
        }
    }

    unsafe fn push_bitmap_and_pos(&self, screen_dc: Hdc, src_pixels: &[u32], x: i32, y: i32) {
        self.push_with_alpha(screen_dc, src_pixels, x, y, 255);
    }
    unsafe fn push_with_alpha(
        &self,
        screen_dc: Hdc,
        src_pixels: &[u32],
        x: i32,
        y: i32,
        opacity: u8,
    ) {
        let count = (self.w * self.h) as usize;
        let dst = std::slice::from_raw_parts_mut(self.bits, count);
        dst.copy_from_slice(&src_pixels[..count]);

        let dst_pt = Point { x, y };
        let size = Size {
            cx: self.w,
            cy: self.h,
        };
        let src_pt = Point { x: 0, y: 0 };
        let blend = BlendFunction {
            blend_op: AC_SRC_OVER,
            blend_flags: 0,
            source_constant_alpha: opacity,
            alpha_format: AC_SRC_ALPHA,
        };
        UpdateLayeredWindow(
            self.hwnd,
            screen_dc,
            &dst_pt,
            &size,
            self.mem_dc,
            &src_pt,
            0,
            &blend,
            ULW_ALPHA,
        );
    }

    unsafe fn move_only(&self, x: i32, y: i32) {
        let dst_pt = Point { x, y };
        UpdateLayeredWindow(
            self.hwnd,
            null_mut(),
            &dst_pt,
            null(),
            null_mut(),
            null(),
            0,
            null(),
            0,
        );
    }

    unsafe fn alpha_at(&self, lx: i32, ly: i32) -> u8 {
        if lx < 0 || ly < 0 || lx >= self.w || ly >= self.h {
            return 0;
        }
        let px = *self.bits.add((ly * self.w + lx) as usize);
        ((px >> 24) & 0xFF) as u8
    }

    unsafe fn cleanup(&self) {
        if !self.old_obj.is_null() {
            SelectObject(self.mem_dc, self.old_obj);
        }
        if !self.bitmap.is_null() {
            DeleteObject(self.bitmap);
        }
        if !self.mem_dc.is_null() {
            DeleteDC(self.mem_dc);
        }
    }
}

struct AppState {
    updating: bool,
    quota_request: Option<(usize, Point, bool)>,
    quota_close: bool,
    tray: tray::Tray,
    mask: u8,
    pending: u32,
    topmost: bool,
    mode: u32,
    click_through: bool,
    bars_only: bool,
    world: World,
    surfaces: Vec<LayeredSurface>,
    props: props::Shelf,
    hab_surface: LayeredSurface,
    depth: [i32; 6],
    hab_initialized: bool,
    last_frame_at: Instant,
    tick_accum_ms: f32,
    hour_check_accum_ms: f32,

    dragging_id: Option<usize>,
    drag_moved: bool,
    drag_start_pt: Point,
    drag_start_cx: f32,
    drag_start_y: f32,
    drag_last_pt: Point,
    drag_last_at: Instant,
    drag_vx: f32,
    drag_vy: f32,

    ai_shared: Arc<Mutex<detector::AiSnapshot>>,
}

static mut APP: *mut AppState = null_mut();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn local_hour_now() -> u32 {
    unsafe {
        let mut st = SystemTimeWin {
            w_year: 0,
            w_month: 0,
            w_day_of_week: 0,
            w_day: 0,
            w_hour: 0,
            w_minute: 0,
            w_second: 0,
            w_milliseconds: 0,
        };
        GetLocalTime(&mut st);
        st.w_hour as u32
    }
}

unsafe fn find_mascot_by_hwnd(state: &AppState, hwnd: Hwnd) -> Option<usize> {
    state
        .surfaces
        .iter()
        .take(state.world.mascots.len())
        .position(|s| s.hwnd == hwnd)
}

unsafe fn sync_all_windows(state: &mut AppState) {
    let hab_was_dirty = state.world.hab_dirty || !state.hab_initialized;
    state.world.update_render_buffers();
    // Only reorder our own companion windows; never change the user's topmost mode.
    let depth = std::array::from_fn(|i| {
        if i < state.world.mascots.len() {
            state.world.depth(i)
        } else {
            0
        }
    });
    if depth != state.depth {
        let mut order: Vec<_> = (0..state.world.mascots.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(depth[i]));
        for pair in order.windows(2) {
            SetWindowPos(
                state.surfaces[pair[1]].hwnd,
                state.surfaces[pair[0]].hwnd,
                0,
                0,
                0,
                0,
                0x13,
            );
        }
        state.depth = depth;
    }

    let mut screen_dc: Hdc = null_mut();
    let get_dc = |dc: &mut Hdc| -> Hdc {
        if dc.is_null() {
            *dc = GetDC(null_mut());
        }
        *dc
    };

    if hab_was_dirty && state.hab_surface.w > 0 {
        let (hx, hy) = state.world.hab_win_pos();
        state
            .hab_surface
            .push_bitmap_and_pos(get_dc(&mut screen_dc), &state.world.hab_buf, hx, hy);
        state.hab_initialized = true;
    }

    for id in 0..state.world.mascots.len() {
        let (wx, wy) = state.world.mascot_win_pos(id, state.tick_accum_ms);
        let dirty = state.world.mascots[id].dirty_bitmap;
        let moved =
            wx != state.world.mascots[id].last_win_x || wy != state.world.mascots[id].last_win_y;
        if dirty {
            state.surfaces[id].push_bitmap_and_pos(
                get_dc(&mut screen_dc),
                &state.world.mascots[id].buf,
                wx,
                wy,
            );
            state.world.mascots[id].dirty_bitmap = false;
            state.world.mascots[id].last_win_x = wx;
            state.world.mascots[id].last_win_y = wy;
        } else if moved {
            state.surfaces[id].move_only(wx, wy);
            state.world.mascots[id].last_win_x = wx;
            state.world.mascots[id].last_win_y = wy;
        }
    }

    if !screen_dc.is_null() {
        ReleaseDC(null_mut(), screen_dc);
    }
}

unsafe fn update_drag_from_cursor(state: &mut AppState) {
    let Some(id) = state.dragging_id else { return };
    let mut pt = Point::default();
    GetCursorPos(&mut pt);
    let dx_total = pt.x - state.drag_start_pt.x;
    let dy_total = pt.y - state.drag_start_pt.y;
    if !state.drag_moved && ((dx_total * dx_total + dy_total * dy_total) as f32).sqrt() > 6.0 {
        state.drag_moved = true;
        state.world.detach_with_gravity_settle(id);
        let m = &mut state.world.mascots[id];
        m.dragging = true;
        m.ballistic = false;
        m.return_target_cx = None;
        m.away_idle_ticks = 0;
    }
    if state.drag_moved {
        let now = Instant::now();
        let dt = ((now - state.drag_last_at).as_secs_f32() * 1000.0).max(4.0);
        let s = state.world.scale();
        let pad = 32.0 * s;
        let max_lift = (state.world.work_h as f32 - 48.0 * s).max(180.0 * s);
        let next_cx = (state.drag_start_cx + dx_total as f32)
            .clamp(pad, (state.world.work_w as f32 - pad).max(pad + 80.0));
        let next_y = (state.drag_start_y + dy_total as f32).clamp(-max_lift, 0.0);

        let prev_cx = state.world.mascots[id].cx;
        let prev_y = state.world.mascots[id].y;
        let vx = state.drag_vx * 0.45 + ((next_cx - prev_cx) / dt) * 9.6;
        let vy = state.drag_vy * 0.45 + ((next_y - prev_y) / dt) * 9.6;
        state.drag_vx = vx;
        state.drag_vy = vy;
        state.drag_last_pt = pt;
        state.drag_last_at = now;

        let m = &mut state.world.mascots[id];
        m.cx = next_cx;
        m.y = next_y;
        m.rot = (-vx / s * 0.7).clamp(-14.0, 14.0);
    }
}

// arrange reapplies this after showing hidden surfaces.
// Do not hold references to AppState across synchronous window messages.
unsafe fn set_layer(top: bool) -> bool {
    let windows: Vec<_> = (*APP)
        .surfaces
        .iter()
        .map(|s| s.hwnd)
        .chain([(*APP).hab_surface.hwnd, (*APP).props.surface.hwnd])
        .collect();
    let after = if top { -1isize } else { 1isize } as Hwnd; // HWND_TOPMOST / HWND_BOTTOM
    let mut ok = true;
    for hwnd in windows {
        if IsWindowVisible(hwnd) == 0 {
            continue;
        }
        for attempt in 0..3 {
            let current = GetWindowLongW(hwnd, -20) as u32 & WS_EX_TOPMOST != 0;
            if current == top && (top || attempt > 0) {
                break;
            }
            if attempt > 0 {
                if top {
                    SetWindowPos(hwnd, 1isize as Hwnd, 0, 0, 0, 0, 0x13);
                }
                DwmFlush();
            }
            if !top && current {
                SetWindowPos(hwnd, -2isize as Hwnd, 0, 0, 0, 0, 0x13);
            }
            SetWindowPos(hwnd, after, 0, 0, 0, 0, 0x13);
        }
        let matches = (GetWindowLongW(hwnd, -20) as u32 & WS_EX_TOPMOST != 0) == top;
        if !matches {
            eprintln!("Window layer transition failed, requested topmost={top}");
        }
        ok &= matches;
    }
    (*APP).depth = [i32::MIN; 6];
    ok
}
unsafe fn arrange(mask: u8) {
    props::close();
    let state = &mut *APP;
    let w = &state.world;
    let mut world = World::new(
        w.work_left,
        w.work_top,
        w.work_w,
        w.work_h,
        w.px,
        local_hour_now(),
    );
    world.select(mask);
    world.roam = tray::read_option("Roam", 0).min(2);
    world.jobs = state.world.jobs;
    state.world = world;
    state.mask = mask;
    state.hab_initialized = false;
    state.tick_accum_ms = 0.;
    state.dragging_id = None;
    state.last_frame_at = Instant::now();
    let count = state.world.mascots.len();
    for i in 0..6 {
        tray::ShowWindow((&(*APP).surfaces)[i].hwnd, if i < count { 8 } else { 0 });
    }
    tray::ShowWindow((*APP).hab_surface.hwnd, if count > 0 { 8 } else { 0 });
    set_layer((*APP).topmost);
    if count > 0 {
        sync_all_windows(&mut *APP);
    }
}
unsafe fn tick_frame(state: &mut AppState) {
    props::tick(state);
    let now = Instant::now();
    let dt_ms = (now - state.last_frame_at).as_secs_f32() * 1000.0;
    state.last_frame_at = now;

    if state.dragging_id.is_some() {
        update_drag_from_cursor(state);
    }

    // Pull latest CC Switch + Codex/WorkBuddy model snapshot
    if let Ok(snap) = state.ai_shared.try_lock() {
        state.world.apply_ai_snapshot(&snap);
    }

    // Exact VSync-paced physics & falling (60/120/144Hz!)
    state.world.step_physics_60hz(dt_ms);

    // 10Hz sprite animation tick (400ms when dozing for ~0% idle CPU)
    let target_tick = if state.world.all_sleeping() {
        400.0
    } else {
        100.0
    };
    state.tick_accum_ms += dt_ms;
    if state.tick_accum_ms >= target_tick {
        state.tick_accum_ms -= target_tick;
        if state.tick_accum_ms > target_tick * 2.0 {
            state.tick_accum_ms = 0.0;
        }
        state.world.step_anim_tick();
    }

    // Refresh time-of-day habitat prop every 30s
    state.hour_check_accum_ms += dt_ms;
    if state.hour_check_accum_ms >= 30_000.0 {
        state.hour_check_accum_ms = 0.0;
        state.world.update_local_hour(local_hour_now());
    }

    sync_all_windows(state);
}

unsafe extern "system" fn wnd_proc(
    hwnd: Hwnd,
    msg: u32,
    w_param: Wparam,
    l_param: Lparam,
) -> Lresult {
    if APP.is_null() {
        return DefWindowProcW(hwnd, msg, w_param, l_param);
    }
    if msg == 0x10 {
        PostQuitMessage(0);
        return 0;
    }
    // Fixed numeric notification only. No paths, strings or executable commands.
    if msg == 0x806e {
        if w_param < 5 && (1..=3).contains(&l_param) {
            (*APP).world.dispatch(w_param, l_param as u8);
            return 1;
        }
        return 0;
    }
    if msg == tray::CALLBACK && matches!(l_param as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
        let snap = (*APP).ai_shared.lock().map(|g| *g).unwrap_or_default();
        (*APP).pending = tray::menu(
            hwnd,
            tray::MenuState {
                updating: (*APP).updating,
                mask: (*APP).mask,
                mode: (*APP).mode,
                roam: (*APP).world.roam,
                click_through: (*APP).click_through,
                bars_only: (*APP).bars_only,
                snap,
            },
        );
        return 0;
    }
    if msg != 0 && msg == (*APP).tray.restart {
        (*APP).tray.add();
        return 0;
    }
    // Do not dispatch stale input messages queued before the style change.
    // The tray owner remains interactive, including Explorer restarts.
    if (*APP).click_through {
        match msg {
            WM_NCHITTEST => return HTTRANSPARENT,
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_RBUTTONUP => return 0,
            _ => {}
        }
    }
    if msg == WM_LBUTTONDOWN {
        (*APP).quota_close = true;
    }
    if hwnd == (*APP).hab_surface.hwnd && msg == WM_LBUTTONDOWN {
        props::toggle();
        return 0;
    }
    if hwnd == (*APP).props.surface.hwnd {
        if let Some(result) = props::handle(hwnd, msg, l_param) {
            return result;
        }
    }
    let state = &mut *APP;
    match msg {
        // Per-pixel exact hit testing: transparent pixels pass clicks right through!
        WM_NCHITTEST => {
            if let Some(id) = find_mascot_by_hwnd(state, hwnd) {
                let mut pt = Point {
                    x: (l_param as i16) as i32,
                    y: (((l_param >> 16) & 0xFFFF) as u16 as i16) as i32,
                };
                ScreenToClient(hwnd, &mut pt);
                if state.surfaces[id].alpha_at(pt.x, pt.y) > 20 {
                    return HTCLIENT;
                }
            }
            if hwnd == state.hab_surface.hwnd {
                let mut pt = Point {
                    x: l_param as i16 as i32,
                    y: (l_param >> 16) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut pt);
                if state.hab_surface.alpha_at(pt.x, pt.y) > 20 {
                    return HTCLIENT;
                }
            }
            HTTRANSPARENT
        }
        WM_LBUTTONDOWN => {
            if let Some(id) = find_mascot_by_hwnd(state, hwnd) {
                let mut pt = Point::default();
                GetCursorPos(&mut pt);
                state.dragging_id = Some(id);
                state.drag_moved = false;
                state.drag_start_pt = pt;
                state.drag_last_pt = pt;
                state.drag_last_at = Instant::now();
                state.drag_start_cx = state.world.displayed_cx(id);
                state.drag_start_y = state.world.mascots[id].y;
                state.drag_vx = 0.0;
                state.drag_vy = 0.0;
                state.world.mascots[id].woke_on_down = state.world.sleeping(id);
                state.world.defer_theater();
                SetCapture(hwnd);
            }
            0
        }
        // Position is sampled once per VSync inside tick_frame for 1:1 cursor-locked smoothness!
        WM_MOUSEMOVE => 0,
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Some(id) = state.dragging_id.take() {
                ReleaseCapture();
                if state.drag_moved {
                    let stale = state.drag_last_at.elapsed().as_millis() > 45;
                    let vx = if stale { 0.0 } else { state.drag_vx };
                    let vy = if stale { 0.0 } else { state.drag_vy };
                    state.world.finish_drag(id, vx, vy);
                } else {
                    state.world.trigger_poke(id);
                }
                state.drag_moved = false;
                sync_all_windows(state);
            }
            0
        }
        WM_RBUTTONUP
            if w_param & (MK_SHIFT | MK_CONTROL) != 0
                && find_mascot_by_hwnd(state, hwnd).is_some() =>
        {
            PostQuitMessage(0);
            0
        }
        WM_RBUTTONUP => {
            if let Some(id) = find_mascot_by_hwnd(state, hwnd) {
                let mut pt = Point::default();
                if GetCursorPos(&mut pt) != 0 {
                    let key = state.world.mascots[id].species as usize;
                    state.quota_request = (key != 5)
                        .then(|| (key, pt, matches!(key, 1..=4) && GetAsyncKeyState(0x12) < 0));
                    state.quota_close = key == 5;
                }
            }
            0
        }
        WM_DESTROY => {
            if hwnd == state.surfaces[0].hwnd {
                PostQuitMessage(0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}

#[link(name = "shell32")]
extern "system" {
    fn SHQueryUserNotificationState(state: *mut i32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> Hwnd;
    fn GetShellWindow() -> Hwnd;
    fn GetClientRect(hwnd: Hwnd, r: *mut Rect) -> i32;
    fn ClientToScreen(hwnd: Hwnd, p: *mut Point) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetClassNameW(hwnd: Hwnd, name: *mut u16, size: i32) -> i32;
}
fn covers(x: i32, y: i32, w: i32, h: i32, sw: i32, sh: i32) -> bool {
    x <= 0 && y <= 0 && x + w >= sw && y + h >= sh
}
unsafe fn desired(mode: u32) -> bool {
    if mode != 0 {
        return mode == 1;
    }
    let mut state = 0;
    if SHQueryUserNotificationState(&mut state) == 0 && matches!(state, 1 | 3 | 4) {
        return false;
    }
    let hwnd = GetForegroundWindow();
    if hwnd.is_null() {
        return (*APP).topmost;
    }
    if hwnd == GetShellWindow() {
        return true;
    }
    let mut name = [0u16; 64];
    let n = GetClassNameW(hwnd, name.as_mut_ptr(), 64);
    if matches!(
        String::from_utf16_lossy(&name[..n as usize]).as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd"
    ) {
        return true;
    }
    // Pets inhabit the primary monitor. Compare the client area, excluding resize borders.
    let mut r = Rect::default();
    let mut pt = Point::default();
    if GetClientRect(hwnd, &mut r) == 0 || ClientToScreen(hwnd, &mut pt) == 0 {
        return state != 2;
    }
    !covers(
        pt.x,
        pt.y,
        r.right,
        r.bottom,
        GetSystemMetrics(0),
        GetSystemMetrics(1),
    )
}
#[test]
fn fullscreen_bounds() {
    assert!(covers(0, 0, 1920, 1080, 1920, 1080));
    assert!(!covers(0, 30, 1920, 1010, 1920, 1080));
    assert!(!covers(1920, 0, 1920, 1080, 1920, 1080));
    assert!(covers(-1, -1, 1922, 1082, 1920, 1080));
}
fn main() {
    if !updater::wait_for_previous() {
        return;
    }
    unsafe {
        // Raise Windows timer resolution to 1ms so 60Hz ticks don't jitter (15ms/31ms)
        let first = tray::first();
        #[cfg(test)]
        assert!(
            first,
            "Close the running AIs instance before the native test"
        );
        if !first {
            return;
        }
        timeBeginPeriod(1);

        // CRITICAL: crisp native hardware pixels on 125% / 150% / 200% displays!
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let dpi = GetDpiForSystem().max(96);
        let px = ((3.0 * dpi as f32 / 96.0).round() as i32).max(3);

        let mut wa = Rect::default();
        let ok = SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa, 0);
        let (wl, wt, ww, wh) = if ok != 0 && wa.right > wa.left && wa.bottom > wa.top {
            (wa.left, wa.top, wa.right - wa.left, wa.bottom - wa.top)
        } else {
            (0, 0, 1536, 816)
        };

        let mut det = detector::Detector::new();
        let ai_shared = Arc::new(Mutex::new(det.poll()));
        let bg_ai = ai_shared.clone();
        thread::spawn(move || status::run(det, bg_ai));

        let class_name = wide("AiWinPetLayeredV2");
        let h_inst = GetModuleHandleW(null());
        let wc = WndClassExW {
            cb_size: size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: tray::LoadIconW(h_inst, 101 as *const u16),
            h_cursor: LoadCursorW(null_mut(), IDC_HAND),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: tray::LoadIconW(h_inst, 101 as *const u16),
        };
        RegisterClassExW(&wc);

        let world = World::new(wl, wt, ww, wh, px, local_hour_now());
        let cw = world.canvas_w_px();
        let ch = world.canvas_h_px();
        let hw = world.hab_w_px();
        let hh = world.hab_h_px();

        let click_through = tray::read_option("ClickThrough", 0) == 1;
        let hab_title = wide("AIs Habitat");
        let hab_surface = LayeredSurface::new(
            class_name.as_ptr(),
            hab_title.as_ptr(),
            h_inst,
            hw,
            hh,
            click_through,
        );

        let mut surfaces = Vec::with_capacity(6);
        for i in 0..world.mascots.len() {
            let t = wide(&format!("AIs {i}"));
            surfaces.push(LayeredSurface::new(
                class_name.as_ptr(),
                t.as_ptr(),
                h_inst,
                cw,
                ch,
                click_through,
            ));
        }

        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            wide("AI Pets Tray").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            h_inst,
            null_mut(),
        );
        let tray = tray::Tray::new(owner);
        let registered = tray.add();
        #[cfg(test)]
        assert!(registered, "Tray registration failed");
        if !registered {
            tray::warn("无法创建托盘图标，请在资源管理器就绪后重试。");
            return;
        }
        let boxed = Box::new(AppState {
            tray,
            mask: 63,
            pending: 0,
            mode: tray::read_option("LayerMode", 0).min(2),
            updating: false,
            quota_request: None,
            quota_close: false,
            bars_only: tray::read_option("QuotaBars", 0) == 1,
            topmost: false,
            click_through,
            world,
            surfaces,
            props: props::Shelf::new(class_name.as_ptr(), h_inst, px, click_through),
            hab_surface,
            depth: [0; 6],
            hab_initialized: false,
            last_frame_at: Instant::now(),
            tick_accum_ms: 0.0,
            hour_check_accum_ms: 0.0,
            dragging_id: None,
            drag_moved: false,
            drag_start_pt: Point::default(),
            drag_start_cx: 0.0,
            drag_start_y: 0.0,
            drag_last_pt: Point::default(),
            drag_last_at: Instant::now(),
            drag_vx: 0.0,
            drag_vy: 0.0,
            ai_shared,
        });
        let mut updates = updater::Updater::default();
        let mut panel = quota::Panel::new(class_name.as_ptr(), h_inst, px);
        APP = Box::into_raw(boxed);
        (*APP).topmost = desired((*APP).mode);
        let mut check = Instant::now();
        #[cfg(test)]
        {
            assert!(passthrough::set(false));
            for mask in [63, 0, 16, 32, 63] {
                arrange(mask);
                for top in [true, false] {
                    assert!(set_layer(top));
                    if mask != 0 {
                        sync_all_windows(&mut *APP);
                    }
                    assert_eq!((*APP).mask, mask);
                }
                for (i, surface) in (*APP).surfaces.iter().enumerate() {
                    assert_eq!(
                        IsWindowVisible(surface.hwnd) != 0,
                        i < (mask.count_ones() as usize)
                    );
                }
            }
            assert!((*APP).world.sleep_group(5, true));
            (*APP).world.now_ms += 43000.;
            (*APP).world.step_physics_60hz(16.);
            sync_all_windows(&mut *APP);
            assert!((*APP).depth.contains(&2));
            assert!(set_layer(true));
            assert!(set_layer(false));
            arrange(63);
            sync_all_windows(&mut *APP);
            props::exercise();
            props::exercise_stacks();
            passthrough::exercise();
            panel.exercise();
            assert_eq!(wnd_proc(owner, 0x806e, 4, 1), 1);
            assert_eq!(wnd_proc(owner, 0x806e, 9, 1), 0);
            assert_eq!((&(*APP).world.jobs)[4].unwrap().0, 1);
            PostQuitMessage(0);
        }
        #[cfg(not(test))]
        arrange((tray::read_option("Visible", 63) & 63) as u8);

        let mut msg: Msg = zeroed();
        let mut quit = false;
        while !quit {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    quit = true;
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if quit {
                break;
            }
            if updates.poll() {
                break;
            }
            (*APP).updating = updates.busy();
            let command = std::mem::take(&mut (*APP).pending);
            if command != 0 {
                panel.close();
                (*APP).quota_request = None;
            }
            match command {
                1..=8 => {
                    let mask = match command {
                        7 => 63,
                        8 => 0,
                        _ => (*APP).mask ^ (1 << (command - 1)),
                    };
                    arrange(mask);
                    if !tray::save_option("Visible", mask as u32) {
                        tray::warn("本次设置已生效，但无法保存到下次启动。");
                    }
                }
                11..=13 => {
                    let mode = command - 11;
                    let next = desired(mode);
                    if set_layer(next) {
                        (*APP).mode = mode;
                        (*APP).topmost = next;
                        if !tray::save_option("LayerMode", mode) {
                            tray::warn("无法保存图层设置。");
                        }
                    } else {
                        set_layer((*APP).topmost);
                        tray::warn("图层切换失败。");
                    }
                }
                16..=18 => {
                    let range = command - 16;
                    (*APP).world.roam = range;
                    if !tray::save_option("Roam", range) {
                        tray::warn("活动范围仅本次有效。");
                    }
                }
                34 | 35 => {
                    (*APP).bars_only = command == 35;
                    if !tray::save_option("QuotaBars", (*APP).bars_only as u32) {
                        tray::warn("本次设置已生效，但无法保存到下次启动。");
                    }
                }
                33 => {
                    let enabled = !(*APP).click_through;
                    if passthrough::set(enabled) {
                        if !tray::save_option("ClickThrough", enabled as u32) {
                            tray::warn("防遮挡模式仅本次有效。");
                        }
                    } else {
                        tray::warn("防遮挡模式切换失败，已尝试恢复原设置。");
                    }
                }
                36 => {
                    updates.check();
                    (*APP).updating = true;
                }
                15 => tray::about(),
                9 => tray::toggle_startup(),
                10 => break,
                _ => {}
            }
            if (*APP).mode == 0 && check.elapsed() >= Duration::from_millis(400) {
                check = Instant::now();
                let next = desired(0);
                if next != (*APP).topmost && set_layer(next) {
                    (*APP).topmost = next;
                }
            }
            if (*APP).mask == 0
                || ((*APP).mode == 0
                    && !(*APP).topmost
                    && (*APP).dragging_id.is_none()
                    && (*APP).props.drag.is_none())
            {
                panel.close();
                (*APP).quota_request = None;
                MsgWaitForMultipleObjectsEx(0, null(), 400, 0x04ff, 4);
                continue;
            }
            // Full refresh for direct manipulation. Input wakes idle waits immediately.
            let state = &*APP;
            let actors = &state.world.mascots;
            if state.props.drag.is_some()
                || state.dragging_id.is_some()
                || actors.iter().any(|m| m.ballistic)
            {
                if DwmFlush() < 0 {
                    thread::sleep(Duration::from_millis(8));
                }
            } else {
                let walking = state.world.moving_to_bed()
                    || actors.iter().any(|m| {
                        matches!(
                            m.override_pose,
                            Some("walk" | "hand" | "hammer" | "pancake")
                        )
                    });
                let interval: u32 = if walking { 16 } else { 33 };
                let remaining =
                    interval.saturating_sub(state.last_frame_at.elapsed().as_millis() as u32);
                // QS_ALLINPUT, MWMO_INPUTAVAILABLE
                if remaining > 0
                    && MsgWaitForMultipleObjectsEx(0, null(), remaining, 0x04ff, 4) == 0
                {
                    continue;
                }
            }
            props::release_outside();
            tick_frame(&mut *APP);
            panel.update(&mut *APP);
        }

        panel.cleanup();
        (*APP).tray.remove();
        for s in &(*APP).surfaces {
            s.cleanup();
        }
        (*APP).props.surface.cleanup();
        (*APP).hab_surface.cleanup();
        let _ = Box::from_raw(APP);
        APP = null_mut();
        timeEndPeriod(1);
    }
}

#[test]
fn walk_interpolation() {
    let mut w = World::new(0, 0, 1920, 1080, 4, 12);
    let m = &mut w.mascots[0];
    m.prev_cx = 400.0;
    m.cx = 404.0;
    m.override_pose = Some("walk");
    m.ballistic = false;
    let x = |t| w.mascot_win_pos(0, t).0 + 68;
    assert_eq!(
        [x(0.), x(25.), x(50.), x(75.), x(100.)],
        [400, 401, 402, 403, 404]
    );
    w.mascots[0].dragging = true;
    assert_eq!(w.mascot_win_pos(0, 0.).0 + 68, 404);
}

#[test]
fn every_selection_renders() {
    use detector::{Activity::*, AiSnapshot};
    for mask in 0u8..64 {
        let mut w = World::new(0, 0, 1920, 1080, 3, 12);
        w.select(mask);
        assert_eq!(w.mascots.len(), mask.count_ones() as usize);
        let mut snap = AiSnapshot {
            status: [Error, Recent, Recent, Idle, Recent, Idle],
            ..AiSnapshot::default()
        };
        for step in 0..90 {
            if step == 16 {
                snap.status = [Idle; 6];
            }
            w.apply_ai_snapshot(&snap);
            w.step_physics_60hz(16.);
            w.step_anim_tick();
            if step % 15 == 0 {
                w.update_render_buffers();
                for m in &w.mascots {
                    assert!(m.buf.iter().any(|p| *p != 0));
                }
            }
        }
    }
}

#[test]
#[ignore]
fn tray_visibility_cycle() {
    main();
}

//! On-demand quota HUD. Only the selected agent's presentation crosses the worker boundary.
use super::*;
use std::{
    os::windows::process::CommandExt,
    process::Command,
    sync::mpsc::{self, Receiver},
    time::{SystemTime, UNIX_EPOCH},
};

const NAMES: [&str; 6] = [
    "Claude Code",
    "Antigravity",
    "Codex",
    "DeepSeek",
    "WorkBuddy",
    "SaltyFish",
];
const KEYS: [&str; 6] = ["", "agy", "gpt", "dsh", "wb", ""];
fn read(id: usize, mode: &str) -> Option<String> {
    let py = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("CodexHarness/runtime/Scripts/python.exe");
    let script = super::status::zhongshu_script("ais_snapshot.py")?;
    let out = Command::new(py)
        .creation_flags(0x08000000)
        .args(["-I", "-B", "-c", include_str!("quota_view.py")])
        .arg(script)
        .args([KEYS[id], mode])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() > 8192 {
        return None;
    }
    String::from_utf8(out.stdout)
        .ok()
        .filter(|s| !s.trim().is_empty())
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        h: i32,
        w: i32,
        a: i32,
        b: i32,
        weight: i32,
        i: u32,
        u: u32,
        s: u32,
        c: u32,
        o: u32,
        clip: u32,
        q: u32,
        p: u32,
        name: *const u16,
    ) -> Hgdiobj;
    fn SetTextColor(dc: Hdc, c: u32) -> u32;
    fn SetBkMode(dc: Hdc, m: i32) -> i32;
    fn GdiFlush() -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn DrawTextW(dc: Hdc, t: *const u16, n: i32, r: *mut Rect, f: u32) -> i32;
}

struct Canvas<'a> {
    s: &'a LayeredSurface,
    k: i32,
}
impl Canvas<'_> {
    unsafe fn block(&self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let k = self.k;
        for j in y * k..(y + h) * k {
            let pixels = std::slice::from_raw_parts_mut(
                self.s.bits.add((j * self.s.w + x * k) as usize),
                (w * k) as usize,
            );
            pixels.fill(c | 0xff000000);
        }
    }
    // Fill and highlight share one pixel boundary, even across segment gaps.
    unsafe fn meter(&self, y: i32, height: i32, percent: f32, color: u32, ms: u128) {
        let edge = bar_edge(percent, ms);
        let glow = 1. - (ms.saturating_sub(FILL_MS).min(FADE_MS) as f32 / FADE_MS as f32);
        for j in 0..24 {
            let x = 10 + j * 6;
            self.block(
                x,
                y,
                5,
                height,
                if percent == 0. { 0x693444 } else { 0x363b5a },
            );
            let n = (edge - j * 5).clamp(0, 5);
            if n == 0 {
                continue;
            }
            self.block(x, y, n, height, color);
            self.block(x, y, n, 1, ((color >> 1) & 0x7f7f7f) + 0x808080);
            self.block(x, y + height - 1, n, 1, (color >> 1) & 0x7f7f7f);
            if glow > 0. && edge - j * 5 <= 16 {
                for k in 0..n {
                    let behind = edge - 1 - (j * 5 + k);
                    if behind >= 10 {
                        continue;
                    }
                    let power = glow * (1. - behind as f32 / 10.).powi(2);
                    let tint = |shift: u32| {
                        let base = (color >> shift) & 255;
                        (base as f32 + (255 - base) as f32 * power).round() as u32
                    };
                    let margin = if behind <= 1 { 0 } else { 1 };
                    self.block(
                        x + k,
                        y + margin,
                        1,
                        height - 2 * margin,
                        tint(16) << 16 | tint(8) << 8 | tint(0),
                    );
                }
            }
        }
    }
    unsafe fn label(&self, x: i32, y: i32, right: i32, text: &str, c: u32, align: u32) {
        let k = self.k;
        let mut r = Rect {
            left: x * k,
            top: y * k,
            right: right * k,
            bottom: (y + 11) * k,
        };
        SetTextColor(
            self.s.mem_dc,
            (c & 0xff00) | ((c & 255) << 16) | ((c >> 16) & 255),
        );
        DrawTextW(
            self.s.mem_dc,
            wide(text).as_ptr(),
            -1,
            &mut r,
            0x8824 | align,
        );
    }
}
// One in-memory presentation per pet. The fast path expires after 20 s,
// but a failed refresh can still return the last observation with its original timestamp.
#[derive(Default)]
struct Slot {
    pending: Option<Receiver<Option<String>>>,
    cached: Option<(Instant, String)>,
    failed: bool,
}
impl Slot {
    fn hit(&self, now: u64) -> Option<&str> {
        let (at, data) = self.cached.as_ref()?;
        if self.failed || self.pending.is_some() || at.elapsed() >= Duration::from_secs(20) {
            return None;
        }
        let mut rows = data.lines().skip(2).peekable();
        rows.peek()?;
        for row in rows {
            let end = row.rsplit_once('\t')?.1.parse::<u64>().ok()?;
            if end != 0 && now >= end {
                return None;
            }
        }
        Some(data)
    }
    fn request(&mut self, id: usize, manual: bool, now: u64) -> String {
        if !manual {
            if let Some(data) = self.hit(now) {
                return data.to_owned();
            }
        }
        if self.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            thread::spawn(move || {
                let _ = tx.send(read(id, if manual { "manual" } else { "local" }));
            });
        }
        String::new()
    }
    fn complete(&mut self, result: Option<String>) -> String {
        self.pending = None;
        self.failed = false;
        // An explicit empty result (including account or provider changes)
        // invalidates the previous snapshot. Transport failures are retryable.
        if result.as_deref().is_none_or(|s| s.trim() == "!retry") {
            self.failed = true;
            return self
                .cached
                .as_ref()
                .map_or_else(|| "刷新失败".into(), |(_, s)| s.clone());
        }
        let data = result.unwrap();
        self.cached = data.lines().nth(2).map(|_| (Instant::now(), data.clone()));
        data
    }
}
const FILL_MS: u128 = 1250;
const FADE_MS: u128 = 220;
const LOW_PERCENT: f32 = 20.;
const LOW_COLOR: u32 = 0xff6476;
fn low(v: f32) -> bool {
    (0. ..=LOW_PERCENT).contains(&v)
}
fn bar_edge(percent: f32, ms: u128) -> i32 {
    let target = (percent.clamp(0., 100.) * 120. / 100.).ceil() as i32;
    let t = ms.min(FILL_MS) as f32 / FILL_MS as f32;
    let eased = t * t * (3. - 2. * t);
    (target as f32 * eased).round() as i32
}

#[derive(Default)]
struct Dismissal(Option<u128>);
impl Dismissal {
    fn opacity(&mut self, elapsed: u128, over: bool) -> u8 {
        if elapsed < 3000 || over {
            self.0 = None;
            return 255;
        }
        let start = *self.0.get_or_insert(elapsed);
        let t = ((elapsed - start) as f32 / 380.).min(1.);
        (255. * (1. - t * t * (3. - 2. * t))).round() as u8
    }
}
#[test]
fn minimum_dwell_then_hover_and_fade() {
    let mut d = Dismissal::default();
    assert_eq!(d.opacity(2999, false), 255);
    assert_eq!(d.opacity(3000, false), 255);
    assert_eq!(d.opacity(3190, false), 128);
    assert_eq!(d.opacity(3300, true), 255);
    assert_eq!(d.opacity(9200, true), 255);
    assert_eq!(d.opacity(9300, false), 255);
    assert_eq!(d.opacity(9680, false), 0);
}

pub struct Panel {
    dismissal: Dismissal,
    opacity: u8,
    animating: bool,
    s: LayeredSurface,
    k: i32,
    id: usize,
    pt: Point,
    started: Instant,
    slots: [Slot; 6],
    data: String,
    active: bool,
    last: u64,
}
impl Panel {
    pub unsafe fn new(class: *const u16, inst: Hinstance, px: i32) -> Self {
        let k = (px / 2).clamp(2, 3);
        let s = LayeredSurface::new(
            class,
            wide("AIs Quota").as_ptr(),
            inst,
            164 * k,
            100 * k,
            true,
        );
        tray::ShowWindow(s.hwnd, 0);
        Self {
            s,
            k,
            id: 0,
            pt: Point::default(),
            started: Instant::now(),
            dismissal: Dismissal::default(),
            opacity: 255,
            animating: false,
            slots: Default::default(),
            data: String::new(),
            active: false,
            last: 0,
        }
    }
    pub unsafe fn close(&mut self) {
        if self.active {
            self.active = false;
            self.data.clear();
            self.animating = false;
            tray::ShowWindow(self.s.hwnd, 0);
        }
    }
    pub unsafe fn cleanup(&self) {
        self.s.cleanup()
    }
    unsafe fn under_pointer(app: &AppState, key: usize, pt: Point) -> bool {
        let Some(id) = app
            .world
            .mascots
            .iter()
            .position(|m| m.species as usize == key)
        else {
            return false;
        };
        let surface = &app.surfaces[id];
        let mut local = pt;
        if IsWindowVisible(surface.hwnd) == 0 || ScreenToClient(surface.hwnd, &mut local) == 0 {
            return false;
        }
        // Follow the actual painted silhouette, not the transparent 34x34 canvas.
        if surface.alpha_at(local.x, local.y) <= 20 {
            return false;
        }
        #[link(name = "user32")]
        extern "system" {
            fn WindowFromPoint(pt: Point) -> Hwnd;
        }
        WindowFromPoint(pt) == surface.hwnd
    }
    pub unsafe fn update(&mut self, app: &mut AppState) -> bool {
        if app.click_through
            || app.dragging_id.is_some()
            || app.props.drag.is_some()
            || app.quota_close
        {
            app.quota_close = false;
            app.quota_request = None;
            self.close();
            return false;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if let Some((id, pt, manual)) = app.quota_request.take() {
            self.close();
            self.id = id;
            self.pt = pt;
            self.started = Instant::now();
            self.last = 0;
            self.active = true;
            self.animating = false;
            self.data = match id {
                0 => "暂未接入额度".into(),
                _ => self.slots[id].request(id, manual, now),
            };
        }
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let Some(rx) = &slot.pending else { continue };
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => None,
                Ok(d) => d,
            };
            let data = slot.complete(result);
            if self.active && i == self.id {
                self.data = data;
                self.started = Instant::now();
                self.last = 0;
            }
        }
        if !self.active {
            return false;
        }
        if GetAsyncKeyState(27) < 0 {
            self.close();
            return false;
        }
        if self.slots[self.id].pending.is_some() {
            return false;
        }
        if self.last == 0 {
            self.started = Instant::now();
            self.dismissal = Dismissal::default();
            self.animating = self.data.lines().nth(2).is_some();
        }
        let elapsed = self.started.elapsed().as_millis();
        let mut cursor = Point::default();
        let over = elapsed >= 3000
            && GetCursorPos(&mut cursor) != 0
            && Self::under_pointer(app, self.id, cursor);
        let alpha = self.dismissal.opacity(elapsed, over);
        if alpha == 0 {
            self.close();
            return false;
        }
        if self.last != now || self.animating || self.opacity != alpha {
            self.opacity = alpha;
            self.draw(app, now, elapsed);
            self.animating &= elapsed < FILL_MS + FADE_MS;
            self.last = now;
        }
        true
    }
    unsafe fn draw(&self, app: &AppState, now: u64, elapsed: u128) {
        if self.slots[self.id].pending.is_some() {
            return;
        }
        let s = &self.s;
        let c = Canvas { s, k: self.k };
        let dc = s.mem_dc;
        let accent = [0xffaa80, 0xbb9aff, 0x7fe6d8, 0x80baff, 0x9ded98, 0x9be5ff][self.id];
        let white = 0xf6f4ff;
        let dim = 0xb6c2de;
        let total = (s.w * s.h) as usize;
        std::slice::from_raw_parts_mut(s.bits, total).fill(0);
        // A stepped rim, a little light on the top edge and a dark lower lip.
        for (pad, col) in [(0, 0x0d1021), (1, 0x48516e), (2, 0x1b1e35)] {
            c.block(5, pad, 154, 100 - 2 * pad, col);
            c.block(3, 2 + pad, 158, 96 - 2 * pad, col);
            c.block(pad, 5, 164 - 2 * pad, 90, col);
        }
        c.block(6, 2, 152, 1, 0x687494);
        c.block(4, 5, 156, 16, 0x292d49);
        c.block(7, 21, 150, 1, 0x414762);
        c.block(7, 21, 18, 1, accent);
        // Tiny portraits borrow the silhouette of each mascot.
        let icon: &[&str] = match self.id {
            0 => &[
                " ########## ",
                " ########## ",
                " ##.####.## ",
                " ##.####.## ",
                "############",
                " ########## ",
                "  # #  # #  ",
            ],
            1 => &[
                "#          #",
                " ##      ## ",
                " ########## ",
                " ##.####.## ",
                " ##.####.## ",
                " ########## ",
                " ########## ",
                "  #      #  ",
            ],
            2 => &[
                "#          #",
                " ########## ",
                " ########## ",
                " ##.####.## ",
                " ##.####.## ",
                " ##++++++## ",
                " ########## ",
                " ##      ## ",
            ],
            3 => &[
                "  #######   ",
                " ######### #",
                "##.####.####",
                "##########  ",
                " ++++++++   ",
                "  ++++++    ",
            ],
            4 => &[
                "   ##  ##   ",
                "    ####    ",
                "     #      ",
                "   ######   ",
                "  ########  ",
                "  #.####.#  ",
                "  #.####.#  ",
                " ########## ",
                "  ########  ",
                "   #    #   ",
            ],
            _ => &[
                "    ###     ",
                "  #######  #",
                " ###########",
                " #.####.### ",
                " ###########",
                "  +++++++  #",
                "    ###     ",
            ],
        };
        for (y, line) in icon.iter().enumerate() {
            for (x, ink) in line.bytes().enumerate() {
                let color = match ink {
                    b'#' => accent,
                    b'.' => 0x141730,
                    b'+' => white,
                    _ => continue,
                };
                c.block(
                    9 + x as i32,
                    13 - icon.len() as i32 / 2 + y as i32,
                    1,
                    1,
                    color,
                );
            }
        }
        c.block(117, 7, 38, 12, 0x171a30);
        for (x, y) in [(104, 9), (111, 15)] {
            c.block(x - 1, y, 3, 1, accent);
            c.block(x, y - 1, 1, 3, accent);
        }
        let make_font = |height: i32| {
            CreateFontW(
                -height * self.k,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                1,
                0,
                0,
                3,
                0,
                wide("Microsoft YaHei UI").as_ptr(),
            )
        };
        let font = make_font(8);
        let small = make_font(7);
        let old = SelectObject(dc, font);
        SetBkMode(dc, 1);
        c.label(26, 7, 102, NAMES[self.id], white, 0);
        let mut lines = self.data.lines();
        let title = lines.next().unwrap_or("");
        let event = lines.next().unwrap_or("—");
        let mut rows = vec![];
        let mut expired = false;
        for line in lines {
            let mut f = line.split('\t');
            let (Some(name), Some(value), Some(bar), Some(extra)) =
                (f.next(), f.next(), f.next(), f.next())
            else {
                continue;
            };
            let (hint, end) = f.next().map_or(("", extra), |end| (extra, end));
            if let (Ok(v), Ok(end)) = (bar.parse::<f32>(), end.parse::<u64>()) {
                expired |= end != 0 && end <= now;
                rows.push((name, value, v, hint));
            }
        }
        let slot = &self.slots[self.id];
        let history = !rows.is_empty() && (expired || slot.failed);
        let event = if history { "—" } else { event };
        c.label(
            117,
            7,
            155,
            if history {
                "上次"
            } else if self.id == 4 {
                "积分"
            } else if self.id == 3 {
                "余额"
            } else {
                "额度"
            },
            if history { 0xffce83 } else { accent },
            1,
        );
        c.label(9, 24, 156, title, dim, 0);
        let pages = rows.len().div_ceil(2).max(1);
        let page = self.started.elapsed().as_secs() as usize / 3 % pages;
        let compact = app.bars_only;
        let shown = rows.len().saturating_sub(page * 2).clamp(1, 2) as i32;
        let base = if compact { 100 - 23 * shown } else { 34 };
        if compact {
            GdiFlush();
            std::slice::from_raw_parts_mut(s.bits, total).fill(0);
            c.block(2, base, 160, 100 - base, 0x101428);
            c.block(0, base + 2, 164, 96 - base, 0x101428);
            c.block(3, base + 1, 158, 1, accent);
            if rows.is_empty() {
                c.label(7, base + 6, 156, title, white, 1);
            }
        }
        for (i, &(name, value, v, hint)) in rows.iter().skip(page * 2).take(2).enumerate() {
            let y = base
                + if compact {
                    3 + 23 * i as i32
                } else {
                    17 * i as i32
                };
            let x = if compact { 6 } else { 9 };
            let label = if compact && (history || self.id == 4 && title.contains("历史")) {
                let short = name.replace(" 小时", "h").replace(" 天", "d");
                format!("上次 {short}")
            } else {
                name.to_owned()
            };
            let estimated = hint == "~";
            let hint = if estimated { "" } else { hint };
            let alert = low(v) && (!estimated || v == 0.);
            let ink = if alert {
                LOW_COLOR
            } else if history {
                0xffce83
            } else {
                accent
            };
            c.label(
                x,
                y,
                if hint.is_empty() { 90 } else { 50 },
                &label,
                white,
                0,
            );
            if !hint.is_empty() {
                SelectObject(dc, small);
                c.label(50, y, 122, hint, dim, 1);
                SelectObject(dc, font);
            }
            c.label(
                if hint.is_empty() { 80 } else { 119 },
                y,
                164 - x,
                value,
                ink,
                2,
            );
            if v >= 0. {
                let color = if alert {
                    LOW_COLOR
                } else if self.id == 4 {
                    0x79da99
                } else if i == 0 {
                    0x48c9f5
                } else {
                    0xb396fc
                };
                c.meter(y + 11, if compact { 6 } else { 4 }, v, color, elapsed);
            }
        }
        if !compact {
            if rows.is_empty() {
                c.block(8, 40, 148, 21, 0x101428);
                c.label(10, 45, 154, "—", accent, 1);
            }
            let show_event = event != "—" && self.started.elapsed().as_secs() % 6 >= 3;
            let note = if pages > 1 {
                format!(
                    "{} / {}   {}",
                    page + 1,
                    pages,
                    if show_event {
                        event.to_owned()
                    } else {
                        card::caption(&app.world, self.id)
                    }
                )
            } else if show_event {
                event.into()
            } else {
                card::caption(&app.world, self.id)
            };
            c.label(9, 68, 155, &note, dim, 0);
            c.block(8, 81, 148, 1, 0x393e58);
            c.block(112, 84, 43, 11, 0x2c304a);
            if matches!(self.id, 1..=4) {
                c.label(
                    9,
                    84,
                    109,
                    if slot.failed {
                        "Alt + 右键  重试"
                    } else {
                        "Alt + 右键  刷新"
                    },
                    accent,
                    0,
                );
            }
            c.label(112, 84, 155, "Esc 关闭", dim, 1);
        }
        SelectObject(dc, old);
        DeleteObject(font);
        DeleteObject(small);
        GdiFlush();
        let mut buf = std::slice::from_raw_parts(s.bits, total).to_vec();
        for v in &mut buf {
            if *v != 0 {
                *v |= 0xff000000;
            }
        }
        let w = &app.world;
        let x = (self.pt.x - s.w / 2).clamp(w.work_left, w.work_left + (w.work_w - s.w).max(0));
        let y =
            (self.pt.y - s.h - 16 * self.k).clamp(w.work_top, w.work_top + (w.work_h - s.h).max(0));
        let screen = GetDC(null_mut());
        s.push_with_alpha(screen, &buf, x, y, self.opacity);
        ReleaseDC(null_mut(), screen);
        SetWindowPos(
            s.hwnd,
            if app.topmost { -1isize } else { -2isize } as Hwnd,
            0,
            0,
            0,
            0,
            0x53,
        );
    }
}

#[cfg(test)]
impl Panel {
    pub unsafe fn exercise(&mut self) {
        let app = APP;
        (*app).quota_close = false;
        for i in 0..6 {
            let hwnd = (&(*app).surfaces)[i].hwnd;
            wnd_proc(hwnd, WM_RBUTTONUP, 0, 0);
            if (&(*app).world.mascots)[i].species as usize == 5 {
                assert!((*app).quota_request.is_none());
                assert!((*app).quota_close);
                (*app).quota_close = false;
                continue;
            }
            let (id, _, _) = (*app).quota_request.take().unwrap();
            assert_eq!(id, (&(*app).world.mascots)[i].species as usize);
        }
        let pet = &(&(*app).world.mascots)[0];
        let p = (*app).world.px;
        let key = pet.species as usize;
        assert!(Self::under_pointer(
            &*app,
            key,
            Point {
                x: pet.last_win_x + 17 * p,
                y: pet.last_win_y + 25 * p
            }
        ));
        assert!(!Self::under_pointer(
            &*app,
            key,
            Point {
                x: pet.last_win_x - 1,
                y: pet.last_win_y
            }
        ));
        let saved = (*app).bars_only;
        for compact in [false, true] {
            (*app).bars_only = compact;
            for (id,sample) in [
        (2,"Codex CLI  ·  12/31 15:20\n—\n5 小时\t78%\t78\t12/31 18:45 重置\t0\n7 天\t35%\t35\t01/04 09:00 重置\t0"),
        (3,"官方余额  ·  01/01 15:20\n—\nCNY\t12.35\t61.75\t~\t0\nUSD\t0\t0\t~\t0"),
        (4,"CC Switch  ·  历史积分\n历史 · 收到结果  12/30 15:21\n12/31 15:21\t1,280 分\t64\t0\n12/30 16:25\t360 分\t18\t0"),
        (1,"Antigravity CLI  ·  12/31 15:20\n近期 · 收到结果  12/31 15:19\n每周\t0%\t0\t01/03 19:00 重置\t0")]{
            self.id=id;
            self.active=true;
            self.data=sample.into();
            let (_tx,rx)=mpsc::channel();
            if id==2 { self.slots[id].pending=Some(rx); }
            self.draw(&*app,1,0);
            if id==2{
                assert_eq!(IsWindowVisible(self.s.hwnd),0);
                self.slots[id].pending=None;
                self.slots[id].failed=true;
            }
            self.draw(&*app,1,FILL_MS+FADE_MS);
            if id==2 {
                let pixels=std::slice::from_raw_parts(self.s.bits,(self.s.w*self.s.h) as usize);
                assert!(pixels.contains(&0xffffce83)&&pixels.contains(&0xff48c9f5));
                self.slots[id].failed=false;
            }
            assert_ne!(IsWindowVisible(self.s.hwnd),0);
            assert_ne!(GetWindowLongW(self.s.hwnd,-20) as u32 & WS_EX_TRANSPARENT,0);
            let bmp=std::slice::from_raw_parts(self.s.bits,(self.s.w*self.s.h) as usize);
            assert!(bmp.contains(&0xfff6f4ff));
            if id==3 {
                // Both layouts show the filled wallet and a distinct zero balance.
                assert!(bmp.contains(&0xff48c9f5) && bmp.contains(&0xff693444));
            }
            if let Some(dir)=std::env::var_os("AIS_MOCK_PREVIEW"){
                let bytes:Vec<_>=bmp.iter().flat_map(|p|p.to_le_bytes()).collect();
                std::fs::write(std::path::PathBuf::from(dir).join(format!("{}-{id}-{}.bgra",if compact{"bars"}else{"mock"},self.k)),bytes).unwrap();
            }
            if compact{assert!(bmp[..(self.s.w*50*self.k) as usize].iter().all(|&v|v==0));}
            self.close();
            assert_eq!(IsWindowVisible(self.s.hwnd),0);
        }
        }
        (*app).bars_only = true;
        self.id = 2;
        self.data="Codex CLI\n—\n5 小时\t78%\t78\t12/31 18:45 重置\t0\n7 天\t18%\t18\t01/04 09:00 重置\t0".into();
        for i in 0..51 {
            self.draw(&*app, 1, i * 30);
            let bmp = std::slice::from_raw_parts(self.s.bits, (self.s.w * self.s.h) as usize);
            assert!(bmp.contains(&0xff363b5a));
            assert!(bmp.contains(&(0xff000000 | LOW_COLOR)));
            if i == 50 {
                assert!(bmp.contains(&0xff48c9f5));
            }
            if let Some(dir) = std::env::var_os("AIS_MOCK_PREVIEW") {
                let bytes: Vec<_> = bmp.iter().flat_map(|p| p.to_le_bytes()).collect();
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("sweep-{i:02}-{}.bgra", self.k)),
                    bytes,
                )
                .unwrap();
            }
        }
        self.active = true;
        self.close();
        let (tx, rx) = mpsc::channel();
        self.slots[2].pending = Some(rx);
        tx.send(Some("CLI\n—\n5h\t10%\t10\t0".into())).unwrap();
        assert!(!self.update(&mut *app));
        assert!(self.slots[2].cached.is_some());
        assert_eq!(IsWindowVisible(self.s.hwnd), 0);
        // Simulate a delayed response without moving the real cursor.
        self.id = 2;
        self.active = true;
        self.last = 0;
        self.started = Instant::now() - std::time::Duration::from_secs(8);
        let (tx, rx) = mpsc::channel();
        self.slots[2].pending = Some(rx);
        assert!(!self.update(&mut *app));
        assert!(self.active);
        tx.send(Some("CLI\n—\n5h\t10%\t10\t0".into())).unwrap();
        assert!(self.update(&mut *app));
        assert_ne!(IsWindowVisible(self.s.hwnd), 0);
        assert!(self.started.elapsed().as_millis() < 3000);
        assert_eq!(self.opacity, 255);
        self.close();
        (*app).bars_only = saved;
    }
}
#[test]
#[ignore]
fn local_quota_protocol() {
    for id in 1..=4 {
        let result = read(id, "snapshot").expect("snapshot adapter");
        assert!(result.lines().count() >= 2);
        assert!(!result.contains('{'));
    }
}

#[test]
fn cache_honors_source_deadline() {
    let mut slot = Slot {
        cached: Some((Instant::now(), "采集\n—\n5h\t0%\t0\t111".into())),
        pending: None,
        failed: false,
    };
    assert!(slot.hit(110).is_some());
    assert_eq!(slot.request(2, false, 110), slot.cached.as_ref().unwrap().1);
    assert!(slot.pending.is_none());
    assert!(slot.hit(111).is_none());
    slot.cached = Some((Instant::now(), "读取失败\n—".into()));
    assert!(slot.hit(110).is_none());
}

#[test]
fn pending_is_silent_and_failure_preserves_original_deadline() {
    let data = "CLI · 12/31 15:20\n—\n5h\t0%\t0\t111";
    let mut slot = Slot::default();
    slot.complete(Some(data.into()));
    slot.cached.as_mut().unwrap().0 = Instant::now() - Duration::from_secs(21);
    assert!(slot.hit(110).is_none());
    let (_tx, rx) = mpsc::channel();
    slot.pending = Some(rx);
    assert!(slot.request(2, false, 112).is_empty());
    assert!(slot.request(2, true, 112).is_empty());
    assert_eq!(slot.complete(None), data);
    assert!(slot.failed && slot.hit(110).is_none());
    let new = "CLI · 12/31 15:24\n—\n5h\t32%\t32\t500";
    assert_eq!(slot.complete(Some(new.into())), new);
    assert_eq!(slot.hit(300), Some(new));
    slot.complete(Some("已切换\n—".into()));
    assert!(slot.cached.is_none());
}

#[test]
fn bar_moves_right_and_settles() {
    for percent in [0., 0.1, 10., 20., 35., 78., 100.] {
        let target = bar_edge(percent, FILL_MS);
        assert_eq!(bar_edge(percent, 0), 0);
        for t in 0..FILL_MS {
            assert!(bar_edge(percent, t) <= bar_edge(percent, t + 1));
        }
        assert_eq!(bar_edge(percent, 9000), target);
    }
    assert_eq!(bar_edge(20., FILL_MS), 24);
    assert!(low(0.) && low(20.) && !low(20.01) && !low(-1.));
}

use super::*;
#[repr(C)]
#[derive(Default)]
struct Tool {
    size: u32,
    flags: u32,
    hwnd: Hwnd,
    id: usize,
    rect: Rect,
    instance: Hinstance,
    text: *const u16,
    param: isize,
    reserved: *mut c_void,
}
#[link(name = "comctl32")]
extern "system" {
    fn InitCommonControls();
}
#[link(name = "user32")]
extern "system" {
    fn SendMessageW(h: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    fn WindowFromPoint(pt: Point) -> Hwnd;
}
pub struct Card {
    hwnd: Hwnd,
    tool: Tool,
    text: Vec<u16>,
    candidate: Option<usize>,
    since: Instant,
    shown: bool,
    updated: Instant,
}
fn describe(w: &World, id: usize) -> String {
    use detector::Activity::*;
    let idx = w.mascots[id].species as usize;
    if idx == 5 {
        return format!(
            "SaltyFish  ·  {}\n今日计划   巡视、翻肚皮、吹泡泡\n左键点装饰品，把食物拖给我。",
            w.idle_caption(id)
        );
    }
    let name = [
        "Claude  /  Claude Code",
        "Gemini  /  Antigravity",
        "ChatGPT  /  Codex",
        "DeepSeek  /  DSH",
        "WorkBuddy",
    ][idx];
    let snap = &w.snapshot;
    let state = match w.jobs[idx] {
        Some((1, at)) => format!("中书派单中  {} 秒", at.elapsed().as_secs()),
        Some((2, _)) => "中书已收到结果".into(),
        Some((_, _)) => "派单结果待核查".into(),
        None => match snap.status[idx] {
            Idle => w.idle_caption(id),
            Recent => "近期活跃",
            Error => "请求异常",
        }
        .to_string(),
    };
    let mut s = format!("{name}  ·  {state}");
    if !snap.connected {
        return s + "\nCC Switch 暂不可用";
    }
    let a = snap.stats[idx];
    let model = String::from_utf8_lossy(&a.model);
    let model = model.trim_end_matches('\0');
    if !model.is_empty() {
        s += &format!("\n最近模型   {model}");
        if a.latency >= 0 {
            s += &format!("\n最近延迟   {} ms", a.latency);
        }
    }
    if a.valid {
        s += &format!(
            "\n今日请求   {} 次    异常 {} 次\nToken   输入 {}   输出 {}",
            a.requests, a.errors, a.input, a.output
        );
    } else {
        s += "\n今日统计暂不可用";
    }
    s
}
impl Card {
    #[cfg(test)]
    pub fn hwnd_for_test(&self) -> Hwnd {
        self.hwnd
    }
    pub unsafe fn new(owner: Hwnd) -> Self {
        InitCommonControls();
        let h = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            wide("tooltips_class32").as_ptr(),
            null(),
            WS_POPUP | 3 | 0x30,
            0,
            0,
            0,
            0,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            null_mut(),
        );
        let text = wide("AI");
        let tool = Tool {
            size: (size_of::<Tool>() - size_of::<usize>()) as u32,
            flags: 0x20 | 0x80 | 0x100,
            hwnd: owner,
            id: 1,
            text: text.as_ptr(),
            ..Default::default()
        };
        let added = SendMessageW(h, 0x432, 0, &tool as *const _ as isize);
        debug_assert_ne!(added, 0);
        SendMessageW(h, 0x418, 0, 420);
        SendMessageW(h, 0x414, 0, 255);
        Self {
            hwnd: h,
            tool,
            text,
            candidate: None,
            since: Instant::now(),
            shown: false,
            updated: Instant::now(),
        }
    }
    pub unsafe fn hide(&mut self) {
        if self.shown {
            SendMessageW(self.hwnd, 0x411, 0, &self.tool as *const _ as isize);
        }
        self.shown = false;
        self.candidate = None;
    }
    pub unsafe fn update(&mut self, state: &AppState) {
        let mut pt = Point::default();
        if state.click_through
            || state.props.drag.is_some()
            || state.dragging_id.is_some()
            || GetCursorPos(&mut pt) == 0
        {
            return self.hide();
        }
        let Some(id) = find_mascot_by_hwnd(state, WindowFromPoint(pt)) else {
            return self.hide();
        };
        if self.candidate != Some(id) {
            self.hide();
            self.candidate = Some(id);
            self.since = Instant::now();
        }
        if self.since.elapsed().as_millis() < 800
            || (self.shown && self.updated.elapsed().as_millis() < 1000)
        {
            return;
        }
        self.updated = Instant::now();
        self.text = wide(&describe(&state.world, id));
        self.tool.text = self.text.as_ptr();
        self.show_at(pt, state.world.work_w);
    }
    pub unsafe fn show_at(&mut self, pt: Point, width: i32) {
        let info = &self.tool as *const _ as isize;
        SendMessageW(self.hwnd, 0x439, 0, info);
        let x = (pt.x - 135).clamp(0, (width - 400).max(0));
        let y = if pt.y < 240 { pt.y + 55 } else { pt.y - 205 };
        SendMessageW(self.hwnd, 0x412, 0, ((y << 16) | (x & 65535)) as isize);
        SendMessageW(self.hwnd, 0x411, 1, info);
        self.shown = true;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stats_card() {
        let mut w = World::new(0, 0, 1920, 1080, 3, 12);
        w.snapshot.connected = true;
        w.snapshot.stats[4].valid = true;
        w.snapshot.stats[4].requests = 17;
        assert!(describe(&w, 4).contains("17 次"));
        assert!(!describe(&w, 5).contains("Token"));
        w.dispatch(4, 1);
        assert!(describe(&w, 4).contains("派单中"));
    }
}

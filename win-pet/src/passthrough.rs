// SPDX-License-Identifier: GPL-3.0-only
//! Mouse pass-through is orthogonal to z-order and actor visibility.
//! WS_EX_TRANSPARENT on layered windows also works across application threads.
use super::*;

const GWL_EXSTYLE: i32 = -20;
#[link(name = "user32")]
extern "system" {
    fn SetWindowLongW(hwnd: Hwnd, index: i32, value: i32) -> i32;
}

unsafe fn apply(hwnd: Hwnd, enabled: bool) -> bool {
    let before = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let after = if enabled {
        before | WS_EX_TRANSPARENT
    } else {
        before & !WS_EX_TRANSPARENT
    };
    if before != after {
        SetWindowLongW(hwnd, GWL_EXSTYLE, after as i32);
        // SWP_FRAMECHANGED without moving, resizing, activating or reordering.
        SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, 0x37);
    }
    let actual = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    actual & WS_EX_LAYERED != 0 && (actual & WS_EX_TRANSPARENT != 0) == enabled
}

pub(super) unsafe fn set(enabled: bool, card: &mut card::Card) -> bool {
    let previous = (*APP).click_through;
    if enabled {
        card.hide();
        props::close();
        if let Some(id) = (*APP).dragging_id.take() {
            ReleaseCapture();
            if std::mem::take(&mut (*APP).drag_moved) {
                (*APP).world.finish_drag(id, 0., 0.);
            }
        }
    }
    // Include hidden actors. Showing one later must not create a clickable island.
    let windows: Vec<_> = (*APP)
        .surfaces
        .iter()
        .map(|s| s.hwnd)
        .chain([(*APP).hab_surface.hwnd, (*APP).props.surface.hwnd])
        .collect();
    if !windows.iter().all(|&hwnd| apply(hwnd, enabled)) {
        for h in windows {
            apply(h, previous);
        }
        return false;
    }
    (*APP).click_through = enabled;
    true
}

#[cfg(test)]
pub(super) unsafe fn exercise(card: &mut card::Card) {
    #[link(name = "user32")]
    extern "system" {
        fn WindowFromPoint(pt: Point) -> Hwnd;
    }
    (*APP).topmost = true;
    arrange(63);
    assert!(set_layer(true));
    let hwnd = (&(*APP).surfaces)[0].hwnd;
    let m = &(&(*APP).world.mascots)[0];
    let px = (*APP).world.px;
    let pt = Point {
        x: m.last_win_x + 17 * px,
        y: m.last_win_y + 25 * px,
    };
    let l = ((pt.x & 65535) | (pt.y << 16)) as isize;
    let where_is = || WindowFromPoint(pt);
    assert_eq!(wnd_proc(hwnd, WM_NCHITTEST, 0, l), HTCLIENT);
    assert_eq!(where_is(), hwnd);
    let before = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    for _ in 0..2 {
        props::toggle();
        card.show_at(pt, (*APP).world.work_w);
        assert_ne!(IsWindowVisible((*APP).props.surface.hwnd), 0);
        assert!(set(true, card));
        assert_eq!(IsWindowVisible(card.hwnd_for_test()), 0);
        assert_eq!(IsWindowVisible((*APP).props.surface.hwnd), 0);
        assert_eq!(wnd_proc(hwnd, WM_NCHITTEST, 0, l), HTTRANSPARENT);
        assert_ne!(where_is(), hwnd);
        wnd_proc(hwnd, WM_LBUTTONDOWN, 0, 0);
        wnd_proc((*APP).hab_surface.hwnd, WM_LBUTTONDOWN, 0, 0);
        assert!((*APP).dragging_id.is_none());
        assert_eq!(IsWindowVisible((*APP).props.surface.hwnd), 0);
        assert_eq!(
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            before | WS_EX_TRANSPARENT
        );
        for s in &(*APP).surfaces {
            assert_ne!(IsWindowVisible(s.hwnd), 0);
            assert_ne!(
                GetWindowLongW(s.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT,
                0
            );
        }
        assert!(set(false, card));
        assert_eq!(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32, before);
        assert_eq!(where_is(), hwnd);
        assert_eq!(wnd_proc(hwnd, WM_NCHITTEST, 0, l), HTCLIENT);
    }
    assert!(set(true, card));
    arrange(0);
    arrange(63);
    assert!(set_layer(false));
    assert!(set_layer(true));
    assert_ne!(where_is(), hwnd);
    assert!(set(false, card));
    assert_eq!(where_is(), hwnd);
}

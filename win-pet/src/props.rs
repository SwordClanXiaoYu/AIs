// SPDX-License-Identifier: GPL-3.0-only
use super::*;

pub struct Shelf {
    pub surface: LayeredSurface,
    pub drag: Option<&'static str>,
    food: &'static str,
    opened: Option<Instant>,
    hovering: Option<(usize, Instant)>,
    touch: Option<usize>,
    paused: Option<usize>,
}

impl Shelf {
    pub unsafe fn new(
        class: *const u16,
        instance: Hinstance,
        px: i32,
        click_through: bool,
    ) -> Self {
        let surface = LayeredSurface::new(
            class,
            wide("AIs Props").as_ptr(),
            instance,
            34 * px,
            34 * px,
            click_through,
        );
        tray::ShowWindow(surface.hwnd, 0);
        Self {
            surface,
            drag: None,
            food: "cookie",
            opened: None,
            hovering: None,
            touch: None,
            paused: None,
        }
    }
    unsafe fn paint(&self, px: i32, x: i32, y: i32) {
        let buf = leisure::shelf(px, self.food, self.drag);
        let dc = GetDC(null_mut());
        self.surface.push_bitmap_and_pos(dc, &buf, x, y);
        ReleaseDC(null_mut(), dc);
    }
}

pub unsafe fn close() {
    let hwnd = (*APP).props.surface.hwnd;
    (*APP).props.opened = None;
    (*APP).props.hovering = None;
    (*APP).props.paused = None;
    if let Some(id) = (*APP).props.touch.take() {
        (*APP).world.release_pat(id);
    }
    if (*APP).props.drag.take().is_some() {
        ReleaseCapture();
    }
    tray::ShowWindow(hwnd, 0);
}

pub unsafe fn toggle() {
    if (*APP).click_through {
        return;
    }
    if (*APP).props.opened.is_some() {
        close();
        return;
    }
    let (hx, hy) = (*APP).world.hab_win_pos();
    let px = (*APP).world.px;
    (*APP).props.food = (*APP).world.random_food();
    (*APP).props.opened = Some(Instant::now());
    (*APP).props.paint(px, hx - 5 * px, hy - 32 * px);
    tray::ShowWindow((*APP).props.surface.hwnd, 8);
    set_layer((*APP).topmost);
}

// WS_EX_NOACTIVATE windows may only receive captured input over their own pixels.
pub unsafe fn release_outside() {
    if (*APP).props.drag.is_some() && GetAsyncKeyState(1) >= 0 {
        let mut pt = Point::default();
        if GetCursorPos(&mut pt) != 0 {
            finish(pt)
        } else {
            close()
        }
    }
}

// Scrubbing over the same head keeps the grip anchored even as the sprite squishes.
// The drag window keeps mouse capture but becomes clear during direct contact.
unsafe fn rub(state: &mut AppState, pt: Point) -> bool {
    let px = state.world.px;
    if let Some(id) = state.props.touch {
        let m = &state.world.mascots[id];
        let dx = pt.x - m.last_win_x - 17 * px;
        let dy = pt.y - m.last_win_y - 24 * px;
        let crossed = dy.abs() > 5 * px && target(state, pt).is_some_and(|other| other != id);
        if !crossed && dx.abs() <= 12 * px && dy.abs() <= 10 * px && state.world.patting(id) {
            state.world.guide_pat(id, dx as f32 / (6. * px as f32));
            return true;
        }
        // A task can interrupt a long rub. Require the hand to leave that
        // actor before another rub can take over from the notification.
        if !state.world.patting(id) {
            state.props.paused = Some(id);
        }
        state.world.release_pat(id);
        state.props.touch = None;
        state.props.hovering = None;
        state.props.paint(px, pt.x - 17 * px, pt.y - 17 * px);
    }
    let Some(id) = target(state, pt) else {
        state.props.hovering = None;
        state.props.paused = None;
        return false;
    };
    if state.props.paused == Some(id) {
        return false;
    }
    state.props.paused = None;
    match state.props.hovering {
        Some((old, since)) if old == id => {
            if since.elapsed().as_millis() >= 165 && state.world.begin_pat(id, true) {
                state.props.touch = Some(id);
                let dc = GetDC(null_mut());
                let clear = vec![0; (34 * px * 34 * px) as usize];
                state
                    .props
                    .surface
                    .push_bitmap_and_pos(dc, &clear, pt.x - 17 * px, pt.y - 17 * px);
                ReleaseDC(null_mut(), dc);
                return true;
            }
        }
        _ => state.props.hovering = Some((id, Instant::now())),
    }
    false
}

pub unsafe fn tick(state: &mut AppState) {
    if state.props.drag.is_some() {
        let mut pt = Point::default();
        if GetCursorPos(&mut pt) != 0 {
            if state.props.drag == Some("hand") && rub(state, pt) {
                return;
            }
            let half = 17 * state.world.px;
            state.props.surface.move_only(pt.x - half, pt.y - half);
        }
    } else if state
        .props
        .opened
        .is_some_and(|at| at.elapsed().as_secs() >= 10)
    {
        state.props.opened = None;
        tray::ShowWindow(state.props.surface.hwnd, 0);
    }
}

fn target(state: &AppState, pt: Point) -> Option<usize> {
    let px = state.world.px;
    state
        .world
        .mascots
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            if m.last_win_x == i32::MIN || m.last_win_y == i32::MIN || !state.world.can_use_tool(i)
            {
                return None;
            }
            let dx = pt.x - m.last_win_x - 17 * px;
            let dy = pt.y - m.last_win_y - 25 * px;
            if dx.abs() > 10 * px || dy.abs() > 8 * px {
                return None;
            }
            let local_x = dx + 17 * px;
            let local_y = dy + 25 * px;
            let solid = m.buf[(local_y * 34 * px + local_x) as usize] >> 24 > 20;
            // Target the visible layer first. Near a transparent silhouette edge,
            // fall back to the closest actor so that the small hit area is forgiving.
            Some((
                !(solid && state.world.body_at(i, local_x, local_y)),
                !solid,
                if solid { -state.world.depth(i) } else { 0 },
                dx * dx + dy * dy,
                i,
            ))
        })
        .min()
        .map(|(.., i)| i)
}
unsafe fn finish(pt: Point) {
    if let Some(prop) = (*APP).props.drag {
        let recipient = if (*APP).props.touch.is_some() {
            None
        } else {
            target(&*APP, pt).filter(|&id| (*APP).props.paused != Some(id))
        };
        close();
        if let Some(id) = recipient {
            (*APP).world.use_tool(id, prop);
            sync_all_windows(&mut *APP);
        }
    }
}
pub unsafe fn handle(hwnd: Hwnd, msg: u32, l: isize) -> Option<Lresult> {
    let px = (*APP).world.px;
    match msg {
        WM_NCHITTEST => {
            let mut pt = Point {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut pt);
            return Some(if (*APP).props.surface.alpha_at(pt.x, pt.y) > 20 {
                HTCLIENT
            } else {
                HTTRANSPARENT
            });
        }
        WM_LBUTTONDOWN => {
            let mut pt = Point::default();
            if GetCursorPos(&mut pt) == 0 {
                return Some(0);
            }
            (*APP).props.drag = Some(if (l >> 16) as i16 as i32 <= 16 * px {
                "hand"
            } else if (l as i16 as i32) < 17 * px {
                "hammer"
            } else {
                (*APP).props.food
            });
            SetCapture(hwnd);
            (*APP).props.paint(px, pt.x - 17 * px, pt.y - 17 * px);
        }
        WM_LBUTTONUP => {
            let mut pt = Point::default();
            if GetCursorPos(&mut pt) != 0 {
                finish(pt)
            } else {
                close()
            }
        }
        WM_CAPTURECHANGED => {
            if (*APP).props.drag.take().is_some() {
                close();
            }
        }
        _ => return None,
    }
    Some(0)
}

#[cfg(test)]
pub unsafe fn exercise() {
    let px = (*APP).world.px;
    for x in [6, 25, 17] {
        toggle();
        let hwnd = (*APP).props.surface.hwnd;
        assert!(IsWindowVisible(hwnd) != 0);
        handle(
            hwnd,
            WM_LBUTTONDOWN,
            ((x * px) | (((if x == 17 { 8 } else { 24 }) * px) << 16)) as isize,
        );
        let prop = (*APP).props.drag.unwrap();
        assert_eq!(prop == "hammer", x == 6);
        assert_eq!(prop == "hand", x == 17);
        let m = &(&(*APP).world.mascots)[0];
        finish(Point {
            x: m.last_win_x + 17 * px,
            y: m.last_win_y + 25 * px,
        });
        assert_eq!((&(*APP).world.mascots)[0].override_pose, Some(prop));
        assert_eq!(IsWindowVisible(hwnd), 0);
    }
    toggle();
    let hwnd = (*APP).props.surface.hwnd;
    handle(
        hwnd,
        WM_LBUTTONDOWN,
        ((6 * px) | ((24 * px) << 16)) as isize,
    );
    finish(Point { x: 0, y: 0 });
    toggle();
    handle(
        hwnd,
        WM_LBUTTONDOWN,
        ((6 * px) | ((24 * px) << 16)) as isize,
    );
    ReleaseCapture();
    assert!((*APP).props.drag.is_none());
    assert_ne!((&(*APP).world.mascots)[0].override_pose, Some("hammer"));

    // Exercise the real transparent drag window and mouse capture without
    // injecting pointer movement or clicking another program.
    for interrupted in [false, true] {
        toggle();
        handle(
            hwnd,
            WM_LBUTTONDOWN,
            ((17 * px) | ((8 * px) << 16)) as isize,
        );
        let m = &(&(*APP).world.mascots)[0];
        let mut pt = Point {
            x: m.last_win_x + 17 * px,
            y: m.last_win_y + 25 * px,
        };
        assert_eq!(target(&*APP, pt), Some(0));
        (*APP).props.hovering = Some((0, Instant::now() - Duration::from_millis(200)));
        assert!(rub(&mut *APP, pt));
        assert_eq!((*APP).props.touch, Some(0));
        assert!((*APP).world.patting(0));
        let started = (*APP).world.now_ms;
        for i in 0..32 {
            pt.x += if i < 16 { 1 } else { -1 };
            (*APP).world.step_physics_60hz(20.);
            assert!(rub(&mut *APP, pt));
        }
        if interrupted {
            let species = (&(*APP).world.mascots)[0].species as usize;
            (*APP).world.dispatch(species, 1);
            assert!(!rub(&mut *APP, pt));
            assert!(!(*APP).world.patting(0));
        }
        finish(pt);
        assert!((*APP).props.touch.is_none() && (*APP).props.drag.is_none());
        assert_eq!(IsWindowVisible(hwnd), 0);
        for _ in 0..45 {
            (*APP).world.step_physics_60hz(20.);
        }
        assert!(!(*APP).world.patting(0));
        assert!((*APP).world.now_ms > started + 1400.);
        if interrupted {
            assert_eq!((&(*APP).world.mascots)[0].override_pose, Some("letter"));
        }
    }
}

#[cfg(test)]
pub unsafe fn exercise_stacks() {
    arrange(63);
    let px = (*APP).world.px;
    {
        let w = &mut (*APP).world;
        w.roam = 0;
        let home = w.home_cx_for(0);
        let m = &mut w.mascots[0];
        m.cx = home - 140. * px as f32;
        m.prev_cx = m.cx;
        m.return_target_cx = Some(home);
        w.step_anim_tick();
    }
    (*APP).tick_accum_ms = 32.;
    sync_all_windows(&mut *APP);
    let x = (&(*APP).world.mascots)[0].last_win_x;
    for id in 1..6 {
        let w = &mut (*APP).world;
        w.detach_with_gravity_settle(id);
        let y = w.mascots[id - 1].y;
        let m = &mut w.mascots[id];
        m.dragging = true;
        m.cx = (x + 17 * px - w.work_left) as f32;
        m.y = y - 9. * px as f32;
        w.finish_drag(id, 0., 0.);
        sync_all_windows(&mut *APP);
        assert_eq!((&(*APP).world.mascots)[id].stacked_on, Some(id - 1));
    }
    for frame in 1..=90 {
        (*APP).world.step_physics_60hz(1000. / 60.);
        if frame % 6 == 0 {
            (*APP).world.step_anim_tick();
        }
        sync_all_windows(&mut *APP);
        for (id, m) in (*APP).world.mascots.iter().enumerate() {
            assert_eq!(m.last_win_x, x);
            assert_eq!(m.stacked_on, id.checked_sub(1));
            assert!(!m.ballistic);
        }
    }
    for slot in [6, 17, 25] {
        for id in 0..6 {
            let m = &(&(*APP).world.mascots)[id];
            let pt = Point {
                x: m.last_win_x + 17 * px,
                y: m.last_win_y + 26 * px,
            };
            assert_eq!(
                target(&*APP, pt),
                Some(id),
                "stack target slot {slot}, layer {id}"
            );
            toggle();
            let hwnd = (*APP).props.surface.hwnd;
            let row = if slot == 17 { 8 } else { 24 };
            handle(
                hwnd,
                WM_LBUTTONDOWN,
                ((slot * px) | ((row * px) << 16)) as isize,
            );
            let prop = (*APP).props.drag.unwrap();
            if slot == 17 && id == 2 {
                (*APP).props.hovering = Some((id, Instant::now() - Duration::from_millis(200)));
                assert!(rub(&mut *APP, pt));
                assert_eq!((*APP).props.touch, Some(id));
            }
            finish(pt);
            let w = &mut (*APP).world;
            assert_eq!(w.mascots[id].override_pose, Some(prop));
            assert_eq!(w.tower_members(id), [0, 1, 2, 3, 4, 5]);
            w.now_ms += 5000.;
            w.step_physics_60hz(16.);
            w.step_anim_tick();
            sync_all_windows(&mut *APP);
        }
    }
}

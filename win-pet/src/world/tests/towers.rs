// SPDX-License-Identifier: GPL-3.0-only
use super::*;

fn place(w: &mut World, top: usize, base: usize) {
    w.detach_with_gravity_settle(top);
    w.mascots[top].dragging = true;
    w.mascots[top].cx = w.mascots[base].cx;
    w.mascots[top].y = w.mascots[base].y - 9. * w.px as f32;
    w.finish_drag(top, 0., 0.);
    assert_eq!(w.mascots[top].stacked_on, Some(base));
}

fn gap(w: &World, base: usize, top: usize) -> i32 {
    let p = w.px as usize;
    let n = 34 * p;
    let a = &w.mascots[base];
    let b = &w.mascots[top];
    let d = a.y.round() as i32 - b.y.round() as i32;
    let mut gaps = Vec::new();
    for x in 11 * p..23 * p {
        let head = (13 * p..30 * p).find(|&y| a.buf[y * n + x] >> 24 > 128);
        let foot = (23 * p..n).rfind(|&y| b.buf[y * n + x] >> 24 > 128);
        if let (Some(h), Some(f)) = (head, foot) {
            gaps.push(h as i32 + d - f as i32 - 1);
        }
    }
    gaps.sort();
    gaps[p.min(gaps.len() - 1)]
}

#[test]
fn all_species_touch() {
    for p in [3, 4, 6, 8] {
        for i in 0..6 {
            for j in 0..6 {
                if i == j {
                    continue;
                }
                let mut w = World::new(0, 0, 3840, 2160, p, 12);
                w.theater_next_ms = 100000.;
                place(&mut w, j, i);
                for t in [0, 1, 9, 10, 20, 21, 25, 26] {
                    w.tick = t;
                    w.now_ms = 100. * t as f64;
                    w.step_anim_tick();
                    w.update_render_buffers();
                    let d = gap(&w, i, j);
                    assert!(
                        (-p..=0).contains(&d),
                        "{:?} under {:?}, gap {d} at px={p}, tick={t}",
                        w.mascots[i].species,
                        w.mascots[j].species
                    );
                }
            }
        }
    }
}

#[test]
fn tools_reach_the_whole_stack() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.theater_next_ms = 100000.;
    for j in 1..6 {
        place(&mut w, j, j - 1);
    }
    for i in 0..6 {
        for prop in ["hammer", "hand", "cookie"] {
            w.use_tool(i, prop);
            assert_eq!(w.mascots[i].override_pose, Some(prop), "id={i}");
            for _ in 0..48 {
                w.now_ms += 100.;
                w.step_anim_tick();
                w.update_render_buffers();
                assert_eq!(w.tower_members(i), [0, 1, 2, 3, 4, 5]);
            }
            assert!(!w.patting(i));
        }
    }
}

#[test]
fn gentle_drop_onto_a_walker_keeps_one_support() {
    for returning in [true, false] {
        let mut w = World::new(0, 0, 1920, 1080, 3, 14);
        w.select(3);
        w.theater_next_ms = 100000.;
        w.mascots[0].cx = 570.;
        w.mascots[0].prev_cx = 570.;
        if returning {
            w.mascots[0].return_target_cx = Some(1420.);
        }
        w.start_clip(0, Clip::new("walk", 600.).patrol(1.));
        w.step_anim_tick();
        let contact = w.mascot_win_pos(0, 30.).0 + 17 * w.px;
        w.mascots[0].last_win_x = contact - 17 * w.px;
        w.detach_with_gravity_settle(1);
        let m = &mut w.mascots[1];
        m.dragging = true;
        m.cx = contact as f32;
        m.y = -30.;
        w.finish_drag(1, 0., 0.);
        assert_eq!(w.mascots[1].stacked_on, Some(0));
        let mut flips = 0;
        let mut last = w.mascots[1].stacked_on;
        let mut trace = Vec::new();
        for frame in 1..=300 {
            w.step_physics_60hz(1000. / 60.);
            if frame % 6 == 0 {
                w.step_anim_tick();
            }
            let rider = &w.mascots[1];
            if last != rider.stacked_on {
                last = rider.stacked_on;
                flips += 1;
                if trace.len() < 12 {
                    trace.push((frame, last, rider.ballistic));
                }
            }
        }
        assert_eq!(flips, 0, "returning {returning}, stack changes {trace:?}");
        assert_eq!(w.mascots[1].stacked_on, Some(0));
        assert!((w.mascots[0].cx - contact as f32).abs() < 1.);
        assert_eq!(w.mascots[0].override_pose, None);
    }
}

#[test]
fn held_passes_do_not_steer_walkers_and_removal_resumes_a_trip() {
    for px in [3, 4, 6, 8] {
        for hz in [60, 120, 144] {
            let mut w = World::new(-330, 0, 3840, 2160, px, 12);
            w.select(3);
            w.theater_next_ms = 100000.;
            w.mascots[0].cx = 900.;
            w.mascots[1].dragging = true;
            w.mascots[1].cx = 900.;
            w.mascots[1].y = -9. * px as f32;
            w.start_clip(0, Clip::new("walk", 90.).patrol(1.));
            w.now_ms = 100.;
            w.step_anim_tick();
            assert_eq!(w.mascots[0].return_target_cx, None);
            w.mascots[0].return_target_cx = Some(2400.);
            w.step_anim_tick();
            let wx = w.mascot_win_pos(0, 40.).0;
            w.mascots[0].last_win_x = wx;
            w.mascots[1].cx = w.displayed_cx(0);
            assert!(w.depth(1) > w.depth(0));
            w.finish_drag(1, 0., 0.);
            for i in 1..=hz * 3 {
                w.step_physics_60hz(1000. / hz as f32);
                if i * 10 / hz != (i - 1) * 10 / hz {
                    w.step_anim_tick();
                }
                assert_eq!(w.mascots[1].stacked_on, Some(0));
                for j in 0..=1 {
                    assert!(!w.mascots[j].ballistic);
                    assert_eq!(w.mascot_win_pos(j, 25.).0, wx);
                }
            }
            let x = w.mascots[0].cx;
            w.detach_with_gravity_settle(1);
            w.mascots[1].dragging = true;
            w.step_anim_tick();
            assert!(w.mascots[0].cx > x);
            assert_eq!(w.mascots[0].override_pose, Some("walk"));
        }
    }
}

#[test]
fn choose_nearest_and_keep_one_rider_when_a_support_is_removed() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.theater_next_ms = 100000.;
    w.mascots[0].cx = 504.;
    w.mascots[1].cx = 521.;
    w.start_clip(0, Clip::new("walk", 8400.).patrol(-1.));
    place(&mut w, 2, 1);
    place(&mut w, 3, 2);
    w.detach_with_gravity_settle(2);
    w.mascots[2].dragging = true;
    place(&mut w, 4, 1);
    for _ in 0..30 {
        w.step_physics_60hz(16.);
        assert!(w.mascots.iter().filter(|m| m.stacked_on == Some(1)).count() <= 1);
    }
    assert_eq!(w.mascots[4].stacked_on, Some(1));
    assert_eq!(w.mascots[3].stacked_on, None);
}

fn crown_height(w: &World, id: usize) -> i32 {
    let p = w.px;
    let mut heights = Vec::new();
    for x in 13 * p..21 * p {
        if let Some(y) = (12 * p..30 * p).find(|&y| w.body_at(id, x, y)) {
            heights.push(30 * p - y);
        }
    }
    heights.sort_unstable();
    heights[heights.len() / 2]
}

#[test]
fn mallet_contact_moves_body_and_rider_in_the_same_render() {
    use leisure::impact::{Reaction, CONTACT_MS, PANCAKE_MS};
    for p in [3, 4, 6, 8] {
        for base in 0..6 {
            for top in 0..6 {
                if base == top {
                    continue;
                }
                let mut w = World::new(0, 0, 3840, 2160, p, 12);
                w.theater_next_ms = 100_000.;
                place(&mut w, top, base);
                // Force a breath on the first idle frame. Contact must hold
                // during it. Compare resting heights once both poses match.
                for m in &mut w.mascots {
                    m.next_breath_tick = if m.id == top { 36 } else { u64::MAX };
                    m.next_twitch_tick = u64::MAX;
                    m.next_snap_tick = u64::MAX;
                }
                w.now_ms = 1300.;
                w.tick = 13;
                w.step_anim_tick();
                w.update_render_buffers();
                w.use_tool(base, "hammer");
                w.mascots[base].last_hit = Some(Reaction::Pancake);
                let start = w.now_ms;
                w.mascots[base].override_until_ms = start + PANCAKE_MS;
                w.now_ms = start + CONTACT_MS as f64 - 1.;
                w.update_render_buffers();
                let before = crown_height(&w, base);
                let y = w.mascots[top].y;
                for m in &mut w.mascots {
                    m.dirty_bitmap = false;
                }
                // No sprite tick here. The last pre-impact frame may have been cached.
                w.now_ms += 1.;
                w.update_render_buffers();
                let after = crown_height(&w, base);
                assert!(after * 10 < before * 7, "{before}->{after} on {base} @ {p}");
                assert!(w.mascots[top].y > y + p as f32);
                assert_eq!(w.mascots[base].y, 0.);
                assert!(w.mascots[base].dirty_bitmap);
                for t in [280, 420, 530, 850, 1190, 1270, 1370, 1540, 1900, 2280, 2560] {
                    w.now_ms = start + t as f64;
                    w.tick = 13 + (t / 100) as u64;
                    w.step_anim_tick();
                    w.update_render_buffers();
                    let m = &w.mascots[top];
                    assert_eq!(m.stacked_on, Some(base));
                    assert!(!m.ballistic);
                    assert_eq!(m.cx, w.mascots[base].cx);
                    if t == 2280 {
                        assert_eq!(m.breath_tick, 36);
                        assert!(w.mascots[base].override_pose.is_none());
                    }
                    if t >= 530 {
                        let air = gap(&w, base, top);
                        assert!(air <= 1, "gap {air}: {base} under {top}, px={p}, t={t}");
                    }
                }
                assert_eq!(w.mascots[top].y, y, "{base} under {top}, px={p}");
            }
        }
    }
}

#[test]
fn pending_mallet_reaction_cannot_replace_a_newer_action() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.use_tool(0, "hammer");
    w.use_tool(1, "hammer");
    w.now_ms = 280.;
    w.update_render_buffers();
    w.dispatch(w.mascots[0].species as usize, 1);
    w.use_tool(1, "hand");
    w.now_ms = 1040.;
    w.step_anim_tick();
    w.update_render_buffers();
    assert_eq!(w.mascots[0].override_pose, Some("letter"));
    assert!(w.patting(1));
}

// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::detector::AiSnapshot;
use crate::rig::Species;
fn world(mask: u8, px: i32) -> World {
    let mut w = World::new(0, 0, 1920, 1080, px, 14);
    w.select(mask);
    w.rng.0 = 0x51ee_51ee;
    w
}
fn settled(mask: u8, px: i32) -> World {
    let mut w = world(mask, px);
    assert!(w.sleep_group(5, true));
    w.now_ms = 43000.;
    w.move_sleepers();
    assert!(w.all_sleeping());
    w
}
fn check_beds(w: &World) {
    for m in &w.mascots {
        if let Some(b) = w.bed(m.id) {
            assert!(w.supported(b), "floating pet {} in {:?}", m.id, b);
            assert!(
                w.clear_for(m.id, b, false),
                "occupied bed {} in {:?}",
                m.id,
                b
            );
            assert!(!m.dragging && !m.ballistic && m.stacked_on.is_none());
        }
    }
}
fn advance(w: &mut World, ticks: usize) {
    for _ in 0..ticks {
        for _ in 0..5 {
            w.step_physics_60hz(20.);
        }
        w.step_anim_tick();
        w.update_render_buffers();
        check_beds(w);
    }
}
#[test]
fn remove_any_member_at_multiple_scales() {
    for px in [3, 4, 6, 8] {
        for mask in 1u8..64 {
            let size = mask.count_ones() as usize;
            for pulled in 0..size {
                let mut w = settled(mask, px);
                let before: Vec<_> = w.mascots.iter().map(|m| m.nap.unwrap()).collect();
                w.detach_with_gravity_settle(pulled);
                w.mascots[pulled].dragging = true;
                check_beds(&w);
                for (i, n) in before.iter().enumerate() {
                    if i == pulled {
                        assert!(w.bed(i).is_none());
                        continue;
                    }
                    assert!(w.sleeping(i));
                    assert_eq!(w.mascots[i].nap.unwrap().wake, n.wake);
                    if n.bed.row <= before[pulled].bed.row {
                        assert_eq!(w.bed(i), Some(n.bed));
                    }
                    assert_eq!(w.resolve_pose(i).0, "sleep");
                }
                w.now_ms += 1000.;
                w.move_sleepers();
                check_beds(&w);
                for m in &w.mascots {
                    if m.id != pulled {
                        let b = w.bed(m.id).unwrap();
                        assert!((m.y + b.height(px as f32)).abs() < px as f32);
                        assert!((m.cx - b.x).abs() < 0.01);
                    }
                }
            }
        }
    }
}
#[test]
fn successive_removals_leave_no_air_gaps() {
    // 6! orders, including taking a second support before the first slide ends.
    for mut permutation in 0..720 {
        let mut w = settled(63, 3);
        let mut remaining: Vec<usize> = (0..6).collect();
        while !remaining.is_empty() {
            let k = permutation % remaining.len();
            permutation /= remaining.len();
            let id = remaining.remove(k);
            w.detach_with_gravity_settle(id);
            w.mascots[id].dragging = true;
            w.now_ms += 90.;
            w.move_sleepers();
            check_beds(&w);
            for &i in &remaining {
                assert!(w.sleeping(i));
            }
        }
    }
}
#[test]
fn joining_by_choice_and_by_drop_does_not_reset_a_neighbour() {
    let mut w = world(63, 4);
    w.start_nap(2, Bed::floor(w.mascots[2].cx), 0., false);
    advance(&mut w, 12);
    let first = w.mascots[2].nap.unwrap();
    assert!(w.can_join_nap());
    assert!(w.sleep_group(6, true));
    advance(&mut w, 22);
    assert_eq!(w.mascots.iter().filter(|m| w.sleeping(m.id)).count(), 2);
    let id = if w.sleeping(1) { 3 } else { 1 };
    let sign = if id == 3 { -1. } else { 1. };
    w.detach_with_gravity_settle(id);
    w.mascots[id].cx = first.bed.x + sign * LEAN * 4.;
    w.mascots[id].y = -4.;
    w.finish_drag(id, 0., 0.);
    assert!(w.mascots[id].nap.is_some());
    advance(&mut w, 18);
    assert!(w.sleeping(id) && w.sleeping(2));
    assert_eq!(w.bed(2), Some(first.bed));
    assert_eq!(w.mascots[2].nap.unwrap().wake, first.wake);
    w.detach_with_gravity_settle(id);
    w.finish_drag(id, 7., -3.);
    assert!(w.mascots[id].nap.is_none());
    assert!(w.mascots[id].ballistic);
}
#[test]
fn patting_a_sleeper_is_quiet_and_task_is_local() {
    let mut w = settled(63, 4);
    let before: Vec<_> = w.mascots.iter().map(|m| m.nap.unwrap()).collect();
    assert!(w.begin_pat(2, true));
    for k in 0..50 {
        w.guide_pat(2, (k as f32 / 5.).sin());
        advance(&mut w, 1);
        assert!(w.mascots.iter().all(|m| w.sleeping(m.id)));
    }
    w.release_pat(2);
    advance(&mut w, 8);
    assert!(w.all_sleeping());
    for (id, old) in before.iter().enumerate() {
        assert_eq!(w.bed(id), Some(old.bed));
    }
    let mut snap = AiSnapshot::default();
    snap.status[Species::Dragon as usize] = Activity::Recent;
    w.apply_ai_snapshot(&snap);
    advance(&mut w, 90);
    for m in &w.mascots {
        if m.species == Species::Dragon {
            assert!(!w.sleeping(m.id));
            continue;
        }
        assert!(w.sleeping(m.id));
        assert_eq!(m.nap.unwrap().wake, before[m.id].wake);
    }
}
#[test]
fn naps_are_not_global_when_one_agent_works() {
    let mut w = world(63, 3);
    w.theater_next_ms = 100000.;
    let mut snap = AiSnapshot::default();
    snap.status[Species::Buddy as usize] = Activity::Recent;
    w.apply_ai_snapshot(&snap);
    for (k, m) in w.mascots.iter_mut().enumerate() {
        m.sleep_due = 1000. + k as f64 * 200.;
    }
    advance(&mut w, 30);
    assert_eq!(w.mascots.iter().filter(|m| w.sleeping(m.id)).count(), 1);
    let first = w.mascots.iter().find(|m| w.sleeping(m.id)).unwrap().id;
    let first_deadline = w.mascots[first].nap.unwrap().wake;
    advance(&mut w, 135);
    assert!(w.mascots.iter().filter(|m| w.sleeping(m.id)).count() >= 2);
    assert_eq!(w.mascots[first].nap.unwrap().wake, first_deadline);
    let worker = w
        .mascots
        .iter()
        .position(|m| m.species == Species::Buddy)
        .unwrap();
    assert_eq!(w.resolve_pose(worker).0, "write");
    assert!(w.mascots[worker].nap.is_none());
}

#[test]
fn stagger_arrivals_and_natural_departures() {
    let mut w = world(63, 4);
    assert!(w.sleep_group(5, true));
    let mut arrivals: Vec<_> = w
        .mascots
        .iter()
        .map(|m| {
            let n = m.nap.unwrap();
            n.start + n.travel
        })
        .collect();
    arrivals.sort_by(f64::total_cmp);
    assert!(arrivals[5] - arrivals[0] > 10000.);
    let mut plans = w.mascots.iter().filter_map(|m| m.nap).collect::<Vec<_>>();
    plans.sort_by(|a, b| a.start.total_cmp(&b.start));
    for p in plans.windows(2) {
        assert!(p[0].start + p[0].travel < p[1].start);
    }
    for n in &plans {
        assert!(n.wake - n.start - n.travel >= 150000.);
    }
    w.now_ms = arrivals[5] + 50.;
    w.move_sleepers();
    assert!(w.all_sleeping());
    let first = w
        .mascots
        .iter()
        .map(|m| m.nap.unwrap().wake)
        .min_by(f64::total_cmp)
        .unwrap();
    w.now_ms = first + 0.01;
    w.move_sleepers();
    assert_eq!(w.mascots.iter().filter(|m| w.sleeping(m.id)).count(), 5);
    check_beds(&w);
}
#[test]
fn stable_sleepers_are_not_relocated_by_newcomers() {
    let mut w = world(63, 3);
    w.theater_next_ms = 100000.;
    let x = w.mascots[2].cx;
    assert!(!w.can_join_nap());
    w.start_nap(2, Bed::floor(x), 0., false);
    advance(&mut w, 15);
    let old = w.mascots[2].nap.unwrap();
    for _ in 0..5 {
        assert!(w.sleep_group(6, true));
        advance(&mut w, 40);
        assert_eq!(w.bed(2), Some(old.bed));
        assert_eq!(w.mascots[2].nap.unwrap().wake, old.wake);
    }
    assert!(w.all_sleeping());
    assert!(!w.can_join_nap());
}
#[test]
fn interruptions_during_approach() {
    for t in [
        0., 240., 980., 2200., 3600., 5000., 10500., 15400., 21200., 25000.,
    ] {
        for id in 0..6 {
            let mut w = world(63, 4);
            w.sleep_group(5, true);
            w.now_ms = t;
            w.move_sleepers();
            w.detach_with_gravity_settle(id);
            w.mascots[id].dragging = true;
            check_beds(&w);
            w.now_ms += 43000.;
            w.move_sleepers();
            assert_eq!(w.mascots.iter().filter(|m| w.sleeping(m.id)).count(), 5);
            check_beds(&w);
        }
    }
}

#[test]
fn wake_at_a_desk_other_than_an_occupied_bed() {
    let mut w = settled(63, 4);
    let mut snap = AiSnapshot::default();
    snap.status[2] = Activity::Recent;
    w.apply_ai_snapshot(&snap);
    advance(&mut w, 140);
    let id = w
        .mascots
        .iter()
        .position(|m| m.species == Species::Dragon)
        .unwrap();
    assert_eq!(w.resolve_pose(id).0, "write");
    assert!((w.mascots[id].cx - w.free_desk(id)).abs() < 7.);
    for m in &w.mascots {
        if let Some(b) = w.bed(m.id) {
            if b.row == 0 {
                assert!((b.x - w.mascots[id].cx).abs() >= 16. * w.px as f32);
            }
        }
    }
}

#[test]
fn mixed_commands_keep_sleepers_supported_and_in_bounds() {
    for seed in 0..12 {
        let mut w = world(63, 3 + (seed % 3) as i32);
        w.rng.0 = 1 + seed * 177311;
        w.roam = (seed % 3) as u32;
        let mut snap = AiSnapshot::default();
        for step in 0..3600 {
            if step % 95 == 0 {
                w.sleep_group((step / 95) % 7, true);
            }
            if step % 147 == 12 {
                let k = (w.rng.next_u64() % 5) as usize;
                snap.status[k] = if snap.status[k] == Activity::Idle {
                    Activity::Recent
                } else {
                    Activity::Idle
                };
            }
            if step % 88 == 33 {
                let k = w.rng.next_u64() as usize % 6;
                let prop = ["hand", "hammer", "apple"][step % 3];
                w.use_tool(k, prop);
            }
            if step % 151 == 135 {
                let k = w.rng.next_u64() as usize % 6;
                w.detach_with_gravity_settle(k);
                w.mascots[k].dragging = true;
                w.mascots[k].cx = 1370.;
                w.mascots[k].y = -100.;
                w.finish_drag(k, 3., 0.);
            }
            w.apply_ai_snapshot(&snap);
            for _ in 0..5 {
                w.step_physics_60hz(20.);
            }
            w.step_anim_tick();
            // Exercise pose expiry even on steps between render samples.
            for id in 0..6 {
                let _ = w.resolve_pose(id);
            }
            if step % 37 == 0 {
                w.update_render_buffers();
            }
            check_beds(&w);
            for m in &w.mascots {
                assert!(m.cx.is_finite() && m.y.is_finite());
                assert!(m.cx >= 0. && m.cx <= w.work_w as f32);
                assert!(
                    m.nap.is_none()
                        || snap.status[m.species as usize] == Activity::Idle
                        || !w.sleeping(m.id)
                );
            }
        }
    }
}

#[test]
fn naturally_sleepy_actor_never_crosses_the_screen_to_join() {
    let mut w = world(7, 4);
    w.theater_next_ms = 1e7;
    w.mascots[0].cx = 350.;
    w.mascots[1].cx = 1580.;
    w.mascots[2].cx = 1660.;
    w.start_nap(0, Bed::floor(350.), 0., false);
    w.now_ms = 2000.;
    w.move_sleepers();
    assert!(!w.can_join_nap());
    w.mascots[1].sleep_due = w.now_ms;
    assert!(w.maybe_nap());
    assert_eq!(w.bed(1), Some(Bed::floor(1580.)));
    w.now_ms += 2400.;
    w.move_sleepers();
    let before = w.mascots[1].nap.unwrap();
    let (spot, _) = w.join_spot(2, Visit::Passing).unwrap();
    assert!((spot.x - w.mascots[2].cx).abs() <= 7.5 * w.px as f32);
    w.start_nap(2, spot, 0., true);
    let start = w.mascots[2].cx;
    w.now_ms += 160.;
    w.move_sleepers();
    assert_eq!(w.mascots[2].cx, start);
    w.now_ms += 3000.;
    w.move_sleepers();
    assert_eq!(w.bed(1), Some(before.bed));
    assert_eq!(w.mascots[1].nap.unwrap().wake, before.wake);
    assert!(w.all_sleeping());
}

#[test]
fn afternoon_and_overnight_naps_last_minutes() {
    for hour in [0, 4, 5, 10, 22, 23] {
        let mut w = world(1, 3);
        w.local_hour = hour;
        let (min, max) = if (5..23).contains(&hour) {
            (150000., 360000.)
        } else {
            (300000., 720000.)
        };
        for _ in 0..90 {
            assert!(w.sleep_group(0, true));
            let n = w.mascots[0].nap.unwrap();
            let length = n.wake - n.start - n.travel;
            assert!((min..=max).contains(&length));
            w.now_ms = n.wake - 1000.;
            w.move_sleepers();
            assert!(w.sleeping(0));
            w.now_ms += 5500.;
            w.move_sleepers();
            assert!(w.mascots[0].nap.is_none());
        }
    }
}

#[test]
fn sleeping_piles_keep_visible_contact_during_breathing() {
    for p in [3, 4, 6, 8] {
        for mask in 1u8..64 {
            if mask.count_ones() < 3 {
                continue;
            }
            let mut w = settled(mask, p);
            let n = (34 * p) as usize;
            for t in 0..8 {
                w.now_ms = 43_000. + (t * 400) as f64;
                w.move_sleepers();
                w.update_render_buffers();
                for m in &w.mascots {
                    let bed = w.bed(m.id).unwrap();
                    if bed.row == 0 {
                        continue;
                    }
                    let joined = w.mascots.iter().any(|lower| {
                        if w.bed(lower.id).unwrap().row + 1 != bed.row {
                            return false;
                        }
                        let dx = m.cx.round() as i32 - lower.cx.round() as i32;
                        let dy = lower.y.round() as i32 - m.y.round() as i32;
                        (9 * p..25 * p).any(|x| {
                            let tx = x + dx;
                            if !(9 * p..25 * p).contains(&tx) {
                                return false;
                            }
                            let top = (17 * p..30 * p)
                                .find(|&y| lower.buf[y as usize * n + tx as usize] >> 24 > 128);
                            let bottom = (23 * p..31 * p)
                                .rfind(|&y| m.buf[y as usize * n + x as usize] >> 24 > 128);
                            top.zip(bottom).is_some_and(|(a, b)| a + dy <= b + 1)
                        })
                    });
                    assert!(joined, "row {} of {mask} at px={p}, tick={t}", bed.row);
                }
            }
        }
    }
}

#[test]
fn a_sleeper_clears_the_neighbour_before_landing() {
    for p in [3, 4, 5, 6, 8] {
        let px = p as f32;
        for side in [-1., 1.] {
            let sleeper = Nap {
                from_x: side * 6.5 * px,
                from_y: -6.5 * px,
                bed: Bed::floor(side * 13. * px),
                motion: Motion::Settle,
                start: 0.,
                travel: 460.,
                wake: 100000.,
                phase: 0.,
                dream: dream::Dream::new(60000.),
                cuddle: true,
            };
            for t in 0..=460 {
                let (x, y) = sleeper.position(t as f64, px);
                if y.abs() < 3.65 * px {
                    assert!(x.abs() >= 11. * px, "{p} {t}: {x} {y}");
                }
            }
        }
    }
}

#[test]
fn local_codex_wakes_without_a_dispatch_or_status_edge() {
    let mut w = settled(63, 4);
    let mut snap = AiSnapshot::default();
    let key = Species::Dragon as usize;
    snap.status[key] = Activity::Recent;
    w.snapshot = snap;
    w.apply_ai_snapshot(&snap);
    advance(&mut w, 60);
    for m in &w.mascots {
        assert_eq!(w.sleeping(m.id), m.species != Species::Dragon);
    }
}

#[test]
fn sleeping_neighbours_lean_in_and_release() {
    let mut w = settled(3, 4);
    let (a, b) = (w.cuddle(0), w.cuddle(1));
    assert!(a.0 > 0 && b.0 > 0 && a.1 * b.1 < 0);
    w.pluck(1);
    assert_eq!(w.cuddle(0), (0, 0));
    assert!(w.sleeping(0));
}

#[test]
fn closed_eyes_stay_pixel_perfect_while_nestled() {
    use crate::atlas_data::{CHAR_EYE, PALETTES_ARGB};
    for px in [3, 4, 6, 8] {
        let mut w = settled(63, px);
        w.hab_mode = "none";
        for m in &mut w.mascots {
            m.nap.as_mut().unwrap().dream = dream::Dream::new(43000. + 5000. * m.id as f64);
        }
        for t in 0..150 {
            w.now_ms = 43000. + 200. * t as f64;
            w.move_sleepers();
            w.update_render_buffers();
            for m in &w.mascots {
                let ink = match m.species {
                    Species::Buddy | Species::Fish => {
                        crate::friends::color(b'd', m.species == Species::Fish)
                    }
                    sp => PALETTES_ARGB[sp.palette_idx()][CHAR_EYE as usize - 1],
                };
                let stride = 34 * px;
                let mut rows = Vec::new();
                for row in m.buf.chunks(stride as usize) {
                    let xs: Vec<_> = row
                        .iter()
                        .enumerate()
                        .filter_map(|(x, &v)| (v == ink).then_some(x))
                        .collect();
                    if !xs.is_empty() {
                        rows.push(xs);
                    }
                }
                assert_eq!(rows.len(), px as usize, "{:?} at {t}", m.species);
                assert!(
                    rows.iter()
                        .all(|row| row == &rows[0] && row.len() == 4 * px as usize),
                    "{:?} at {t}",
                    m.species
                );
            }
        }
    }
}

#[test]
fn dreaming_keeps_beds_and_wake_times_even_if_a_friend_leaves() {
    for pluck in [false, true] {
        let mut w = settled(3, 4);
        for m in &mut w.mascots {
            m.nap.as_mut().unwrap().dream = dream::Dream::new(43000.);
        }
        let original = w.mascots[0].nap.unwrap();
        w.move_sleepers();
        w.now_ms += 900.;
        w.move_sleepers();
        assert!(w.dream_pose(0).0 > 0);
        assert_eq!(w.dream_pose(1), (0, 0, false, 0));
        w.now_ms += 1200.;
        w.move_sleepers();
        assert_eq!(w.rest_symbol(0), Some("heart"));
        let dx = w.mascots[1].cx - w.mascots[0].cx;
        assert!(w.dream_pose(0).1 as f32 * dx > 0.);
        if pluck {
            w.pluck(1);
            w.move_sleepers();
            assert_eq!(w.dream_pose(0).1, 0);
        }
        w.now_ms += 2800.;
        w.move_sleepers();
        assert_eq!(w.dream_pose(0), (0, 0, true, 0));
        let n = w.mascots[0].nap.unwrap();
        assert_eq!((n.bed, n.wake), (original.bed, original.wake));
        assert!(w.sleeping(0));
    }
}
#[test]
fn solo_turn_is_quiet() {
    let mut w = world(1, 4);
    assert!(w.sleep_group(0, true));
    w.now_ms = 43000.;
    w.mascots[0].nap.as_mut().unwrap().dream = dream::Dream::new(w.now_ms);
    w.move_sleepers();
    w.now_ms += 2300.;
    w.move_sleepers();
    assert_ne!(w.rest_symbol(0), Some("heart"));
    assert!(w.dream_pose(0).2);
    assert!(w.sleeping(0));
}

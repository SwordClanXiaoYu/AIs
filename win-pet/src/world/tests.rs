// SPDX-License-Identifier: GPL-3.0-only
// Based on Obsidian Prism, Copyright (C) 2026 RMvdesi. See NOTICE and THIRD_PARTY_NOTICES.md.
// Modified by AIs on 2026-12-26: Rust/Win32 adaptation and additional mascot support.

use super::*;
#[test]
fn pass_without_pushing() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.select(3);
    let other = w.mascots[1].cx;
    w.start_clip(0, Clip::new("walk", 3000.).patrol(-1.));
    assert!(w.depth(0) < w.depth(1));
    w.theater_next_ms = 50000.;
    for _ in 0..80 {
        w.now_ms += 100.;
        w.step_anim_tick();
        assert_eq!(w.mascots[1].cx, other);
        assert!(w.mascots[1].stacked_on.is_none());
    }
    assert!(w.mascots[0].cx <= other - 50.);
    assert_eq!(w.depth(0), w.depth(1));
    w.mascots[0].cx = other - 43.;
    w.mascots[0].y = -6.;
    w.finish_drag(0, 8., 0.);
    w.step_physics_60hz(16.);
    assert!(w.mascots[0].vx < 0.);
}
#[test]
fn nap_shapes_and_recovery() {
    for mode in 0..6 {
        let mut w = World::new(0, 0, 1920, 1080, 3, 12);
        w.select(63);
        assert!(w.sleep_group(mode, true));
        w.now_ms = 43000.;
        w.move_sleepers();
        let group: Vec<_> = w.mascots.iter().filter(|m| m.nap.is_some()).collect();
        assert_eq!(group.len(), [1, 2, 3, 4, 6, 6][mode]);
        assert_eq!(
            group.iter().filter(|m| m.y < -10.).count(),
            [0, 0, 1, 1, 0, 3][mode]
        );
        assert!(group.iter().all(|m| m.nap.unwrap().resting(w.now_ms)));
        w.now_ms = 90000.;
        w.move_sleepers();
        assert_eq!(
            w.mascots.iter().filter(|m| w.sleeping(m.id)).count(),
            [1, 2, 3, 4, 6, 6][mode]
        );
        w.now_ms = 430000.;
        w.move_sleepers();
        for m in &w.mascots {
            assert_eq!(m.y, 0.);
            assert!((w.roam_edge()..=w.work_w as f32).contains(&m.cx));
            assert!(m.nap.is_none());
        }
    }
}
#[test]
fn interrupted_sleep_and_relay() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.select(63);
    w.sleep_group(5, true);
    w.now_ms = 43000.;
    w.move_sleepers();
    let mut snap = AiSnapshot::default();
    snap.status[2] = crate::detector::Activity::Recent;
    w.apply_ai_snapshot(&snap);
    w.now_ms += 7000.;
    w.move_sleepers();
    for m in &w.mascots {
        assert_eq!(w.sleeping(m.id), m.species != Species::Dragon);
    }
    for count in [3, 4] {
        let mut w = World::new(0, 0, 1920, 1080, 3, 12);
        assert!(w.relay(count, true));
        assert_eq!(
            w.mascots
                .iter()
                .filter(|m| m.override_pose == Some("relay"))
                .count(),
            count
        );
        for _ in 0..count * 12 {
            w.tick += 1;
            assert!(
                (0..6)
                    .filter(
                        |&i| w.resolve_pose(i).3 < 0 && w.mascots[i].override_pose == Some("relay")
                    )
                    .count()
                    <= 1
            );
            w.update_render_buffers();
        }
    }
}
#[test]
fn reactions_and_interrupts() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.select(48);
    w.request_pair(0);
    assert_eq!(w.state(1), State::Social);
    w.use_tool(0, "hand");
    assert_eq!(w.state(1), State::Idle);
    assert_eq!(w.state(0), State::Reaction);
    let mut prev = None;
    for _ in 0..8 {
        w.use_tool(0, "hammer");
        assert_eq!(w.state(0), State::Swing);
        for _ in 0..9 {
            w.now_ms += 100.;
            w.step_anim_tick();
            w.update_render_buffers();
        }
        assert_eq!(w.state(0), State::Reaction);
        assert_ne!(prev, w.mascots[0].override_pose);
        prev = w.mascots[0].override_pose;
    }
    w.request_pair(0);
    let mut snap = AiSnapshot::default();
    snap.status[4] = crate::detector::Activity::Recent;
    w.apply_ai_snapshot(&snap);
    assert!(!w.mascots.iter().any(|m| m.override_pose == Some("talk")));
}
#[test]
fn no_competing_lively_events() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    for _ in 0..1800 {
        for _ in 0..5 {
            w.step_physics_60hz(20.);
        }
        w.step_anim_tick();
        w.update_render_buffers();
        let actions: Vec<_> = w
            .mascots
            .iter()
            .filter_map(|m| m.override_pose)
            .filter(|&p| matches!(p, "game" | "roll" | "water" | "talk" | "play" | "highfive"))
            .collect();
        assert!(
            actions.len() <= 1
                || (actions.len() == 2
                    && actions[0] == actions[1]
                    && matches!(actions[0], "talk" | "play" | "highfive"))
        );
    }
}
#[test]
fn drop_with_blinks() {
    for mask in [16, 32] {
        let mut w = World::new(0, 0, 1920, 1080, 3, 12);
        w.select(mask);
        w.mascots[0].y = -920.;
        w.finish_drag(0, -2., 3.);
        for frame in 0..240 {
            w.step_physics_60hz(16.67);
            if frame % 6 == 0 {
                w.step_anim_tick();
            }
            w.update_render_buffers();
            let m = &w.mascots[0];
            assert!(m.buf.iter().any(|p| p >> 24 != 0));
        }
        assert!(!w.mascots[0].ballistic);
    }
}
#[test]
fn walk_range_and_return() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.select(4);
    w.roam = 2;
    let edge = w.roam_edge();
    w.mascots[0].cx = edge + 1.;
    w.start_clip(0, Clip::new("walk", 5000.).patrol(-1.));
    w.step_anim_tick();
    assert!(w.mascots[0].cx >= edge);
    w.mascots[0].cx = 120.;
    w.step_anim_tick();
    assert!(w.mascots[0].cx < 130.);
    let mut snap = AiSnapshot::default();
    snap.status[2] = crate::detector::Activity::Recent;
    for _ in 0..650 {
        w.apply_ai_snapshot(&snap);
        w.now_ms += 100.;
        w.step_anim_tick();
        w.update_render_buffers();
    }
    assert!((w.mascots[0].cx - w.home_cx_for(0)).abs() < 6.);
    assert_eq!(w.resolve_pose(0).0, "write");
}
#[test]
fn leisure_frames() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    for k in 0..2 {
        let mut w = World::new(0, 0, 1920, 1080, 3, 12);
        w.request_pair(k);
        assert_eq!(
            w.mascots
                .iter()
                .filter(|m| m.override_pose == Some(leisure::PAIRS[k]))
                .count(),
            2
        );
    }
    for pose in leisure::SOLO
        .into_iter()
        .chain(leisure::PAIRS)
        .chain(leisure::FOOD)
        .chain([
            "hammer", "temper", "dizzy", "pancake", "hand", "flat", "squash", "dangle",
        ])
    {
        for i in 0..6 {
            w.start_clip(i, Clip::new(pose, 8000.).facing_left(i % 2 == 1));
        }
        for _ in 0..35 {
            w.tick += 1;
            w.update_render_buffers();
            for m in &w.mascots {
                assert!(m.buf.iter().any(|&p| p != 0));
            }
        }
    }
}
#[test]
fn independent_activity() {
    use crate::detector::Activity::*;
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    let snap = AiSnapshot {
        status: [Idle, Error, Recent, Idle, Recent, Idle],
        ..AiSnapshot::default()
    };
    for _ in 0..12 {
        w.apply_ai_snapshot(&snap);
        for _ in 0..5 {
            w.step_physics_60hz(20.);
        }
        w.step_anim_tick();
    }
    for id in 0..6 {
        let sp = w.mascots[id].species;
        let pose = w.resolve_pose(id).0;
        match sp {
            Species::Dragon | Species::Buddy => assert_eq!(pose, "write"),
            Species::Cat => assert_eq!(pose, "angry"),
            _ => assert_ne!(pose, "write"),
        }
    }
}

#[test]
fn show_all() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.showcase();
    for _ in 0..34 {
        w.step_anim_tick();
        w.update_render_buffers();
        for m in &w.mascots {
            assert!(m.buf.iter().any(|p| *p != 0));
        }
    }
}

mod towers;

#[test]
fn desk_actions_stay_above_taskbar() {
    for px in [3, 4, 6, 8] {
        let mut w = World::new(15, 25, 1920, 1080, px, 12);
        let stride = w.canvas_w_px() as usize;
        for pose in leisure::SOLO.into_iter().chain(["idle", "write"]) {
            for id in 0..w.mascots.len() {
                w.start_clip(id, Clip::new(pose, 60000.));
                w.mascots[id].clip_param = Some(0);
            }
            let ticks = match pose {
                "book" | "paper" => 76,
                "sketch" => 82,
                "bubbles" => 44,
                "listen" => 33,
                "roll" => 16,
                _ => 12,
            };
            for tick in 0..ticks {
                w.tick += 1;
                w.now_ms += 100.;
                w.update_render_buffers();
                for m in &w.mascots {
                    let (_, top) = w.mascot_win_pos(m.id, 0.);
                    let cut = (w.work_top + w.work_h - top) as usize * stride;
                    assert!(
                        m.buf[cut..].iter().all(|&v| v >> 24 == 0),
                        "{pose} {:?} tick {tick} px {px}",
                        m.species
                    );
                }
            }
        }
    }
}

#[test]
fn dsh_wakes_only_whale_and_responds_to_dispatch() {
    use crate::detector::Activity::*;
    let mut w = World::new(0, 0, 1920, 1080, 4, 12);
    w.select(0b111100);
    assert!(w.sleep_group(5, true));
    w.now_ms = 43000.;
    w.move_sleepers();
    let whale = w
        .mascots
        .iter()
        .position(|m| m.species == Species::Whale)
        .unwrap();
    let mut s = AiSnapshot::default();
    s.status[3] = Recent;
    w.apply_ai_snapshot(&s);
    assert_eq!(w.resolve_pose(whale).0, "whaleSpout");
    for i in 0..4 {
        assert_eq!(w.sleeping(i), i != whale);
    }
    w.now_ms += 5000.;
    w.move_sleepers();
    w.step_anim_tick();
    w.apply_ai_snapshot(&s);
    // Returning from a shared bed takes several steps before the pen comes out.
    for _ in 0..240 {
        if w.resolve_pose(whale).0 == "write" {
            break;
        }
        w.now_ms += 100.;
        w.move_sleepers();
        w.step_anim_tick();
        w.apply_ai_snapshot(&s);
    }
    assert_eq!(w.resolve_pose(whale).0, "write");
    s.status[3] = Waiting;
    w.apply_ai_snapshot(&s);
    assert_eq!(w.resolve_pose(whale).0, "peek");
    w.dispatch(3, 1);
    assert_eq!(w.resolve_pose(whale).0, "whaleSpout");
    w.dispatch(3, 3);
    assert_eq!(w.resolve_pose(whale).0, "worry");
    w.dispatch(3, 2);
    assert_eq!(w.mascots[whale].override_pose, Some("happy"));
}

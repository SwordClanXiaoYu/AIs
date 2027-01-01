// SPDX-License-Identifier: GPL-3.0-only
// Based on Obsidian Prism, Copyright (C) 2026 RMvdesi. See NOTICE and THIRD_PARTY_NOTICES.md.
// Modified by AIs on 2026-12-26: Rust/Win32 adaptation and additional mascot support.
//! Pose resolution, facial details and dirty tracking for the layered windows.
use super::{contact::Profile, leisure, pat, Species, World};
use crate::rig::{
    build_clip_layers, eval_actor_hab_light, render_habitat_buffer, render_mascot_buffer, ClipOpts,
    HabLight, RenderOpts,
};
use leisure::impact::{Impact, Reaction};

const BLINK_SINGLE: [&str; 3] = ["half", "closed", "half"];
const BLINK_DOUBLE: [&str; 5] = ["half", "closed", "half", "closed", "half"];

/// Compare values directly instead of allocating and formatting one string
/// per actor on every screen refresh. Translation is handled by Win32.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct RenderKey {
    pose: &'static str,
    tick: u64,
    clip: i64,
    variant: Option<i32>,
    detail_frame: u32,
    friend_gap: Option<f32>,
    symbol: Option<&'static str>,
    blink: Option<&'static str>,
    breath: bool,
    twitch: Option<char>,
    snap: Option<char>,
    glance: i32,
    deformation: (i32, i32, i32, f32),
    curl: (i32, i32),
    chest: i32,
    shadowless: bool,
    measure_body: bool,
    covered: bool,
    mirror: bool,
    left: bool,
    light: (i32, i32),
    chroma: (i32, i32),
}

impl World {
    pub(super) fn resolve_pose(&mut self, id: usize) -> (&'static str, i32, i32, i32) {
        let now = self.now_ms;
        let m = &mut self.mascots[id];
        if m.dragging {
            return ("dangle", 0, 0, 0);
        }
        if !m.seq.is_empty() {
            let mut k = self.tick.saturating_sub(m.seq_start_tick);
            for st in &m.seq {
                if k < st.ticks {
                    return (st.pose, st.sq_w, st.sq_h, st.lift);
                }
                k -= st.ticks;
            }
            m.seq.clear();
        }
        if let Some(nap) = m.nap {
            if m.override_pose.is_none() {
                return nap.pose(now);
            }
        }
        if let Some(op) = m.override_pose {
            if now < m.override_until_ms {
                let t = self.tick.saturating_sub(m.clip_start_tick);
                return match op {
                    "relay" => {
                        let code = m.clip_param.unwrap_or(30) as u64;
                        let count = code / 10;
                        let rank = code % 10;
                        let beat = t / 6 % (2 * count);
                        let active = if beat < count {
                            beat
                        } else {
                            2 * count - 1 - beat
                        };
                        if active != rank {
                            return ("idle", 0, 0, 0);
                        }
                        match t % 6 {
                            0 | 5 => ("squash", 2, -1, 0),
                            k => ("happy", 0, 0, -[0, 4, 7, 7, 4, 0][k as usize]),
                        }
                    }
                    _ => (op, 0, 0, 0),
                };
            }
        }
        let activity = self.snapshot.status[m.species as usize];
        if activity == crate::detector::Activity::Waiting {
            return ("peek", 0, 0, 0);
        }
        if activity == crate::detector::Activity::Error {
            return ("angry", 0, 0, 0);
        }
        if activity == crate::detector::Activity::Recent && m.species != Species::Fish {
            return ("write", 0, 0, 0);
        }
        ("idle", 0, 0, 0)
    }

    /// Re-rasterize only when a visual input has changed.
    pub fn update_render_buffers(&mut self) {
        let now = self.now_ms;
        let tick = self.tick;
        let bw = self.canvas_w_px();
        let bh = self.canvas_h_px();
        let px = self.px;
        let stage_w = self.work_w as f32;
        let hab_mode = self.hab_mode;

        if self.hab_dirty {
            let hab_w = self.hab_w_px();
            let hab_h = self.hab_h_px();
            render_habitat_buffer(&mut self.hab_buf, hab_w, hab_h, px, hab_mode, self.breath_t);
            self.hab_dirty = false;
        }

        for id in 0..self.mascots.len() {
            let (pose, sq_w, mut sq_h, lift) = self.resolve_pose(id);
            let lean = self.visit_tilt(id);
            let (roll, rub, turned, paw) = self.dream_pose(id);
            let chest = if pose == "sleep" {
                self.chest_lift(id) + roll
            } else {
                0
            };
            let curl = if pose == "sleep" {
                let (tuck, lean) = self.cuddle(id);
                (tuck, lean + rub)
            } else {
                (0, 0)
            };
            let has_rider = self.has_rider(id);
            let covered = has_rider || self.sleeper_above(id);
            let effective_pose = if has_rider && pose == "idle" {
                "squash"
            } else {
                pose
            };
            let struck = matches!(effective_pose, "hammer" | "pancake");
            if has_rider && pose != "idle" && !struck && sq_h == 0 {
                sq_h = -1;
            }

            let is_stacked = self.mascots[id].stacked_on.is_some();
            let fy = self.foot_y_of(id);
            let nap_symbol = self.rest_symbol(id);
            let friend_gap = self.mascots[id].routine.friend.and_then(|other| {
                let a = &self.mascots[id];
                let b = &self.mascots[other];
                (b.routine.friend == Some(id)).then_some((b.cx - a.cx).abs() / px as f32)
            });
            let m = &mut self.mascots[id];
            let measure_body = has_rider || is_stacked || m.nap.is_some() || struck;

            // Idle micro-behaviors
            if tick >= m.next_blink_tick {
                m.blink_tick = tick as i64;
                m.blink_double = self.rng.f32() < 0.15;
                m.next_blink_tick =
                    tick + self.rng.ticks_in(2400.0, 6000.0) + if m.blink_double { 5 } else { 3 };
            }
            let bk = tick as i64 - m.blink_tick;
            let blink_stage = if m.blink_double {
                if bk >= 0 && (bk as usize) < BLINK_DOUBLE.len() {
                    Some(BLINK_DOUBLE[bk as usize])
                } else {
                    None
                }
            } else if bk >= 0 && (bk as usize) < BLINK_SINGLE.len() {
                Some(BLINK_SINGLE[bk as usize])
            } else {
                None
            };

            let idle_now = pose == "idle" && m.seq.is_empty() && !m.dragging;
            let mut breath = false;
            let mut ear_twitch = None;
            let mut claw_snap = None;
            let mut glance = 0;

            if idle_now {
                if tick >= m.next_breath_tick {
                    m.breath_tick = tick as i64;
                    m.next_breath_tick = tick + self.rng.ticks_in(2800.0, 4200.0);
                }
                let brk = tick as i64 - m.breath_tick;
                breath = (0..2).contains(&brk);

                if matches!(m.species, Species::Cat | Species::Dragon | Species::Whale) {
                    if tick >= m.next_twitch_tick {
                        m.twitch_tick = tick as i64;
                        m.twitch_len = if self.rng.f32() < 0.5 { 1 } else { 2 };
                        m.twitch_side = if self.rng.f32() < 0.5 { 'L' } else { 'R' };
                        m.next_twitch_tick = tick + self.rng.ticks_in(6000.0, 10000.0);
                    }
                    let tk = tick as i64 - m.twitch_tick;
                    if tk >= 0 && (tk as u64) < m.twitch_len {
                        ear_twitch = Some(m.twitch_side);
                    }
                }
                if matches!(m.species, Species::Clawd | Species::Dragon | Species::Whale) {
                    if tick >= m.next_snap_tick {
                        m.snap_tick = tick as i64;
                        m.snap_side = if self.rng.f32() < 0.5 { 'L' } else { 'R' };
                        m.next_snap_tick = tick + self.rng.ticks_in(8000.0, 12000.0);
                    }
                    let sk = tick as i64 - m.snap_tick;
                    if (0..4).contains(&sk) && sk % 2 == 0 {
                        claw_snap = Some(m.snap_side);
                    }
                }
                if m.glance_dir == 0 && now >= m.next_glance_ms {
                    m.glance_dir = if self.rng.f32() < 0.5 { -1 } else { 1 };
                    m.glance_until_ms = now + self.rng.range(600.0, 1800.0) as f64;
                    m.glance_second = self.rng.f32() < 0.3;
                }
                if m.glance_dir != 0 && now >= m.glance_until_ms {
                    if m.glance_second {
                        m.glance_dir = -m.glance_dir;
                        m.glance_until_ms = now + self.rng.range(500.0, 1400.0) as f64;
                        m.glance_second = false;
                    } else {
                        m.glance_dir = 0;
                        m.next_glance_ms = now + self.rng.range(4000.0, 9000.0) as f64;
                    }
                }
                glance = m.glance_dir;
            } else {
                m.glance_dir = 0;
            }

            let sym: Option<&str> = if m.sym.is_some() && now < m.sym_until_ms {
                m.sym
            } else if m.nap.is_some() {
                nap_symbol
            } else if matches!(pose, "sleep" | "loaf") {
                Some(if tick % 8 < 4 { "z1" } else { "z2" })
            } else if pose == "angry" {
                Some("vein")
            } else {
                None
            };

            let local_tick = if pose == "write" {
                if self.snapshot.intense[m.species as usize] {
                    tick
                } else {
                    tick / 2
                }
            } else {
                tick
            };
            // Settled sleepers change their bubble and position, not their body atlas.
            let clip_tick = if effective_pose == "sleep" {
                0
            } else {
                tick.saturating_sub(m.clip_start_tick) as i64
            };
            let blink_stage = if effective_pose == "sleep" {
                None
            } else {
                blink_stage
            };
            let look = if m.dir_left { -1 } else { 1 };
            let elapsed = (now - m.clip_start_ms).max(0.) as f32;
            let impact = struck.then(|| {
                Impact::sample(
                    elapsed,
                    effective_pose == "pancake" || m.last_hit == Some(Reaction::Pancake),
                )
            });
            let blink_stage = impact.map_or(blink_stage, Impact::eyes);
            let gesture = elapsed / 100.;
            if matches!(pose, "peek" | "play" | "highfive" | "talk" | "taste") {
                glance = look;
            } else if matches!(pose, "book" | "paper") {
                glance = [-1, 0, 1, 0][((clip_tick / 8) % 4) as usize];
            } else if m.nap.is_some() && pose == "idle" {
                glance = look;
            }
            let sulk_jit = if effective_pose == "sulk" && tick % 4 >= 2 {
                -1
            } else {
                0
            };
            let ty_grid = sulk_jit
                + lift
                + match effective_pose {
                    p if leisure::FOOD.contains(&p)
                        && matches!(m.species, Species::Fish | Species::Whale)
                        && gesture < 28. =>
                    {
                        if (1.0..6.).contains(&(gesture % 8.)) {
                            -2
                        } else {
                            -1
                        }
                    }
                    // Raise seated poses together with their foreground props so
                    // shorter pets can still see over the page.
                    "book" | "paper" => -2,
                    "sketch" => -3,
                    "write" | "game" => -1,
                    "listen" if !matches!(clip_tick % 12, 0 | 1 | 6) => -1,
                    "temper" if clip_tick % 5 == 0 => -1,
                    "play" => -(((gesture + if m.dir_left { 8. } else { 0. })
                        * std::f32::consts::PI
                        / 8.)
                        .cos()
                        .max(0.)
                        * 1.5)
                        .round() as i32,
                    "highfive" => {
                        let t = clip_tick - if m.dir_left { 1 } else { 0 };
                        if (6..12).contains(&t) {
                            [0, -1, -2, -2, -1, 0][(t - 6) as usize]
                        } else {
                            0
                        }
                    }
                    _ => 0,
                };
            let no_shadow = m.nap.is_some()
                || effective_pose == "roll"
                || m.dragging
                || m.y < -2.0
                || m.stacked_on.is_some();
            let rot_deg = if m.stacked_on.is_some() && m.bal_rot != 0.0 && !m.dragging {
                m.bal_rot
            } else if now < m.override_until_ms && m.override_rot != 0.0 {
                m.override_rot
            } else {
                m.rot
            };
            let rot_q = if effective_pose == "peek" {
                let remaining = ((m.override_until_ms - now) as f32 / 800.).clamp(0., 1.);
                let ease = (elapsed / 800.).min(remaining);
                (look as f32 * ease * (9. + (elapsed * 0.002).sin() * 2.)).round()
            } else if effective_pose == "roll" {
                (clip_tick % 16) as f32 * 22.5
            } else if effective_pose == "dizzy" {
                ((clip_tick as f32 * 0.6).sin() * 12.).round()
            } else {
                (rot_deg + lean).round()
            };

            let hl = if m.dragging || m.ballistic {
                HabLight::NONE
            } else {
                eval_actor_hab_light(hab_mode, m.cx, fy, stage_w, px)
            };

            let is_chroma = self.chroma_cat && m.species == Species::Cat;
            let cp_bucket = if is_chroma {
                (self.chroma_phase * 12.0).round() as i32
            } else {
                0
            };
            let esp = if is_chroma {
                ((tick / 2) % 10) as i32
            } else {
                -1
            };

            let detail_frame = if effective_pose == "sleep" {
                (paw + 5) as u32
            } else if struck {
                (elapsed / 16.) as u32
            } else if matches!(effective_pose, "play" | "taste")
                || leisure::FOOD.contains(&effective_pose)
            {
                (elapsed / 33.) as u32
            } else {
                m.pat.map_or(0, |p| p.frame(now))
            };
            let sig = RenderKey {
                pose: effective_pose,
                tick: if effective_pose == "sleep" {
                    0
                } else {
                    local_tick
                },
                clip: clip_tick,
                variant: m.clip_param,
                detail_frame,
                friend_gap,
                symbol: sym,
                blink: blink_stage,
                breath,
                twitch: ear_twitch,
                snap: claw_snap,
                glance,
                deformation: (sq_w, sq_h, ty_grid, rot_q),
                curl,
                chest,
                shadowless: no_shadow,
                measure_body,
                covered,
                mirror: m.mirror ^ (pose == "sleep" && turned),
                left: m.dir_left,
                light: (hl.lv, hl.dir),
                chroma: (cp_bucket, esp),
            };
            if !m.dirty_bitmap && m.last_render_sig == Some(sig) {
                continue;
            }
            m.last_render_sig = Some(sig);

            let stroking = effective_pose == "hand" && m.pat.is_some();
            let base = if struck && has_rider {
                "squash"
            } else if stroking && m.nap.is_some_and(|n| n.resting(now)) {
                "sleep"
            } else {
                leisure::base(effective_pose)
            };
            let base = match effective_pose {
                "taste" if gesture > 21. => "happy",
                p if leisure::FOOD.contains(&p)
                    && (gesture > 24. || (5.7..7.7).contains(&(gesture % 8.))) =>
                {
                    "happy"
                }
                "highfive" if gesture < 6. => "idle",
                _ => base,
            };
            let layers = build_clip_layers(
                m.species,
                base,
                local_tick,
                ClipOpts {
                    clip_tick,
                    sym: if stroking || struck { None } else { sym },
                    blink_stage: if stroking { None } else { blink_stage },
                    breath,
                    ear_twitch,
                    claw_snap,
                    clip_param: m.clip_param,
                    reduced: false,
                    eye_scan: glance,
                    no_shadow: no_shadow || stroking,
                    dir_left: m.dir_left,
                },
            );

            render_mascot_buffer(
                &mut m.buf,
                &mut m.tmp,
                (bw, bh),
                px,
                m.species,
                &layers,
                &RenderOpts {
                    mirror: m.mirror ^ (pose == "sleep" && turned),
                    ty_grid,
                    sq_w,
                    sq_h,
                    roll: effective_pose == "roll",
                    rot_deg: rot_q,
                    chroma: is_chroma,
                    chroma_phase: self.chroma_phase,
                    ear_spark_phase: esp,
                    hab_light: hl,
                    clip_feet_below: false,
                },
            );
            if effective_pose == "roll" {
                // A rolling tail can extend past the nominal foot anchor.
                let stride = bw as usize;
                let floor = ((crate::rig::OY_GRID + 10) * px) as usize * stride;
                if let Some(last) = m.buf[floor..].iter().rposition(|&v| v != 0) {
                    let shift = (last / stride + 1) * stride;
                    m.buf.copy_within(shift.., 0);
                    let end = m.buf.len() - shift;
                    m.buf[end..].fill(0);
                }
            }
            if curl != (0, 0) || chest > 0 {
                nestle(&mut m.buf, px, m.species, curl, chest);
            }
            let measure = |body: &[u32]| {
                measure_body.then(|| Profile::measure(body, px, m.species == Species::Buddy))
            };
            if let Some(hit) = impact {
                hit.deform(&mut m.buf, &mut m.tmp, px);
                m.contact = measure(&m.buf);
                leisure::mallet(&mut m.buf, px, elapsed, covered);
            } else if stroking {
                pat::render(
                    &mut m.buf,
                    &mut m.tmp,
                    px,
                    m.pat.unwrap(),
                    now,
                    covered,
                    |body| m.contact = measure(body),
                );
            } else {
                m.contact = measure(&m.buf);
            }
            if effective_pose == "sleep" && paw != 0 {
                leisure::sleepy_paws(&mut m.buf, px, paw);
            }
            leisure::draw(
                &mut m.buf,
                px,
                leisure::Action {
                    pose: effective_pose,
                    tick: clip_tick as i32,
                    time: gesture,
                    left: m.dir_left,
                    variant: m.clip_param.unwrap_or(0) as usize,
                    friend_gap,
                },
            );
            m.dirty_bitmap = true;
        }
        self.align_towers();
        self.align_sleepers();
    }
}

// Keep the entire face on one integer translation. Below the chin the
// belly curves back towards the planted paws. Never resample an eye.
fn nestle(buf: &mut [u32], px: i32, species: Species, (curl, lean): (i32, i32), chest: i32) {
    let stride = (34 * px) as usize;
    let sink = match species {
        Species::Dragon => curl,
        Species::Clawd => (curl * 2).min(px),
        _ => 0,
    };
    for y in (18 * px..30 * px).rev() {
        let src = y - sink;
        let base = (y as usize) * stride;
        if sink > 0 {
            if src >= 18 * px {
                buf.copy_within(src as usize * stride..(src as usize + 1) * stride, base);
            } else {
                buf[base..base + stride].fill(0);
            }
        }
        let row = &mut buf[base..base + stride];
        let offset = match src / px {
            28 => -lean / 3,
            29 => -lean / 2,
            27 => 0,
            18..=23 => lean,
            _ => lean / 2,
        };
        if offset > 0 {
            row.rotate_right(offset as usize)
        }
        if offset < 0 {
            row.rotate_left((-offset) as usize)
        }
        // Round off the lower corners and let the flanks spread on exhale.
        if species == Species::Dragon {
            continue;
        }
        let belly = if species == Species::Clawd { 28 } else { 29 };
        if src / px == belly {
            let inset = match species {
                Species::Cat | Species::Buddy | Species::Clawd => curl * 2,
                _ => curl,
            } as usize;
            let mid = stride / 2;
            if let Some(l) = row[..mid].iter().position(|&v| v != 0) {
                row[l..(l + inset).min(mid)].fill(0);
            }
            if let Some(r) = row.iter().rposition(|&v| v != 0) {
                if r >= mid + inset {
                    row[r + 1 - inset..=r].fill(0);
                }
            }
        } else if (27..=28).contains(&(src / px)) {
            let spread = ((curl + 1) / 2) as usize;
            if let Some(l) = row.iter().position(|&p| p != 0) {
                let r = row.iter().rposition(|&p| p != 0).unwrap();
                let (a, b) = (row[l], row[r]);
                if l >= 7 * px as usize {
                    row[l - spread..l].fill(a);
                }
                if r < 27 * px as usize {
                    row[r + 1..r + 1 + spread].fill(b);
                }
            }
        }
    }

    // Keep the paws planted. Move the chest and head together and extend
    // the last scanline under the chin to join the stationary belly.
    if chest > 0 {
        let start = (18 * px) as usize * stride;
        let end = (28 * px + sink) as usize * stride;
        let lift = chest as usize * stride;
        buf.copy_within(start..end, start - lift);
        for y in 0..chest as usize {
            buf.copy_within(end - lift - stride..end - lift, end - lift + y * stride);
        }
    }
}

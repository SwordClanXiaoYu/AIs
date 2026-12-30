// SPDX-License-Identifier: GPL-3.0-only
// Based on Obsidian Prism, Copyright (C) 2026 RMvdesi. See NOTICE and THIRD_PARTY_NOTICES.md.
// Modified by AIs on 2026-12-26: Rust/Win32 adaptation and additional mascot support.
//! Shared actor state, activity updates, clip priority and the 100 ms tick.
//! Behavior and social rules choose actions. Physics and naps update positions.
//! Render is the only part that turns resolved poses into pixel buffers.

use crate::detector::AiSnapshot;
use crate::leisure::{self, pat};
use crate::rig::{
    resolve_habitat_mode_for_time, Species, CANVAS_GRID_H, CANVAS_GRID_W, HAB_GRID_H, HAB_GRID_W,
    OY_GRID,
};
use std::time::{SystemTime, UNIX_EPOCH};

const TICK_MS: f32 = 100.0; // exact original dual-mascot-rig.js TICK
const RETURN_IDLE_TICKS: u64 = 1800; // 3 minutes idle away from right edge -> stroll home

mod behavior;
mod clip;
mod contact;
mod gestures;
mod physics;
mod render;
mod sleep;
mod social;
#[cfg(test)]
mod tests;
use behavior::Routine;
use clip::Clip;
use sleep::Nap;

#[derive(Clone, Copy)]
struct SeqStep {
    pose: &'static str,
    ticks: u64,
    sq_w: i32,
    sq_h: i32,
    lift: i32,
}

/// Small local random stream for independent timings and cosmetic choices.
struct Rng(u64);
impl Rng {
    fn new() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(seed | 1)
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
    fn ticks_in(&mut self, min_ms: f32, max_ms: f32) -> u64 {
        (self.range(min_ms, max_ms) / TICK_MS).round().max(1.0) as u64
    }
}

fn current_hour_and_day() -> (u32, u64) {
    // Windows local hour approximation via offset isn't trivial without GetLocalTime;
    // main.rs passes actual local hour when constructing/updating World.
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (((secs / 3600) % 24) as u32, secs / 86400)
}

#[derive(Clone)]
pub struct Mascot {
    pub id: usize,
    pub species: Species,
    pub cx: f32, // logical screen X of mascot center (0..work_w)
    pub y: f32,  // logical offset upward from taskbar top (<= 0)
    pub vx: f32,
    pub vy: f32,
    pub rot: f32,
    pub bal_rot: f32,
    pub prev_cx: f32,

    pub dragging: bool,
    pub ballistic: bool,
    pub gravity_settle: bool,
    pub settle_target: Option<usize>,
    pub bounces: u8,
    pub throws: u8,
    pub last_throw_ms: f64,
    pub poke_count: u8,
    pub last_poke_ms: f64,
    pub awake_until_ms: f64,
    sleep_due: f64,
    pub woke_on_down: bool,

    pub stacked_on: Option<usize>,
    pub perch_until_ms: f64,
    contact: Option<contact::Profile>,
    rise: Option<i32>,
    nap: Option<Nap>,
    pat: Option<pat::Pat>,

    pub mirror: bool,
    pub dir_left: bool,
    pub patrol_dir: f32,

    routine: Routine,
    last_hit: Option<leisure::impact::Reaction>,
    pub override_pose: Option<&'static str>,
    pub override_until_ms: f64,
    pub override_rot: f32,
    pub clip_start_tick: u64,
    clip_start_ms: f64,
    pub clip_param: Option<i32>,
    pub sym: Option<&'static str>,
    pub sym_until_ms: f64,

    seq: Vec<SeqStep>,
    pub seq_start_tick: u64,

    // Idle micro-behaviors
    pub phase_off: u64,
    pub blink_tick: i64,
    pub blink_double: bool,
    pub next_blink_tick: u64,
    pub breath_tick: i64,
    pub next_breath_tick: u64,
    pub twitch_tick: i64,
    pub twitch_len: u64,
    pub twitch_side: char,
    pub next_twitch_tick: u64,
    pub snap_tick: i64,
    pub snap_side: char,
    pub next_snap_tick: u64,
    pub glance_dir: i32,
    pub glance_until_ms: f64,
    pub glance_second: bool,
    pub next_glance_ms: f64,

    // Smart 3-min return state
    pub return_target_cx: Option<f32>,
    pub away_idle_ticks: u64,

    // Rendering / dirty tracking
    pub dirty_bitmap: bool,
    last_render_sig: Option<render::RenderKey>,
    pub buf: Vec<u32>,
    pub tmp: Vec<u32>,
    pub last_win_x: i32,
    pub last_win_y: i32,
}

impl Mascot {
    fn new(
        id: usize,
        species: Species,
        cx: f32,
        px: i32,
        phase_ticks: u64,
        phase_off: u64,
        rng: &mut Rng,
    ) -> Self {
        let bw = (CANVAS_GRID_W * px) as usize;
        let bh = (CANVAS_GRID_H * px) as usize;
        Self {
            id,
            species,
            cx,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            rot: 0.0,
            bal_rot: 0.0,
            prev_cx: cx,
            dragging: false,
            ballistic: false,
            gravity_settle: false,
            settle_target: None,
            bounces: 0,
            throws: 0,
            last_throw_ms: -99_999.0,
            poke_count: 0,
            last_poke_ms: -99_999.0,
            awake_until_ms: 0.0,
            sleep_due: rng.range(75000., 250000.) as f64,
            woke_on_down: false,
            stacked_on: None,
            perch_until_ms: 0.0,
            contact: None,
            rise: None,
            nap: None,
            pat: None,
            mirror: false,
            dir_left: false,
            patrol_dir: if id.is_multiple_of(2) { 1.0 } else { -1.0 },

            routine: Routine::new(rng),
            last_hit: None,
            override_pose: None,
            override_until_ms: 0.0,
            override_rot: 0.0,
            clip_start_tick: 0,
            clip_start_ms: 0.,
            clip_param: None,
            sym: None,
            sym_until_ms: 0.0,
            seq: Vec::new(),
            seq_start_tick: 0,
            phase_off,
            blink_tick: -99,
            blink_double: false,
            next_blink_tick: phase_ticks + rng.ticks_in(2400.0, 6000.0),
            breath_tick: -99,
            next_breath_tick: phase_ticks + rng.ticks_in(2800.0, 4200.0),
            twitch_tick: -99,
            twitch_len: 1,
            twitch_side: 'R',
            next_twitch_tick: phase_ticks + rng.ticks_in(6000.0, 10000.0),
            snap_tick: -99,
            snap_side: 'R',
            next_snap_tick: phase_ticks + rng.ticks_in(8000.0, 12000.0),
            glance_dir: 0,
            glance_until_ms: 0.0,
            glance_second: false,
            next_glance_ms: (phase_ticks as f64) * 100.0 + rng.range(3000.0, 7000.0) as f64,
            return_target_cx: None,
            away_idle_ticks: 0,
            dirty_bitmap: true,
            last_render_sig: None,
            buf: vec![0u32; bw * bh],
            tmp: vec![0u32; bw * bh],
            last_win_x: i32::MIN,
            last_win_y: i32::MIN,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Physics,
    Task,
    Swing,
    Reaction,
    Social,
    Solo,
    Rest,
    Idle,
}

pub struct World {
    pub roam: u32,

    pub work_left: i32,
    pub work_top: i32,
    pub work_w: i32,
    pub work_h: i32,
    pub px: i32,
    pub local_hour: u32,
    pub day_idx: u64,
    pub hab_seed: u64,
    pub hab_mode: &'static str,
    pub hab_buf: Vec<u32>,
    pub hab_dirty: bool,
    pub breath_t: f32,

    pub mascots: Vec<Mascot>,
    pub tick: u64,
    pub now_ms: f64,
    pub active_camp: &'static str,
    pub streaming: bool,
    pub snapshot: AiSnapshot,
    pub jobs: [Option<(u8, std::time::Instant)>; 5],
    next_nap_check: f64,
    pub theater_next_ms: f64,
    pub theater_cursor: usize,
    next_bump_ms: f64,
    pub chroma_cat: bool,
    pub chroma_phase: f32,
    rng: Rng,
}

impl World {
    pub fn new(
        work_left: i32,
        work_top: i32,
        work_w: i32,
        work_h: i32,
        px: i32,
        local_hour: u32,
    ) -> Self {
        let mut rng = Rng::new();
        let (_, day_idx) = current_hour_and_day();
        let hab_seed = rng.next_u64() % 60;
        let hab_mode = resolve_habitat_mode_for_time(local_hour, day_idx, hab_seed, false);

        // Species order matches dual-mascot-rig.js: k(cat) -> c(clawd) -> d(dragon) -> w(whale)
        let defs = [
            (Species::Cat, 14u64, 4u64),
            (Species::Clawd, 0, 0),
            (Species::Dragon, 23, 7),
            (Species::Whale, 31, 10),
            (Species::Buddy, 37, 12),
            (Species::Fish, 42, 15),
        ];

        let scale = px as f32 / 3.0;
        let right_anchor = work_w as f32 - 120.0 * scale;
        let spacing = 60.0 * scale;
        let mut mascots = Vec::with_capacity(defs.len());
        for (i, &(sp, pt, po)) in defs.iter().enumerate() {
            let cx = (right_anchor - i as f32 * spacing).max(40.0 * scale);
            let mut m = Mascot::new(i, sp, cx, px, pt, po, &mut rng);
            if !(5..23).contains(&local_hour) {
                m.sleep_due *= 0.60;
            }
            mascots.push(m);
        }

        let hab_bw = (HAB_GRID_W * px) as usize;
        let hab_bh = (HAB_GRID_H * px) as usize;
        Self {
            work_left,
            work_top,
            work_w,
            work_h,
            px,
            local_hour,
            day_idx,
            hab_seed,
            hab_mode,
            hab_buf: vec![0u32; hab_bw * hab_bh],
            hab_dirty: true,
            breath_t: 0.0,
            mascots,
            tick: 0,
            now_ms: 0.0,
            active_camp: "gemini",
            streaming: false,
            roam: 0,
            snapshot: AiSnapshot::default(),
            jobs: [None; 5],
            next_nap_check: 0.,
            theater_next_ms: 3800.0,
            theater_cursor: 0,
            next_bump_ms: 0.,
            chroma_cat: false,
            chroma_phase: 0.0,
            rng,
        }
    }

    #[inline]
    pub fn scale(&self) -> f32 {
        self.px as f32 / 3.0
    }

    #[inline]
    pub fn canvas_w_px(&self) -> i32 {
        CANVAS_GRID_W * self.px
    }

    #[inline]
    pub fn canvas_h_px(&self) -> i32 {
        CANVAS_GRID_H * self.px
    }

    #[inline]
    pub fn hab_w_px(&self) -> i32 {
        HAB_GRID_W * self.px
    }

    #[inline]
    pub fn hab_h_px(&self) -> i32 {
        HAB_GRID_H * self.px
    }

    #[inline]
    pub fn hab_win_pos(&self) -> (i32, i32) {
        let s = self.scale();
        let right_margin = (28.0 * s).round() as i32;
        let x = self.work_left + self.work_w - right_margin - self.hab_w_px();
        let y = self.work_top + self.work_h - self.hab_h_px();
        (x, y)
    }

    #[inline]
    pub fn mascot_win_pos(&self, id: usize, elapsed_ms: f32) -> (i32, i32) {
        let m = &self.mascots[id];
        // Interpolate only short ground steps between 100 ms animation ticks.
        // Physics, dragging and stacked actors need their live coordinates.
        let cx = if m.override_pose == Some("walk")
            && !m.dragging
            && !m.ballistic
            && m.nap.is_none()
            && m.stacked_on.is_none()
            && !self.has_rider(id)
            && (m.cx - m.prev_cx).abs() <= 4.5 * self.scale()
        {
            m.prev_cx + (m.cx - m.prev_cx) * (elapsed_ms / 100.0).clamp(0.0, 1.0)
        } else {
            m.cx
        };
        let cx_scr = self.work_left + cx.round() as i32;
        let foot_scr = self.work_top + self.work_h + m.y.round() as i32;
        let wx = cx_scr - ((8 + 9) * self.px); // center aligns with OX_GRID+8
        let wy = foot_scr - ((OY_GRID + 10) * self.px);
        (wx, wy)
    }

    /// On contact, pin the position already shown on screen. The next sprite
    /// clock can be as much as one interpolated step ahead of the cursor.
    pub fn displayed_cx(&self, id: usize) -> f32 {
        let m = &self.mascots[id];
        if m.override_pose == Some("walk") && m.last_win_x != i32::MIN {
            let shown = (m.last_win_x - self.work_left + 17 * self.px) as f32;
            if (shown - m.cx).abs() <= 4.5 * self.scale() + 0.5 {
                return shown;
            }
        }
        m.cx
    }

    fn bounds_cx(&self) -> (f32, f32) {
        let s = self.scale();
        let pad = 32.0 * s;
        (pad, (self.work_w as f32 - pad).max(pad + 80.0))
    }

    fn clamp_cx(&self, cx: f32) -> f32 {
        let (lo, hi) = self.bounds_cx();
        cx.clamp(lo, hi)
    }

    pub fn home_cx_for(&self, id: usize) -> f32 {
        let s = self.scale();
        let right_anchor = self.work_w as f32 - 120.0 * s;
        let spacing = 60.0 * s;
        self.clamp_cx(right_anchor - id as f32 * spacing)
    }

    fn roam_edge(&self) -> f32 {
        let (lo, hi) = self.bounds_cx();
        if self.roam == 0 {
            return lo;
        }
        (self.work_w as f32 * (1. - 1. / (self.roam + 1) as f32) + lo)
            .min(hi - 60. * self.scale() * self.mascots.len() as f32)
            .max(lo)
    }
    // Derive the current state from the live motion/clip clocks, never queue stale actions.
    fn state(&self, id: usize) -> State {
        let m = &self.mascots[id];
        if m.pat.is_some() {
            return State::Reaction;
        }
        if m.nap.is_some() {
            return State::Rest;
        }
        if !self.is_free_ground(id) || self.has_rider(id) || !m.seq.is_empty() {
            return State::Physics;
        }
        if let Some(p) = m.override_pose {
            if p == "hammer" {
                return State::Swing;
            }
            if matches!(p, "temper" | "pancake" | "dizzy" | "hand") || leisure::FOOD.contains(&p) {
                return State::Reaction;
            }
            if matches!(p, "relay" | "highfive" | "peek" | "taste") || leisure::PAIRS.contains(&p) {
                return State::Social;
            }
        }
        if self.snapshot.status[m.species as usize] != crate::detector::Activity::Idle {
            return State::Task;
        }
        if m.override_pose.is_some() || m.return_target_cx.is_some() {
            return State::Solo;
        }

        State::Idle
    }
    fn available(&self, id: usize) -> bool {
        self.state(id) == State::Idle
    }

    fn play_seq(&mut self, id: usize, steps: Vec<SeqStep>) {
        let m = &mut self.mascots[id];
        m.seq = steps;
        m.seq_start_tick = self.tick + 1;
    }

    fn landing_steps(flat_ticks: u64) -> Vec<SeqStep> {
        vec![
            SeqStep {
                pose: "flat",
                ticks: flat_ticks,
                sq_w: 2,
                sq_h: 0,
                lift: 0,
            },
            SeqStep {
                pose: "idle",
                ticks: 1,
                sq_w: -2,
                sq_h: 1,
                lift: 0,
            },
            SeqStep {
                pose: "idle",
                ticks: 1,
                sq_w: 2,
                sq_h: -1,
                lift: 0,
            },
        ]
    }

    fn hop_steps(air_pose: &'static str) -> Vec<SeqStep> {
        vec![
            SeqStep {
                pose: "squash",
                ticks: 1,
                sq_w: 2,
                sq_h: -1,
                lift: 0,
            },
            SeqStep {
                pose: air_pose,
                ticks: 1,
                sq_w: -1,
                sq_h: 1,
                lift: -2,
            },
            SeqStep {
                pose: air_pose,
                ticks: 1,
                sq_w: 0,
                sq_h: 0,
                lift: -4,
            },
            SeqStep {
                pose: air_pose,
                ticks: 1,
                sq_w: 0,
                sq_h: 0,
                lift: -4,
            },
            SeqStep {
                pose: air_pose,
                ticks: 1,
                sq_w: 0,
                sq_h: 0,
                lift: -2,
            },
            SeqStep {
                pose: "idle",
                ticks: 1,
                sq_w: 2,
                sq_h: -1,
                lift: 0,
            },
        ]
    }

    fn reset_motion(&mut self, id: usize, keep_pose: bool, keep_seq: bool) {
        let m = &mut self.mascots[id];
        m.ballistic = false;
        m.gravity_settle = false;
        m.settle_target = None;
        m.nap = None;
        m.pat = None;
        m.vx = 0.0;
        m.vy = 0.0;
        m.rot = 0.0;
        m.bounces = 0;
        if !keep_pose {
            m.override_pose = None;
            m.override_until_ms = 0.0;
        }
        m.override_rot = 0.0;
        m.bal_rot = 0.0;
        m.mirror = false;
        m.clip_param = None;
        if !keep_seq {
            m.seq.clear();
        }
    }

    fn is_free_ground(&self, id: usize) -> bool {
        let m = &self.mascots[id];
        !m.dragging && !m.ballistic && m.stacked_on.is_none() && (m.nap.is_some() || m.y >= -0.5)
    }

    fn is_late_night(&self) -> bool {
        self.local_hour >= 23 || self.local_hour < 5
    }

    pub fn defer_theater(&mut self) {
        self.theater_next_ms = self.theater_next_ms.max(self.now_ms + 1700.);
    }

    // Walkers use the back lane. Reserve a landing spot without moving any bystander.
    fn find_stop(&mut self, id: usize) {
        if self.has_rider(id) || !self.is_free_ground(id) {
            return;
        }
        let x = self.mascots[id].cx;
        let gap = 51. * self.scale();
        let lo = self.roam_edge().min(x);
        let hi = (self.work_w as f32 - 108. * self.scale()).max(lo);
        let obstacles = self.mascots.iter().filter(|o| {
            o.id != id
                && !o.ballistic
                && !o.dragging
                && o.stacked_on.is_none()
                && o.override_pose != Some("walk")
        });
        let free = |p: f32| obstacles.clone().all(|o| (o.cx - p).abs() >= gap - 0.1);
        if free(x) {
            return;
        }
        let target = obstacles
            .clone()
            .flat_map(|m| [m.cx - gap, m.cx + gap])
            .filter(|&p| p >= lo && p <= hi && free(p))
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()));
        self.mascots[id].return_target_cx = target;
    }
    fn yield_home(&mut self, id: usize) {
        if self.snapshot.status[self.mascots[id].species as usize]
            == crate::detector::Activity::Recent
        {
            for j in 0..self.mascots.len() {
                if j != id
                    && self.available(j)
                    && (self.mascots[j].cx - self.mascots[id].cx).abs() < 50. * self.scale()
                {
                    self.find_stop(j);
                }
            }
        } else {
            self.find_stop(id);
        }
    }

    pub fn depth(&self, id: usize) -> i32 {
        let m = &self.mascots[id];
        if m.dragging {
            return 5;
        }
        if m.ballistic {
            return 4;
        }
        if m.pat.is_some()
            || matches!(
                m.override_pose,
                Some("hammer" | "temper" | "dizzy" | "pancake")
            )
            || m.override_pose.is_some_and(|p| leisure::FOOD.contains(&p))
        {
            return 3;
        }
        if let Some(n) = m.nap {
            return n.depth(self.now_ms);
        }
        if m.override_pose == Some("walk") {
            return -1;
        }
        0
    }
    pub fn select(&mut self, mask: u8) {
        self.mascots.retain(|m| mask & (1 << m.species as u8) != 0);
        for (id, m) in self.mascots.iter_mut().enumerate() {
            m.id = id;
        }
        for id in 0..self.mascots.len() {
            let x = self.home_cx_for(id);
            self.mascots[id].cx = x;
            self.mascots[id].prev_cx = x;
        }
    }
    pub fn showcase(&mut self) {
        self.defer_theater();
        for id in 0..self.mascots.len() {
            if !self.is_free_ground(id)
                || self.has_rider(id)
                || self.mascots[id].nap.is_some()
                || self.mascots[id].pat.is_some()
            {
                continue;
            }
            let pose = match self.mascots[id].species {
                Species::Clawd => "nightSip",
                Species::Cat => "chaseDot",
                Species::Dragon => "dragonFlame",
                Species::Whale => "whaleSpout",
                Species::Buddy => "plant",
                Species::Fish => "drift",
            };
            self.start_clip(id, Clip::new(pose, 3400.));
        }
    }
    pub fn dispatch(&mut self, idx: usize, event: u8) {
        if idx >= 5 || !(1..=3).contains(&event) {
            return;
        }
        self.jobs[idx] = Some((event, std::time::Instant::now()));
        let Some(id) = self.mascots.iter().position(|m| m.species as usize == idx) else {
            return;
        };
        if !self.is_free_ground(id) {
            return;
        }
        self.defer_theater();
        self.postpone_sleep(id);
        let (pose, sym) = match event {
            1 => ("letter", "spark"),
            2 => ("happy", "heart"),
            _ => ("worry", "sweat"),
        };
        self.start_clip(id, Clip::new(pose, 2200.).symbol(sym));
        if event == 2 && !self.has_rider(id) {
            self.play_seq(id, Self::hop_steps("happy"));
        }
        if event == 1 {
            if let Some(f) = self.mascots.iter().position(|m| m.species == Species::Fish) {
                if self.available(f) {
                    self.start_clip(f, Clip::new("wave", 1450.).symbol("note").tilt(-8.));
                }
            }
        }
    }
    pub fn apply_ai_snapshot(&mut self, snap: &AiSnapshot) {
        use crate::detector::Activity::*;
        self.streaming = false;

        for id in 0..self.mascots.len() {
            let sp = self.mascots[id].species;
            let idx = sp as usize;
            let mut status = snap.status[idx];
            if idx < 5 {
                if let Some((event, at)) = self.jobs[idx] {
                    if at.elapsed().as_secs() >= if event == 1 { 270 } else { 8 } {
                        self.jobs[idx] = None;
                    } else {
                        status = match event {
                            1 => Recent,
                            2 => Idle,
                            _ => Error,
                        };
                    }
                }
            }
            if idx == snap.latest && status != Idle {
                self.active_camp = sp.camp();
            }
            self.streaming |= status == Recent;

            if self.snapshot.status[idx] != status
                && (idx == 5 || self.jobs[idx].is_none())
                && self.is_free_ground(id)
            {
                self.postpone_sleep(id);
                match status {
                    Recent => {
                        self.start_clip(id, Clip::new("happy", 650.0).symbol("spark"));
                        if !self.has_rider(id) {
                            self.play_seq(id, Self::hop_steps("happy"));
                        }
                    }
                    Error => self.start_clip(id, Clip::new("worry", 900.0).symbol("sweat")),
                    Idle => self.start_clip(id, Clip::new("idle", 700.0).symbol("note")),
                }
            }
        }
        self.snapshot = *snap;
        for (i, job) in self.jobs.iter().enumerate() {
            if let Some((event, _)) = job {
                self.snapshot.status[i] = match event {
                    1 => Recent,
                    2 => Idle,
                    _ => Error,
                };
            }
        }
    }

    pub fn update_local_hour(&mut self, hour: u32) {
        self.local_hour = hour;
        let (_, day) = current_hour_and_day();
        self.day_idx = day;
        let next = resolve_habitat_mode_for_time(hour, day, self.hab_seed, false);
        if next != self.hab_mode {
            self.hab_mode = next;
            self.hab_dirty = true;
        }
    }

    /// Advance clip lifetimes, movement decisions, and idle opportunities.
    pub fn step_anim_tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        let now = self.now_ms;
        let s = self.scale();

        // Update stack balance tilt
        for i in 0..self.mascots.len() {
            let base = self.mascots[i].stacked_on;
            let target = match base {
                Some(b) => (-(self.mascots[b].cx - self.mascots[b].prev_cx) * 4.0).clamp(-8.0, 8.0),
                None => 0.0,
            };
            let br = self.mascots[i].bal_rot;
            self.mascots[i].bal_rot = if target.abs() >= br.abs() {
                target
            } else {
                br * 0.55 + target * 0.45
            };
            if self.mascots[i].bal_rot.abs() < 0.4 {
                self.mascots[i].bal_rot = 0.0;
            }
        }
        for m in &mut self.mascots {
            m.prev_cx = m.cx;
        }

        if self.chroma_cat && !self.all_sleeping() && self.tick.is_multiple_of(3) {
            self.chroma_phase = (self.chroma_phase + 1.0 / 12.0).rem_euclid(1.0);
        }

        // Per-actor tick updates: walk, smart 3-min return, auto-perch dismount
        let n = self.mascots.len();

        let (lo, hi) = self.bounds_cx();

        for i in 0..n {
            self.check_listener(i);
            self.step_action(i);
            // Expire clip overrides
            if self.mascots[i].override_pose == Some("walk")
                && now >= self.mascots[i].override_until_ms
                && self.mascots[i].return_target_cx.is_none()
            {
                self.find_stop(i);
            }
            if self.mascots[i].override_pose.is_some() && now >= self.mascots[i].override_until_ms {
                self.theater_next_ms = self
                    .theater_next_ms
                    .max(now + self.rng.range(1400., 3500.) as f64);
                self.mascots[i].routine.reset_links();
                self.mascots[i].routine.next_choice = now + self.rng.range(5200., 19800.) as f64;
                self.mascots[i].override_pose = None;
                self.mascots[i].pat = None;
                self.mascots[i].override_rot = 0.0;
                self.mascots[i].mirror = false;
                self.mascots[i].clip_param = None;
            }
            if self.mascots[i].sym.is_some() && now >= self.mascots[i].sym_until_ms {
                self.mascots[i].sym = None;
            }

            // Auto-perch dismount after ~7.6s
            if self.mascots[i].stacked_on.is_some()
                && self.mascots[i].perch_until_ms > 0.0
                && now >= self.mascots[i].perch_until_ms
                && !self.mascots[i].dragging
            {
                let fy = self.foot_y_of(i);
                let dir = if self.mascots[i].species == Species::Cat {
                    1.0
                } else {
                    -1.0
                };
                self.mascots[i].perch_until_ms = 0.0;
                self.mascots[i].stacked_on = None;
                self.reset_motion(i, false, false);
                self.mascots[i].y = fy;
                self.mascots[i].ballistic = true;
                self.mascots[i].vx = dir * 2.8 * s;
                self.mascots[i].vy = -3.6 * s;
                continue;
            }

            if self.mascots[i].nap.is_some() {
                continue;
            }

            // Pause a return trip while carrying a rider, then resume when free.
            let has_rider = self.has_rider(i);
            let is_free = self.is_free_ground(i);
            if is_free {
                let home = self.free_desk(i);
                let dx = home - self.mascots[i].cx;
                if (self.snapshot.status[self.mascots[i].species as usize]
                    == crate::detector::Activity::Recent
                    && dx.abs() > 5. * s
                    || self.mascots[i].cx < self.roam_edge() - s
                        && self.mascots[i].cx < home - 5. * s)
                    && !has_rider
                {
                    self.mascots[i].return_target_cx = Some(home);
                }
                let has_non_walk_clip = matches!(self.mascots[i].override_pose, Some(p) if p != "walk" && now < self.mascots[i].override_until_ms);

                if has_rider {
                    self.mascots[i].away_idle_ticks = 0;
                } else if let Some(target) = self.mascots[i].return_target_cx {
                    if !has_non_walk_clip {
                        let rem = target - self.mascots[i].cx;
                        if rem.abs() <= 3.0 * s {
                            self.mascots[i].cx = target;
                            self.mascots[i].return_target_cx = None;
                            self.yield_home(i);
                            self.mascots[i].away_idle_ticks = 0;
                            if self.mascots[i].override_pose == Some("walk") {
                                self.mascots[i].override_pose = None;
                                self.mascots[i].override_until_ms = 0.0;
                            }
                            self.mascots[i].dir_left = false;
                        } else {
                            let dir = if rem > 0.0 { 1.0 } else { -1.0 };
                            let speed = (if rem.abs() > 480.0 * s {
                                4.4
                            } else if rem.abs() > 200.0 * s {
                                3.0
                            } else {
                                2.0
                            }) * s;
                            self.mascots[i].cx =
                                (self.mascots[i].cx + dir * speed.min(rem.abs())).clamp(lo, hi);
                            self.mascots[i].patrol_dir = dir;
                            self.mascots[i].dir_left = dir < 0.0;
                            self.mascots[i].override_pose = Some("walk");
                            self.mascots[i].override_until_ms = now + 450.0;
                        }
                    }
                } else if !self.streaming
                    && !has_non_walk_clip
                    && dx.abs() > 56.0 * s
                    && self.mascots[i].override_pose != Some("walk")
                {
                    self.mascots[i].away_idle_ticks += 1;
                    if self.mascots[i].away_idle_ticks >= RETURN_IDLE_TICKS {
                        self.mascots[i].return_target_cx = Some(home);
                        self.mascots[i].away_idle_ticks = 0;
                    }
                } else if dx.abs() <= 56.0 * s {
                    self.mascots[i].away_idle_ticks = 0;
                }
            }

            // Patrol step during ambient Walk clip (never move while pinned under a rider!)
            if self.mascots[i].override_pose == Some("walk")
                && now < self.mascots[i].override_until_ms
                && self.mascots[i].return_target_cx.is_none()
                && !has_rider
                && is_free
            {
                let edge = self.roam_edge();
                let lo = edge.min(self.mascots[i].cx);
                if self.mascots[i].cx <= edge + 2. * s {
                    self.mascots[i].patrol_dir = 1.;
                }
                let hi = hi.min((self.work_w as f32 - 108. * s).max(lo));
                let step = 2.4 * s;
                let dir = self.mascots[i].patrol_dir;
                self.mascots[i].cx = (self.mascots[i].cx + dir * step).clamp(lo, hi);
                self.mascots[i].dir_left = dir < 0.0;
                if self.mascots[i].cx >= hi - 2.0 * s {
                    self.mascots[i].patrol_dir *= -1.0;
                }
            }
        }

        self.think();
        self.sync_stack();
    }
}

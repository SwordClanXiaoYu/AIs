// SPDX-License-Identifier: GPL-3.0-only
// Based on Obsidian Prism, Copyright (C) 2026 RMvdesi. See NOTICE and THIRD_PARTY_NOTICES.md.
// Modified by AIs on 2026-12-26: Rust/Win32 adaptation and additional mascot support.
//! Full lossless layer compositor, integer seam-carving squash/stretch,
//! directional habitat rim lighting, crisp nearest-neighbor rotation, and
//! prismatic coat shader — ported verbatim from RMvdesi/obsidian-prism (GPL-3.0).

pub use crate::atlas_data::Species;
use crate::atlas_data::{
    habitat_light_kind, habitat_prop_name, lookup_part, lookup_prop, lookup_sym, CHAR_EYE,
    CHAR_HASH, CHAR_SHADOW, FRAMES, HABITAT_MODES, PALETTES_ARGB, PIXELS, POSE_DSL_RAW,
};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::OnceLock;

pub const CANVAS_GRID_W: i32 = 34;
pub const CANVAS_GRID_H: i32 = 34;
pub const OX_GRID: i32 = 9;
pub const OY_GRID: i32 = 20;

pub const HAB_GRID_W: i32 = 24;
pub const HAB_GRID_H: i32 = 22;

const RIM_PALS: [(&str, [[u8; 3]; 4]); 6] = [
    (
        "default",
        [
            [164, 208, 255],
            [155, 114, 203],
            [37, 99, 235],
            [124, 58, 237],
        ],
    ),
    (
        "warm",
        [
            [255, 220, 176],
            [240, 163, 126],
            [194, 89, 52],
            [217, 119, 6],
        ],
    ),
    (
        "cobalt",
        [
            [148, 228, 255],
            [66, 133, 244],
            [29, 78, 216],
            [2, 132, 199],
        ],
    ),
    (
        "iris",
        [
            [221, 214, 254],
            [165, 138, 248],
            [91, 33, 182],
            [139, 92, 246],
        ],
    ),
    (
        "amber",
        [
            [253, 230, 138],
            [242, 184, 75],
            [180, 83, 9],
            [245, 158, 11],
        ],
    ),
    (
        "mono",
        [
            [236, 242, 248],
            [148, 163, 184],
            [51, 65, 85],
            [100, 116, 139],
        ],
    ),
];

pub const CHROMA_RGB: [[u8; 3]; 5] = [
    [0x42, 0x85, 0xF4],
    [0x9B, 0x72, 0xCB],
    [0xEA, 0x43, 0x35],
    [0xFB, 0xBC, 0x04],
    [0x5C, 0xC6, 0xFC],
];

impl Species {
    pub fn camp(self) -> &'static str {
        match self {
            Species::Clawd => "claude",
            Species::Cat => "gemini",
            Species::Dragon => "gpt",
            Species::Whale => "deepseek",
            Species::Buddy => "workbuddy",
            Species::Fish => "fish",
        }
    }

    /// Approximate crown before the first frame. Rendered stacks use actual silhouettes.
    pub fn mount_step_logical(self) -> f32 {
        match self {
            Species::Whale | Species::Fish => 21.0,
            Species::Buddy => 33.0,
            Species::Cat | Species::Dragon | Species::Clawd => 24.0,
        }
    }

    pub fn is_feline_rig(self) -> bool {
        matches!(self, Species::Cat | Species::Dragon | Species::Whale)
    }

    pub fn palette_idx(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub ox: i32,
    pub oy: i32,
    pub w: usize,
    pub h: usize,
    pub grounded: bool,
    pub rigid: bool,
    pub is_sym: bool,
    pub data: LayerPixels,
}

#[derive(Clone, Debug)]
pub enum LayerPixels {
    Ref(u32), // start offset in atlas_data::PIXELS
    Owned(Vec<u8>),
}

impl Layer {
    fn from_frame_id(id: u16) -> Self {
        let f = &FRAMES[id as usize];
        Self {
            ox: f.ox as i32,
            oy: f.oy as i32,
            w: f.w as usize,
            h: f.h as usize,
            grounded: f.grounded,
            rigid: f.rigid,
            is_sym: f.is_sym,
            data: LayerPixels::Ref(f.start),
        }
    }

    #[inline]
    fn get(&self, x: usize, y: usize) -> u8 {
        let idx = y * self.w + x;
        match &self.data {
            LayerPixels::Ref(start) => PIXELS[(*start as usize) + idx],
            LayerPixels::Owned(v) => v[idx],
        }
    }

    fn shifted(&self, dx: i32, dy: i32) -> Self {
        if dx == 0 && dy == 0 {
            return self.clone();
        }
        let mut c = self.clone();
        c.ox += dx;
        c.oy += dy;
        c
    }
}

#[derive(Clone, Copy, Debug)]
pub enum PartVal {
    None,
    Name(&'static str),
    Frame(u16, i32, i32), // frame id + (dx, dy)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ClipOpts<'a> {
    pub clip_tick: i64,
    pub sym: Option<&'static str>,
    pub blink_stage: Option<&'a str>,
    pub breath: bool,
    pub ear_twitch: Option<char>, // 'L' | 'R'
    pub claw_snap: Option<char>,  // 'L' | 'R'
    pub clip_param: Option<i32>,
    pub reduced: bool,
    pub eye_scan: i32,
    pub no_shadow: bool,
    pub dir_left: bool,
}

struct PoseSlots {
    back_prop: PartVal,
    shadow: PartVal,
    body: PartVal,
    eyes: PartVal,
    legs: PartVal,
    mouth: PartVal,
    prop1: PartVal,
    prop2: PartVal,
    extra_sym: PartVal,
    sink: i32,
    claw_l: PartVal,
    claw_r: PartVal,
    ears: PartVal,
    paws: PartVal,
    tail: PartVal,
}

impl PoseSlots {
    fn set_key(&mut self, key: &'static str, val: PartVal) {
        match key {
            "backProp" => self.back_prop = val,
            "shadow" => self.shadow = val,
            "body" => self.body = val,
            "eyes" => self.eyes = val,
            "legs" => self.legs = val,
            "mouth" => self.mouth = val,
            "prop1" => self.prop1 = val,
            "prop2" => self.prop2 = val,
            "clawL" => self.claw_l = val,
            "clawR" => self.claw_r = val,
            "ears" => self.ears = val,
            "paws" => self.paws = val,
            "tail" => self.tail = val,
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
enum DslMode {
    Fixed,
    Range(i64, i64),
    FrameMod,
    ClipMod,
    Phase4,
    Mod3,
    Loop,
}

#[derive(Clone, Debug)]
struct DslRule {
    scope: char, // '\0' | 'C' | 'K' | 'S' | 'W' | 'N'
    prop: &'static str,
    mode: DslMode,
    vals: Vec<Option<&'static str>>,
}

fn dsl_prop_name(k: &str) -> &'static str {
    match k {
        "0" => "backProp",
        "sh" => "shadow",
        "b" => "body",
        "e" => "eyes",
        "l" => "legs",
        "L" => "clawL",
        "R" => "clawR",
        "a" => "ears",
        "w" => "paws",
        "t" => "tail",
        "m" => "mouth",
        "1" => "prop1",
        "2" => "prop2",
        "y" => "extraSym",
        "Y" => "forceSym",
        "z" => "sink",
        _ => "",
    }
}

fn parse_dsl() -> &'static HashMap<&'static str, Vec<DslRule>> {
    static DSL: OnceLock<HashMap<&'static str, Vec<DslRule>>> = OnceLock::new();
    DSL.get_or_init(|| {
        let mut map = HashMap::new();
        for seg in POSE_DSL_RAW.split('|') {
            let Some(idx) = seg.find(':') else { continue };
            let pose = &seg[..idx];
            let mut rules = Vec::new();
            for kv in seg[idx + 1..].split(',') {
                let (scope, rest) = if kv.as_bytes().get(1) == Some(&b':') {
                    (kv.chars().next().unwrap_or('\0'), &kv[2..])
                } else {
                    ('\0', kv)
                };
                let Some(eq) = rest.find('=') else { continue };
                let prop = dsl_prop_name(&rest[..eq]);
                let raw_v = &rest[eq + 1..];
                if raw_v == "~" {
                    rules.push(DslRule {
                        scope,
                        prop,
                        mode: DslMode::Fixed,
                        vals: vec![None],
                    });
                    continue;
                }
                if let Some(t_idx) = raw_v.rfind('~') {
                    let m_str = &raw_v[t_idx + 1..];
                    let parts: Vec<Option<&'static str>> = raw_v[..t_idx]
                        .split('/')
                        .map(|x| if x == "~" { None } else { Some(x) })
                        .collect();
                    let mode = if let Some(di) = m_str.find('-') {
                        let a: i64 = m_str[..di].parse().unwrap_or(0);
                        let b: i64 = if m_str[di + 1..].is_empty() {
                            1_000_000_000
                        } else {
                            m_str[di + 1..].parse().unwrap_or(1_000_000_000)
                        };
                        DslMode::Range(a, b)
                    } else {
                        match m_str {
                            "f" => DslMode::FrameMod,
                            "c" => DslMode::ClipMod,
                            "4" => DslMode::Phase4,
                            "3" => DslMode::Mod3,
                            "l" => DslMode::Loop,
                            _ => DslMode::Fixed,
                        }
                    };
                    rules.push(DslRule {
                        scope,
                        prop,
                        mode,
                        vals: parts,
                    });
                } else {
                    rules.push(DslRule {
                        scope,
                        prop,
                        mode: DslMode::Fixed,
                        vals: vec![Some(raw_v)],
                    });
                }
            }
            map.insert(pose, rules);
        }
        map
    })
}

fn pick_plant_stage(is_feline: bool, lt: i64) -> &'static str {
    if lt < 5 {
        "seed"
    } else if lt < 9 {
        "p1"
    } else if lt < 13 {
        "p2"
    } else if lt < 17 {
        "p3"
    } else if lt < 23 {
        "p4"
    } else if is_feline {
        if lt < 27 {
            "wilt1"
        } else {
            "wilt2"
        }
    } else if lt < 27 {
        "wilt1"
    } else if lt < 31 {
        "wilt2"
    } else {
        "wilt3"
    }
}

fn resolve_layer(species: Species, part: &str, val: PartVal) -> Option<Layer> {
    match val {
        PartVal::None => None,
        PartVal::Frame(id, dx, dy) => Some(Layer::from_frame_id(id).shifted(dx, dy)),
        PartVal::Name(name) => {
            if name.is_empty() {
                return None;
            }
            let id = match part {
                "prop" => lookup_prop(name),
                "sym" => lookup_sym(name).or_else(|| lookup_prop(name)),
                _ => lookup_part(species, part, name),
            }?;
            Some(Layer::from_frame_id(id))
        }
    }
}

pub fn build_clip_layers(
    species: Species,
    pose_key: &str,
    tick_idx: u64,
    opts: ClipOpts<'_>,
) -> Vec<Layer> {
    if pose_key == "yawnStretch" {
        let lt = opts.clip_tick;
        let first = lt < 10;
        let mut next = opts;
        next.clip_tick = if first { lt } else { lt - 10 };
        return build_clip_layers(
            species,
            if first { "yawn" } else { "stretch" },
            tick_idx,
            next,
        );
    }

    // The new companions share the original action, prop and symbol timelines.
    let friend = matches!(species, Species::Fish | Species::Buddy).then_some(species);
    let species = match species {
        Species::Fish => Species::Whale,
        Species::Buddy => Species::Clawd,
        _ => species,
    };
    let is_cat = species == Species::Cat;
    let is_dragon = species == Species::Dragon;
    let is_whale = species == Species::Whale;
    let is_feline = species.is_feline_rig();
    let frame_mod = (tick_idx % 2) as usize;
    let phase4 = (tick_idx % 4) as usize;
    let lt = opts.clip_tick.max(0);
    let clip_mod = (lt % 2) as usize;
    let blink_stage = opts.blink_stage;

    let default_tail = ["up", "sway", "curl", "up"][phase4];
    let sym_val = match opts.sym {
        Some(s) if !s.is_empty() => PartVal::Name(s),
        _ => PartVal::None,
    };

    let mut s = PoseSlots {
        back_prop: PartVal::None,
        shadow: if opts.no_shadow {
            PartVal::None
        } else {
            PartVal::Name("w12")
        },
        body: PartVal::Name("stand"),
        eyes: match opts.eye_scan {
            -1 => PartVal::Name("openL"),
            1 => PartVal::Name("openR"),
            _ => PartVal::Name("open"),
        },
        legs: if is_whale {
            PartVal::None
        } else {
            PartVal::Name("stand")
        },
        mouth: PartVal::None,
        prop1: PartVal::None,
        prop2: PartVal::None,
        extra_sym: sym_val,
        sink: 0,
        claw_l: if is_feline {
            PartVal::None
        } else {
            PartVal::Name("stub")
        },
        claw_r: if is_feline {
            PartVal::None
        } else {
            PartVal::Name("stub")
        },
        ears: if is_feline {
            PartVal::Name("stand")
        } else {
            PartVal::None
        },
        paws: if is_feline {
            PartVal::Name("none")
        } else {
            PartVal::None
        },
        tail: if is_feline {
            PartVal::Name(default_tail)
        } else {
            PartVal::None
        },
    };

    let apply_loaf = |slots: &mut PoseSlots| {
        if !is_cat && !is_whale {
            return;
        }
        slots.shadow = PartVal::Name("w14");
        slots.ears = PartVal::Name("loaf");
        slots.body = PartVal::Name("loaf");
        slots.legs = PartVal::None;
        if is_whale {
            slots.paws = PartVal::Name("tuck");
        }
        slots.eyes = PartVal::Name("loafShut");
        slots.tail = PartVal::Name(
            if pose_key == "sleep" || is_whale || (tick_idx / 4) % 2 == 1 {
                "loaf"
            } else {
                "curl"
            },
        );
    };

    match pose_key {
        "idle" => {}
        "nuzzle" => {
            s.eyes = PartVal::Name("happy");
            s.shadow = PartVal::None;
        }
        "squash" => {
            s.shadow = PartVal::Name("w14");
            s.body = PartVal::Name("squash");
            s.legs = if is_whale {
                PartVal::None
            } else {
                PartVal::Name("crouch")
            };
            if is_feline {
                s.ears = PartVal::Name("nod");
                s.eyes = PartVal::Name("half");
                if is_whale {
                    s.paws = PartVal::Name("tuck");
                }
            } else if let Some(id) = lookup_part(species, "eyes", "squint") {
                s.eyes = PartVal::Frame(id, 0, 1);
            }
        }
        "loaf" => apply_loaf(&mut s),
        "sleep" => {
            if is_cat || is_whale {
                apply_loaf(&mut s);
            } else if is_dragon {
                s.shadow = PartVal::Name("w14");
                s.body = PartVal::Name("squash");
                s.ears = PartVal::Name("loaf");
                s.eyes = PartVal::Name("shut");
                s.legs = PartVal::Name("tuck");
                s.paws = PartVal::Name("tuck");
                s.tail = PartVal::Name("curl");
            } else {
                s.body = PartVal::Name("squash");
                s.eyes = PartVal::Name("shut");
                s.legs = PartVal::Name("tuck");
            }
        }
        "walk" => {
            let b = ((tick_idx / 2) % 4) as usize;
            if is_whale {
                s.legs = PartVal::None;
                if b.is_multiple_of(2) {
                    s.sink = -1;
                }
                s.body = PartVal::Name(if opts.dir_left { "turnL" } else { "turnR" });
                s.paws = PartVal::Name(if b < 2 { "flap" } else { "none" });
                s.tail = PartVal::Name(if b < 2 { "puff" } else { "sway" });
            } else {
                s.legs = PartVal::Name(["walkA", "stand", "walkB", "stand"][b]);
                if b.is_multiple_of(2) {
                    s.sink = 1;
                }
                if is_cat {
                    s.tail = PartVal::Name(if b < 2 { "up" } else { "sway" });
                } else if is_dragon {
                    s.body = PartVal::Name(if opts.dir_left { "turnL" } else { "turnR" });
                    s.paws = PartVal::Name(if b.is_multiple_of(2) { "cheer" } else { "none" });
                    s.tail = PartVal::Name(if b < 2 { "up" } else { "sway" });
                } else {
                    s.body = PartVal::Name(if opts.dir_left { "turnL" } else { "turnR" });
                }
            }
        }
        "plant" => {
            s.legs = PartVal::Name(if lt < 8 { "crouch" } else { "stand" });
            if is_feline {
                s.ears = PartVal::Name("nod");
                s.body = PartVal::Name(if lt < 8 { "squash" } else { "stand" });
                s.eyes = PartVal::Name(if (16..=24).contains(&lt) {
                    "happy"
                } else {
                    "open"
                });
                s.prop1 = PartVal::Name(pick_plant_stage(true, lt));
                s.prop2 = if (17..21).contains(&lt) {
                    PartVal::Name("d1")
                } else {
                    PartVal::None
                };
            } else {
                s.body = PartVal::Name(if lt < 8 { "squash2" } else { "stand" });
                s.claw_r = PartVal::Name(if lt < 8 { "low" } else { "stub" });
                s.eyes = if lt < 8 {
                    lookup_part(species, "eyes", "open")
                        .map(|id| PartVal::Frame(id, 0, 3))
                        .unwrap_or(PartVal::Name("open"))
                } else if (16..=24).contains(&lt) {
                    PartVal::Name("happy")
                } else if lt > 24 {
                    PartVal::Name("half")
                } else {
                    PartVal::Name("open")
                };
                s.prop1 = PartVal::Name(pick_plant_stage(false, lt));
                s.prop2 = if (17..21).contains(&lt) {
                    PartVal::Name("d1")
                } else if (21..23).contains(&lt) {
                    PartVal::Name("d2")
                } else {
                    PartVal::None
                };
                s.extra_sym = if lt > 28 {
                    PartVal::Name("sweat")
                } else {
                    sym_val
                };
            }
        }
        "butterfly" => {
            let lp = (lt % 16) >= 8;
            let rest = (24..=30).contains(&lt);
            s.eyes = PartVal::Name(if rest {
                "happy"
            } else if lp {
                "openL"
            } else {
                "openR"
            });
            s.prop1 = PartVal::Name(if rest {
                "bfRest"
            } else if lp {
                if clip_mod != 0 {
                    "bfLeftUp"
                } else {
                    "bfLeftDn"
                }
            } else if clip_mod != 0 {
                "bfUp"
            } else {
                "bfDn"
            });
            s.extra_sym = if rest {
                PartVal::Name("spark")
            } else {
                sym_val
            };
            if is_feline {
                s.ears = PartVal::Name(if rest { "nod" } else { "stand" });
                s.tail = PartVal::Name(if clip_mod != 0 { "sway" } else { "puff" });
            } else {
                s.claw_r = PartVal::Name(if lt % 10 < 5 { "reach1" } else { "stub" });
            }
        }
        "onFire" => {
            let cool = lt >= 30;
            let fire_name = match (lt < 5, lt < 10, lt % 4) {
                (true, _, 0) => "fire10",
                (true, _, 1) => "fire11",
                (true, _, 2) => "fire12",
                (true, _, _) => "fire13",
                (false, true, 0) => "fire20",
                (false, true, 1) => "fire21",
                (false, true, 2) => "fire22",
                (false, true, _) => "fire23",
                (false, false, 0) => "fire30",
                (false, false, 1) => "fire31",
                (false, false, 2) => "fire32",
                _ => "fire33",
            };
            s.back_prop = if cool {
                PartVal::None
            } else {
                PartVal::Name(fire_name)
            };
            s.prop1 = PartVal::Name("mug");
            s.eyes = PartVal::Name("open");
            s.extra_sym = if cool {
                PartVal::Name("smoke")
            } else {
                PartVal::Name(["fireSpark0", "fireSpark1", "fireSpark2"][(lt % 3) as usize])
            };
        }
        "siren" => {
            let alt = ((lt / 6) % 2) == 1;
            let i = (lt % 4) as usize;
            s.body = PartVal::Name(if clip_mod != 0 { "squash" } else { "stand" });
            s.eyes = PartVal::Name("wide");
            s.prop1 = PartVal::Name(if alt {
                ["sirenLB", "sirenFB", "sirenRB", "sirenDimB"][i]
            } else {
                ["sirenL", "sirenF", "sirenR", "sirenDim"][i]
            });
            s.prop2 = match (alt, i) {
                (false, 0) => PartVal::Name("beamL"),
                (false, 1) => PartVal::Name("beamF"),
                (false, 2) => PartVal::Name("beamR"),
                (true, 0) => PartVal::Name("beamLB"),
                (true, 1) => PartVal::Name("beamFB"),
                (true, 2) => PartVal::Name("beamRB"),
                _ => PartVal::None,
            };
            s.extra_sym = PartVal::Name(if clip_mod != 0 { "bang" } else { "sweat" });
            if is_feline {
                s.ears = PartVal::Name("airplane");
            }
        }
        "lookNod" => {
            let at = opts.clip_param.unwrap_or(if is_feline { 9 } else { 5 }) as i64;
            let nod = lt >= at && lt < at + 2;
            s.body = PartVal::Name(if opts.dir_left { "turnL" } else { "turnR" });
            s.eyes = PartVal::Name(if nod {
                "happy"
            } else if opts.dir_left {
                "openL"
            } else {
                "openR"
            });
            if nod {
                s.sink = 1;
                s.legs = PartVal::Name("crouch");
            }
            s.extra_sym = match sym_val {
                PartVal::None if lt >= at + 2 && lt < at + 8 => {
                    PartVal::Name(if is_feline { "heart" } else { "note" })
                }
                other => other,
            };
        }
        "gaze" => {
            let up = opts.clip_param == Some(1);
            s.body = PartVal::Name(if opts.dir_left { "turnL" } else { "turnR" });
            s.eyes = PartVal::Name(if up {
                if opts.dir_left {
                    "upL"
                } else {
                    "upR"
                }
            } else if opts.dir_left {
                "openL"
            } else {
                "openR"
            });
            if (is_cat || is_dragon) && matches!(opts.ear_twitch, Some('L' | 'R')) {
                s.ears = PartVal::Name(if opts.ear_twitch == Some('L') {
                    "twitchL"
                } else {
                    "twitchR"
                });
            }
        }
        _ => {
            if let Some(rules) = parse_dsl().get(pose_key) {
                for r in rules {
                    let skip = match r.scope {
                        'C' => is_feline,
                        'K' => !is_feline,
                        'S' => !is_cat,
                        'W' => !is_whale,
                        'N' => is_whale,
                        _ => false,
                    };
                    if skip {
                        continue;
                    }
                    let picked: Option<&'static str> = match r.mode {
                        DslMode::Fixed => r.vals[0],
                        DslMode::Range(a, b) => {
                            let idx = if lt >= a && lt < b { 0 } else { 1 };
                            r.vals.get(idx).copied().flatten()
                        }
                        DslMode::FrameMod => {
                            let idx = if frame_mod != 0 { 0 } else { 1 };
                            r.vals.get(idx).copied().flatten()
                        }
                        DslMode::ClipMod => {
                            let idx = if clip_mod != 0 { 0 } else { 1 };
                            r.vals.get(idx).copied().flatten()
                        }
                        DslMode::Phase4 => r.vals.get(phase4).copied().flatten(),
                        DslMode::Mod3 => r.vals.get((tick_idx % 3) as usize).copied().flatten(),
                        DslMode::Loop => {
                            let idx = (lt as usize) % r.vals.len().max(1);
                            r.vals.get(idx).copied().flatten()
                        }
                    };
                    // Match JS `if (v === '') continue;`
                    if picked == Some("") {
                        continue;
                    }
                    if r.prop == "extraSym" {
                        if matches!(sym_val, PartVal::None) {
                            s.extra_sym = picked.map(PartVal::Name).unwrap_or(PartVal::None);
                        }
                    } else if r.prop == "forceSym" {
                        s.extra_sym = picked.map(PartVal::Name).unwrap_or(PartVal::None);
                    } else if r.prop == "sink" {
                        if let Some(sv) = picked {
                            s.sink = sv.parse().unwrap_or(0);
                        }
                    } else {
                        let pv = picked.map(PartVal::Name).unwrap_or(PartVal::None);
                        s.set_key(r.prop, pv);
                    }
                }
            }
        }
    }

    // Exact post-rules from dual-mascot-rig.js
    if is_feline
        && matches!(s.body, PartVal::Name("squash"))
        && matches!(s.ears, PartVal::Name("stand"))
    {
        s.ears = PartVal::Name("nod");
    }
    if is_dragon && matches!(pose_key, "happy" | "pet") {
        s.paws = PartVal::Name(if frame_mod != 0 { "up" } else { "cheer" });
    }
    if is_dragon && pose_key == "peek" {
        s.paws = PartVal::Name("tuck");
    }
    if is_whale && matches!(pose_key, "happy" | "pet") && matches!(s.prop1, PartVal::None) {
        s.prop1 = PartVal::Name(if frame_mod != 0 {
            "whaleSpout1"
        } else {
            "whaleSpout0"
        });
    }
    if is_whale && pose_key == "flat" {
        s.tail = PartVal::Name("loaf");
    }
    if is_feline && matches!(pose_key, "idle" | "lookNod" | "readAlong" | "gaze") {
        s.tail = PartVal::Name(if opts.reduced {
            "up"
        } else if (tick_idx / 3) % 2 == 1 {
            "sway"
        } else {
            "up"
        });
    }
    if pose_key == "idle" {
        if is_cat || is_dragon {
            if opts.ear_twitch == Some('L') {
                s.ears = PartVal::Name("twitchL");
            } else if opts.ear_twitch == Some('R') {
                s.ears = PartVal::Name("twitchR");
            }
            if is_dragon && opts.claw_snap.is_some() {
                s.paws = PartVal::Name("cheer");
            }
        } else if is_whale {
            if opts.ear_twitch.is_some() {
                s.tail = PartVal::Name("puff");
            }
            if opts.claw_snap.is_some() {
                s.paws = PartVal::Name("flap");
            }
        } else if opts.claw_snap == Some('L') {
            s.claw_l = PartVal::Name("open");
        } else if opts.claw_snap == Some('R') {
            s.claw_r = PartVal::Name("open");
        }
        if opts.breath {
            s.sink = 1;
            if !is_whale {
                s.legs = PartVal::Name("crouch");
            }
            if !matches!(s.shadow, PartVal::None) {
                s.shadow = PartVal::Name("w14");
            }
        }
    }
    if is_whale && s.sink > 0 {
        if matches!(s.body, PartVal::Name("stand")) {
            s.body = PartVal::Name("squash");
        }
        s.sink = 0;
    }

    let mut back_prop = resolve_layer(species, "prop", s.back_prop);
    let shadow = if opts.no_shadow && pose_key == "sleep" {
        None
    } else {
        resolve_layer(species, "shadow", s.shadow)
    };
    let legs = resolve_layer(species, "legs", s.legs);
    let body = resolve_layer(species, "body", s.body);
    let mouth = resolve_layer(species, "mouth", s.mouth);
    let mut eyes = resolve_layer(species, "eyes", s.eyes);
    let prop1 = resolve_layer(species, "prop", s.prop1);
    let prop2 = resolve_layer(species, "prop", s.prop2);
    let extra_sym = resolve_layer(species, "sym", s.extra_sym);

    // Exact blink replacement on blinkable poses
    if let Some(bs) = blink_stage {
        if matches!(pose_key, "idle" | "walk" | "lookNod" | "readAlong" | "gaze") {
            let eye_dx = match s.eyes {
                PartVal::Name("open") => Some(0),
                PartVal::Name("openL") => Some(-1),
                PartVal::Name("openR") => Some(1),
                _ => None,
            };
            if let Some(dx) = eye_dx {
                let target_name = if bs == "half" { "half" } else { "blink" };
                if let Some(id) = lookup_part(species, "eyes", target_name) {
                    eyes = Some(Layer::from_frame_id(id).shifted(dx, 0));
                }
            }
        }
    }

    let sh = |opt: Option<Layer>| opt.map(|l| l.shifted(0, s.sink));
    let mut out = Vec::with_capacity(14);
    if let Some(sp) = friend {
        let mut body = crate::friends::body(sp, pose_key, tick_idx, opts);
        if sp == Species::Fish && pose_key == "drift" {
            // Invert only the swimming silhouette, never the ground or bubbles.
            if let LayerPixels::Owned(ref mut pixels) = body.data {
                for row in 0..4 {
                    for x in 0..body.w {
                        pixels.swap((row + 4) * body.w + x, (12 - row) * body.w + x);
                    }
                }
            }
            let bubble = resolve_layer(
                species,
                "sym",
                PartVal::Name(if tick_idx % 8 < 4 {
                    "sleepBubble0"
                } else {
                    "sleepBubble1"
                }),
            );
            out.extend([shadow, Some(body), bubble].into_iter().flatten());
            return out;
        }
        let prop1 = if sp == Species::Fish && pose_key == "happy" {
            None
        } else {
            prop1
        };

        out.extend(
            [
                back_prop.take(),
                shadow,
                Some(body),
                prop1,
                prop2,
                extra_sym,
            ]
            .into_iter()
            .flatten(),
        );
        return out;
    }
    if !is_feline {
        let mut claw_l = resolve_layer(species, "clawL", s.claw_l);
        let mut claw_r = resolve_layer(species, "clawR", s.claw_r);
        if matches!(s.body, PartVal::Name("squash")) {
            if matches!(s.claw_l, PartVal::Name("up")) {
                claw_l = claw_l.map(|l| l.shifted(0, 2));
            }
            if matches!(s.claw_r, PartVal::Name("up")) {
                claw_r = claw_r.map(|l| l.shifted(0, 2));
            }
        }
        for l in [
            back_prop.take(),
            shadow,
            legs,
            sh(body),
            sh(mouth),
            sh(eyes),
            sh(claw_l),
            sh(claw_r),
            prop1,
            prop2,
            extra_sym,
        ]
        .into_iter()
        .flatten()
        {
            out.push(l);
        }
    } else {
        let ears = resolve_layer(species, "ears", s.ears);
        let paws = resolve_layer(species, "paws", s.paws);
        let tail = resolve_layer(species, "tail", s.tail);
        for l in [
            back_prop.take(),
            shadow,
            sh(tail),
            legs,
            sh(body),
            sh(mouth),
            sh(ears),
            sh(eyes),
            sh(paws),
            prop1,
            prop2,
            extra_sym,
        ]
        .into_iter()
        .flatten()
        {
            out.push(l);
        }
    }
    out
}

// ── Exact integer seam-carving squashLayersToGrid ──

fn pick_seams(lines: &[String], count: usize, remove: bool, protect_tail: usize) -> Vec<bool> {
    let n = lines.len();
    let mut chosen = vec![false; n];
    if count == 0 || n < 3 {
        return chosen;
    }
    let center = (n - 1) as f32 / 2.0;
    let mut cand: Vec<(usize, f32, bool)> = Vec::with_capacity(n);
    for (i, line) in lines.iter().enumerate() {
        let blank = line.bytes().all(|b| b == 0);
        let pure = !blank && line.bytes().all(|b| b == 0 || b == CHAR_HASH);
        let same = (i > 0 && &lines[i - 1] == line) || (i + 1 < n && &lines[i + 1] == line);
        let mut score = (i as f32 - center).abs()
            + if pure {
                0.0
            } else if same {
                2.0
            } else {
                20.0
            };
        if blank {
            score += 40.0;
        }
        if protect_tail > 0 && i >= n.saturating_sub(protect_tail) {
            score += 30.0;
        }
        if i == 0 || i == n - 1 {
            score += 8.0;
        }
        cand.push((i, score, pure));
    }
    cand.sort_by(|a, b| {
        a.1.partial_cmp(&b.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    let limit = count.min(n - 2);
    let mut picked = 0usize;
    for &(i, _, pure) in &cand {
        if picked >= limit {
            break;
        }
        if remove && !pure {
            let ok_prev = i > 0 && !chosen[i - 1] && lines[i - 1] == lines[i];
            let ok_next = i + 1 < n && !chosen[i + 1] && lines[i + 1] == lines[i];
            if !ok_prev && !ok_next {
                continue;
            }
        }
        chosen[i] = true;
        picked += 1;
    }
    for &(i, _, _) in &cand {
        if picked >= limit {
            break;
        }
        if !chosen[i] {
            chosen[i] = true;
            picked += 1;
        }
    }
    chosen
}

fn build_seam_map(n: usize, remove_set: &[bool], dup_set: &[bool]) -> Vec<usize> {
    let mut map = Vec::with_capacity(n + 4);
    for i in 0..n {
        if remove_set[i] {
            continue;
        }
        map.push(i);
        if dup_set[i] {
            map.push(i);
        }
    }
    map
}

struct Squashed<X, Y> {
    layer: Layer,
    x: X,
    y: Y,
}

fn squash_layers_to_grid(
    body_layers: &[Layer],
    sq_w: i32,
    sq_h: i32,
) -> Option<Squashed<impl Fn(i32) -> i32, impl Fn(i32) -> i32>> {
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    for part in body_layers {
        for ry in 0..part.h {
            for rx in 0..part.w {
                if part.get(rx, ry) != 0 {
                    let gx = part.ox + rx as i32;
                    let gy = part.oy + ry as i32;
                    min_x = min_x.min(gx);
                    max_x = max_x.max(gx);
                    min_y = min_y.min(gy);
                    max_y = max_y.max(gy);
                }
            }
        }
    }
    if min_x == i32::MAX {
        return None;
    }
    let w = (max_x - min_x + 1) as usize;
    let h = (max_y - min_y + 1) as usize;
    let mut g = vec![0u8; w * h];
    for part in body_layers {
        for ry in 0..part.h {
            for rx in 0..part.w {
                let c = part.get(rx, ry);
                if c != 0 {
                    let gx = (part.ox + rx as i32 - min_x) as usize;
                    let gy = (part.oy + ry as i32 - min_y) as usize;
                    g[gy * w + gx] = c;
                }
            }
        }
    }

    let rows_sig: Vec<String> = (0..h)
        .map(|y| unsafe {
            String::from_utf8_unchecked(g[y * w..(y + 1) * w].iter().map(|&b| b + 32).collect())
        })
        .collect();
    let cols_sig: Vec<String> = (0..w)
        .map(|x| {
            let v: Vec<u8> = (0..h).map(|y| g[y * w + x] + 32).collect();
            unsafe { String::from_utf8_unchecked(v) }
        })
        .collect();

    let dw = sq_w.max(-(w as i32 - 2));
    let dh = sq_h.max(-(h as i32 - 2));
    let col_pick = pick_seams(&cols_sig, dw.unsigned_abs() as usize, dw < 0, 0);
    let mut row_pick = pick_seams(&rows_sig, dh.unsigned_abs() as usize, dh < 0, 2);
    // Keep a visible eye row even when a deep impact removes most of the face.
    if dh < 0 {
        let eyes = |y: usize| g[y * w..(y + 1) * w].contains(&CHAR_EYE);
        if !(0..h).any(|y| eyes(y) && !row_pick[y]) {
            if let Some(y) = (0..h).rev().find(|&y| eyes(y)) {
                row_pick[y] = false;
                if let Some(other) = (0..h.saturating_sub(2))
                    .rev()
                    .find(|&i| !eyes(i) && !row_pick[i])
                {
                    row_pick[other] = true;
                }
            }
        }
    }
    let empty_w = vec![false; w];
    let empty_h = vec![false; h];
    let col_map = build_seam_map(
        w,
        if dw < 0 { &col_pick } else { &empty_w },
        if dw > 0 { &col_pick } else { &empty_w },
    );
    let row_map = build_seam_map(
        h,
        if dh < 0 { &row_pick } else { &empty_h },
        if dh > 0 { &row_pick } else { &empty_h },
    );

    let new_w = col_map.len();
    let new_h = row_map.len();
    let left = min_x + ((w as i32 - new_w as i32) as f32 / 2.0).round() as i32;
    let top = min_y + (h as i32 - new_h as i32);

    let mut out_px = vec![0u8; new_w * new_h];
    for (ny, &ry) in row_map.iter().enumerate() {
        for (nx, &cx) in col_map.iter().enumerate() {
            out_px[ny * new_w + nx] = g[ry * w + cx];
        }
    }

    let row_map_c = row_map;
    let col_map_c = col_map;
    let shift_x = move |x: i32| -> i32 {
        let src = (x - min_x).clamp(0, w as i32 - 1) as usize;
        let t = (src..w)
            .find_map(|s| col_map_c.iter().position(|&v| v == s))
            .unwrap_or(col_map_c.len()) as i32;
        left + t - (min_x + src as i32)
    };
    let shift_y = move |y: i32| -> i32 {
        if y > min_y + h as i32 - 1 {
            return 0;
        }
        let src = (y - min_y).max(0) as usize;
        let t = (src..h)
            .find_map(|s| row_map_c.iter().position(|&v| v == s))
            .unwrap_or(row_map_c.len()) as i32;
        top + t - (min_y + src as i32)
    };

    Some(Squashed {
        layer: Layer {
            ox: left,
            oy: top,
            w: new_w,
            h: new_h,
            grounded: false,
            rigid: false,
            is_sym: false,
            data: LayerPixels::Owned(out_px),
        },
        x: shift_x,
        y: shift_y,
    })
}

// ── Prismatic Coat Shader (exact evalChromaColorAt) ──

pub fn eval_chroma_color(gx: i32, gy: i32, phase: f32, is_shadow: bool) -> u32 {
    let raw = ((gx + gy) as f32 * 0.068 - phase).rem_euclid(1.0);
    let u = raw * CHROMA_RGB.len() as f32;
    let i0 = (u.floor() as usize) % CHROMA_RGB.len();
    let i1 = (i0 + 1) % CHROMA_RGB.len();
    let t = u - u.floor();
    let s = t * t * (3.0 - 2.0 * t);
    let c0 = CHROMA_RGB[i0];
    let c1 = CHROMA_RGB[i1];
    let mut r = c0[0] as f32 + (c1[0] as f32 - c0[0] as f32) * s;
    let mut g = c0[1] as f32 + (c1[1] as f32 - c0[1] as f32) * s;
    let mut b = c0[2] as f32 + (c1[2] as f32 - c0[2] as f32) * s;
    if is_shadow {
        r = r * 0.68 + 18.0 * 0.14;
        g = g * 0.68 + 22.0 * 0.14;
        b = b * 0.72 + 40.0 * 0.14;
    }
    0xFF00_0000
        | ((r.round().clamp(0.0, 255.0) as u32) << 16)
        | ((g.round().clamp(0.0, 255.0) as u32) << 8)
        | (b.round().clamp(0.0, 255.0) as u32)
}

#[inline]
pub fn premultiply(argb: u32) -> u32 {
    let a = (argb >> 24) & 0xFF;
    let r = (((argb >> 16) & 0xFF) * a) / 255;
    let g = (((argb >> 8) & 0xFF) * a) / 255;
    let b = ((argb & 0xFF) * a) / 255;
    (a << 24) | (r << 16) | (g << 8) | b
}

#[inline]
fn blend_premul(dst: u32, src: u32) -> u32 {
    let sa = (src >> 24) & 0xFF;
    if sa == 255 {
        return src;
    }
    if sa == 0 {
        return dst;
    }
    let inv = 255 - sa;
    let a = sa + (((dst >> 24) & 0xFF) * inv) / 255;
    let r = ((src >> 16) & 0xFF) + (((dst >> 16) & 0xFF) * inv) / 255;
    let g = ((src >> 8) & 0xFF) + (((dst >> 8) & 0xFF) * inv) / 255;
    let b = (src & 0xFF) + ((dst & 0xFF) * inv) / 255;
    (a.min(255) << 24) | (r.min(255) << 16) | (g.min(255) << 8) | b.min(255)
}

#[inline]
fn blend_source_atop_rgb(dst_premul: u32, rgb: [u8; 3], alpha: f32) -> u32 {
    let da = (dst_premul >> 24) & 0xFF;
    if da == 0 || alpha <= 0.001 {
        return dst_premul;
    }
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    let da_f = da as f32 / 255.0;
    let dr = ((dst_premul >> 16) & 0xFF) as f32;
    let dg = ((dst_premul >> 8) & 0xFF) as f32;
    let db = (dst_premul & 0xFF) as f32;
    let nr = (dr * inv + rgb[0] as f32 * da_f * a)
        .round()
        .clamp(0.0, 255.0) as u32;
    let ng = (dg * inv + rgb[1] as f32 * da_f * a)
        .round()
        .clamp(0.0, 255.0) as u32;
    let nb = (db * inv + rgb[2] as f32 * da_f * a)
        .round()
        .clamp(0.0, 255.0) as u32;
    (da << 24) | (nr << 16) | (ng << 8) | nb
}

#[inline]
fn rim_pal(key: &str) -> [[u8; 3]; 4] {
    for &(k, p) in &RIM_PALS {
        if k == key {
            return p;
        }
    }
    RIM_PALS[0].1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HabLight {
    pub lv: i32,
    pub dir: i32, // -2..=2
    pub warm: bool,
}

impl HabLight {
    pub const NONE: Self = Self {
        lv: 0,
        dir: 0,
        warm: true,
    };
}

/// Evaluate directional rim light from right-corner habitat prop onto mascot (exact evalActorHabLight).
pub fn eval_actor_hab_light(
    mode: &str,
    mascot_cx: f32,
    foot_y: f32,
    stage_w: f32,
    px: i32,
) -> HabLight {
    let Some(lk) = habitat_light_kind(mode) else {
        return HabLight::NONE;
    };
    let s = px as f32 / 3.0;
    let prop_cx = (stage_w - 40.0 * s).max(24.0 * s);
    let dx = (mascot_cx - prop_cx) / s;
    let fy = foot_y / s;
    let dist = (1.0 - dx.abs() / 240.0).max(0.0);
    let vert = (1.0 - fy.abs() / 56.0).max(0.0);
    let strength = dist * (0.45 + 0.55 * dist) * vert;
    let lv = (strength * 10.0).round() as i32;
    let dir = if lv > 0 && dx.abs() > 24.0 {
        let m = (dx.abs() / 42.0).round().clamp(1.0, 2.0) as i32;
        if dx < 0.0 {
            m
        } else {
            -m
        }
    } else {
        0
    };
    HabLight {
        lv,
        dir,
        warm: lk == "warm",
    }
}

pub struct RenderOpts {
    pub mirror: bool,
    pub ty_grid: i32,
    pub sq_w: i32,
    pub sq_h: i32,
    pub roll: bool,
    pub rot_deg: f32,
    pub chroma: bool,
    pub chroma_phase: f32,
    pub ear_spark_phase: i32, // -1 = off
    pub hab_light: HabLight,
    pub clip_feet_below: bool, // keep shadow neatly tucked at taskbar edge
}

/// Rasterize a mascot's layer stack into a tiny premultiplied ARGB pixel buffer (`buf_w × buf_h`).
/// Zero anti-aliasing, exact integer cell size `px`, exact nearest-neighbor rotation.
pub fn render_mascot_buffer(
    buf: &mut [u32],
    tmp: &mut [u32],
    (buf_w, buf_h): (i32, i32),
    px: i32,
    species: Species,
    layers: &[Layer],
    opts: &RenderOpts,
) {
    buf.fill(0);
    let mut custom;
    let pal = if matches!(species, Species::Fish | Species::Buddy) {
        custom = PALETTES_ARGB[Species::Clawd.palette_idx()];
        for (index, c) in [
            (CHAR_EYE as usize, b'd'),
            (1, b'l'),
            (21, b'w'),
            (22, b'g'),
            (25, b'h'),
        ] {
            custom[index - 1] = crate::friends::color(c, species == Species::Fish);
        }
        &custom
    } else {
        &PALETTES_ARGB[species.palette_idx()]
    };

    let mut grounded = Vec::new();
    let mut body_ls = Vec::new();
    let mut rigid_ls = Vec::new();
    for l in layers {
        if l.grounded {
            // A floor shadow belongs to the last visible row of the work area.
            let overhang = (l.oy + l.h as i32 - 10).max(0);
            grounded.push(l.shifted(0, -overhang));
        } else if l.rigid {
            rigid_ls.push(l.clone());
        } else {
            body_ls.push(l.clone());
        }
    }

    let elastic: Vec<Layer> = if (opts.sq_w != 0 || opts.sq_h != 0) && !body_ls.is_empty() {
        if let Some(Squashed {
            layer: sq_l,
            x: sx,
            y: sy,
        }) = squash_layers_to_grid(&body_ls, opts.sq_w, opts.sq_h)
        {
            let mut v = Vec::with_capacity(1 + rigid_ls.len());
            v.push(sq_l);
            for r in &rigid_ls {
                let w = r.w.max(1) as i32;
                let dx = ((sx(r.ox) + sx(r.ox + w - 1)) as f32 / 2.0).round() as i32;
                let dy = sy(r.oy + r.h as i32 - 1);
                v.push(r.shifted(dx, dy));
            }
            v
        } else {
            [body_ls, rigid_ls].concat()
        }
    } else {
        [body_ls, rigid_ls].concat()
    };

    let anchor_x = (OX_GRID + 8) * px;
    let anchor_y = (OY_GRID + 10) * px;

    let paint_cell = |target: &mut [u32], gx: i32, gy: i32, col_premul: u32| {
        let sx = (OX_GRID + gx) * px;
        let sy = (OY_GRID + gy) * px;
        for dy in 0..px {
            let y = sy + dy;
            if y < 0 || y >= buf_h || (opts.clip_feet_below && y >= anchor_y) {
                continue;
            }
            let row_off = (y * buf_w) as usize;
            for dx in 0..px {
                let x = sx + dx;
                if x >= 0 && x < buf_w {
                    let idx = row_off + x as usize;
                    target[idx] = blend_premul(target[idx], col_premul);
                }
            }
        }
    };

    let draw_layer_set = |target: &mut [u32],
                          ls: &[Layer],
                          flip_x: bool,
                          ty_g: i32,
                          apply_chroma: bool| {
        for part in ls {
            for ry in 0..part.h {
                for rx in 0..part.w {
                    let c_idx = part.get(rx, ry);
                    if c_idx == 0 {
                        continue;
                    }
                    let gx_raw = part.ox + rx as i32;
                    let gy_raw = part.oy + ry as i32;
                    let argb = if apply_chroma && (c_idx == CHAR_HASH || c_idx == CHAR_SHADOW) {
                        eval_chroma_color(gx_raw, gy_raw, opts.chroma_phase, c_idx == CHAR_SHADOW)
                    } else {
                        pal[(c_idx - 1) as usize]
                    };
                    if argb == 0 {
                        continue;
                    }
                    let gx = if flip_x { 15 - gx_raw } else { gx_raw };
                    paint_cell(target, gx, gy_raw + ty_g, premultiply(argb));
                }
            }
        }
    };

    // 1. Grounded shadow (flips horizontally, stays pinned on ground)
    if !grounded.is_empty() {
        draw_layer_set(buf, &grounded, opts.mirror, 0, false);
    }

    // 2. Render elastic + props + sym onto tmp (if rotating) or directly onto buf
    let need_rot = opts.rot_deg.abs() >= 0.05;
    let target: &mut [u32] = if need_rot {
        tmp.fill(0);
        tmp
    } else {
        buf
    };

    if opts.mirror {
        let (sym_ls, flip_ls): (Vec<Layer>, Vec<Layer>) =
            elastic.into_iter().partition(|l| l.is_sym);
        draw_layer_set(target, &flip_ls, true, opts.ty_grid, opts.chroma);
        if !sym_ls.is_empty() {
            // Exact rule: SYMS never mirror backwards — just shift horizontally around center
            let shifted_syms: Vec<Layer> = sym_ls
                .into_iter()
                .map(|mut s| {
                    s.ox = 16 - (s.ox + s.w.max(1) as i32);
                    s
                })
                .collect();
            draw_layer_set(target, &shifted_syms, false, opts.ty_grid, false);
        }
    } else {
        draw_layer_set(target, &elastic, false, opts.ty_grid, opts.chroma);
    }

    // Optional rainbow cat ear twinkle sparkle
    if opts.chroma && opts.ear_spark_phase >= 0 {
        let ep = opts.ear_spark_phase;
        if ep < 3 || (5..8).contains(&ep) {
            let left_ear = ep < 3;
            let sx = if left_ear { 2 } else { 13 };
            let sy = -3 + opts.ty_grid;
            let gx = if opts.mirror { 15 - sx } else { sx };
            paint_cell(target, gx, sy, 0xFFFF_FFFF);
            if ep == 1 || ep == 6 {
                paint_cell(target, gx - 1, sy, 0xFFFF_FFFF);
                paint_cell(target, gx + 1, sy, 0xFFFF_FFFF);
                paint_cell(target, gx, sy - 1, 0xFFFF_FFFF);
                paint_cell(target, gx, sy + 1, 0xFFFF_FFFF);
            }
        }
    }

    // Exact directional habitat rim light (source-atop tinting only opaque mascot pixels)
    if opts.hab_light.lv > 0 {
        let p = rim_pal(if opts.hab_light.warm {
            "amber"
        } else {
            "default"
        });
        let lv = opts.hab_light.lv as f32 / 10.0;
        let top_y = ((OY_GRID - 2) * px).max(0);
        let bot_y = ((OY_GRID + 10) * px).min(buf_h);
        let mid_y = (OY_GRID + 5) as f32 * px as f32;
        if opts.hab_light.dir != 0 {
            let pos = opts.hab_light.dir > 0;
            let gx0 = (OX_GRID as f32 + if pos { 16.5 } else { -0.5 }) * px as f32;
            let r0 = 7.0 * px as f32;
            let gx1 = (OX_GRID as f32 + if pos { 15.5 } else { 0.5 }) * px as f32;
            let r1 = 4.5 * px as f32;
            for y in top_y..bot_y {
                let row_off = (y * buf_w) as usize;
                let dy = y as f32 - mid_y;
                for x in 0..buf_w {
                    let idx = row_off + x as usize;
                    if (target[idx] >> 24) == 0 {
                        continue;
                    }
                    let d0 = ((x as f32 - gx0).powi(2) + dy * dy).sqrt() / r0;
                    if d0 < 1.0 {
                        let a = (1.0 - d0) * 0.36 * lv;
                        target[idx] = blend_source_atop_rgb(target[idx], p[0], a);
                    }
                    let d1 = ((x as f32 - gx1).powi(2) + dy * dy).sqrt() / r1;
                    if d1 < 1.0 {
                        let a = (1.0 - d1) * 0.44 * lv;
                        target[idx] = blend_source_atop_rgb(target[idx], p[0], a);
                    }
                }
            }
        } else {
            let cx = (OX_GRID + 8) as f32 * px as f32;
            let ty = (OY_GRID - 2) as f32 * px as f32;
            let r_top = 9.5 * px as f32;
            for y in top_y..bot_y {
                let row_off = (y * buf_w) as usize;
                let dy = y as f32 - ty;
                for x in 0..buf_w {
                    let idx = row_off + x as usize;
                    if (target[idx] >> 24) == 0 {
                        continue;
                    }
                    let d = ((x as f32 - cx).powi(2) + dy * dy).sqrt() / r_top;
                    if d < 1.0 {
                        target[idx] =
                            blend_source_atop_rgb(target[idx], p[0], (1.0 - d) * 0.30 * lv);
                    }
                }
            }
        }
    }

    // 3. Nearest-neighbor crisp rotation around (anchor_x, anchor_y) onto buf
    if need_rot {
        let rad = opts.rot_deg * PI / 180.0;
        let cos_a = rad.cos();
        let sin_a = rad.sin();
        let ax = anchor_x as f32;
        let ay = anchor_y as f32 - if opts.roll { 6. * px as f32 } else { 0. };
        for y in 0..buf_h {
            if opts.clip_feet_below && y >= anchor_y {
                continue;
            }
            let dy = y as f32 - ay
                + if opts.roll {
                    (sin_a.abs() * 4. + (1. - cos_a) * 0.5) * px as f32
                } else {
                    0.
                };
            let row_off = (y * buf_w) as usize;
            for x in 0..buf_w {
                let dx = x as f32 - ax;
                let sx = (ax + dx * cos_a + dy * sin_a).round() as i32;
                let sy = (ay - dx * sin_a + dy * cos_a).round() as i32;
                if sx >= 0 && sx < buf_w && sy >= 0 && sy < buf_h {
                    let col = tmp[(sy * buf_w + sx) as usize];
                    if (col >> 24) != 0 {
                        let idx = row_off + x as usize;
                        buf[idx] = blend_premul(buf[idx], col);
                    }
                }
            }
        }
    }
    let _ = CHAR_EYE;
}

// ── Habitat Prop Selection & Crisp Rendering (all 11 props + breathing glow) ──

pub fn resolve_habitat_mode_for_time(
    hour: u32,
    day_idx: u64,
    seed: u64,
    force_hourglass: bool,
) -> &'static str {
    if force_hourglass {
        return "hourglass";
    }
    let pool: &[&str] = if !(6..21).contains(&hour) {
        &HABITAT_MODES[0..6]
    } else if hour < 11 {
        &["coffee", "cactus", "books"]
    } else if hour < 17 {
        &["cactus", "coffee", "books", "vinyl", "crystal"]
    } else {
        &["lantern", "lamp", "starjar", "candle", "vinyl"]
    };
    let idx = ((day_idx * 7 + hour as u64 + seed) as usize) % pool.len();
    pool[idx]
}

pub fn render_habitat_buffer(
    buf: &mut [u32],
    buf_w: i32,
    buf_h: i32,
    px: i32,
    mode: &str,
    breath_t: f32,
) {
    buf.fill(0);
    let prop_name = habitat_prop_name(mode);
    let Some(id) = lookup_prop(prop_name) else {
        return;
    };
    let f = &FRAMES[id as usize];
    let pal = &PALETTES_ARGB[Species::Clawd.palette_idx()];
    let w = f.w as i32;
    let h = f.h as i32;

    // Anchor bottom-center of prop inside the tiny habitat window
    let prop_left = (buf_w - w * px) / 2;
    let prop_bottom = buf_h - 1;
    let prop_top = prop_bottom - h * px;

    // Breathing radial glow (exact HABITAT_LIGHT_CSS warm/prism palettes)
    if let Some(lk) = habitat_light_kind(mode) {
        let p = rim_pal(if lk == "warm" { "amber" } else { "default" });
        let pulse = 0.78 + 0.22 * (0.5 + 0.5 * breath_t.sin());
        let cx = (prop_left + (w * px) / 2) as f32;
        let cy = (prop_top as f32) + (h * px) as f32 * 0.38;
        let rad = 8.0 * px as f32;
        let gy_base = (prop_bottom - px) as f32;
        let gx_rad = 9.5 * px as f32;
        let gy_rad = 1.6 * px as f32;

        for y in 0..buf_h {
            let row_off = (y * buf_w) as usize;
            let dy = y as f32 - cy;
            let gdy = (y as f32 - gy_base) / gy_rad;
            for x in 0..buf_w {
                let dx = x as f32 - cx;
                let d = (dx * dx + dy * dy).sqrt() / rad;
                let mut col = 0u32;
                if d < 1.0 {
                    let (rgb, a) = if d < 0.34 {
                        (p[0], 0.32 * (1.0 - d / 0.34) + 0.15 * (d / 0.34))
                    } else if d < 0.62 {
                        (
                            p[1],
                            0.15 * (1.0 - (d - 0.34) / 0.28) + 0.048 * ((d - 0.34) / 0.28),
                        )
                    } else {
                        (p[1], 0.048 * (1.0 - (d - 0.62) / 0.38))
                    };
                    let ai = (a * pulse * 255.0).round().clamp(0.0, 255.0) as u32;
                    if ai > 0 {
                        col = premultiply(
                            (ai << 24)
                                | ((rgb[0] as u32) << 16)
                                | ((rgb[1] as u32) << 8)
                                | rgb[2] as u32,
                        );
                    }
                }
                let gdx = dx / gx_rad;
                let gd = (gdx * gdx + gdy * gdy).sqrt();
                if gd < 1.0 {
                    let ga = (0.26 * (1.0 - gd) * pulse * 255.0)
                        .round()
                        .clamp(0.0, 255.0) as u32;
                    if ga > 0 {
                        let gsrc = premultiply(
                            (ga << 24)
                                | ((p[0][0] as u32) << 16)
                                | ((p[0][1] as u32) << 8)
                                | p[0][2] as u32,
                        );
                        col = blend_premul(col, gsrc);
                    }
                }
                if col != 0 {
                    buf[row_off + x as usize] = col;
                }
            }
        }
    }

    // Crisp foreground prop pixels
    for ry in 0..f.h {
        for rx in 0..f.w {
            let c_idx = PIXELS[(f.start as usize) + (ry as usize) * (f.w as usize) + rx as usize];
            if c_idx == 0 {
                continue;
            }
            let argb = pal[(c_idx - 1) as usize];
            if argb == 0 {
                continue;
            }
            let pre = premultiply(argb);
            let sx = prop_left + (rx as i32) * px;
            let sy = prop_top + (ry as i32) * px;
            for dy in 0..px {
                let y = sy + dy;
                if y < 0 || y >= buf_h {
                    continue;
                }
                let row_off = (y * buf_w) as usize;
                for dx in 0..px {
                    let x = sx + dx;
                    if x >= 0 && x < buf_w {
                        let idx = row_off + x as usize;
                        buf[idx] = blend_premul(buf[idx], pre);
                    }
                }
            }
        }
    }
}

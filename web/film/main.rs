// One module instance per export. Coordinates are fractional zoom-17 cells.
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};
include!("font.rs");
const N: usize = 900;
const NAVY: u32 = 0x14142c;
const GOLD: u32 = 0xffda46;
const MINT: u32 = 0x55ffe4;
const WHITE: u32 = 0xffffff;
type Point = (f64, f64);
#[derive(Clone, Copy, Default)]
struct Event {
    total: u32,
    delta: u32,
    tier: u32,
    big: bool,
    fresh: bool,
}
#[derive(Default)]
struct Scene {
    input: Vec<Point>,
    path: Vec<Point>,
    cells: HashMap<(i32, i32, i32), bool>,
    events: Vec<Event>,
    pixels: Vec<u32>,
    length: f64,
    scale: f64,
}
thread_local! {static SCENE:RefCell<Scene>=RefCell::new(Scene::default());}
#[link(wasm_import_module = "view")]
extern "C" {
    fn bounds(x: f64, y: f64, w: f64, h: f64, scale: f64);
    fn sample(x: f64, y: f64, left: f64, top: f64, km: f64, tiles: i32, minis: i32, sound: u32);
}
#[no_mangle]
pub extern "C" fn point(lat: f64, lon: f64) {
    SCENE.with_borrow_mut(|s| {
        let mut x = (lon + 180.) * 131072. / 360.;
        let y = (1. - lat.to_radians().tan().asinh() / std::f64::consts::PI) * 65536.;
        if let Some(&(prev, _)) = s.input.last() {
            x += ((prev - x) / 131072.).round() * 131072.;
        } else {
            s.scale = 305.748 * lat.to_radians().cos();
        }
        s.input.push((x, y));
    });
}
#[no_mangle]
pub extern "C" fn cell(x: i32, y: i32, big: i32, new: i32) {
    SCENE.with_borrow_mut(|s| {
        s.cells.insert((x, y, big), new == 1);
    });
}
fn progress(i: usize) -> f64 {
    ((i as f64 - 12.) / 842.).clamp(0., 1.)
}
#[no_mangle]
pub extern "C" fn plan(
    trim: f64,
    w: f64,
    h: f64,
    follow: bool,
    total: u32,
    tier: u32,
    recorded: f64,
) -> bool {
    SCENE.with_borrow_mut(|s| {
        let mut distances = vec![0.];
        for p in s.input.windows(2) {
            distances.push(
                distances.last().unwrap() + (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1) * s.scale,
            );
        }
        s.length = distances.last().unwrap() - 2. * trim;
        if s.length < 5. {
            return false;
        }
        s.events = vec![Event::default(); N];
        s.pixels = vec![0; 180 * 320];
        let (mut xmin, mut ymin, mut xmax, mut ymax) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut small = HashSet::new();
        let mut large = HashSet::new();
        let mut counts = vec![];
        let (mut score, mut combo, mut prev) = (0, 0, 0);
        for i in 0..N {
            let m = trim + progress(i) * s.length;
            let j = distances
                .partition_point(|d| *d <= m)
                .clamp(1, distances.len() - 1);
            let f = (m - distances[j - 1]) / (distances[j] - distances[j - 1]).max(1e-10);
            let (x, y) = s.input[j - 1];
            let (u, v) = s.input[j];
            let (x, y) = (x + f * (u - x), y + f * (v - y));
            s.path.push((x, y));
            xmin = xmin.min(x);
            xmax = xmax.max(x);
            ymin = ymin.min(y);
            ymax = ymax.max(y);
            let (a, b) = ((x.floor() as i32).rem_euclid(131072), y.floor() as i32);
            let parent = (a / 8 * 8, b / 8 * 8, 1);
            let big = s.cells.get(&parent) == Some(&true) && large.insert(parent);
            let fresh = s.cells.get(&(a, b, 0)) == Some(&true);
            if small.insert((a, b)) || big {
                combo = if i - prev <= 30 {
                    tier.min(combo + 1)
                } else {
                    1
                };
                prev = i;
                let evt = &mut s.events[(i.div_ceil(10) * 10).max(12)];
                score += (1 + fresh as u32 + 4 * big as u32) * combo;
                evt.total = score;
                evt.tier = combo;
                evt.big |= big;
                evt.fresh |= fresh;
            }
            counts.push((large.len() as i32, small.len() as i32));
        }
        // GPS simplification shortens bends. Match the recorded activity
        // distance while keeping trim and interpolation in path metres.
        if recorded > 0.0 && recorded > 2. * trim {
            s.length = recorded - 2. * trim;
        }
        let mut previous = 0;
        for e in s.events.iter_mut().filter(|e| e.tier > 0) {
            e.total = ((total as u64 * e.total as u64) / score.max(1) as u64) as u32;
            e.delta = e.total - previous;
            previous = e.total;
        }
        let (dx, dy) = ((xmax - xmin).max(0.01), (ymax - ymin).max(0.01));
        let z = if follow {
            w / 8.5
        } else {
            (w * 0.78 / dx).min(h * 0.72 / dy).min(150.)
        };
        let (bw, bh) = if follow {
            (dx + w / z, dy + h / z)
        } else {
            (w / z, h / z)
        };
        let (ox, oy) = ((xmin + xmax - bw) / 2., (ymin + ymax - bh) / 2.);
        unsafe {
            bounds(ox, oy, bw, bh, z);
        }
        for (i, &(x, y)) in s.path.iter().enumerate() {
            let seg = &s.path[i.saturating_sub(10)..(i + 11).min(N)];
            let (sx, sy) = seg.iter().fold((0., 0.), |(a, b), &(x, y)| (a + x, b + y));
            let cx = ((sx / seg.len() as f64).clamp(x - 0.35, x + 0.35) - ox - w / (2. * z))
                .max(0.)
                .min((bw - w / z).max(0.));
            let cy = ((sy / seg.len() as f64).clamp(y - 0.35, y + 0.35) - oy - h / (2. * z))
                .max(0.)
                .min((bh - h / z).max(0.));
            let e = s.events[i];
            let sound = if i == 864 {
                8
            } else if e.big {
                7
            } else if e.tier > 0 {
                1 + e.tier.min(5)
            } else {
                0
            };
            unsafe {
                sample(
                    x - ox,
                    y - oy,
                    cx,
                    cy,
                    s.length * progress(i) / 1000.,
                    counts[i].0,
                    counts[i].1,
                    sound,
                );
            }
        }
        true
    })
}
struct Art<'a>(&'a mut [u32]);
impl Art<'_> {
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let color = (c << 8 | 255).swap_bytes();
        for j in y.max(0)..(y + h).min(320) {
            for i in x.max(0)..(x + w).min(180) {
                self.0[(j * 180 + i) as usize] = color;
            }
        }
    }
    fn text(&mut self, x: i32, y: i32, t: &str, c: u32, k: i32) {
        for (n, a) in t.chars().enumerate() {
            for j in 0..15 {
                if glyph(a) & (1 << (14 - j)) != 0 {
                    self.rect(x + (4 * n as i32 + j % 3) * k, y + j / 3 * k, k, k, c);
                }
            }
        }
    }
    fn diamond(&mut self, x: i32, y: i32, k: i32, col: u32) {
        for j in -k..=k {
            let w = k - j.abs();
            self.rect(x - w, y + j, 2 * w + 1, 1, col);
        }
    }
}
#[no_mangle]
pub extern "C" fn arcade(frame: usize) -> *const u32 {
    SCENE.with_borrow_mut(|s| {
        let mut d = Art(&mut s.pixels);
        let i = frame as i32;
        let last = (0..=frame).rev().find(|&n| s.events[n].tier > 0);
        let e = last.map(|n| s.events[n]).unwrap_or_default();
        let dt = last.map(|n| i - n as i32).unwrap_or(100);
        let p = progress(frame);
        d.rect(0, 0, 180, 36, NAVY);
        d.text(7, 5, "TILERUNNER PTS", MINT, 1);
        d.text(110, 5, "DISTANCE", MINT, 1);
        d.text(
            7,
            14,
            &format!("{:07}", e.total),
            GOLD,
            if e.total < 100000000 { 3 } else { 2 },
        );
        d.text(
            110,
            16,
            &format!("{:.2} KM", s.length * p / 1000.),
            WHITE,
            2,
        );
        d.rect(0, 34, (180. * p) as i32, 2, MINT);
        let scroll = 2 * (i.clamp(12, 854) - 12);
        let top = 233;
        d.rect(0, top, 180, 87, NAVY);
        for y in 0..48 {
            d.rect(0, top + y, 180, 1, 0x714eb6 + y as u32 * 0x30200 - y as u32);
        }
        for y in -14..=14 {
            let a = ((196 - y * y) as f64).sqrt() as i32;
            if y < 0 || y % 4 != 0 {
                d.rect(134 - a, top + 21 + y, 2 * a + 1, 1, 0xffed96);
            }
        }
        for x in [10, 26, 102, 166] {
            let y = top + 5 + x % 9;
            d.rect(x - 1, y, 3, 1, WHITE);
            d.rect(x, y - 1, 1, 3, WHITE);
        }
        for x in 0..180 {
            let peak = ((x + scroll / 14) % 62 - 31).abs();
            let y = 15 + peak * 4 / 5;
            d.rect(
                x,
                top + y,
                1,
                47 - y,
                if peak < 9 { 0xffd2bd } else { 0x685697 },
            );
            let h = 19 - ((x + scroll / 6) % 44 - 22).abs() * 3 / 4;
            d.rect(x, top + 47 - h, 1, h, 0x44396e);
        }
        for x in (0..215).step_by(17) {
            let px = x - scroll / 3 % 17;
            for j in 0..3 {
                for r in 0..7 {
                    let w = r * 2 / 3 + j;
                    d.rect(px - w, top + 29 + j * 5 + r, 2 * w + 1, 1, 0x183956);
                }
            }
        }
        d.rect(0, top + 47, 180, 2, MINT);
        for x in (0..202).step_by(14) {
            let a = x - scroll % 14;
            d.rect(a, top + 49, 10, 3, 0x157278);
            d.rect(a + 3, top + 52, 4, 2, 0x157278);
        }
        let jump = (frame.saturating_sub(10)..(frame + 11).min(N))
            .filter(|&t| s.events[t].big)
            .map(|t| 15 - (t as i32 - i).pow(2) * 15 / 100)
            .max()
            .unwrap_or(0);
        let y = top + 46 - jump;
        let stride = (5. * (i as f64 * std::f64::consts::PI / 6.).cos()) as i32;
        for a in [-stride, stride] {
            for j in 0..7 {
                d.rect(48 + a * j / 6, y - 7 + j, 3, 2, NAVY);
                d.rect(48 - a * j / 6, y - 13 + j, 3, 2, 0x067486);
            }
            d.rect(47 + a, y - 1, 5, 2, 0xffe58a);
        }
        d.rect(46, y - 14, 7, 8, MINT);
        d.rect(46, y - 21, 8, 7, NAVY);
        d.rect(50, y - 19, 5, 4, 0xffcc94);
        d.rect(53, y - 18, 1, 1, NAVY);
        d.rect(45, y - 22, 9, 2, GOLD);
        d.rect(46, y - 20, 11, 1, GOLD);
        d.rect(41, y - 15, 12, 2, 0xff424f);
        d.rect(35, y - 16 + i % 3, 7, 2, 0xff424f);
        for t in frame + 1..(frame + 33).min(N) {
            let evt = s.events[t];
            if evt.tier == 0 {
                continue;
            }
            let x = 50 + 4 * (t as i32 - i);
            let y = top + if evt.big { 21 } else { 36 };
            d.diamond(x, y, 6, NAVY);
            d.diamond(x, y, 5, if evt.fresh || evt.big { GOLD } else { MINT });
            d.rect(x - 2, y - 2, 2, 2, WHITE);
        }
        if dt < 16 {
            for a in [-1, 1] {
                for b in [-1, 1] {
                    d.diamond(50 + a * (5 + dt), top + 30 + b * dt, 1, WHITE);
                }
            }
            d.text(65, top + 8 - dt / 3, &format!("+{}", e.delta), NAVY, 2);
        }
        if i >= 864 {
            d.text(61, top + 60, "RUN COMPLETE", GOLD, 1);
        } else if dt < 30 {
            d.text(
                7,
                top + 60,
                if e.big {
                    "TILE BONUS"
                } else if e.fresh {
                    "NEW TILEINHO"
                } else {
                    "REVISIT"
                },
                GOLD,
                1,
            );
            if e.tier > 1 {
                d.text(112, top + 60, &format!("COMBO X{}", e.tier), MINT, 1);
            }
        }

        s.pixels.as_ptr()
    })
}

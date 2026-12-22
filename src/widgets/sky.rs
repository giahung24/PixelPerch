//! Small weather pictures, drawn from shapes so they stay sharp at any size.
//!
//! Each picture is a few parts (`parts`): a sun, a cloud, raindrops. Drawn
//! together they are the still picture; the dock's weather popup (this fork)
//! gives each its own layer and lets Windows move it, as Meteocons' animated
//! icons do (`render/sky_live.rs`), with the motion each part has here.

use windows::Foundation::Numerics::Vector2;

use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::Painter;

const SUN: Rgba = Rgba(0xFF, 0xC8, 0x3D, 0xFF);
const MOON: Rgba = Rgba(0xD9, 0xE2, 0xFF, 0xFF);
const CLOUD: Rgba = Rgba(0xE6, 0xEC, 0xF5, 0xFF);
const DARK_CLOUD: Rgba = Rgba(0x9F, 0xAC, 0xC0, 0xFF);
const DROP: Rgba = Rgba(0x5A, 0xB2, 0xFF, 0xFF);
const FLAKE: Rgba = Rgba(0xBF, 0xE3, 0xFF, 0xFF);
const RAYS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

/// One piece of a picture, on its grid of 24.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    SunCore { x: f32, y: f32, r: f32 },
    SunRays { x: f32, y: f32, r: f32 },
    Moon { x: f32, y: f32, r: f32 },
    /// About 18 wide, its flat base at `base`.
    Cloud { x: f32, base: f32, dark: bool },
    FogLine { y: f32, from: f32, to: f32 },
    Drop { x: f32 },
    Flake { x: f32, y: f32 },
    Bolt,
}

/// How a part moves in the popup, after Meteocons (their grid is 128, ours
/// 24: their 3 is our 0.5625). Times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Still,
    /// Round its centre, once in `secs`, evenly.
    Spin { secs: f32 },
    /// From 6° one way to 6° the other and back, in 3 s.
    Rock,
    /// Up a little and down again in 3 s; `low` starts at the top.
    Bob { low: bool },
    /// Right a little and back in 3 s.
    Drift { delay: f32 },
    /// Down 3.75 in 1 s, fading in at its start and out at its end.
    Fall { delay: f32 },
    /// Off and on a few times in 2 s.
    Flash { delay: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub shape: Shape,
    pub motion: Motion,
}

impl Part {
    /// The point it turns round (grid of 24).
    pub fn centre(&self) -> (f32, f32) {
        match self.shape {
            Shape::SunCore { x, y, .. } | Shape::SunRays { x, y, .. } | Shape::Moon { x, y, .. } => (x, y),
            Shape::Cloud { x, base, .. } => (x + 9.0, base - 4.0),
            Shape::FogLine { y, from, to } => ((from + to) / 2.0, y),
            Shape::Drop { x } => (x - 0.9, 19.0),
            Shape::Flake { x, y } => (x, y),
            Shape::Bolt => (12.0, 17.0),
        }
    }
}

const fn part(shape: Shape, motion: Motion) -> Part {
    Part { shape, motion }
}

/// Meteocons' moves on our grid.
pub const BOB: f32 = 3.0 * 24.0 / 128.0;
pub const FALL: f32 = 20.0 * 24.0 / 128.0;
pub const SPIN_SECS: f32 = 6.0;

/// The parts of the picture for `sky`, back to front; at night the moon for
/// the sun.
pub fn parts(sky: Sky, day: bool) -> Vec<Part> {
    use Motion::*;
    use Shape::*;
    let sun = |x, y, r| [part(SunCore { x, y, r }, Still), part(SunRays { x, y, r }, Spin { secs: SPIN_SECS })];
    let cloud = |x, base, dark| part(Cloud { x, base, dark }, Bob { low: false });
    match sky {
        Sky::Clear if day => sun(12.0, 12.0, 5.2).to_vec(),
        Sky::Clear => vec![part(Moon { x: 12.0, y: 12.0, r: 7.5 }, Rock)],
        Sky::Partly => {
            let mut v = if day { sun(15.5, 8.5, 3.9).to_vec() } else { vec![part(Moon { x: 16.0, y: 8.0, r: 5.2 }, Rock)] };
            v.push(cloud(1.5, 20.0, false));
            v
        }
        Sky::Cloudy => vec![part(Cloud { x: 5.5, base: 15.5, dark: true }, Bob { low: true }), cloud(1.5, 19.5, false)],
        Sky::Fog => vec![
            cloud(3.0, 13.5, false),
            part(FogLine { y: 16.5, from: 4.0, to: 20.0 }, Drift { delay: 0.0 }),
            part(FogLine { y: 20.0, from: 6.5, to: 17.5 }, Drift { delay: 0.2 }),
        ],
        Sky::Rain => vec![
            cloud(3.0, 14.5, false),
            part(Drop { x: 8.0 }, Fall { delay: 0.0 }),
            part(Drop { x: 12.5 }, Fall { delay: 0.4 }),
            part(Drop { x: 17.0 }, Fall { delay: 0.8 }),
        ],
        Sky::Snow => vec![
            cloud(3.0, 14.0, false),
            part(Flake { x: 7.0, y: 17.5 }, Fall { delay: 0.2 }),
            part(Flake { x: 12.0, y: 20.5 }, Fall { delay: 0.7 }),
            part(Flake { x: 17.0, y: 17.5 }, Fall { delay: 1.2 }),
        ],
        Sky::Storm => vec![cloud(3.0, 14.0, true), part(Bolt, Flash { delay: 0.0 })],
    }
}

/// Where the grid of 24 lies in `r`: its corner, and one unit (DIP).
pub fn grid(r: RectF) -> (f32, f32, f32) {
    let side = r.w.min(r.h);
    (r.x + (r.w - side) / 2.0, r.y + (r.h - side) / 2.0, side / 24.0)
}

/// Places points and lengths of a 24×24 drawing in a square on screen.
struct Pen<'a, 'b> {
    p: &'a mut Painter<'b>,
    x: f32,
    y: f32,
    s: f32,
}

impl Pen<'_, '_> {
    fn at(&self, x: f32, y: f32) -> Vector2 {
        Vector2 { x: self.x + x * self.s, y: self.y + y * self.s }
    }

    fn circle(&mut self, x: f32, y: f32, r: f32, c: Rgba) {
        let at = self.at(x, y);
        let r = r * self.s;
        self.p.circle(at.x, at.y, r, c);
    }

    fn line(&mut self, from: (f32, f32), to: (f32, f32), w: f32, c: Rgba) {
        let pts = [self.at(from.0, from.1), self.at(to.0, to.1)];
        let w = w * self.s;
        self.p.stroke(&pts, w, c);
    }

    fn rays(&mut self, x: f32, y: f32, r: f32) {
        for i in 0..RAYS {
            let (sin, cos) = (i as f32 * std::f32::consts::TAU / RAYS as f32).sin_cos();
            let (a, b) = (r * 1.45, r * 1.95);
            self.line((x + cos * a, y + sin * a), (x + cos * b, y + sin * b), r * 0.3, SUN);
        }
    }

    /// A crescent: its outer arc, then back along the inner one.
    fn moon(&mut self, x: f32, y: f32, r: f32) {
        const STEPS: usize = 24;
        let arc = |cx: f32, cy: f32, r: f32, from: f32, to: f32| {
            (0..=STEPS).map(move |i| {
                let (sin, cos) = (from + (to - from) * i as f32 / STEPS as f32).to_radians().sin_cos();
                (cx + cos * r, cy + sin * r)
            })
        };
        // The inner circle, as large, sits up and to the right by `d`; they
        // meet where each is 60° to either side of the line between them.
        let d = r * 0.5f32.sqrt();
        let outer = arc(x, y, r, 15.0, 255.0);
        let inner = arc(x + d, y - d, r, 195.0, 75.0);
        let pts: Vec<Vector2> = outer.chain(inner).map(|(x, y)| self.at(x, y)).collect();
        self.p.fill_polygon(&pts, MOON);
    }

    /// A cloud about 18 wide, its flat base at `base`.
    fn cloud(&mut self, x: f32, base: f32, c: Rgba) {
        self.circle(x + 4.5, base - 4.0, 4.0, c);
        self.circle(x + 9.0, base - 6.6, 5.4, c);
        self.circle(x + 14.0, base - 4.4, 4.4, c);
        let (a, s) = (self.at(x + 4.5, base - 4.0), self.s);
        self.p.round_rect(RectF { x: a.x, y: a.y, w: 9.5 * s, h: 4.0 * s }, 0.0, c);
    }

    fn shape(&mut self, shape: Shape) {
        match shape {
            Shape::SunCore { x, y, r } => self.circle(x, y, r, SUN),
            Shape::SunRays { x, y, r } => self.rays(x, y, r),
            Shape::Moon { x, y, r } => self.moon(x, y, r),
            Shape::Cloud { x, base, dark } => self.cloud(x, base, if dark { DARK_CLOUD } else { CLOUD }),
            Shape::FogLine { y, from, to } => self.line((from, y), (to, y), 1.5, DARK_CLOUD),
            Shape::Drop { x } => self.line((x, 17.0), (x - 1.8, 21.0), 1.6, DROP),
            Shape::Flake { x, y } => self.circle(x, y, 1.3, FLAKE),
            Shape::Bolt => {
                let bolt: Vec<Vector2> = [(13.2, 11.5), (9.0, 17.6), (11.8, 17.6), (10.4, 22.5), (15.2, 15.8), (12.4, 15.8)]
                    .iter()
                    .map(|(x, y)| self.at(*x, *y))
                    .collect();
                self.p.fill_polygon(&bolt, SUN);
            }
        }
    }
}

/// One part of a picture, where it stands in the picture of square `r`.
pub fn draw_part(p: &mut Painter, r: RectF, part: &Part) {
    let (x, y, s) = grid(r);
    Pen { p, x, y, s }.shape(part.shape);
}

/// The picture for `sky` in the middle of `r`; at night the moon for the sun.
pub fn draw(p: &mut Painter, r: RectF, sky: Sky, day: bool) {
    for part in parts(sky, day) {
        draw_part(p, r, &part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sky_moves_as_its_meteocons_icon_does() {
        let moves = |sky, day| parts(sky, day).iter().map(|p| p.motion).collect::<Vec<_>>();
        // The sun's rays turn; its core stands.
        assert_eq!(moves(Sky::Clear, true), [Motion::Still, Motion::Spin { secs: 6.0 }]);
        assert_eq!(moves(Sky::Clear, false), [Motion::Rock]);
        // Clouds rise and fall; behind one, the other the other way round.
        assert_eq!(moves(Sky::Cloudy, true), [Motion::Bob { low: true }, Motion::Bob { low: false }]);
        // Drops and flakes fall one after another; the bolt flashes.
        let fall: Vec<f32> = parts(Sky::Rain, true).iter().filter_map(|p| if let Motion::Fall { delay } = p.motion { Some(delay) } else { None }).collect();
        assert_eq!(fall, [0.0, 0.4, 0.8]);
        assert_eq!(moves(Sky::Storm, true)[1], Motion::Flash { delay: 0.0 });
        // Their 3 on a grid of 128 is ours 0.5625; their 20, ours 3.75.
        assert_eq!((BOB, FALL), (0.5625, 3.75));
    }

    #[test]
    fn a_turning_part_turns_round_its_own_middle() {
        let rays = parts(Sky::Partly, true)[1];
        assert_eq!(rays.centre(), (15.5, 8.5));
        let moon = parts(Sky::Clear, false)[0];
        assert_eq!(moon.centre(), (12.0, 12.0));
        // The grid sits in the middle of a rectangle that is not square.
        assert_eq!(grid(RectF { x: 10.0, y: 0.0, w: 72.0, h: 48.0 }), (22.0, 0.0, 2.0));
    }
}

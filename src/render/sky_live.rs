//! The weather popup's moving pictures (this fork): the big one and each in
//! the row of hours or days. Each part of a picture (`widgets::sky::parts`)
//! is drawn once on a layer of its own, and moved by Windows, round and
//! round, while the popup is open: the sun's rays turn, clouds rise and fall,
//! rain and snow fall, lightning flashes. The app does nothing per frame, as
//! with the island's equaliser bars. Timings follow Meteocons' animated
//! icons.

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::{
    AnimationDelayBehavior, AnimationIterationBehavior, CompositionEasingFunction, CompositionStretch, Compositor, ContainerVisual, KeyFrameAnimation,
    SpriteVisual,
};
use windows::core::{HSTRING, Interface, Result};

use crate::config::Theme;
use crate::layout::RectF;
use crate::render::device::RenderDevice;
use crate::ui::painter::{TextCache, draw_on};
use crate::widgets::sky::{self, BOB, FALL, Motion, Part, Sky};

/// Room round the picture for what moves out of it (falling drops) (DIP,
/// as a share of its side).
const ROOM: f32 = 0.25;

/// One picture: what it shows, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Showing {
    pub sky: Sky,
    pub day: bool,
    /// Where the picture is (DIP), and the screen's scale.
    pub at: RectF,
    pub scale: f32,
}

impl Showing {
    /// Whether `other` is the same picture, wherever it is: then it is only
    /// moved there, and keeps moving as it did.
    fn looks_as(&self, other: &Showing) -> bool {
        (self.sky, self.day, self.at.w, self.at.h, self.scale) == (other.sky, other.day, other.at.w, other.at.h, other.scale)
    }
}

/// A picture on the layer: its parts in one visual, placed as a whole.
struct Shown {
    showing: Showing,
    holder: ContainerVisual,
}

pub struct LiveSky {
    layer: ContainerVisual,
    shown: Vec<Shown>,
}

fn ms(secs: f32) -> TimeSpan {
    TimeSpan { duration: (secs * 10_000_000.0) as i64 }
}

impl LiveSky {
    /// An empty sky on `layer` (its frame: the popup's content, px).
    pub fn new(layer: ContainerVisual) -> LiveSky {
        LiveSky { layer, shown: Vec::new() }
    }

    /// Shows these pictures, each already moving; none takes them all away.
    /// One that was there before in the same place stays as it is, and one
    /// that only moved (the wheel turned the hours) keeps moving as it did.
    pub fn show(&mut self, dev: &RenderDevice, c: &Compositor, text: &TextCache, theme: &Theme, showing: &[Showing]) -> Result<()> {
        // Should a part fail, none stand: the popup draws the still pictures.
        if let Err(e) = self.place(dev, c, text, theme, showing) {
            let _ = self.clear();
            return Err(e);
        }
        Ok(())
    }

    fn place(&mut self, dev: &RenderDevice, c: &Compositor, text: &TextCache, theme: &Theme, showing: &[Showing]) -> Result<()> {
        let children = self.layer.Children()?;
        for gone in self.shown.drain(showing.len().min(self.shown.len())..) {
            children.Remove(&gone.holder)?;
        }
        for (i, s) in showing.iter().enumerate() {
            match self.shown.get_mut(i) {
                Some(old) if old.showing == *s => {}
                Some(old) if old.showing.looks_as(s) => {
                    old.holder.SetOffset(corner(s))?;
                    old.showing = *s;
                }
                old => {
                    let holder = fill(dev, c, text, theme, *s)?;
                    children.InsertAtTop(&holder)?;
                    match old {
                        Some(old) => children.Remove(&std::mem::replace(old, Shown { showing: *s, holder }).holder)?,
                        None => self.shown.push(Shown { showing: *s, holder }),
                    }
                }
            }
        }
        Ok(())
    }

    /// Takes the pictures away; the layer stays for the next ones.
    fn clear(&mut self) -> Result<()> {
        self.shown.clear();
        self.layer.Children()?.RemoveAll()
    }
}

/// Room round a picture (DIP).
fn room(at: RectF) -> f32 {
    at.w.max(at.h) * ROOM
}

/// Where a picture's holder stands: the corner of the picture and its room
/// (px, whole pixels).
fn corner(s: &Showing) -> Vector3 {
    let room = room(s.at);
    Vector3 { x: ((s.at.x - room) * s.scale).round(), y: ((s.at.y - room) * s.scale).round(), z: 0.0 }
}

/// The parts of a picture, each already moving, in a holder at its place.
fn fill(dev: &RenderDevice, c: &Compositor, text: &TextCache, theme: &Theme, showing: Showing) -> Result<ContainerVisual> {
    let Showing { sky, day, at, scale } = showing;
    let room = room(at);
    // Every part's own surface covers the picture and the room round it.
    let inner = RectF { x: room, y: room, w: at.w, h: at.h };
    let (gx, gy, unit) = sky::grid(inner);
    let (w, h) = (((at.w + 2.0 * room) * scale).ceil(), ((at.h + 2.0 * room) * scale).ceil());
    let holder = c.CreateContainerVisual()?;
    holder.SetOffset(corner(&showing))?;
    let base = Vector3 { x: 0.0, y: 0.0, z: 0.0 };
    for part in sky::parts(sky, day) {
        let surface = dev.create_surface(w, h)?;
        draw_on(&surface, &dev.dwrite, text, theme, scale, |p| sky::draw_part(p, inner, &part))?;
        let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetBrush(&brush)?;
        sprite.SetSize(Vector2 { x: w, y: h })?;
        sprite.SetOffset(base)?;
        let (cx, cy) = part.centre();
        sprite.SetCenterPoint(Vector3 { x: (gx + cx * unit) * scale, y: (gy + cy * unit) * scale, z: 0.0 })?;
        move_it(c, &sprite, &part, base, unit * scale)?;
        holder.Children()?.InsertAtTop(&sprite)?;
    }
    Ok(holder)
}

/// Starts `part`'s motion on `sprite`, standing at `base`; `unit` is one
/// step of the picture's grid (px).
fn move_it(c: &Compositor, sprite: &SpriteVisual, part: &Part, base: Vector3, unit: f32) -> Result<()> {
    let smooth: CompositionEasingFunction = c.CreateCubicBezierEasingFunction(Vector2 { x: 0.42, y: 0.0 }, Vector2 { x: 0.58, y: 1.0 })?.cast()?;
    let ease_in: CompositionEasingFunction = c.CreateCubicBezierEasingFunction(Vector2 { x: 0.42, y: 0.0 }, Vector2 { x: 1.0, y: 1.0 })?.cast()?;
    let even: CompositionEasingFunction = c.CreateLinearEasingFunction()?.cast()?;
    let forever = |a: &KeyFrameAnimation, secs: f32, delay: f32| -> Result<()> {
        a.SetDuration(ms(secs))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        if delay > 0.0 {
            a.SetDelayTime(ms(delay))?;
            // Until it starts, it stands as it will start.
            a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        }
        Ok(())
    };
    let at = |dx: f32, dy: f32| Vector3 { x: base.x + dx * unit, y: base.y + dy * unit, z: 0.0 };
    match part.motion {
        Motion::Still => {}
        Motion::Spin { secs } => {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(0.0, 0.0, &even)?;
            a.InsertKeyFrameWithEasingFunction(1.0, 360.0, &even)?;
            forever(&a.cast()?, secs, 0.0)?;
            sprite.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &a)?;
        }
        Motion::Rock => {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, -6.0)?;
            a.InsertKeyFrameWithEasingFunction(0.5, 6.0, &smooth)?;
            a.InsertKeyFrameWithEasingFunction(1.0, -6.0, &smooth)?;
            forever(&a.cast()?, 3.0, 0.0)?;
            sprite.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &a)?;
        }
        Motion::Bob { low } => {
            let (from, mid) = if low { (-BOB, 0.0) } else { (0.0, -BOB) };
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, at(0.0, from))?;
            a.InsertKeyFrameWithEasingFunction(0.5, at(0.0, mid), &smooth)?;
            a.InsertKeyFrameWithEasingFunction(1.0, at(0.0, from), &smooth)?;
            forever(&a.cast()?, 3.0, 0.0)?;
            sprite.StartAnimation(&HSTRING::from("Offset"), &a)?;
        }
        Motion::Drift { delay } => {
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, at(0.0, 0.0))?;
            a.InsertKeyFrameWithEasingFunction(0.5, at(BOB, 0.0), &smooth)?;
            a.InsertKeyFrameWithEasingFunction(1.0, at(0.0, 0.0), &smooth)?;
            forever(&a.cast()?, 3.0, delay)?;
            sprite.StartAnimation(&HSTRING::from("Offset"), &a)?;
        }
        Motion::Fall { delay } => {
            let down = c.CreateVector3KeyFrameAnimation()?;
            down.InsertKeyFrame(0.0, at(0.0, 0.0))?;
            down.InsertKeyFrameWithEasingFunction(1.0, at(0.0, FALL), &ease_in)?;
            forever(&down.cast()?, 1.0, delay)?;
            sprite.StartAnimation(&HSTRING::from("Offset"), &down)?;
            let seen = c.CreateScalarKeyFrameAnimation()?;
            for (t, v) in [(0.0, 0.0), (0.15, 1.0), (0.85, 1.0), (1.0, 0.0)] {
                seen.InsertKeyFrameWithEasingFunction(t, v, &even)?;
            }
            forever(&seen.cast()?, 1.0, delay)?;
            sprite.StartAnimation(&HSTRING::from("Opacity"), &seen)?;
        }
        Motion::Flash { delay } => {
            let seen = c.CreateScalarKeyFrameAnimation()?;
            for (t, v) in FLASH {
                seen.InsertKeyFrameWithEasingFunction(t, v, &even)?;
            }
            forever(&seen.cast()?, 2.0, delay)?;
            sprite.StartAnimation(&HSTRING::from("Opacity"), &seen)?;
        }
    }
    Ok(())
}

/// Meteocons' lightning: on, then off and on three times, then on.
const FLASH: [(f32, f32); 9] = [(0.0, 1.0), (0.25, 1.0), (0.33, 0.0), (0.42, 1.0), (0.5, 0.0), (0.57, 1.0), (0.63, 0.0), (0.67, 1.0), (1.0, 1.0)];

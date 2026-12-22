//! The weather popup's moving sky (this fork): each part of the picture
//! (`widgets::sky::parts`) drawn once on a layer of its own, and moved by
//! Windows, round and round, while the popup is open: the sun's rays turn,
//! clouds rise and fall, rain and snow fall, lightning flashes. The app does
//! nothing per frame, as with the island's equaliser bars. Timings follow
//! Meteocons' animated icons.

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

/// What the layer shows, to know when it must be made again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Showing {
    pub sky: Sky,
    pub day: bool,
    /// Where the picture is (DIP), and the screen's scale.
    pub at: RectF,
    pub scale: f32,
}

pub struct LiveSky {
    layer: ContainerVisual,
    sprites: Vec<SpriteVisual>,
    showing: Option<Showing>,
}

fn ms(secs: f32) -> TimeSpan {
    TimeSpan { duration: (secs * 10_000_000.0) as i64 }
}

impl LiveSky {
    /// An empty sky on `layer` (its frame: the popup's content, px).
    pub fn new(layer: ContainerVisual) -> LiveSky {
        LiveSky { layer, sprites: Vec::new(), showing: None }
    }

    /// Shows the parts of what `showing` says, each already moving; `None`
    /// takes them away. The same again changes nothing.
    pub fn show(&mut self, dev: &RenderDevice, c: &Compositor, text: &TextCache, theme: &Theme, showing: Option<Showing>) -> Result<()> {
        if self.showing == showing {
            return Ok(());
        }
        self.clear()?;
        let Some(s) = showing else { return Ok(()) };
        // Should a part fail, none stand: the popup draws the still picture.
        if let Err(e) = self.fill(dev, c, text, theme, s) {
            let _ = self.clear();
            return Err(e);
        }
        self.showing = Some(s);
        Ok(())
    }

    fn fill(&mut self, dev: &RenderDevice, c: &Compositor, text: &TextCache, theme: &Theme, showing: Showing) -> Result<()> {
        let Showing { sky, day, at, scale } = showing;
        let room = at.w.max(at.h) * ROOM;
        // Every part's own surface covers the picture and the room round it.
        let outer = RectF { x: at.x - room, y: at.y - room, w: at.w + 2.0 * room, h: at.h + 2.0 * room };
        let inner = RectF { x: room, y: room, w: at.w, h: at.h };
        let (gx, gy, unit) = sky::grid(inner);
        let (w, h) = ((outer.w * scale).ceil(), (outer.h * scale).ceil());
        let base = Vector3 { x: (outer.x * scale).round(), y: (outer.y * scale).round(), z: 0.0 };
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
            self.layer.Children()?.InsertAtTop(&sprite)?;
            self.sprites.push(sprite);
        }
        Ok(())
    }

    /// Takes the parts away; the layer stays for the next ones.
    fn clear(&mut self) -> Result<()> {
        self.sprites.clear();
        self.showing = None;
        self.layer.Children()?.RemoveAll()
    }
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

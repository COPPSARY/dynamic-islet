//! What makes glass look thick. A pane is flat in the middle and curves down to
//! its edge, where it bends light, so what is behind bunches up along it. The
//! curve and its numbers come from the glass of Skylight Control.
//!
//! The compositor cannot bend a picture. But it can show one larger, so a few
//! outlines inside each other do, each with less of it than the one around it.

/// How wide the curve is and how far it moves light at most, in DIPs, and both
/// for a body of a height of 1. A low one has less room for them.
const BEZEL: (f32, f32) = (20.0, 0.30);
const BEND: (f32, f32) = (26.0, 0.27);
/// Where the outlines are, from the edge (0) to the end of the curve (1).
/// It hardly bends any more in the last part, which is drawn flat.
const STEPS: [f32; 16] =
    [0.0, 0.02, 0.04, 0.06, 0.085, 0.11, 0.14, 0.17, 0.2, 0.235, 0.27, 0.31, 0.35, 0.4, 0.47, 0.64];
/// Ordinary glass.
const DENSITY: f32 = 1.5;
/// How much of the blur there is at the last outlines. Everywhere else the glass
/// is clear, as it is each blur that costs, and not the outlines.
const VEIL: [f32; 2] = [0.5, 1.0];
/// Light that falls into the curve.
const SHEEN: f32 = 0.30;
/// Light on the edge from above on the left, and what comes out on the other
/// side: places from corner to corner, and how strong it is there.
pub const GLINT: [(f32, f32); 5] = [(0.0, 1.0), (0.22, 0.38), (0.5, 0.12), (0.8, 0.22), (1.0, 0.62)];

/// Everything between one outline and the next one inside.
#[derive(Clone, Copy, Debug)]
pub struct Ring {
    from: f32,
    bend: f32,
    /// Parts of the blur and of the light on the pane.
    pub veil: f32,
    pub sheen: f32,
}

/// How far light is moved at a place in the curve, before it is made to fit.
fn moved(at: f32) -> f32 {
    let left = 1.0 - at.clamp(0.002, 1.0);
    // A rounded square, which flows into the flat part.
    let height = (1.0 - left.powi(4)).powf(0.25);
    let hit = (left / height).powi(3).atan();
    let inside = (hit.sin() / DENSITY).asin();
    (hit - inside).tan() * (height + 0.35)
}

/// From the edge inwards. The last one is flat, and as blurred as the theme says.
/// Only Windows has them. A Mac blurs what is behind a window by itself and does
/// not show it larger, and on Linux the processor would have to draw them all.
pub fn rings() -> impl Iterator<Item = Ring> {
    let steps = if cfg!(windows) { &STEPS[..] } else { &STEPS[..0] };
    let most = (0..=100).map(|i| moved(i as f32 / 100.0)).fold(0.0, f32::max);
    steps.iter().enumerate().map(move |(i, from)| {
        let Some(to) = STEPS.get(i + 1) else { return Ring { from: *from, bend: 0.0, veil: 1.0, sheen: 0.0 } };
        let middle = (from + to) / 2.0;
        let left = 1.0 - middle;
        let veil = (i + VEIL.len()).checked_sub(STEPS.len()).map_or(0.0, |i| VEIL[i]);
        Ring { from: *from, bend: moved(middle) / most, veil, sheen: SHEEN * left.powi(3) }
    })
}

impl Ring {
    /// How far inside the edge it starts, for the compositor.
    pub fn inset(&self, scale: f32) -> String {
        format!("({} * Min({}, (b.Size.Y - p.up) * {}))", self.from, BEZEL.0 * scale, BEZEL.1)
    }

    /// How much larger it shows what is behind, so that the edge shows what is
    /// this much further inside.
    pub fn zoom(&self, scale: f32) -> String {
        let bend = format!("{} * Min({}, (b.Size.Y - p.up) * {})", self.bend, BEND.0 * scale, BEND.1);
        let of = |side: &str| format!("1 / (1 - {bend} / Max(1, {side} / 2))");
        format!("Vector3({}, {}, 1)", of("b.Size.X"), of("(b.Size.Y - p.up)"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_bends_less_and_less_towards_the_flat_middle() {
        let all: Vec<Ring> = rings().collect();
        if cfg!(not(windows)) {
            return assert!(all.is_empty());
        }
        assert_eq!(all.len(), STEPS.len());
        for (a, b) in all.iter().zip(&all[1..]) {
            assert!(a.from < b.from && a.bend > b.bend && a.veil <= b.veil && a.sheen > b.sheen, "{a:?} {b:?}");
        }
        let (first, last) = (all[0], all[all.len() - 1]);
        assert!((0.5..=1.0).contains(&first.bend), "{first:?}");
        assert_eq!((last.bend, last.veil, last.sheen), (0.0, 1.0, 0.0));
        assert_eq!(all.iter().filter(|r| r.veil > 0.0).count(), VEIL.len(), "each blur costs");
        // Never as far as the middle, or it would show things upside down.
        assert!(BEND.1 < 0.5 && BEZEL.1 < 0.5);
    }
}

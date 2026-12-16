/// An easing curve: a cubic Bézier from (0, 0) to (1, 1), as CSS `cubic-bezier()` defines it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    // x(s) and y(s) of the curve parameter s as ((a·s + b)·s + c)·s.
    ax: f32,
    bx: f32,
    cx: f32,
    ay: f32,
    by: f32,
    cy: f32,
}

impl Curve {
    /// Moves and scale changes on screen.
    pub const STANDARD: Curve = Curve::new(0.2, 0.0, 0.0, 1.0);
    /// Things that come in.
    pub const ENTER: Curve = Curve::new(0.05, 0.7, 0.1, 1.0);
    /// Things that leave.
    pub const EXIT: Curve = Curve::new(0.3, 0.0, 0.8, 0.15);
    /// Scrolling.
    pub const OUT_CUBIC: Curve = Curve::new(0.215, 0.61, 0.355, 1.0);
    /// Small pops; overshoots before it settles.
    pub const OUT_BACK: Curve = Curve::new(0.34, 1.56, 0.64, 1.0);
    /// Opacity cross-fades, progress values.
    pub const LINEAR: Curve = Curve::new(0.0, 0.0, 1.0, 1.0);

    /// The curve with the control points (x1, y1) and (x2, y2); x1 and x2 lie in 0..=1.
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Curve {
        let cx = 3.0 * x1;
        let bx = 3.0 * (x2 - x1) - cx;
        let cy = 3.0 * y1;
        let by = 3.0 * (y2 - y1) - cy;
        Curve {
            ax: 1.0 - cx - bx,
            bx,
            cx,
            ay: 1.0 - cy - by,
            by,
            cy,
        }
    }

    /// The eased progress at time `t` (0 to 1); between the ends it may leave 0..=1.
    pub fn at(&self, t: f32) -> f32 {
        const PRECISION: f32 = 1e-6;
        let t = t.clamp(0.0, 1.0);
        let x = |s: f32| ((self.ax * s + self.bx) * s + self.cx) * s;
        // Newton's method finds the parameter for x = t in a few steps; bisection covers flat slopes.
        let mut s = t;
        for _ in 0..8 {
            let error = x(s) - t;
            let slope = (3.0 * self.ax * s + 2.0 * self.bx) * s + self.cx;
            if error.abs() < PRECISION || slope.abs() < PRECISION {
                break;
            }
            s -= error / slope;
        }
        if !(0.0..=1.0).contains(&s) || (x(s) - t).abs() >= PRECISION {
            let (mut low, mut high) = (0.0, 1.0);
            s = t;
            for _ in 0..32 {
                if x(s) < t {
                    low = s;
                } else {
                    high = s;
                }
                s = (low + high) / 2.0;
            }
        }
        ((self.ay * s + self.by) * s + self.cy) * s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Curve; 6] = [
        Curve::STANDARD,
        Curve::ENTER,
        Curve::EXIT,
        Curve::OUT_CUBIC,
        Curve::OUT_BACK,
        Curve::LINEAR,
    ];

    #[test]
    fn curves_start_at_0_and_end_at_1() {
        for curve in ALL {
            assert_eq!(curve.at(0.0), 0.0, "{curve:?}");
            assert!((curve.at(1.0) - 1.0).abs() < 1e-5, "{curve:?}");
            assert_eq!(curve.at(-1.0), 0.0);
            assert!((curve.at(2.0) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn solves_x_for_the_time() {
        // CSS `ease` at half time; the value browsers compute.
        assert!((Curve::new(0.25, 0.1, 0.25, 1.0).at(0.5) - 0.8024).abs() < 1e-3);
        for t in [0.1, 0.3, 0.77] {
            assert!((Curve::LINEAR.at(t) - t).abs() < 1e-5);
        }
    }

    #[test]
    fn shapes_match_their_use() {
        assert!(Curve::STANDARD.at(0.5) > 0.5);
        assert!(Curve::ENTER.at(0.5) > 0.5);
        assert!(Curve::EXIT.at(0.5) < 0.5);
        assert!((1..100).any(|step| Curve::OUT_BACK.at(step as f32 / 100.0) > 1.0));
        for curve in [Curve::STANDARD, Curve::ENTER, Curve::EXIT, Curve::OUT_CUBIC] {
            let values: Vec<f32> = (0..=100)
                .map(|step| curve.at(step as f32 / 100.0))
                .collect();
            assert!(
                values.windows(2).all(|pair| pair[0] <= pair[1] + 1e-6),
                "{curve:?}"
            );
        }
    }
}

// SPDX-FileCopyrightText: (C) 2026 Pawel Jankiewicz, SARDONYX
// SPDX-License-Identifier: MIT
//! Reads the SVG of an icon into lines, circles and rectangles.
//!
//! Supported subset: `<path>`(`M L H V C A Z`), `<circle>` and `<rect>`.

/// `[x, y]` in the 24x24 view box.
pub(crate) type Point = [f32; 2];

/// What an icon is drawn with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Shape {
    /// The curves of a path are lines already.
    Path {
        closed: bool,
        points: Vec<Point>,
    },
    Circle {
        center: Point,
        radius: f32,
    },
    Rect {
        min: Point,
        size: Point,
        corner: f32,
    },
}

/// e.g. `<path d="M5 12h14" />` -> one [`Shape::Path`] of `[5, 12]`, `[19, 12]`
pub(crate) fn shapes(svg: &str) -> Vec<Shape> {
    let mut pen = Pen::default();
    for chunk in svg.split('<') {
        let tag = chunk.split('>').next().unwrap_or_default().trim().trim_end_matches('/');
        let num = |name: &str| attr(tag, name).and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);

        match tag.split_ascii_whitespace().next() {
            Some("path") => {
                if let Some(d) = attr(tag, "d") {
                    pen.path(d);
                }
            }
            Some("circle") => pen.shapes.push(Shape::Circle { center: [num("cx"), num("cy")], radius: num("r") }),
            Some("rect") => {
                let (min, size) = ([num("x"), num("y")], [num("width"), num("height")]);
                pen.shapes.push(Shape::Rect { min, size, corner: num("rx") });
            }
            _ => {}
        }
    }
    pen.shapes
}

/// Extract the value of ` name="value"` from a tag string.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let after = &rest[i..][name.len()..];
        if rest[..i].ends_with(' ')
            && let Some(value) = after.strip_prefix("=\"")
        {
            return value.split('"').next();
        }
        rest = after;
    }
    None
}

// ── Path ────────────────────────────────────────────────────────

/// Draws the paths.
#[derive(Default)]
struct Pen {
    shapes: Vec<Shape>,
    /// Current subpath.
    points: Vec<Point>,
    /// Current point.
    cur: Point,
    /// Subpath start.
    start: Point,
}

const CUBIC_SEGMENTS: usize = 8;

impl Pen {
    fn line_to(&mut self, p: Point) {
        self.cur = p;
        self.points.push(p);
    }

    fn flush(&mut self, closed: bool) {
        if self.points.len() >= 2 {
            self.shapes.push(Shape::Path { closed, points: std::mem::take(&mut self.points) });
        } else {
            self.points.clear();
        }
    }

    /// Paint an SVG path `d` attribute.
    ///
    /// Each `<path>` starts with no current point, so its first `m` is from the origin: e.g., in
    /// `ArrowRight`, `m12 5` of the 2nd path is `(12, 5)`, not `(12, 5)` from the end `(19, 12)` of the 1st.
    fn path(&mut self, d: &str) {
        self.cur = [0.0; 2];
        self.start = [0.0; 2];
        let tokens = tokenize(d);
        let mut cmd = b'M';
        let mut i = 0;

        while i < tokens.len() {
            if let Token::Command(c) = tokens[i] {
                cmd = c;
                i = i.saturating_add(1);
                if c.eq_ignore_ascii_case(&b'z') {
                    self.cur = self.start;
                    self.flush(true);
                    continue;
                }
            }

            let n = match cmd.to_ascii_uppercase() {
                b'H' | b'V' => 1,
                b'M' | b'L' => 2,
                b'C' => 6,
                b'A' => 7,
                _ => 0, // unsupported
            };
            let mut args = [0.0_f32; 7];
            let enough = n > 0
                && tokens.get(i..i.saturating_add(n)).is_some_and(|ts| {
                    ts.iter().zip(&mut args).all(|(t, arg)| match t {
                        Token::Number(v) => {
                            *arg = *v;
                            true
                        }
                        Token::Command(_) => false,
                    })
                });
            if !enough {
                i = i.saturating_add(1);
                continue;
            }
            i = i.saturating_add(n);

            self.command(cmd, &args);
            // After M, implicit repeats become L
            match cmd {
                b'M' => cmd = b'L',
                b'm' => cmd = b'l',
                _ => {}
            }
        }

        self.flush(false);
    }

    fn command(&mut self, cmd: u8, a: &[f32; 7]) {
        let o = if cmd.is_ascii_lowercase() { self.cur } else { [0.0; 2] };
        let at = |x: f32, y: f32| [x + o[0], y + o[1]];

        match cmd.to_ascii_uppercase() {
            b'M' => {
                self.flush(false);
                self.start = at(a[0], a[1]);
                self.line_to(self.start);
            }
            b'L' => self.line_to(at(a[0], a[1])),
            b'H' => self.line_to([a[0] + o[0], self.cur[1]]),
            b'V' => self.line_to([self.cur[0], a[0] + o[1]]),
            b'C' => self.cubic(at(a[0], a[1]), at(a[2], a[3]), at(a[4], a[5])),
            b'A' => self.arc(a[0], a[1], a[2], a[3] != 0.0, a[4] != 0.0, at(a[5], a[6])),
            _ => {}
        }
    }

    #[expect(clippy::suboptimal_flops, reason = "the formula of the curve, as it is written")]
    fn cubic(&mut self, p1: Point, p2: Point, p3: Point) {
        let p0 = self.cur;
        for i in 1..=CUBIC_SEGMENTS {
            let t = i as f32 / CUBIC_SEGMENTS as f32;
            let u = 1.0 - t;
            let on_axis = |axis: usize| {
                p0[axis] * (u * u * u)
                    + p1[axis] * (3.0 * u * u * t)
                    + p2[axis] * (3.0 * u * t * t)
                    + p3[axis] * (t * t * t)
            };
            self.points.push([on_axis(0), on_axis(1)]);
        }
        self.cur = p3;
    }

    /// Convert an SVG arc to cubic Bézier segments (SVG spec endpoint-to-center parameterisation).
    fn arc(&mut self, rx: f32, ry: f32, x_rotation_deg: f32, large_arc: bool, sweep: bool, end: Point) {
        let start = self.cur;

        // Degenerate: zero radius → line
        if rx.abs() < 1e-6 || ry.abs() < 1e-6 {
            self.line_to(end);
            return;
        }

        let (mut rx, mut ry) = (rx.abs(), ry.abs());
        let (sin_phi, cos_phi) = x_rotation_deg.to_radians().sin_cos();

        // Step 1: compute (x1', y1') in rotated coordinate system
        let d = [(start[0] - end[0]) / 2.0, (start[1] - end[1]) / 2.0];
        let x1p = f32::mul_add(sin_phi, d[1], cos_phi * d[0]);
        let y1p = f32::mul_add(cos_phi, d[1], -sin_phi * d[0]);

        // Step 2: correct radii if too small
        let (x1p2, y1p2) = (x1p * x1p, y1p * y1p);
        let lambda = x1p2 / (rx * rx) + y1p2 / (ry * ry);
        if lambda > 1.0 {
            let sqrt_lambda = lambda.sqrt();
            rx *= sqrt_lambda;
            ry *= sqrt_lambda;
        }
        let (rx2, ry2) = (rx * rx, ry * ry);

        // Step 3: compute center point (cx', cy')
        let num = f32::mul_add(ry2, -x1p2, f32::mul_add(rx2, -y1p2, rx2 * ry2)).max(0.0);
        let den = f32::mul_add(ry2, x1p2, rx2 * y1p2);
        let sq = if den > 0.0 { (num / den).sqrt() } else { 0.0 };
        let sign = if large_arc == sweep { -1.0 } else { 1.0 };
        let cxp = sign * sq * (rx * y1p / ry);
        let cyp = sign * sq * (-(ry * x1p / rx));

        // Step 4: compute center in original coordinates
        let mid = [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0];
        let center =
            [f32::mul_add(sin_phi, -cyp, cos_phi * cxp) + mid[0], f32::mul_add(cos_phi, cyp, sin_phi * cxp) + mid[1]];

        // Step 5: compute start angle and sweep angle
        let theta1 = angle_between(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
        let mut dtheta = angle_between((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
        if !sweep && dtheta > 0.0 {
            dtheta -= std::f32::consts::TAU;
        } else if sweep && dtheta < 0.0 {
            dtheta += std::f32::consts::TAU;
        }

        // Step 6: approximate arc with cubic Bézier segments
        let n_segs = ((dtheta.abs() / std::f32::consts::FRAC_PI_4).ceil() as usize).max(1);
        let seg_angle = dtheta / n_segs as f32;

        // Point on the rotated ellipse at angle `a`, offset by `alpha` along its tangent.
        let ellipse = |a: f32, alpha: f32| {
            let (sin, cos) = a.sin_cos();
            let ex = (alpha * -rx).mul_add(sin, rx * cos);
            let ey = (alpha * ry).mul_add(cos, ry * sin);
            [
                f32::mul_add(sin_phi, -ey, f32::mul_add(cos_phi, ex, center[0])),
                f32::mul_add(cos_phi, ey, f32::mul_add(sin_phi, ex, center[1])),
            ]
        };

        for i in 0..n_segs {
            let a1 = seg_angle.mul_add(i as f32, theta1);
            let a2 = a1 + seg_angle;
            let half = (a2 - a1) / 2.0;
            let alpha = half.sin() * (3.0_f32.mul_add((2.0 * half).tan().powi(2), 4.0).sqrt() - 1.0) / 3.0;

            self.cur = ellipse(a1, 0.0);
            self.cubic(ellipse(a1, alpha), ellipse(a2, -alpha), ellipse(a2, 0.0));
        }
        self.cur = end;
    }
}

fn angle_between(ux: f32, uy: f32, vx: f32, vy: f32) -> f32 {
    let dot = uy.mul_add(vy, ux * vx);
    let len = ux.hypot(uy) * vx.hypot(vy);
    let angle = (dot / len).clamp(-1.0, 1.0).acos();
    if uy.mul_add(-vx, ux * vy) < 0.0 { -angle } else { angle }
}

// ── Tokenizer ───────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
enum Token {
    Command(u8),
    Number(f32),
}

fn tokenize(d: &str) -> Vec<Token> {
    let bytes = d.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        let ch = bytes[i];

        if ch.is_ascii_alphabetic() {
            tokens.push(Token::Command(ch));
            i = i.saturating_add(1);
            continue;
        }

        if matches!(ch, b'-' | b'+' | b'.') || ch.is_ascii_digit() {
            let start = i;
            let skip_digits = |mut i: usize| {
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i = i.saturating_add(1);
                }
                i
            };

            // Leading sign
            if matches!(ch, b'-' | b'+') {
                i = i.saturating_add(1);
            }
            // Integer part
            i = skip_digits(i);
            // Decimal part
            if bytes.get(i) == Some(&b'.') {
                i = skip_digits(i.saturating_add(1));
            }

            if let Ok(v) = d[start..i].parse::<f32>() {
                tokens.push(Token::Number(v));
            }
            continue;
        }

        i = i.saturating_add(1); // whitespace, ',' etc.
    }

    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_is_lines_and_circles() {
        let search = shapes(r#"<path d="m21 21-4 -4" /> <circle cx="11" cy="11" r="8" />"#);
        let path = Shape::Path { closed: false, points: vec![[21.0, 21.0], [17.0, 17.0]] };
        assert_eq!(search, [path, Shape::Circle { center: [11.0, 11.0], radius: 8.0 }]);
    }

    #[test]
    fn tokenize_implicit_decimals() {
        // "a.5.5 0 0 1 .923 0" → a, .5, .5, 0, 0, 1, .923, 0
        let tokens = tokenize("a.5.5 0 0 1 .923 0L11-.16");
        let nums: Vec<f32> = tokens
            .iter()
            .filter_map(|t| match t {
                Token::Number(v) => Some(*v),
                Token::Command(_) => None,
            })
            .collect();
        assert_eq!(nums, [0.5, 0.5, 0.0, 0.0, 1.0, 0.923, 0.0, 11.0, -0.16]);
    }

    #[test]
    fn attr_requires_word_boundary() {
        let tag = r#"rect width="18" height="11" x="3" y="11" rx="2" ry="2""#;
        assert_eq!(attr(tag, "x"), Some("3"));
        assert_eq!(attr(tag, "rx"), Some("2"));
        assert_eq!(attr(tag, "r"), None);
    }
}

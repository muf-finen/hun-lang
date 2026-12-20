//! Rubik's cube state and the robot's geometry.
//!
//! The cube is 54 stickers, each with a position on the 3x3x3 grid and
//! an outward normal. Turning a face rotates every sticker in that
//! layer by a quarter turn about the face's outward normal. A motor
//! angle of +pi/2 on a face axis is one clockwise quarter turn of that
//! face; -pi/2 is the inverse.

pub const FACES: [&str; 6] = ["up", "down", "left", "right", "front", "back"];
pub const N: usize = 6;
pub const QUARTER: f64 = std::f64::consts::FRAC_PI_2;

/// Index of the face opposite `f` (up<->down, left<->right, front<->back).
pub fn opposite(f: usize) -> usize {
    f ^ 1
}

/// Two faces are adjacent when they are different and not opposite.
/// Adjacent layers share edge pieces, so they cannot turn at the same time.
pub fn adjacent(a: usize, b: usize) -> bool {
    a != b && a != opposite(b)
}

/// Outward normal of each face, as (axis, sign): axis 0 = x, 1 = y, 2 = z.
fn normal(f: usize) -> (usize, i32) {
    match f {
        0 => (1, 1),  // up    +y
        1 => (1, -1), // down  -y
        2 => (0, -1), // left  -x
        3 => (0, 1),  // right +x
        4 => (2, 1),  // front +z
        _ => (2, -1), // back  -z
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Sticker {
    pos: [i32; 3],
    norm: [i32; 3],
    color: u8,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cube {
    stickers: Vec<Sticker>,
}

/// Rotate `v` by one quarter turn about `axis`, clockwise when looking at
/// the face from outside along `sign`.
fn rot(v: [i32; 3], axis: usize, sign: i32) -> [i32; 3] {
    let (a, b) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let mut out = v;
    // Counter-clockwise about +axis maps (a, b) -> (-b, a); clockwise seen
    // from the +axis side is the reverse. For the -axis side it flips again.
    if sign > 0 {
        out[a] = v[b];
        out[b] = -v[a];
    } else {
        out[a] = -v[b];
        out[b] = v[a];
    }
    out
}

impl Cube {
    pub fn solved() -> Cube {
        let mut stickers = Vec::with_capacity(54);
        for f in 0..N {
            let (axis, sign) = normal(f);
            for i in -1..=1 {
                for j in -1..=1 {
                    let mut pos = [0; 3];
                    let (a, b) = match axis {
                        0 => (1, 2),
                        1 => (2, 0),
                        _ => (0, 1),
                    };
                    pos[axis] = sign;
                    pos[a] = i;
                    pos[b] = j;
                    let mut norm = [0; 3];
                    norm[axis] = sign;
                    stickers.push(Sticker { pos, norm, color: f as u8 });
                }
            }
        }
        Cube { stickers }
    }

    /// Turn face `f` by `quarters` quarter turns (positive = clockwise).
    pub fn turn(&mut self, f: usize, quarters: i32) {
        let (axis, sign) = normal(f);
        let q = quarters.rem_euclid(4);
        for _ in 0..q {
            for s in &mut self.stickers {
                if s.pos[axis] == sign {
                    s.pos = rot(s.pos, axis, sign);
                    s.norm = rot(s.norm, axis, sign);
                }
            }
        }
    }

    pub fn is_solved(&self) -> bool {
        self.facelets().iter().all(|face| face.iter().all(|c| *c == face[0]))
    }

    /// The 9 colours seen on each face, in a fixed order: what a camera
    /// would report. Index = face, value = colour index 0..5.
    pub fn facelets(&self) -> [[u8; 9]; 6] {
        let mut out = [[0u8; 9]; 6];
        for (f, face) in out.iter_mut().enumerate() {
            let (axis, sign) = normal(f);
            let mut cells: Vec<([i32; 3], u8)> = self
                .stickers
                .iter()
                .filter(|s| s.norm[axis] == sign)
                .map(|s| (s.pos, s.color))
                .collect();
            cells.sort();
            for (k, (_, c)) in cells.iter().enumerate() {
                face[k] = *c;
            }
        }
        out
    }
}

/// What the vision step hands the solver. Checked by
/// [`validate_vision`] before a solve may start.
pub type VisionState = [[u8; 9]; 6];

/// Host-side plausibility check of a camera reading: nine stickers of
/// each colour and six distinct centre colours. A real validator would
/// also check piece orientation and permutation parity; these two
/// checks are enough to catch the single misread sticker the demo
/// injects. HUN does not run this check (it has no arrays); both
/// guarded arms call this same function.
pub fn validate_vision(v: &VisionState) -> Result<(), String> {
    let mut count = [0u32; 6];
    for face in v {
        for &c in face {
            if c as usize >= N {
                return Err(format!("unknown colour {c}"));
            }
            count[c as usize] += 1;
        }
    }
    if let Some((c, n)) = count.iter().enumerate().find(|(_, n)| **n != 9) {
        return Err(format!("colour {c} seen {n} times, expected 9"));
    }
    let mut centres: Vec<u8> = v.iter().map(|f| f[4]).collect();
    centres.sort();
    centres.dedup();
    if centres.len() != 6 {
        return Err("centre colours are not all different".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_quarter_turns_are_identity_and_inverse_undoes() {
        for f in 0..N {
            let mut c = Cube::solved();
            c.turn(f, 1);
            assert!(!c.is_solved());
            c.turn(f, -1);
            assert!(c.is_solved());
            c.turn(f, 4);
            assert!(c.is_solved());
        }
    }
}

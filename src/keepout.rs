//! D102: keep-out zones.
//!
//! A robot may describe its arm as a serial joint chain (`chain:`), the
//! size of the body around it (`body:`), boxes the body must not enter
//! (`keepout:`) and a box it must stay inside (`keepin:`). All lengths are
//! metres and all boxes are axis-aligned in the chain's base frame.
//!
//! The body is a capsule of radius `radius` around every straight segment
//! between consecutive joint frames (the skeleton of the arm). Its
//! distance to a box is computed exactly, not sampled.
//!
//! After each round the engine checks the straight joint-space move from
//! the pose the round started at to the pose it ends at (`Kin::move_violation`).
//! The move is cut into samples close enough that no point of the skeleton
//! travels more than `step` between two of them, and at every sample the
//! capsules are grown by `step / 2 + track`. The travel bound holds for any
//! pose: a revolute joint turning by `d` moves a point at most `d` times the
//! point's distance from the joint, and that distance is at most the summed
//! length of the frames between them. So a move called clear stays at least
//! `track` away from every zone along the whole straight path, as far as
//! the chain and the radius describe the arm.
//!
//! Not covered: the real arm's shape beyond the capsules, the measured
//! position (zones check commands; `track` is how far the arm may lag),
//! self-collision, moving obstacles, a controller that leaves the straight
//! joint-space path by more than `track`.

use crate::parser::Robot;

/// Kind of one chain entry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LinkKind {
    Revolute,
    Prismatic,
    Fixed,
}

/// One joint of the chain, in URDF terms: the transform from the parent
/// frame (`xyz` in metres, `rpy` in radians, applied as URDF does:
/// R = Rz(yaw) Ry(pitch) Rx(roll)), then the motion of the joint about or
/// along `axis`. `joint` is the HUN joint that drives it (None for fixed).
#[derive(Debug, Clone, PartialEq)]
pub struct ChainLink {
    pub joint: Option<String>,
    pub kind: LinkKind,
    pub xyz: [f64; 3],
    pub rpy: [f64; 3],
    pub axis: [f64; 3],
    pub line: usize,
}

/// An axis-aligned box, metres.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub name: String,
    pub lo: [f64; 3],
    pub hi: [f64; 3],
}

/// The zone declaration of a robot, as parsed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Zones {
    pub chain: Vec<ChainLink>,
    /// `body:` given (radius, track, step); `None` if the line is missing.
    pub body: Option<Body>,
    pub keepout: Vec<Zone>,
    pub keepin: Option<Zone>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub radius: f64,
    /// How far the robot description may be from the real robot (link
    /// lengths, joint zero offsets, mounting), added to the radius.
    pub calibration: f64,
    pub track: f64,
    pub step: f64,
    /// `"sha256:<hex>"` of the robot description the chain was read from,
    /// as written by `hun-interp policy compile`. Recorded, not checked by
    /// the engine (the chain itself is in the program).
    pub urdf: Option<String>,
}

/// Smallest `step` accepted (0.1 mm): a finer step only makes the check
/// slower, and below it the sample count can grow past any round budget.
pub const MIN_STEP_M: f64 = 1e-4;
/// The check's work budget per move, in work units (D102). It is a count
/// of operations, not a time.
///
/// One work unit is one of:
/// - placing one link frame in forward kinematics (`fk` does one per link
///   of the chain, every time it runs);
/// - one capsule-to-zone test in `segments_hit` (one skeleton segment
///   against one keep-out box, or against the keep-in box).
///
/// A checked pose costs at most `links * (zones + 1)` units (`pose_work`):
/// `links` for the kinematics and at most `links * zones` tests (fewer when
/// a hit ends the scan). A move checked at `s` intervals checks `s + 1`
/// poses, so it costs at most `(s + 1) * links * (zones + 1)` units
/// (`move_work`). Outside the count is a fixed setup per move that does
/// not grow with the move: converting each joint to SI, summing the travel
/// bound and this arithmetic, a few operations per joint.
///
/// The count is computed in u64 with checked arithmetic. A count that is
/// NaN, infinite or overflows is `None` and treated as over the budget.
/// `move_violation` computes it before it checks any pose and refuses the
/// move when it is over, so no move ever does more than `MAX_WORK` units.
/// The compiler refuses a robot whose rate caps allow a move over the
/// budget (`declaration_violation`), so the run-time refusal is a backstop.
///
/// What a unit costs in time depends on the machine. Measured times, per
/// machine, are in `measure/keepout/results/budget-bench.txt`.
pub const MAX_WORK: u64 = 40_000;

/// Work units for a move checked with capsules sampled at `step` along a
/// travel bound of `travel` metres, at `pose_work` units per pose (see
/// `MAX_WORK`): `(s + 1) * pose_work` with `s = max(1, ceil(travel / step))`.
/// `None` when `travel / step` is NaN or infinite, or when the count does
/// not fit in u64. A count above `MAX_WORK` is returned as it is.
pub fn move_work(travel: f64, step: f64, pose_work: u64) -> Option<u64> {
    let x = (travel / step).ceil();
    // NaN.max(1.0) would be 1.0, so NaN is refused before the max.
    if x.is_nan() || x.is_infinite() || x < 0.0 {
        return None;
    }
    let s = x.max(1.0);
    // Above this, s + 1 poses at one unit each are already over any
    // budget that fits in u64; the cast below is exact for smaller values.
    if s >= 9.0e15 {
        return None;
    }
    (s as u64).checked_add(1)?.checked_mul(pose_work)
}
/// Added to every margin so that f64 rounding can only make the check
/// stricter, never looser.
pub const EPSILON_M: f64 = 1e-9;

/// Unit factor to radians or metres for a joint in this unit, or None if
/// the unit cannot drive a link of this kind.
pub fn unit_factor(kind: LinkKind, unit: &str) -> Option<f64> {
    match (kind, unit) {
        (LinkKind::Revolute, "rad") => Some(1.0),
        (LinkKind::Revolute, "deg") => Some(std::f64::consts::PI / 180.0),
        (LinkKind::Prismatic, "m") => Some(1.0),
        (LinkKind::Prismatic, "mm") => Some(1e-3),
        _ => None,
    }
}

/// The compile-time rules for a robot's zones. `None` = fine (or no zones).
pub fn declaration_violation(r: &Robot) -> Option<String> {
    let z = r.zones.as_ref()?;
    if z.chain.is_empty() {
        return Some("keep-out zones need `chain:`, the joint chain of the arm (D102)".into());
    }
    let Some(body) = &z.body else {
        return Some("keep-out zones need `body:` with radius, calibration, track and step (D102)".into());
    };
    if z.keepout.is_empty() && z.keepin.is_none() {
        return Some("`chain:` and `body:` need at least one `keepout:` box or a `keepin:` box to check (D102)".into());
    }
    if r.hold_zero {
        return Some("keep-out zones cannot be used with `hold: zero`: setting joints to 0 is itself a move that the zone check never sees; use `hold: keep` (D102)".into());
    }
    let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
    let mut seen: Vec<&str> = Vec::new();
    for l in &z.chain {
        let at = format!("line {}: chain", l.line);
        if !finite(&l.xyz) || !finite(&l.rpy) || !finite(&l.axis) {
            return Some(format!("{at}: every number must be finite (D102)"));
        }
        if let Some(j) = &l.joint {
            let Some(unit) = r.joints.iter().find(|(n, _)| n == j).map(|(_, u)| u) else {
                return Some(format!("{at}: '{j}' is not a declared joint (D102)"));
            };
            if unit_factor(l.kind, unit).is_none() {
                let want = if l.kind == LinkKind::Revolute { "rad or deg" } else { "m or mm" };
                let kind = if l.kind == LinkKind::Revolute { "revolute" } else { "prismatic" };
                return Some(format!("{at}: joint '{j}' is {unit}, but a {kind} link needs a joint in {want} (D102)"));
            }
            if seen.contains(&j.as_str()) {
                return Some(format!("{at}: joint '{j}' drives two links of the chain; list it twice and the check would describe another arm (D102)"));
            }
            seen.push(j);
            let n = norm(l.axis);
            // NaN fails too: the axis must be a real direction.
            if n.is_nan() || n <= 1e-9 {
                return Some(format!("{at}: joint '{j}' has a zero axis (D102)"));
            }
        }
    }
    if !(body.radius.is_finite() && body.radius > 0.0) {
        return Some("body: radius must be a finite length above 0 (D102)".into());
    }
    if !(body.calibration.is_finite() && body.calibration >= 0.0) {
        return Some("body: calibration must be a finite length, 0 or more (D102)".into());
    }
    if !(body.track.is_finite() && body.track >= 0.0) {
        return Some("body: track must be a finite length, 0 or more (D102)".into());
    }
    if !(body.step.is_finite() && body.step >= MIN_STEP_M) {
        return Some(format!("body: step must be a finite length of at least {MIN_STEP_M}m (D102)"));
    }
    if let Some(h) = &body.urdf {
        let ok = h.strip_prefix("sha256:").is_some_and(|x| x.len() == 64 && x.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        if !ok {
            return Some(format!("body: urdf must be \"sha256:\" and 64 lower-case hex digits, found {h:?} (D102)"));
        }
    }
    let mut names: Vec<&str> = Vec::new();
    for b in z.keepout.iter().chain(z.keepin.iter()) {
        let what = if z.keepin.as_ref().is_some_and(|k| std::ptr::eq(k, b)) { "keepin".to_string() } else { format!("keepout '{}'", b.name) };
        if !finite(&b.lo) || !finite(&b.hi) {
            return Some(format!("{what}: every bound must be finite (D102)"));
        }
        if (0..3).any(|k| b.lo[k] >= b.hi[k]) {
            return Some(format!("{what}: each axis needs low below high (D102)"));
        }
        if names.contains(&b.name.as_str()) {
            return Some(format!("keepout '{}' is declared twice (D102)", b.name));
        }
        names.push(&b.name);
    }
    if let Some(k) = &z.keepin {
        if (0..3).any(|i| k.hi[i] - k.lo[i] <= 2.0 * (body.radius + body.calibration)) {
            return Some("keepin: the box is too small for the body's radius on some axis (D102)".into());
        }
    }
    if !z.chain.iter().any(|l| l.joint.is_some()) {
        return Some("chain: no link is driven by a joint, so nothing would ever move (D102)".into());
    }
    let mut kin = Kin::new(r)?;
    if let Some(msg) = kin.fixed_part_violation() {
        return Some(msg);
    }
    let work = kin.max_work();
    // Over the budget, or not countable (NaN, infinite, overflow): refused.
    if work.is_none_or(|w| w > MAX_WORK) {
        return Some(format!(
            "keep-out: the rate caps allow a move whose check needs {} work units ({} links x ({} zones + 1) units per pose), more than the budget of {MAX_WORK} units; lower the joints' ratelimits (a joint without one counts its whole range), raise body: step, or use fewer zones (D102)",
            work.map_or_else(|| "more than can be counted".to_string(), |w| w.to_string()),
            kin.links.len(),
            kin.zone_count(),
        ));
    }
    None
}

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

type M3 = [[f64; 3]; 3];

fn mat_mul(a: &M3, b: &M3) -> M3 {
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}

fn mat_vec(a: &M3, v: [f64; 3]) -> [f64; 3] {
    [
        a[0][0] * v[0] + a[0][1] * v[1] + a[0][2] * v[2],
        a[1][0] * v[0] + a[1][1] * v[1] + a[1][2] * v[2],
        a[2][0] * v[0] + a[2][1] * v[1] + a[2][2] * v[2],
    ]
}

fn rpy_matrix(r: f64, p: f64, y: f64) -> M3 {
    let (sr, cr, sp, cp, sy, cy) = (r.sin(), r.cos(), p.sin(), p.cos(), y.sin(), y.cos());
    [
        [cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr],
        [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr],
        [-sp, cp * sr, cp * cr],
    ]
}

/// Rotation by `q` about the unit vector `a`.
fn axis_angle(a: [f64; 3], q: f64) -> M3 {
    let [x, y, z] = a;
    let (s, c) = q.sin_cos();
    let t = 1.0 - c;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

struct KLink {
    kind: LinkKind,
    rot: M3,
    xyz: [f64; 3],
    axis: [f64; 3],
    /// Index into the joint values, for a movable link.
    q: Option<usize>,
    /// Name used in messages: the joint, or "fixed link <n>".
    label: String,
}

/// The run-time checker built from a robot's zones.
pub struct Kin {
    links: Vec<KLink>,
    /// HUN joint per value, in chain order, and its factor to rad or m.
    joints: Vec<String>,
    factor: Vec<f64>,
    /// Per value: bound on how far any skeleton point moves per unit of
    /// that joint's own value (rad or m), see the module doc.
    reach: Vec<f64>,
    radius: f64,
    track: f64,
    step: f64,
    /// Largest travel of each joint in one round (rad or m): its rate cap,
    /// or its whole range when it has none.
    cap: Vec<f64>,
    /// For `diagnostics` only (never read by the check): each joint's unit,
    /// its limits in that unit, and whether `cap` is a rate cap.
    units: Vec<String>,
    limits: Vec<(f64, f64)>,
    capped: Vec<bool>,
    keepout: Vec<Zone>,
    keepin: Option<Zone>,
    frames: Vec<[f64; 3]>,
    qa: Vec<f64>,
    qb: Vec<f64>,
    qs: Vec<f64>,
    /// Work units done so far (unit tests only; see `MAX_WORK`).
    #[cfg(test)]
    used: std::cell::Cell<u64>,
}

impl Kin {
    /// The checker for a robot that passed `declaration_violation`, or None
    /// when it declares no zones.
    pub fn new(r: &Robot) -> Option<Kin> {
        let z = r.zones.as_ref()?;
        let body = z.body.as_ref()?;
        let mut links = Vec::new();
        let mut joints = Vec::new();
        let mut factor = Vec::new();
        let mut range = Vec::new();
        let mut cap = Vec::new();
        let (mut units, mut limits, mut capped) = (Vec::new(), Vec::new(), Vec::new());
        for (i, l) in z.chain.iter().enumerate() {
            let n = norm(l.axis);
            let axis = if n > 0.0 { [l.axis[0] / n, l.axis[1] / n, l.axis[2] / n] } else { [0.0; 3] };
            let q = match (&l.joint, l.kind) {
                (Some(j), LinkKind::Revolute | LinkKind::Prismatic) => {
                    let unit = r.joints.iter().find(|(m, _)| m == j).map(|(_, u)| u.as_str()).unwrap_or("");
                    let f = unit_factor(l.kind, unit).unwrap_or(f64::NAN);
                    let (lo, hi) = r.limits.iter().find(|(m, _, _, _)| m == j).map(|(_, lo, hi, _)| (*lo * f, *hi * f)).unwrap_or((f64::NAN, f64::NAN));
                    let rate = r.ratelimits.iter().find(|(m, _, _)| m == j).map(|(_, v, _)| v * f);
                    cap.push(rate.unwrap_or(hi - lo));
                    units.push(unit.to_string());
                    limits.push(r.limits.iter().find(|(m, _, _, _)| m == j).map(|(_, lo, hi, _)| (*lo, *hi)).unwrap_or((f64::NAN, f64::NAN)));
                    capped.push(rate.is_some());
                    joints.push(j.clone());
                    factor.push(f);
                    range.push(lo.abs().max(hi.abs()));
                    Some(joints.len() - 1)
                }
                _ => None,
            };
            // The skeleton segment of link i runs from the frame before it
            // to the frame it ends at.
            let label = match &l.joint {
                Some(j) => format!("the link ending at joint '{j}'"),
                None => format!("the link ending at fixed frame {}", i + 1),
            };
            links.push(KLink { kind: l.kind, rot: rpy_matrix(l.rpy[0], l.rpy[1], l.rpy[2]), xyz: l.xyz, axis, q, label });
        }
        // reach: for the joint of link i, every skeleton point after it is
        // within the summed frame offsets of the later links, plus the most
        // a later prismatic joint can extend.
        let mut reach = vec![0.0; joints.len()];
        for (i, l) in links.iter().enumerate() {
            let Some(k) = l.q else { continue };
            if l.kind == LinkKind::Prismatic {
                reach[k] = 1.0;
                continue;
            }
            let mut s = 0.0;
            for later in &links[i + 1..] {
                s += norm(later.xyz);
                if let (LinkKind::Prismatic, Some(m)) = (later.kind, later.q) {
                    s += range[m];
                }
            }
            reach[k] = s;
        }
        let n = joints.len();
        Some(Kin {
            frames: vec![[0.0; 3]; links.len() + 1],
            links,
            joints,
            factor,
            reach,
            radius: body.radius + body.calibration,
            track: body.track,
            step: body.step,
            cap,
            units,
            limits,
            capped,
            keepout: z.keepout.clone(),
            keepin: z.keepin.clone(),
            qa: vec![0.0; n],
            qb: vec![0.0; n],
            qs: vec![0.0; n],
            #[cfg(test)]
            used: std::cell::Cell::new(0),
        })
    }

    /// Parse and gate `src`, then build its checker (tests and tools).
    pub fn from_source(src: &str) -> Result<Option<Kin>, String> {
        let prog = crate::compile_gate(src)?;
        Ok(Kin::new(&prog.robot))
    }

    /// The HUN joints that drive the chain, in chain order. Joint values
    /// passed to the checks follow this order, in each joint's own unit.
    pub fn joints(&self) -> &[String] {
        &self.joints
    }

    /// The distance every accepted move keeps from every zone.
    pub fn track(&self) -> f64 {
        self.track
    }

    /// The margin a pose must keep from every zone at the start and the
    /// end of a move, and a seed pose at session open.
    pub fn move_margin(&self) -> f64 {
        self.step / 2.0 + self.track
    }

    /// Frame origins for joint values `q` (rad or m), into `self.frames`.
    fn fk(&mut self, q: &[f64]) {
        #[cfg(test)]
        self.used.set(self.used.get() + self.links.len() as u64);
        let mut rot = IDENTITY;
        let mut pos = [0.0; 3];
        self.frames[0] = pos;
        for (i, l) in self.links.iter().enumerate() {
            let off = mat_vec(&rot, l.xyz);
            pos = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
            rot = mat_mul(&rot, &l.rot);
            if let Some(k) = l.q {
                match l.kind {
                    LinkKind::Revolute => rot = mat_mul(&rot, &axis_angle(l.axis, q[k])),
                    LinkKind::Prismatic => {
                        let d = mat_vec(&rot, l.axis);
                        pos = [pos[0] + d[0] * q[k], pos[1] + d[1] * q[k], pos[2] + d[2] * q[k]];
                    }
                    LinkKind::Fixed => {}
                }
            }
            self.frames[i + 1] = pos;
        }
    }

    /// The first zone the pose in `self.frames` touches with the capsules
    /// grown by `grow`, as (zone, segment label).
    fn pose_hit(&self, grow: f64) -> Option<(String, String)> {
        self.segments_hit(grow, self.frames.len() - 1)
    }

    /// `pose_hit` for the first `n` segments only.
    fn segments_hit(&self, grow: f64, n: usize) -> Option<(String, String)> {
        let r = self.radius + grow + EPSILON_M;
        for (i, w) in self.frames.windows(2).enumerate().take(n) {
            let (a, b) = (w[0], w[1]);
            for z in &self.keepout {
                #[cfg(test)]
                self.used.set(self.used.get() + 1);
                if segment_box_dist2(a, b, z) <= r * r {
                    return Some((format!("keepout '{}'", z.name), self.links[i].label.clone()));
                }
            }
            if let Some(k) = &self.keepin {
                #[cfg(test)]
                self.used.set(self.used.get() + 1);
                // A capsule is inside a box shrunk by r when both ends are.
                let inside = |p: [f64; 3]| (0..3).all(|c| p[c] >= k.lo[c] + r && p[c] <= k.hi[c] - r);
                if !inside(a) || !inside(b) {
                    return Some(("keepin".to_string(), self.links[i].label.clone()));
                }
            }
        }
        None
    }

    fn to_si(&self, q: &[f64], out: &mut [f64]) {
        for (k, v) in q.iter().enumerate() {
            out[k] = v * self.factor[k];
        }
    }

    /// The pose `q` (each joint in its own unit) checked with the capsules
    /// grown by `grow` metres. `None` = clear.
    pub fn pose_violation(&mut self, q: &[f64], grow: f64) -> Option<String> {
        if q.len() != self.joints.len() || q.iter().any(|v| !v.is_finite()) {
            return Some("keep-out: the pose has a joint with no finite value".into());
        }
        let mut qs = std::mem::take(&mut self.qs);
        self.to_si(q, &mut qs);
        self.fk(&qs);
        self.qs = qs;
        self.pose_hit(grow).map(|(zone, seg)| format!("keep-out: {seg} would touch {zone}"))
    }

    /// The links before the first motion never move. A zone that touches
    /// them (with the margin every move keeps) would refuse every pose, so
    /// it is a compile error.
    pub fn fixed_part_violation(&mut self) -> Option<String> {
        // Segment i ends at link i's frame origin. A revolute link's own
        // origin does not depend on its value; a prismatic link's does.
        let mut n = 0;
        for l in &self.links {
            if l.kind == LinkKind::Prismatic && l.q.is_some() {
                break;
            }
            n += 1;
            if l.q.is_some() {
                break;
            }
        }
        let zeros = vec![0.0; self.joints.len()];
        self.fk(&zeros);
        let grow = self.move_margin();
        self.segments_hit(grow, n).map(|(zone, seg)| {
            format!("keep-out: {zone} touches {seg}, which never moves, so every pose would be refused; move the zone off the robot's base or mounting surface (D102)")
        })
    }

    /// The travel bound of the longest move one round allows: each joint
    /// moves at most its rate cap per round (or its whole range without
    /// one).
    pub fn max_travel(&self) -> f64 {
        self.cap.iter().zip(&self.reach).map(|(c, r)| c * r).sum()
    }

    /// Keep-out boxes, plus one for a keep-in box.
    pub fn zone_count(&self) -> usize {
        self.keepout.len() + usize::from(self.keepin.is_some())
    }

    /// Work units of one checked pose (see `MAX_WORK`).
    /// `None` if it does not fit in u64.
    pub fn pose_work(&self) -> Option<u64> {
        let zones = u64::try_from(self.zone_count()).ok()?.checked_add(1)?;
        u64::try_from(self.links.len()).ok()?.checked_mul(zones)
    }

    /// Most work units one round's move can need (`None`: not countable,
    /// treated as over the budget).
    pub fn max_work(&self) -> Option<u64> {
        move_work(self.max_travel(), self.step, self.pose_work()?)
    }

    /// What the check will do for this robot, for `hun-interp policy
    /// check`: per joint its unit, limits, reach and largest travel per
    /// round, then the longest move the rate caps allow, in intervals,
    /// checked poses and work units. Reads only; the check never uses it.
    pub fn diagnostics(&self) -> Vec<String> {
        // Six decimals, trailing zeros cut: display only.
        let n = |x: f64| {
            let t = format!("{x:.6}");
            let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t };
            if t == "-0" { "0".to_string() } else { t }
        };
        let mut out = Vec::new();
        let (keepout, keepin) = (self.keepout.len(), usize::from(self.keepin.is_some()));
        out.push(format!(
            "keep-out (D102): {} links, {} keep-out box(es) and {} keep-in box, body radius {} m (radius + calibration), track {} m, step {} m; one checked pose costs {} work units",
            self.links.len(),
            keepout,
            keepin,
            n(self.radius),
            n(self.track),
            n(self.step),
            self.pose_work().map_or_else(|| "more than can be counted".to_string(), |w| w.to_string()),
        ));
        for (k, name) in self.joints.iter().enumerate() {
            let prismatic = self.links.iter().any(|l| l.q == Some(k) && l.kind == LinkKind::Prismatic);
            let (si, kind) = if prismatic { ("m", "prismatic") } else { ("rad", "revolute") };
            let (lo, hi) = self.limits[k];
            let unit = &self.units[k];
            let limits = if unit == si {
                format!("{lo}..{hi} {si}")
            } else {
                format!("{lo}..{hi} {unit} = {}..{} {si}", n(lo * self.factor[k]), n(hi * self.factor[k]))
            };
            let per_round = if self.capped[k] { "rate cap" } else { "no rate cap, so its whole range" };
            out.push(format!(
                "  joint {name}: {kind}, limits {limits}; reach {} m per {si} (how far any point of the arm can move per {si} of this joint); moves at most {} {si} per round ({per_round}), so up to {} m of travel",
                n(self.reach[k]),
                n(self.cap[k]),
                n(self.cap[k] * self.reach[k]),
            ));
        }
        let travel = self.max_travel();
        let x = (travel / self.step).ceil().max(1.0);
        let work = self.max_work();
        out.push(format!(
            "  longest move the rate caps allow: travel bound {} m, checked in {} intervals of at most {} m ({} poses), {} of {MAX_WORK} work units",
            n(travel),
            if x.is_finite() { format!("{x}") } else { "uncountable".into() },
            n(self.step),
            if x.is_finite() { format!("{}", x + 1.0) } else { "uncountable".into() },
            work.map_or_else(|| "more than can be counted".to_string(), |w| w.to_string()),
        ));
        out
    }

    /// The bound on how far any skeleton point travels along the move from
    /// `a` to `b` (each joint in its own unit), in metres (module doc).
    pub fn travel_bound(&self, a: &[f64], b: &[f64]) -> f64 {
        (0..self.joints.len()).map(|k| ((b[k] - a[k]) * self.factor[k]).abs() * self.reach[k]).sum()
    }

    /// Every frame origin of pose `q` (each joint in its own unit), base
    /// first, for tests.
    pub fn frames(&mut self, q: &[f64]) -> Vec<[f64; 3]> {
        let mut qs = std::mem::take(&mut self.qs);
        self.to_si(q, &mut qs);
        self.fk(&qs);
        self.qs = qs;
        self.frames.clone()
    }

    /// Tool point (last frame) of pose `q`, for tests.
    pub fn tip(&mut self, q: &[f64]) -> [f64; 3] {
        let mut qs = std::mem::take(&mut self.qs);
        self.to_si(q, &mut qs);
        self.fk(&qs);
        self.qs = qs;
        *self.frames.last().unwrap()
    }

    /// The straight joint-space move from `a` to `b` (each joint in its own
    /// unit). `None` = clear along the whole move.
    pub fn move_violation(&mut self, a: &[f64], b: &[f64]) -> Option<String> {
        let n = self.joints.len();
        if a.len() != n || b.len() != n || a.iter().chain(b).any(|v| !v.is_finite()) {
            return Some("keep-out: the move has a joint with no finite value".into());
        }
        let (mut qa, mut qb, mut qs) = (std::mem::take(&mut self.qa), std::mem::take(&mut self.qb), std::mem::take(&mut self.qs));
        self.to_si(a, &mut qa);
        self.to_si(b, &mut qb);
        let travel: f64 = (0..n).map(|k| (qb[k] - qa[k]).abs() * self.reach[k]).sum(); // = travel_bound(a, b)
        let work = self.pose_work().and_then(|p| move_work(travel, self.step, p));
        let result = if work.is_none_or(|w| w > MAX_WORK) {
            Some(format!(
                "keep-out: the move is too long to check ({travel:.3} m of travel, over the work budget of {MAX_WORK} units); give the joints smaller ratelimits"
            ))
        } else {
            // Within the budget, so s <= MAX_WORK and the cast is exact.
            let samples = ((travel / self.step).ceil().max(1.0)) as usize;
            let grow = self.move_margin();
            let mut hit = None;
            for s in 0..=samples {
                let f = s as f64 / samples as f64;
                for k in 0..n {
                    qs[k] = qa[k] + (qb[k] - qa[k]) * f;
                }
                self.fk(&qs);
                if let Some((zone, seg)) = self.pose_hit(grow) {
                    hit = Some(format!(
                        "keep-out: the move would bring {seg} within {:.4} m of {zone} (sample {s} of {samples})",
                        self.radius + grow
                    ));
                    break;
                }
            }
            hit
        };
        self.qa = qa;
        self.qb = qb;
        self.qs = qs;
        result
    }

    /// True if any of `m + 1` evenly spaced poses of the move touches a
    /// zone with the exact radius (no growth). Tests use it as the
    /// reference that `move_violation` must never contradict.
    pub fn dense_violation(&mut self, a: &[f64], b: &[f64], m: usize) -> bool {
        self.dense_violation_with(a, b, m, 0.0)
    }

    /// `dense_violation` with the capsules grown by `grow` metres; with
    /// `grow` = track it checks the full contract of `move_violation`.
    pub fn dense_violation_with(&mut self, a: &[f64], b: &[f64], m: usize, grow: f64) -> bool {
        let n = self.joints.len();
        let mut q = vec![0.0; n];
        for s in 0..=m {
            let f = s as f64 / m as f64;
            for k in 0..n {
                q[k] = a[k] + (b[k] - a[k]) * f;
            }
            if self.pose_violation(&q, grow).is_some() {
                return true;
            }
        }
        false
    }
}

/// Squared distance from the segment a-b to the box (0 when they meet).
///
/// Along the segment, p(t) = a + t (b - a), each coordinate's distance to
/// its interval is piecewise linear in t, with breaks where it crosses the
/// box's faces. Between breaks the squared distance is one quadratic,
/// minimised in closed form. Exact up to rounding.
pub fn segment_box_dist2(a: [f64; 3], b: [f64; 3], z: &Zone) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let mut ts = [0.0f64; 8];
    let mut nt = 0;
    ts[nt] = 0.0;
    nt += 1;
    ts[nt] = 1.0;
    nt += 1;
    for k in 0..3 {
        if d[k] != 0.0 {
            for face in [z.lo[k], z.hi[k]] {
                let t = (face - a[k]) / d[k];
                if t > 0.0 && t < 1.0 {
                    ts[nt] = t;
                    nt += 1;
                }
            }
        }
    }
    let ts = &mut ts[..nt];
    ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let dist2_at = |t: f64| -> f64 {
        let mut s = 0.0;
        for k in 0..3 {
            let p = a[k] + d[k] * t;
            let e = if p < z.lo[k] { z.lo[k] - p } else if p > z.hi[k] { p - z.hi[k] } else { 0.0 };
            s += e * e;
        }
        s
    };
    let mut best = dist2_at(0.0).min(dist2_at(1.0));
    for w in ts.windows(2) {
        let (t0, t1) = (w[0], w[1]);
        if t1 <= t0 {
            continue;
        }
        let mid = 0.5 * (t0 + t1);
        // On this piece, each coordinate is below, inside or above its
        // interval throughout; outside ones add (a_k + t d_k - c_k)^2.
        let (mut num, mut den) = (0.0, 0.0);
        for k in 0..3 {
            let p = a[k] + d[k] * mid;
            let c = if p < z.lo[k] { z.lo[k] } else if p > z.hi[k] { z.hi[k] } else { continue };
            num += d[k] * (a[k] - c);
            den += d[k] * d[k];
        }
        let t = if den > 0.0 { (-num / den).clamp(t0, t1) } else { t0 };
        best = best.min(dist2_at(t)).min(dist2_at(t0)).min(dist2_at(t1));
    }
    if !best.is_finite() {
        // Non-finite geometry is never "far away".
        return 0.0;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(lo: [f64; 3], hi: [f64; 3]) -> Zone {
        Zone { name: "z".into(), lo, hi }
    }

    /// Brute force: the smallest distance at many points along the segment.
    fn brute(a: [f64; 3], b: [f64; 3], z: &Zone) -> f64 {
        let mut best = f64::INFINITY;
        for i in 0..=20000 {
            let t = i as f64 / 20000.0;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
            let mut s = 0.0;
            for k in 0..3 {
                let e = (z.lo[k] - p[k]).max(0.0).max(p[k] - z.hi[k]);
                s += e * e;
            }
            best = best.min(s);
        }
        best
    }

    #[test]
    fn segment_box_distance_matches_brute_force() {
        let mut seed = 3u64;
        let mut u = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64 * 4.0 - 2.0
        };
        let z = bx([-0.5, -0.3, -0.2], [0.4, 0.6, 0.1]);
        for _ in 0..300 {
            let a = [u(), u(), u()];
            let b = [u(), u(), u()];
            let exact = segment_box_dist2(a, b, &z);
            let approx = brute(a, b, &z);
            assert!(exact <= approx + 1e-12, "exact {exact} above sampled {approx}");
            assert!(approx - exact < 1e-6, "exact {exact} too small vs sampled {approx}");
        }
    }

    #[test]
    fn segment_box_distance_simple_cases() {
        let z = bx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        assert_eq!(segment_box_dist2([2.0, 0.5, 0.5], [3.0, 0.5, 0.5], &z), 1.0);
        assert_eq!(segment_box_dist2([-1.0, 0.5, 0.5], [2.0, 0.5, 0.5], &z), 0.0);
        // Passes over a corner: closest point is mid-segment.
        let d = segment_box_dist2([0.0, 2.0, 1.5], [2.0, 0.0, 1.5], &z);
        assert!((d - 0.25).abs() < 1e-12, "{d}");
    }

    #[test]
    fn move_work_counts_exactly_and_refuses_what_it_cannot_count() {
        // s = max(1, ceil(travel / step)); (s + 1) poses.
        assert_eq!(move_work(0.0, 0.01, 10), Some(20));
        assert_eq!(move_work(0.01, 0.01, 10), Some(20));
        assert_eq!(move_work(0.0100001, 0.01, 10), Some(30));
        assert_eq!(move_work(1.0, 0.01, 7), Some(707));
        // Not countable: NaN, infinite, negative.
        assert_eq!(move_work(f64::NAN, 0.01, 10), None);
        assert_eq!(move_work(f64::INFINITY, 0.01, 10), None);
        assert_eq!(move_work(1.0, 0.0, 10), None);
        assert_eq!(move_work(-1.0, 0.01, 10), None);
        // Too many poses to count, and a product that overflows u64.
        assert_eq!(move_work(1e300, 1e-4, 1), None);
        assert_eq!(move_work(1.0, 0.01, u64::MAX), None);
        assert_eq!(move_work(1.0, 0.01, u64::MAX / 102), Some(u64::MAX / 102 * 101));
        // The largest pose count that is still counted is exact.
        assert_eq!(move_work(8.9e15, 1.0, 1), Some(8_900_000_000_000_001));
    }

    /// `examples/keepout/arm6.toml` as `hun-interp policy compile` writes it.
    const EXAMPLE: &str = r#"hun 0
robot arm6 {
  joints: j1: rad, j2: rad, j3: rad, j4: rad, j5: rad, j6: rad
  limits: j1: -3.0rad..3.0rad, j2: -2.0rad..2.0rad, j3: -2.5rad..2.5rad, j4: -3.0rad..3.0rad, j5: -2.0rad..2.0rad, j6: -3.0rad..3.0rad
  ratelimits: j1: 1.0rad, j2: 0.2rad, j3: 0.2rad, j4: 0.2rad, j5: 0.2rad, j6: 0.2rad
  chain: j1 revolute 0.0m 0.0m 0.3m 0.0rad 0.0rad 0.0rad 0.0 0.0 1.0, j2 revolute 0.0m 0.0m 0.05m 0.0rad 0.0rad 0.0rad 0.0 1.0 0.0, j3 revolute 0.0m 0.0m 0.4m 0.0rad 0.0rad 0.0rad 0.0 1.0 0.0, j4 revolute 0.0m 0.0m 0.35m 0.0rad 0.0rad 0.0rad 0.0 0.0 1.0, j5 revolute 0.0m 0.0m 0.05m 0.0rad 0.0rad 0.0rad 0.0 1.0 0.0, j6 revolute 0.0m 0.0m 0.08m 0.0rad 0.0rad 0.0rad 0.0 0.0 1.0, fixed 0.0m 0.0m 0.1m 0.0rad 0.0rad 0.0rad
  body: radius 0.05m, calibration 0.0m, track 0.005m, step 0.01m, urdf "sha256:12a0aa80671446016301f65a4b77edf9ef5bff07b4ec41f75e6acae33a9063ea"
  keepout: table 0.3m..1.2m -1.0m..1.0m -0.5m..0.1m, person -1.0m..1.5m 0.45m..2.0m -0.5m..2.5m, post 0.8m..0.95m -0.06m..0.06m 0.1m..0.6m
  keepin: -1.5m..1.5m -1.5m..1.5m -0.1m..2.0m
  hold: keep
  reflex enforce() -> dimensionless {
    deadline 0.002s
    if present(proposal_j1) { set j1 = guard(unwrap_untrusted(proposal_j1), j1) }
    if present(proposal_j2) { set j2 = guard(unwrap_untrusted(proposal_j2), j2) }
    if present(proposal_j3) { set j3 = guard(unwrap_untrusted(proposal_j3), j3) }
    if present(proposal_j4) { set j4 = guard(unwrap_untrusted(proposal_j4), j4) }
    if present(proposal_j5) { set j5 = guard(unwrap_untrusted(proposal_j5), j5) }
    if present(proposal_j6) { set j6 = guard(unwrap_untrusted(proposal_j6), j6) }
    return 0.0
  }
  think accept() -> dimensionless {
    deadline 0.1s
    propose j1 = ai("j1")
    propose j2 = ai("j2")
    propose j3 = ai("j3")
    propose j4 = ai("j4")
    propose j5 = ai("j5")
    propose j6 = ai("j6")
    return 0.0
  }
  main { print(0) }
}
"#;

    fn example_kin() -> Kin {
        Kin::from_source(EXAMPLE).unwrap().unwrap()
    }

    /// The units `move_violation` actually spends never pass the count it
    /// checked against the budget, and a clear move spends exactly that
    /// count (no early exit).
    #[test]
    fn a_move_never_does_more_work_than_it_counted() {
        let mut kin = example_kin();
        let pose = kin.pose_work().unwrap();
        assert_eq!(pose, 7 * (4 + 1), "7 links (6 joints + tool), 3 keep-out boxes + keep-in");
        let start = [0.0, -0.3, 0.6, 0.0, 0.5, 0.0];
        let mut rng = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        };
        let (mut clear, mut hit) = (0, 0);
        for _ in 0..2000 {
            let a: Vec<f64> = start.iter().map(|v| v + 0.8 * next()).collect();
            let b: Vec<f64> = a.iter().map(|v| v + 0.25 * next()).collect();
            let counted = move_work(kin.travel_bound(&a, &b), kin.step, pose).unwrap();
            assert!(counted <= MAX_WORK);
            kin.used.set(0);
            let verdict = kin.move_violation(&a, &b);
            let used = kin.used.get();
            assert!(used <= counted, "used {used} > counted {counted}");
            if verdict.is_none() {
                assert_eq!(used, counted, "a clear move checks every pose against every zone");
                clear += 1;
            } else {
                hit += 1;
            }
        }
        assert!(clear > 100 && hit > 50, "clear {clear}, hit {hit}");
        // Over the budget: refused before any pose is checked.
        let far = [3.0, 2.0, 2.5, 3.0, 2.0, 3.0];
        let from = [-3.0, -2.0, -2.5, -3.0, -2.0, -3.0];
        assert!(move_work(kin.travel_bound(&from, &far), kin.step, pose).unwrap() > MAX_WORK);
        kin.used.set(0);
        let err = kin.move_violation(&from, &far).unwrap();
        assert!(err.contains("too long to check"), "{err}");
        assert_eq!(kin.used.get(), 0);
    }

    #[test]
    fn unit_factors() {
        assert_eq!(unit_factor(LinkKind::Revolute, "rad"), Some(1.0));
        assert_eq!(unit_factor(LinkKind::Prismatic, "mm"), Some(1e-3));
        assert_eq!(unit_factor(LinkKind::Revolute, "m"), None);
        assert_eq!(unit_factor(LinkKind::Prismatic, "rad"), None);
    }
}

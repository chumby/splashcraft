//! Armature springs (whose `spring_model.py` this follows): the bones' angles frame by frame when
//! bones have springs, as legacy 5.5 bakes them into a pose span (within about 1°: its own
//! simulation is only seen through its output).
//!
//! A bone with a spring (`springStrength` on its tail node) turns its head node: that node
//! becomes a rigid body, a unit mass at the bone's tail plus [`INERTIA`], with a torsion
//! spring and damper at its joint pulling toward its posed angle relative to its parent
//! (torque `−K·s·sin(a − posed) − G·d·I·a'`, the parent getting the opposite). Nodes without
//! a sprung bone follow their parents at their posed angles. Time runs in steps of 1/24 s
//! whatever the frame rate; a frame's posed values are reached linearly over its first
//! step (at 24 fps over the whole frame), and the motion goes on after the last pose.

/// The bodies' rotational inertia besides their tail mass (px²): ω0² = K·s / (L² + this).
const INERTIA: f64 = 410.7;
/// Spring stiffness per unit strength, unit mass, per (1/24 s)².
const K: f64 = 41668.0 / 576.0;
/// Damping per unit, per 1/24 s.
const G: f64 = 0.000837;
/// Integration steps per 1/24 s.
const SUBSTEPS: usize = 16;

/// One node of the tree for the simulation.
pub(crate) struct Node {
    /// Index of its parent node (`None` for the root joint).
    pub parent: Option<usize>,
    /// Spring strength and damping of the bone ending at this node (its tail).
    pub spring: (f64, f64),
}

/// A node's posed state at a frame: offset from its parent's joint in the parent's frame
/// (pixels; the root's: its place) and angle relative to its parent (radians).
pub(crate) type Posed = (f64, f64, f64);

fn rot(a: f64, (x, y): (f64, f64)) -> (f64, f64) {
    let (s, c) = a.sin_cos();
    (c * x - s * y, s * x + c * y)
}

fn perp((x, y): (f64, f64)) -> (f64, f64) {
    (-y, x)
}

/// Solves `m · x = b` (small, dense; `m` symmetric positive definite).
fn solve(mut m: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for i in 0..n {
        let p = (i..n)
            .max_by(|&a, &c| m[a][i].abs().total_cmp(&m[c][i].abs()))
            .unwrap_or(i);
        m.swap(i, p);
        b.swap(i, p);
        let d = m[i][i];
        if d.abs() < 1e-12 {
            continue;
        }
        for r in i + 1..n {
            let f = m[r][i] / d;
            if f != 0.0 {
                let (top, rest) = m.split_at_mut(r);
                for (x, y) in rest[0][i..].iter_mut().zip(&top[i][i..]) {
                    *x -= f * y;
                }
                b[r] -= f * b[i];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|c| m[i][c] * x[c]).sum();
        x[i] = if m[i][i].abs() < 1e-12 {
            0.0
        } else {
            (b[i] - s) / m[i][i]
        };
    }
    x
}

struct Sim<'a> {
    nodes: &'a [Node],
    posed: &'a [Vec<Posed>],
    /// Body index per node (a node turned by a sprung bone).
    body: Vec<Option<usize>>,
    /// Per body: its node, the sprung tail's node, strength, damping.
    bodies: Vec<(usize, usize, f64, f64)>,
    per_frame: f64,
    ramp: f64,
}

/// Positions, angles and rates of every node at a moment.
struct Pose {
    joint: Vec<(f64, f64)>,
    angle: Vec<f64>,
    rate: Vec<f64>,
    /// The joint's velocity from posed motion alone.
    joint_rate: Vec<(f64, f64)>,
    /// Which body's coordinate a node's angle follows.
    dep: Vec<Option<usize>>,
}

impl Sim<'_> {
    /// The posed values at time `t` (in 1/24 s) and their rates.
    fn posed_at(&self, i: usize, t: f64) -> (Posed, Posed) {
        let v = &self.posed;
        let last = v.len().saturating_sub(1);
        if t <= 0.0 || last == 0 {
            return (v[0][i], (0.0, 0.0, 0.0));
        }
        let f = (t / self.per_frame + 1e-9).floor() as usize;
        if f >= last {
            return (v[last][i], (0.0, 0.0, 0.0));
        }
        let into = t - f as f64 * self.per_frame;
        let (a, z) = (v[f][i], v[f + 1][i]);
        if into < self.ramp - 1e-9 {
            let k = into / self.ramp;
            let r = 1.0 / self.ramp;
            (
                (
                    a.0 + (z.0 - a.0) * k,
                    a.1 + (z.1 - a.1) * k,
                    a.2 + (z.2 - a.2) * k,
                ),
                ((z.0 - a.0) * r, (z.1 - a.1) * r, (z.2 - a.2) * r),
            )
        } else {
            (z, (0.0, 0.0, 0.0))
        }
    }

    fn pose(&self, q: &[f64], qd: &[f64], t: f64) -> Pose {
        let n = self.nodes.len();
        let mut p = Pose {
            joint: vec![(0.0, 0.0); n],
            angle: vec![0.0; n],
            rate: vec![0.0; n],
            joint_rate: vec![(0.0, 0.0); n],
            dep: vec![None; n],
        };
        for i in 0..n {
            let ((x, y, a), (xr, yr, ar)) = self.posed_at(i, t);
            match self.nodes[i].parent {
                None => {
                    p.joint[i] = (x, y);
                    p.joint_rate[i] = (xr, yr);
                    p.angle[i] = a;
                    p.rate[i] = ar;
                }
                Some(par) => {
                    let o = rot(p.angle[par], (x, y));
                    p.joint[i] = (p.joint[par].0 + o.0, p.joint[par].1 + o.1);
                    let w = perp(o);
                    p.joint_rate[i] = (
                        p.joint_rate[par].0 + w.0 * p.rate[par],
                        p.joint_rate[par].1 + w.1 * p.rate[par],
                    );
                    p.angle[i] = p.angle[par] + a;
                    p.rate[i] = p.rate[par] + ar;
                    p.dep[i] = p.dep[par];
                }
            }
            if let Some(b) = self.body[i] {
                p.angle[i] = q[b];
                p.rate[i] = qd[b];
                p.dep[i] = Some(b);
            }
        }
        p
    }

    /// The terms making up body `k`'s mass point: (node whose angle turns it, the vector).
    fn terms(&self, p: &Pose, t: f64, k: usize) -> Vec<(usize, (f64, f64))> {
        let (node, tail, ..) = self.bodies[k];
        let mut out = Vec::new();
        let ((tx, ty, _), _) = self.posed_at(tail, t);
        out.push((node, rot(p.angle[node], (tx, ty))));
        let mut j = node;
        while let Some(par) = self.nodes[j].parent {
            let ((x, y, _), _) = self.posed_at(j, t);
            out.push((par, rot(p.angle[par], (x, y))));
            j = par;
        }
        out
    }

    fn mass(&self, p: &Pose, t: f64) -> Vec<Vec<f64>> {
        let m = self.bodies.len();
        let mut mm = vec![vec![0.0; m]; m];
        for k in 0..m {
            let jac = self.jacobian(p, t, k);
            for a in 0..m {
                for b in 0..m {
                    mm[a][b] += jac[a].0 * jac[b].0 + jac[a].1 * jac[b].1;
                }
            }
            mm[k][k] += INERTIA;
        }
        mm
    }

    fn jacobian(&self, p: &Pose, t: f64, k: usize) -> Vec<(f64, f64)> {
        let mut jac = vec![(0.0, 0.0); self.bodies.len()];
        for (m, v) in self.terms(p, t, k) {
            if let Some(d) = p.dep[m] {
                let w = perp(v);
                jac[d].0 += w.0;
                jac[d].1 += w.1;
            }
        }
        jac
    }

    /// The bodies' generalized momentum.
    fn momentum(&self, q: &[f64], qd: &[f64], t: f64) -> Vec<f64> {
        let p = self.pose(q, qd, t);
        let m = self.bodies.len();
        let mut out = vec![0.0; m];
        for k in 0..m {
            let jac = self.jacobian(&p, t, k);
            let (node, ..) = self.bodies[k];
            // The mass point's velocity: the root's plus each term turning.
            let mut root = node;
            while let Some(par) = self.nodes[root].parent {
                root = par;
            }
            let mut v = p.joint_rate[root];
            for (mm, vec) in self.terms(&p, t, k) {
                let w = perp(vec);
                v.0 += w.0 * p.rate[mm];
                v.1 += w.1 * p.rate[mm];
            }
            for (a, j) in jac.iter().enumerate() {
                out[a] += j.0 * v.0 + j.1 * v.1;
            }
            out[k] += INERTIA * qd[k];
        }
        out
    }

    fn accel(&self, q: &[f64], qd: &[f64], t: f64) -> Vec<f64> {
        let p = self.pose(q, qd, t);
        let m = self.bodies.len();
        let mut f = vec![0.0; m];
        for k in 0..m {
            let jac = self.jacobian(&p, t, k);
            let mut bias = (0.0, 0.0);
            for (mm, v) in self.terms(&p, t, k) {
                let w2 = p.rate[mm] * p.rate[mm];
                bias.0 -= v.0 * w2;
                bias.1 -= v.1 * w2;
            }
            for (a, j) in jac.iter().enumerate() {
                f[a] -= j.0 * bias.0 + j.1 * bias.1;
            }
        }
        for (k, &(node, tail, s, d)) in self.bodies.iter().enumerate() {
            let parent = self.nodes[node].parent;
            let (pa, pw) = parent.map_or((0.0, 0.0), |x| (p.angle[x], p.rate[x]));
            let ((_, _, posed), _) = self.posed_at(node, t);
            let ((tx, ty, _), _) = self.posed_at(tail, t);
            let inertia = tx * tx + ty * ty + INERTIA;
            let tq = -K * s * (p.angle[node] - pa - posed).sin() - G * d * inertia * (qd[k] - pw);
            f[k] += tq;
            if let Some(par) = parent
                && let Some(b) = p.dep[par]
            {
                f[b] -= tq;
            }
        }
        solve(self.mass(&p, t), f)
    }

    /// Velocities after a jump in the posed motion at `t`: the momentum kept.
    fn kick(&self, q: &[f64], qd: &[f64], t: f64) -> Vec<f64> {
        let before = self.momentum(q, qd, t - 1e-9);
        let zero = vec![0.0; qd.len()];
        let after = self.momentum(q, &zero, t + 1e-9);
        let rhs: Vec<f64> = before.iter().zip(&after).map(|(a, b)| a - b).collect();
        let p = self.pose(q, &zero, t + 1e-9);
        solve(self.mass(&p, t + 1e-9), rhs)
    }

    fn rk4(&self, q: &mut [f64], qd: &mut [f64], t: f64, h: f64) {
        let add = |a: &[f64], b: &[f64], k: f64| -> Vec<f64> {
            a.iter().zip(b).map(|(x, y)| x + y * k).collect()
        };
        let a1 = self.accel(q, qd, t);
        let (q2, v2) = (add(q, qd, h / 2.0), add(qd, &a1, h / 2.0));
        let a2 = self.accel(&q2, &v2, t + h / 2.0);
        let (q3, v3) = (add(q, &v2, h / 2.0), add(qd, &a2, h / 2.0));
        let a3 = self.accel(&q3, &v3, t + h / 2.0);
        let (q4, v4) = (add(q, &v3, h), add(qd, &a3, h));
        let a4 = self.accel(&q4, &v4, t + h);
        for i in 0..q.len() {
            q[i] += h / 6.0 * (qd[i] + 2.0 * v2[i] + 2.0 * v3[i] + v4[i]);
            qd[i] += h / 6.0 * (a1[i] + 2.0 * a2[i] + 2.0 * a3[i] + a4[i]);
        }
    }
}

/// Each frame's angles relative to their parents for `nodes`, given their posed states per
/// frame (`posed[frame][node]`, `frames` long or holding its last after) at `fps`; `None`
/// when no bone has a spring.
pub(crate) fn angles(
    nodes: &[Node],
    posed: &[Vec<Posed>],
    frames: usize,
    fps: f64,
) -> Option<Vec<Vec<f64>>> {
    let mut body = vec![None; nodes.len()];
    let mut bodies = Vec::new();
    for (c, n) in nodes.iter().enumerate() {
        if n.spring.0 > 0.0
            && let Some(p) = n.parent
            && body[p].is_none()
        {
            body[p] = Some(bodies.len());
            bodies.push((p, c, n.spring.0, n.spring.1));
        }
    }
    if bodies.is_empty() || posed.is_empty() {
        return None;
    }
    let per_frame = 24.0 / fps.max(1.0);
    let sim = Sim {
        nodes,
        posed,
        body,
        bodies,
        per_frame,
        ramp: per_frame.min(1.0),
    };
    // At rest in the first pose.
    let m = sim.bodies.len();
    let mut q = vec![0.0; m];
    let mut qd = vec![0.0; m];
    {
        let p = sim.pose(&q, &qd, 0.0);
        for (k, &(node, ..)) in sim.bodies.iter().enumerate() {
            let parent = nodes[node].parent.map_or(0.0, |x| p.angle[x]);
            q[k] = parent + posed[0][node].2;
        }
        // Bodies below bodies: their parents' angles are now known.
        for _ in 0..nodes.len() {
            let p = sim.pose(&q, &qd, 0.0);
            for (k, &(node, ..)) in sim.bodies.iter().enumerate() {
                let parent = nodes[node].parent.map_or(0.0, |x| p.angle[x]);
                q[k] = parent + posed[0][node].2;
            }
        }
    }
    let relative = |p: &Pose| -> Vec<f64> {
        (0..nodes.len())
            .map(|i| p.angle[i] - nodes[i].parent.map_or(0.0, |x| p.angle[x]))
            .collect()
    };
    let mut out = vec![relative(&sim.pose(&q, &qd, 0.0))];
    let h = sim.ramp / SUBSTEPS as f64;
    for f in 1..frames {
        let start = (f - 1) as f64 * per_frame;
        let mut segments = vec![(start, start + sim.ramp)];
        if per_frame > sim.ramp + 1e-9 {
            segments.push((start + sim.ramp, start + per_frame));
        }
        for (a, z) in segments {
            qd = sim.kick(&q, &qd, a);
            let steps = ((z - a) / h - 1e-9).ceil().max(1.0) as usize;
            let hh = (z - a) / steps as f64;
            for s in 0..steps {
                sim.rk4(&mut q, &mut qd, a + s as f64 * hh, hh);
            }
        }
        out.push(relative(&sim.pose(&q, &qd, f as f64 * per_frame)));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A single bone on the fixed root joint, stepped by 0.0218 rad (the 80 px bone, strength 100):
    /// legacy 5.5's first frames.
    #[test]
    fn single_bone_step() {
        let nodes = [
            Node {
                parent: None,
                spring: (0.0, 0.0),
            },
            Node {
                parent: Some(0),
                spring: (100.0, 0.0),
            },
        ];
        let a = 0.021821932321209;
        let posed = vec![
            vec![(70.0, 168.0, 0.0), (80.0, 0.0, 0.0)],
            vec![(70.0, 168.0, a), (80.0, 0.0, 0.0)],
        ];
        let out = angles(&nodes, &posed, 8, 24.0).unwrap();
        let legacy = [
            0.0, 0.003938, 0.021311, 0.039180, 0.040188, 0.023356, 0.005034, 0.003018,
        ];
        for (f, o) in out.iter().zip(legacy) {
            assert!((f[0] - o).abs() < 1e-3, "{} vs {o}", f[0]);
        }
    }
}

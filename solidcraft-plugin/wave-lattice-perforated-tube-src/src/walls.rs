//! Wave walls along any path: rounded polygons and picked sketch curves.
//! SPDX-License-Identifier: MIT
//!
//! A path is a closed loop or an open curve in a sketch plane. The band centreline is the
//! path offset to the chosen side, displaced along its normal by A·sin(2πN·s/L + phase)
//! (s = distance along the path, L its length). Each band is a sketch of its strip outline
//! (fit-point splines, several when long), extruded one band tall. Bands are stacked by
//! doubling a two-band unit, as for round tubes. Closed paths get a bottom wall, floor and
//! top ring; open paths get a bottom wall, top strip and solid end posts.

use crate::{invalid, run};
use crate::craft::plugin::types::PluginError;
use serde_json::{Value, json};
use std::f64::consts::{PI, TAU};

const POINTS_PER_WAVE: usize = 12;
const SPLINE_MAX: usize = 480;            // SolidCraft takes at most 500 fit points per spline
const SAMPLE_STEP: f64 = 0.1;             // dense path sampling, mm
const GROW: f64 = 0.05;                   // bottom wall wider than the crests: no tangent contact
const POST_LENGTH: f64 = 3.0;             // solid end posts on open walls, along the path

pub type P2 = [f64; 2];

/// Sketch plane of the wall: origin, in-plane axes; the wall rises along x × y.
#[derive(Clone)]
pub struct Frame { pub o: [f64; 3], pub x: [f64; 3], pub y: [f64; 3] }

impl Frame {
    pub fn xy() -> Self { Frame { o: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0] } }
    fn normal(&self) -> [f64; 3] {
        let (a, b) = (self.x, self.y);
        let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        [n[0] / l, n[1] / l, n[2] / l]
    }
    fn plane_at(&self, z: f64) -> Value {
        let n = self.normal();
        let o = [self.o[0] + n[0] * z, self.o[1] + n[1] * z, self.o[2] + n[2] * z];
        json!({"origin": o, "x_dir": self.x, "y_dir": self.y})
    }
    fn dir(&self) -> [f64; 3] { self.normal() }
}

/// A densely sampled path. Closed loops run counter-clockwise, so the right-hand normal
/// points outward.
#[derive(Clone)]
pub struct Path { pub pts: Vec<P2>, pub closed: bool }

fn dist(a: P2, b: P2) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }

impl Path {
    pub fn new(mut pts: Vec<P2>, closed: bool) -> Self {
        pts.dedup_by(|a, b| dist(*a, *b) < 1e-9);
        if closed && pts.len() > 2 && dist(pts[0], *pts.last().unwrap()) < 1e-6 { pts.pop(); }
        if closed {
            let area: f64 = (0..pts.len()).map(|i| { let (a, b) = (pts[i], pts[(i + 1) % pts.len()]); a[0] * b[1] - b[0] * a[1] }).sum();
            if area < 0.0 { pts.reverse(); }
        }
        Path { pts, closed }
    }
    pub fn length(&self) -> f64 {
        let n = self.pts.len();
        let mut l: f64 = (1..n).map(|i| dist(self.pts[i - 1], self.pts[i])).sum();
        if self.closed { l += dist(self.pts[n - 1], self.pts[0]); }
        l
    }
    /// m points evenly spaced by arc length (closed: without repeating the start; open: both ends).
    pub fn resample(&self, m: usize) -> Vec<P2> {
        let mut seg: Vec<(P2, P2, f64)> = Vec::new();
        let n = self.pts.len();
        let count = if self.closed { n } else { n - 1 };
        for i in 0..count { let (a, b) = (self.pts[i], self.pts[(i + 1) % n]); seg.push((a, b, dist(a, b))); }
        let total: f64 = seg.iter().map(|s| s.2).sum();
        let steps = if self.closed { m } else { m - 1 };
        let mut out = Vec::with_capacity(m);
        let (mut j, mut acc) = (0usize, 0.0);
        for k in 0..m {
            let target = total * k as f64 / steps as f64;
            while j < seg.len() - 1 && acc + seg[j].2 < target { acc += seg[j].2; j += 1; }
            let (a, b, l) = seg[j];
            let t = if l > 0.0 { ((target - acc) / l).clamp(0.0, 1.0) } else { 0.0 };
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
        out
    }
}

/// Right-hand unit normals of a polyline (outward for counter-clockwise loops).
fn normals(pts: &[P2], closed: bool) -> Vec<P2> {
    let n = pts.len();
    (0..n).map(|k| {
        let a = if closed { pts[(k + n - 1) % n] } else { pts[k.saturating_sub(1)] };
        let b = if closed { pts[(k + 1) % n] } else { pts[(k + 1).min(n - 1)] };
        let (tx, ty) = (b[0] - a[0], b[1] - a[1]);
        let t = tx.hypot(ty).max(1e-12);
        [ty / t, -tx / t]
    }).collect()
}

fn offset(pts: &[P2], nrm: &[P2], d: f64) -> Vec<P2> {
    pts.iter().zip(nrm).map(|(p, n)| [p[0] + d * n[0], p[1] + d * n[1]]).collect()
}

/// Count places where an offset curve runs backwards against its base (a fold).
fn folds(base: &[P2], off: &[P2], closed: bool) -> usize {
    let n = base.len();
    let last = if closed { n } else { n - 1 };
    (0..last).filter(|&k| {
        let k1 = (k + 1) % n;
        let (bx, by) = (base[k1][0] - base[k][0], base[k1][1] - base[k][1]);
        (off[k1][0] - off[k][0]) * bx + (off[k1][1] - off[k][1]) * by <= 0.0
    }).count()
}

/// A rounded regular polygon (flat side facing +x), sampled every SAMPLE_STEP.
pub fn rounded_polygon(n: usize, apothem: f64, r: f64) -> Path {
    let a0 = apothem - r;
    let half = a0 * (PI / n as f64).tan();
    let mut pts = Vec::new();
    for j in 0..n {
        let al = TAU * j as f64 / n as f64;
        let (ux, uy) = (al.cos(), al.sin());
        let steps = ((2.0 * half / SAMPLE_STEP).ceil() as usize).max(1);
        for i in 0..steps {
            let t = -half + 2.0 * half * i as f64 / steps as f64;
            pts.push([apothem * ux - t * uy, apothem * uy + t * ux]);
        }
        let vr = a0 / (PI / n as f64).cos();
        let va = al + PI / n as f64;
        let (cx, cy) = (vr * va.cos(), vr * va.sin());
        let arc_steps = (((r * TAU / n as f64) / SAMPLE_STEP).ceil() as usize).max(4);
        for i in 0..arc_steps {
            let phi = al + (TAU / n as f64) * i as f64 / arc_steps as f64;
            pts.push([cx + r * phi.cos(), cy + r * phi.sin()]);
        }
    }
    Path::new(pts, true)
}

// ---------------------------------------------------------------------------
// Picked sketch curves
// ---------------------------------------------------------------------------

fn p2(v: &Value) -> Option<P2> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]) }

/// SolidCraft's fit-point spline: a cubic interpolating spline with chord-length knots,
/// natural at the ends (open) or periodic (closed). Measured against SolidCraft's own curve:
/// mean deviation under 0.001 mm.
fn spline_points(fit: &[P2], periodic: bool) -> Vec<P2> {
    let n = fit.len();
    if n < 2 { return fit.to_vec(); }
    // knots (with the closing point for periodic splines)
    let pts: Vec<P2> = if periodic { let mut v = fit.to_vec(); v.push(fit[0]); v } else { fit.to_vec() };
    let k = pts.len();
    let mut t = vec![0.0; k];
    for i in 1..k { t[i] = t[i - 1] + dist(pts[i - 1], pts[i]).max(1e-9); }
    let h: Vec<f64> = (0..k - 1).map(|i| t[i + 1] - t[i]).collect();
    // second derivatives M per coordinate
    let solve = |y: &[f64]| -> Vec<f64> {
        if periodic {
            // unknowns M_0..M_{n-1} (M_n = M_0); dense solve, n is small
            let m = n;
            let mut a = vec![vec![0.0; m + 1]; m];
            for i in 0..m {
                let hp = h[(i + m - 1) % m]; let hn = h[i];
                let yp = y[(i + m - 1) % m]; let yi = y[i]; let yn = y[i + 1];
                a[i][(i + m - 1) % m] += hp; a[i][i] += 2.0 * (hp + hn); a[i][(i + 1) % m] += hn;
                a[i][m] = 6.0 * ((yn - yi) / hn - (yi - yp) / hp);
            }
            for c in 0..m {                       // Gaussian elimination with partial pivoting
                let piv = (c..m).max_by(|&i, &j| a[i][c].abs().partial_cmp(&a[j][c].abs()).unwrap()).unwrap();
                a.swap(c, piv);
                for r in 0..m { if r != c { let f = a[r][c] / a[c][c]; if f != 0.0 { for q in c..=m { a[r][q] -= f * a[c][q]; } } } }
            }
            let mut mm: Vec<f64> = (0..m).map(|i| a[i][m] / a[i][i]).collect();
            mm.push(mm[0]);
            mm
        } else {
            // natural: M_0 = M_{k-1} = 0; tridiagonal (Thomas algorithm) for the inside
            let mut mm = vec![0.0; k];
            if k > 2 {
                let inner = k - 2;
                let (mut sub, mut dia, mut sup, mut rhs) = (vec![0.0; inner], vec![0.0; inner], vec![0.0; inner], vec![0.0; inner]);
                for j in 0..inner {
                    let i = j + 1;
                    sub[j] = h[i - 1]; dia[j] = 2.0 * (h[i - 1] + h[i]); sup[j] = h[i];
                    rhs[j] = 6.0 * ((y[i + 1] - y[i]) / h[i] - (y[i] - y[i - 1]) / h[i - 1]);
                }
                for j in 1..inner { let f = sub[j] / dia[j - 1]; dia[j] -= f * sup[j - 1]; rhs[j] -= f * rhs[j - 1]; }
                let mut x = vec![0.0; inner];
                x[inner - 1] = rhs[inner - 1] / dia[inner - 1];
                for j in (0..inner - 1).rev() { x[j] = (rhs[j] - sup[j] * x[j + 1]) / dia[j]; }
                for j in 0..inner { mm[j + 1] = x[j]; }
            }
            mm
        }
    };
    let xs: Vec<f64> = pts.iter().map(|p| p[0]).collect();
    let ys: Vec<f64> = pts.iter().map(|p| p[1]).collect();
    let (mx, my) = (solve(&xs), solve(&ys));
    let eval = |y: &[f64], m: &[f64], i: usize, tt: f64| -> f64 {
        let hi = h[i]; let (a, b) = (t[i + 1] - tt, tt - t[i]);
        m[i] * a * a * a / (6.0 * hi) + m[i + 1] * b * b * b / (6.0 * hi)
            + (y[i] / hi - m[i] * hi / 6.0) * a + (y[i + 1] / hi - m[i + 1] * hi / 6.0) * b
    };
    let mut out = Vec::new();
    for i in 0..k - 1 {
        let steps = ((h[i] / SAMPLE_STEP).ceil() as usize).max(2);
        for s in 0..steps {
            let tt = t[i] + h[i] * s as f64 / steps as f64;
            out.push([eval(&xs, &mx, i, tt), eval(&ys, &my, i, tt)]);
        }
    }
    if !periodic { out.push(fit[n - 1]); }
    out
}

/// Sample one sketch curve from `sketch.inspect`; also says whether it is closed by itself.
fn sample_curve(c: &Value) -> Result<(Vec<P2>, bool), PluginError> {
    let kind = c["type"].as_str().unwrap_or("");
    let bad = || invalid("path", "a picked curve has unreadable geometry");
    match kind {
        "line" => Ok((vec![p2(&c["start_at"]).ok_or_else(bad)?, p2(&c["end_at"]).ok_or_else(bad)?], false)),
        "arc" => {
            let (ct, r) = (p2(&c["center_at"]).ok_or_else(bad)?, c["radius"].as_f64().ok_or_else(bad)?);
            let (s, e) = (p2(&c["start_at"]).ok_or_else(bad)?, p2(&c["end_at"]).ok_or_else(bad)?);
            let a0 = (s[1] - ct[1]).atan2(s[0] - ct[0]);
            let mut a1 = (e[1] - ct[1]).atan2(e[0] - ct[0]);
            while a1 <= a0 { a1 += TAU; }                    // arcs run counter-clockwise from start to end
            let steps = (((a1 - a0) * r / SAMPLE_STEP).ceil() as usize).max(4);
            let mut pts: Vec<P2> = (0..steps).map(|i| { let a = a0 + (a1 - a0) * i as f64 / steps as f64; [ct[0] + r * a.cos(), ct[1] + r * a.sin()] }).collect();
            pts.push(e);
            Ok((pts, false))
        }
        "circle" => {
            let (ct, r) = (p2(&c["center_at"]).ok_or_else(bad)?, c["radius"].as_f64().ok_or_else(bad)?);
            let steps = ((TAU * r / SAMPLE_STEP).ceil() as usize).max(32);
            Ok(((0..steps).map(|i| { let a = TAU * i as f64 / steps as f64; [ct[0] + r * a.cos(), ct[1] + r * a.sin()] }).collect(), true))
        }
        "spline" => {
            let fit: Vec<P2> = c["points_at"].as_array().ok_or_else(bad)?.iter().filter_map(p2).collect();
            let periodic = c["periodic"].as_bool().unwrap_or(false);
            Ok((spline_points(&fit, periodic), periodic))
        }
        other => Err(PluginError::Unsupported(format!("Curves of type `{other}` cannot be followed yet; use lines, arcs, circles or fit-point splines"))),
    }
}

/// Join curves into one path, flipping each to continue from the previous end.
fn chain(curves: Vec<Vec<P2>>) -> Result<(Vec<P2>, bool), PluginError> {
    const TOL: f64 = 1e-3;
    let mut out: Vec<P2> = Vec::new();
    let mut rest = curves;
    if rest.len() > 1 {               // orient the first curve so its end meets the second curve
        let (f, s) = (&rest[0], &rest[1]);
        let end_meets = |p: P2| dist(p, s[0]) < TOL || dist(p, *s.last().unwrap()) < TOL;
        if !end_meets(*f.last().unwrap()) && end_meets(f[0]) { rest[0].reverse(); }
    }
    for (i, mut c) in rest.into_iter().enumerate() {
        if i > 0 {
            let last = *out.last().unwrap();
            if dist(c[0], last) < TOL {} else if dist(*c.last().unwrap(), last) < TOL { c.reverse(); }
            else { return Err(invalid("path", "the picked curves do not connect end to end: pick them in order along the path")); }
            c.remove(0);
        }
        out.extend(c);
    }
    let closed = out.len() > 2 && dist(out[0], *out.last().unwrap()) < TOL;
    Ok((out, closed))
}

/// Read the picked profile or curves: the path and the sketch plane it lies in.
pub fn path_from_picks(picks: &Value) -> Result<(Path, Frame), PluginError> {
    let items = picks.as_array().filter(|a| !a.is_empty()).ok_or_else(|| invalid("path", "pick a closed profile or one or more connected sketch curves"))?;
    let sketch = items[0]["sketch"].clone();
    if items.iter().any(|i| i["sketch"] != sketch) { return Err(invalid("path", "pick curves from one sketch only")); }
    let info = run("sketch.inspect", json!({"sketch": sketch}))?;
    let curves = info["curves"].as_array().cloned().unwrap_or_default();
    let find = |id: &str| curves.iter().find(|c| c["id"].as_str() == Some(id)).cloned();
    let wp = &info["world_plane"];
    let v3 = |v: &Value| -> Option<[f64; 3]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?]) };
    let frame = Frame { o: v3(&wp["origin"]).unwrap_or([0.0; 3]), x: v3(&wp["x_dir"]).unwrap_or([1.0, 0.0, 0.0]), y: v3(&wp["y_dir"]).unwrap_or([0.0, 1.0, 0.0]) };

    let mut sampled = Vec::new();
    let mut single_closed = false;
    if items[0]["type"].as_str() == Some("profile") {
        if items.len() > 1 { return Err(invalid("path", "pick one profile")); }
        let idx = items[0]["index"].as_u64().unwrap_or(0) as usize;
        let prof = info["profiles"].as_array().and_then(|p| p.iter().find(|p| p["index"].as_u64() == Some(idx as u64)))
            .ok_or_else(|| invalid("path", "the picked profile was not found in its sketch"))?;
        for id in prof["curves"].as_array().cloned().unwrap_or_default() {
            let c = find(id.as_str().unwrap_or("")).ok_or_else(|| invalid("path", "a curve of the profile was not found"))?;
            let (pts, closed) = sample_curve(&c)?; single_closed |= closed; sampled.push(pts);
        }
    } else {
        for it in items {
            let id = it["id"].as_str().unwrap_or("");
            let c = find(id).ok_or_else(|| invalid("path", format!("curve `{id}` was not found in its sketch")))?;
            let (pts, closed) = sample_curve(&c)?; single_closed |= closed; sampled.push(pts);
        }
    }
    if single_closed && sampled.len() == 1 {
        return Ok((Path::new(sampled.pop().unwrap(), true), frame));
    }
    let (pts, closed) = chain(sampled)?;
    Ok((Path::new(pts, closed), frame))
}

// ---------------------------------------------------------------------------
// Building
// ---------------------------------------------------------------------------

pub struct WallParams {
    pub height: f64, pub line: f64, pub gap: f64, pub waves_per_cm: f64, pub band: f64,
    pub bottom: f64, pub floor: f64, pub top: f64, pub inset: f64,
    pub side: f64,                       // where the path sits: +1 outer face, 0 centre, −1 inner face
}

/// Draw closed loops in a sketch at height z: each loop as fit-point splines (several when long).
/// Corners: indices in a loop where the outline turns sharply (open-wall caps) get line segments.
fn draw_loops(frame: &Frame, z: f64, loops: &[(Vec<P2>, Vec<usize>)]) -> Result<Value, PluginError> {
    let rnd = |v: f64| (v * 1e5).round() / 1e5;
    let sk = run("sketch.create", json!({"plane": frame.plane_at(z)}))?;
    for (pts, corners) in loops {
        let pts: Vec<P2> = pts.iter().map(|p| [rnd(p[0]), rnd(p[1])]).collect();
        if corners.is_empty() && pts.len() <= SPLINE_MAX {
            run("sketch.spline.fit_point", json!({"points": pts, "periodic": true}))?;
            continue;
        }
        // split at corners (straight caps) and into chunks of at most SPLINE_MAX points
        let n = pts.len();
        let mut breaks: Vec<usize> = if corners.is_empty() { vec![0] } else { corners.clone() };
        breaks.sort();
        let mut pieces: Vec<Vec<P2>> = Vec::new();
        for (bi, &b) in breaks.iter().enumerate() {
            let next = if bi + 1 < breaks.len() { breaks[bi + 1] } else { breaks[0] + n };
            let mut run_pts: Vec<P2> = (b..=next).map(|i| pts[i % n]).collect();
            while run_pts.len() > SPLINE_MAX {
                let rest = run_pts.split_off(SPLINE_MAX - 1);
                let mut head = run_pts; head.push(rest[0]);
                pieces.push(head); run_pts = rest;
            }
            pieces.push(run_pts);
        }
        for piece in pieces {
            if piece.len() == 2 { run("sketch.line", json!({"points": piece}))?; }
            else { run("sketch.spline.fit_point", json!({"points": piece}))?; }
        }
    }
    Ok(sk["sketch"].clone())
}

fn extrude(sketch: Value, height: f64, name: Option<&str>, join: bool) -> Result<Value, PluginError> {
    let mut a = json!({"sketch": sketch, "distance": height.to_string(), "operation": if join { "join" } else { "new" }});
    if let Some(n) = name { a["body_name"] = json!(n); }
    run("solid.extrude", a)
}

/// The region of a wall between two offsets of the centreline (closed: two loops; open: one loop with caps).
fn region(cl: &[P2], nrm: &[P2], closed: bool, out_d: f64, in_d: f64) -> Vec<(Vec<P2>, Vec<usize>)> {
    let o = offset(cl, nrm, out_d);
    let i = offset(cl, nrm, in_d);
    if closed { return vec![(o, vec![]), (i, vec![])]; }
    let mut lp = o.clone();
    let mut inner_rev = i; inner_rev.reverse();
    let c1 = lp.len() - 1;
    lp.extend(inner_rev);
    let c2 = lp.len() - 1;
    vec![(lp, vec![0, c1, c2])]
}

pub fn build_wall(path: &Path, frame: &Frame, p: &WallParams, prefix_hint: &str) -> Result<Value, PluginError> {
    let a = (p.gap + p.line) / 2.0;
    let hw = p.line / 2.0;
    let reach = a + hw;
    let closed = path.closed;
    let length0 = path.length();
    // centreline: the path offset so it sits on the chosen face
    let base_m = ((length0 / SAMPLE_STEP).ceil() as usize).max(64);
    let base = path.resample(base_m);
    let bn = normals(&base, closed);
    let cl0 = offset(&base, &bn, -p.side * reach);
    if folds(&base, &cl0, closed) > 0 { return Err(invalid("path", "the path bends too sharply for the wall on this side: use larger radii or put the path in the wall's centre")); }
    let clp = Path { pts: cl0, closed };
    let length = clp.length();
    let n_waves = ((p.waves_per_cm * length / 10.0).round() as usize).max(if closed { 3 } else { 1 });
    let per_wave = POINTS_PER_WAVE;
    let m = n_waves * per_wave + if closed { 0 } else { 1 };
    let cl = clp.resample(m);
    let cn = normals(&cl, closed);

    // strip edges of one band
    let strip = |phase: f64| -> Result<(Vec<P2>, Vec<P2>), PluginError> {
        let q: Vec<P2> = (0..m).map(|k| {
            let d = a * (TAU * n_waves as f64 * k as f64 / (m - if closed { 0 } else { 1 }) as f64 + phase).sin();
            [cl[k][0] + d * cn[k][0], cl[k][1] + d * cn[k][1]]
        }).collect();
        let qn = normals(&q, closed);
        let o = offset(&q, &qn, hw);
        let i = offset(&q, &qn, -hw);
        if folds(&q, &o, closed) + folds(&q, &i, closed) > 0 {
            return Err(invalid("waves_per_cm", "the band folds over itself where the path bends: use fewer waves per cm, a smaller gap or larger radii"));
        }
        Ok((o, i))
    };
    let band_loops = |phase: f64| -> Result<Vec<(Vec<P2>, Vec<usize>)>, PluginError> {
        let (o, mut i) = strip(phase)?;
        if closed { return Ok(vec![(o, vec![]), (i, vec![])]); }
        let mut lp = o; let c1 = lp.len() - 1; i.reverse(); lp.extend(i); let c2 = lp.len() - 1;
        Ok(vec![(lp, vec![0, c1, c2])])
    };
    let loops0 = band_loops(0.0)?;
    let loops1 = band_loops(PI)?;

    let (z0, z1) = (p.bottom, p.height - p.top);
    let count = (((z1 - z0) / p.band).round() as usize).max(2);
    let h = (z1 - z0) / count as f64;
    let (pairs, odd) = (count / 2, count % 2 == 1);

    // 1. the two-band unit
    let s = draw_loops(frame, z0, &loops0)?;
    let first = extrude(s, h, None, false)?;
    let lattice = first["created_bodies"][0].as_str().ok_or_else(|| PluginError::Trap("no body created".into()))?.to_string();
    let existing: Vec<String> = first["bodies"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let prefix = (1..).map(|k| format!("{prefix_hint}{k}")).find(|q| !existing.iter().any(|b| b.starts_with(q.as_str()))).unwrap();
    let s = draw_loops(frame, z0 + h, &loops1)?;
    extrude(s, h, None, true)?;

    // 2. doubling, with blocks for the remaining pairs
    let dir = frame.dir();
    let k_max = usize::BITS - 1 - pairs.leading_zeros();
    let mut pos = z0 + (1usize << k_max) as f64 * 2.0 * h;
    let mut tools: Vec<String> = Vec::new();
    for i in 0..k_max {
        let size = 1usize << i;
        if pairs & size != 0 {
            let name = format!("{prefix}-block{i}-{{i}}");
            run("solid.pattern.rectangular", json!({"bodies": [lattice], "dir1": dir, "count1": 2,
                "spacing1": (pos - z0).to_string(), "join": false, "body_name_template": name}))?;
            tools.push(format!("{prefix}-block{i}-1"));
            pos += size as f64 * 2.0 * h;
        }
        run("solid.pattern.rectangular", json!({"bodies": [lattice], "dir1": dir, "count1": 2,
            "spacing1": (size as f64 * 2.0 * h).to_string(), "join": true}))?;
    }

    // 3. odd band, top overlay and ring, bottom wall, floor, end posts — one combine
    if odd {
        let name = format!("{prefix}-odd");
        let s = draw_loops(frame, z0 + 2.0 * pairs as f64 * h, &loops0)?;
        extrude(s, h, Some(&name), false)?; tools.push(name);
    }
    if p.top > 0.0 {
        let name = format!("{prefix}-overlay");
        let lp = if (count - 2) % 2 == 1 { &loops1 } else { &loops0 };
        let s = draw_loops(frame, z0 + (count - 1) as f64 * h, lp)?;
        extrude(s, h, Some(&name), false)?; tools.push(name);
        let name = format!("{prefix}-top");
        let s = draw_loops(frame, z1, &region(&cl, &cn, closed, reach - p.inset, -reach + p.inset))?;
        extrude(s, p.top, Some(&name), false)?; tools.push(name);
    }
    if z0 > 0.0 {
        let name = format!("{prefix}-bottom");
        let s = draw_loops(frame, 0.0, &region(&cl, &cn, closed, reach + GROW, -reach - GROW))?;
        extrude(s, z0, Some(&name), false)?; tools.push(name);
    }
    if closed && p.floor > 0.0 {
        let name = format!("{prefix}-floor");
        let inner_edge = if z0 > 0.0 { -reach + 0.5 } else { reach };
        let s = draw_loops(frame, 0.0, &[(offset(&cl, &cn, inner_edge), vec![])])?;
        extrude(s, p.floor, Some(&name), false)?; tools.push(name);
    }
    if !closed {
        for (end, sign) in [(0usize, 1.0f64), (m - 1, -1.0)] {
            // a block from the end inward along the path, spanning the wall depth
            let t = { let o = if sign > 0.0 { 1 } else { m - 2 }; let (a_, b_) = (cl[end], cl[o]); let l = dist(a_, b_); [(b_[0] - a_[0]) / l, (b_[1] - a_[1]) / l] };
            let nn = cn[end];
            let w = reach + GROW;
            let e = cl[end];
            let f = [e[0] + t[0] * POST_LENGTH, e[1] + t[1] * POST_LENGTH];
            let rect = vec![[e[0] + nn[0] * w, e[1] + nn[1] * w], [f[0] + nn[0] * w, f[1] + nn[1] * w],
                            [f[0] - nn[0] * w, f[1] - nn[1] * w], [e[0] - nn[0] * w, e[1] - nn[1] * w]];
            let name = format!("{prefix}-post{}", if sign > 0.0 { "a" } else { "b" });
            let s = run("sketch.create", json!({"plane": frame.plane_at(0.0)}))?;
            let mut poly = rect.clone(); poly.push(rect[0]);
            run("sketch.line", json!({"points": poly}))?;
            extrude(s["sketch"].clone(), p.height, Some(&name), false)?; tools.push(name);
        }
    }
    if !tools.is_empty() {
        run("solid.combine", json!({"target": lattice, "tools": tools, "operation": "join"}))?;
    }

    Ok(json!({
        "body": lattice,
        "closed": closed,
        "path_length_mm": (length0 * 10.0).round() / 10.0,
        "waves": n_waves,
        "waves_per_cm": (10.0 * n_waves as f64 / length * 1000.0).round() / 1000.0,
        "wavelength_mm": (length / n_waves as f64 * 100.0).round() / 100.0,
        "bands": count,
        "band_height_mm": (h * 1000.0).round() / 1000.0,
        "wall_depth_mm": (2.0 * reach * 100.0).round() / 100.0,
        "max_gap_mm": ((2.0 * a - p.line) * 100.0).round() / 100.0,
    }))
}

//! Wave-Lattice Perforated Tube: a SolidCraft command plugin that builds a
//! perforated tube whose wall is a wave lattice.
//! SPDX-License-Identifier: MIT
//!
//! The perforated wall is a stack of wavy bands. Band k's centreline is
//!   r(θ) = r_c + A · sin(N·θ + k·π)
//! so neighbouring bands are half a wavelength apart: they touch where their
//! strips cross and leave lens-shaped gaps between. Every layer prints as
//! closed loops (no retractions), with one short bridge per gap.
//!
//! Build plan (SolidCraft commands only):
//! 1. Two bands (one of each phase), each a sketch of two closed fit-point
//!    splines (outer and inner edge of the strip), extruded and joined.
//! 2. That 2-band body is doubled by patterning it upward with join
//!    (2 → 4 → 8 … bands). Joining whole bodies a few times is far faster
//!    than joining band by band. On the way, copies of the smaller blocks
//!    are placed above to make up the exact band count.
//! 3. An odd last band, a band of the other phase in the top band (so the
//!    top ring only spans short pockets), the top ring, the bottom wall and
//!    the floor, all joined in one final combine.

wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

use craft::plugin::commands;
use craft::plugin::types::{FieldFailure, PluginError};
use exports::craft::plugin::entry::Guest;
use serde_json::{Value, json};
use std::f64::consts::{PI, TAU};

/// Spline fit points per wavelength (SolidCraft takes at most 500 per spline).
const POINTS_PER_WAVE: usize = 12;
const MAX_SPLINE_POINTS: usize = 500;
const MIN_POINTS_PER_WAVE: usize = 6;
/// The bottom ring is this much wider on each side than the wall, so the
/// wave crests lie inside it: crests that only touch its edge make a
/// tangent contact the boolean cannot close.
const BOTTOM_GROW: f64 = 0.05;
/// How far the floor disc reaches into the bottom wall.
const FLOOR_OVERLAP: f64 = 0.5;

struct Params {
    outer_diameter: f64,
    height: f64,
    line_width: f64,
    max_gap: f64,
    waves_per_cm: f64,
    band_height: f64,
    bottom_wall: f64,
    floor: f64,
    top_wall: f64,
    top_inset: f64,
    lid: Lid,
}

/// Lid that plugs into the top wall, and circulation slits.
#[derive(Clone)]
struct Lid {
    kind: String, // none | screw | snap | glue
    depth: f64,
    plug_wall: f64,
    top: f64,
    fit: f64,
    pitch: f64,
    bead: f64,
    slots: usize,
    floor_slits: bool,
    lid_slits: bool,
    slit_width: f64,
    slit_rib: f64,
    slit_length: f64,
}

struct Spec {
    a: f64,
    r_out: f64,
    r_c: f64,
    r_in: f64,
    n: usize,
}

impl Spec {
    fn wavelength(&self) -> f64 {
        TAU * self.r_c / self.n as f64
    }
}

fn spec(p: &Params) -> Spec {
    let a = (p.max_gap + p.line_width) / 2.0; // max gap = 2A − line
    let r_out = p.outer_diameter / 2.0;
    let r_c = r_out - p.line_width / 2.0 - a;
    let r_in = r_c - a - p.line_width / 2.0;
    let n = ((p.waves_per_cm * TAU * r_c / 10.0).round() as usize).max(3);
    Spec { a, r_out, r_c, r_in, n }
}

fn num(params: &Value, key: &str, default: f64) -> Result<f64, PluginError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| invalid(key, "enter a number")),
    }
}

fn text(params: &Value, key: &str, default: &str) -> String {
    params.get(key).and_then(|v| v.as_str()).unwrap_or(default).to_string()
}

fn flag(params: &Value, key: &str, default: bool) -> bool {
    params.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn read_lid(params: &Value) -> Result<Lid, PluginError> {
    Ok(Lid {
        kind: text(params, "lid_type", "none"),
        depth: num(params, "lid_depth", 12.0)?,
        plug_wall: num(params, "plug_wall", 2.4)?,
        top: num(params, "lid_top", 2.0)?,
        fit: num(params, "fit", 0.25)?,
        pitch: num(params, "thread_pitch", 3.0)?,
        bead: num(params, "snap_bead", 0.6)?,
        slots: num(params, "relief_slots", 8.0)?.max(0.0).round() as usize,
        floor_slits: flag(params, "floor_slits", false),
        lid_slits: flag(params, "lid_slits", false),
        slit_width: num(params, "slit_width", 2.0)?,
        slit_rib: num(params, "slit_rib", 2.0)?,
        slit_length: num(params, "slit_length", 20.0)?,
    })
}

fn read(params: &Value) -> Result<Params, PluginError> {
    Ok(Params {
        outer_diameter: num(params, "outer_diameter", 90.0)?,
        height: num(params, "height", 205.0)?,
        line_width: num(params, "line_width", 1.2)?,
        max_gap: num(params, "max_gap", 2.0)?,
        waves_per_cm: num(params, "waves_per_cm", 0.75)?,
        band_height: num(params, "band_height", 2.0)?,
        bottom_wall: num(params, "bottom_wall", 8.0)?,
        floor: num(params, "floor", 2.0)?,
        top_wall: num(params, "top_wall", 25.0)?,
        top_inset: num(params, "top_inset", 0.3)?,
        lid: read_lid(params)?,
    })
}

fn check(p: &Params) -> Result<Spec, PluginError> {
    for (key, v) in [
        ("outer_diameter", p.outer_diameter), ("height", p.height), ("line_width", p.line_width),
        ("max_gap", p.max_gap), ("waves_per_cm", p.waves_per_cm), ("band_height", p.band_height),
    ] {
        if v <= 0.0 {
            return Err(invalid(key, "must be greater than 0"));
        }
    }
    for (key, v) in [("bottom_wall", p.bottom_wall), ("floor", p.floor), ("top_wall", p.top_wall), ("top_inset", p.top_inset)] {
        if v < 0.0 {
            return Err(invalid(key, "must be 0 or more"));
        }
    }
    let s = spec(p);
    if s.r_in <= 0.0 {
        return Err(invalid("outer_diameter", "too small for this wall depth (max gap + 2 × line width)"));
    }
    // Centreline radius at a crest ≈ λ² / 4π²A; at or below half the line
    // width the inner edge of the strip folds over itself.
    let crest = s.wavelength().powi(2) / (4.0 * PI * PI * s.a);
    if crest <= p.line_width / 2.0 {
        return Err(invalid("waves_per_cm", "too many for this line width and gap: the band's inner edge would fold over itself at the crests"));
    }
    if s.n * MIN_POINTS_PER_WAVE > MAX_SPLINE_POINTS {
        return Err(invalid("outer_diameter", "too many waves per turn for one spline: lower the diameter or the waves per cm"));
    }
    if p.floor > p.bottom_wall {
        return Err(invalid("floor", "must not be thicker than the bottom wall"));
    }
    if p.top_wall > 0.0 && 2.0 * p.top_inset >= s.r_out - s.r_in {
        return Err(invalid("top_inset", "too large for the wall depth"));
    }
    if p.height - p.bottom_wall - p.top_wall < 2.0 * p.band_height {
        return Err(invalid("height", "the perforated zone (height − bottom wall − top wall) must hold at least two bands"));
    }
    check_lid(p, &s)?;
    Ok(s)
}

fn check_lid(p: &Params, s: &Spec) -> Result<(), PluginError> {
    let l = &p.lid;
    if !["none", "screw", "snap", "glue"].contains(&l.kind.as_str()) {
        return Err(invalid("lid_type", "choose none, screw, snap or glue"));
    }
    if l.floor_slits || (l.kind != "none" && l.lid_slits) {
        for (key, v) in [("slit_width", l.slit_width), ("slit_rib", l.slit_rib), ("slit_length", l.slit_length)] {
            if v <= 0.0 {
                return Err(invalid(key, "must be greater than 0"));
            }
        }
    }
    if l.floor_slits && p.floor <= 0.0 {
        return Err(invalid("floor_slits", "there is no floor: set a floor thickness"));
    }
    if l.kind == "none" {
        return Ok(());
    }
    for (key, v) in [("lid_depth", l.depth), ("plug_wall", l.plug_wall), ("lid_top", l.top), ("fit", l.fit)] {
        if v <= 0.0 {
            return Err(invalid(key, "must be greater than 0"));
        }
    }
    if p.top_wall < l.depth {
        return Err(invalid("lid_depth", "the lid plugs into the top wall, so the top wall must be at least as tall as the lid depth"));
    }
    if l.kind == "screw" {
        if l.pitch < 1.5 {
            return Err(invalid("thread_pitch", "use at least 1.5 mm, or the thread is too fine to print"));
        }
        if l.depth < 2.0 * l.pitch {
            return Err(invalid("lid_depth", "a screw lid needs at least two thread turns (2 × pitch)"));
        }
    }
    if l.kind == "snap" {
        if l.bead <= 0.0 {
            return Err(invalid("snap_bead", "must be greater than 0"));
        }
        if l.depth < 4.0 * l.bead + 3.0 {
            return Err(invalid("lid_depth", "too short for the snap bead and the lead-in (at least 4 × bead + 3 mm)"));
        }
    }
    let g = LidGeom::new(s, p, l.fit);
    if (s.r_out - s.r_in - 2.0 * p.top_inset) - g.groove_depth < 1.2 {
        return Err(invalid(if l.kind == "screw" { "thread_pitch" } else { "snap_bead" }, "less than 1.2 mm of top wall would remain behind the groove"));
    }
    if l.plug_wall < 1.2 {
        return Err(invalid("plug_wall", "use at least 1.2 mm"));
    }
    if g.r_plug_in < 3.0 {
        return Err(invalid("plug_wall", "too thick for this diameter"));
    }
    Ok(())
}

/// Outer and inner edge of one band strip, offset ±line/2 along the normal.
fn strip_edges(s: &Spec, line: f64, phase: f64) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
    let per_wave = POINTS_PER_WAVE.min(MAX_SPLINE_POINTS / s.n);
    let m = s.n * per_wave;
    let h = line / 2.0;
    let (mut outer, mut inner) = (Vec::with_capacity(m), Vec::with_capacity(m));
    let n = s.n as f64;
    let round = |v: f64| (v * 1e5).round() / 1e5;
    for k in 0..m {
        let th = TAU * k as f64 / m as f64;
        let r = s.r_c + s.a * (n * th + phase).sin();
        let dr = s.a * n * (n * th + phase).cos();
        let (x, y) = (r * th.cos(), r * th.sin());
        let (tx, ty) = (dr * th.cos() - r * th.sin(), dr * th.sin() + r * th.cos());
        let t = tx.hypot(ty);
        let (nx, ny) = (ty / t, -tx / t);
        outer.push([round(x + h * nx), round(y + h * ny)]);
        inner.push([round(x - h * nx), round(y - h * ny)]);
    }
    (outer, inner)
}

fn run(command: &str, args: Value) -> Result<Value, PluginError> {
    let reply = commands::run(command, &args.to_string())?;
    serde_json::from_str(&reply).map_err(|e| PluginError::Trap(format!("{command}: unreadable reply: {e}")))
}

/// Snap to 1/1024 mm, which binary floats hold exactly, so stacked parts touch exactly.
fn snap(x: f64) -> f64 {
    (x * 1024.0).round() / 1024.0
}

fn sketch_at(z: f64) -> Result<Value, PluginError> {
    let reply = run("sketch.create", json!({"plane": {"origin": [0, 0, z], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}}))?;
    Ok(reply["sketch"].clone())
}

/// One band as its own body (or joined into `join`); returns the reply.
fn band(s: &Spec, line: f64, z: f64, height: f64, phase: f64, name: Option<&str>, join: bool) -> Result<Value, PluginError> {
    let sketch = sketch_at(z)?;
    let (outer, inner) = strip_edges(s, line, phase);
    run("sketch.spline.fit_point", json!({"points": outer, "periodic": true}))?;
    run("sketch.spline.fit_point", json!({"points": inner, "periodic": true}))?;
    let mut args = json!({"sketch": sketch, "distance": height.to_string(), "operation": if join { "join" } else { "new" }});
    if let Some(n) = name {
        args["body_name"] = json!(n);
    }
    run("solid.extrude", args)
}

fn ring(z: f64, height: f64, r_in: f64, r_out: f64, name: &str) -> Result<(), PluginError> {
    sketch_at(z)?;
    run("sketch.circle.center", json!({"center": [0, 0], "radius": r_out}))?;
    run("sketch.circle.center", json!({"center": [0, 0], "radius": r_in}))?;
    run("solid.extrude", json!({"distance": height.to_string(), "operation": "new", "body_name": name}))?;
    Ok(())
}

/// The lattice tube from z = `base` up; `bottom_inset` narrows the bottom ring
/// (calibration-tower sections that sit on an inset ring).
fn build_lattice(p: &Params, s: &Spec, base: f64, bottom_inset: f64, label: Option<&str>) -> Result<Value, PluginError> {
    let (z0, z1) = (base + p.bottom_wall, base + p.height - p.top_wall);
    let count = (((z1 - z0) / p.band_height).round() as usize).max(2);
    let h = snap((z1 - z0) / count as f64);
    let z1 = z0 + count as f64 * h;
    let (pairs, odd) = (count / 2, count % 2 == 1);

    // 1. The 2-band unit. Its body name comes from the reply, and the other
    //    pieces get a prefix no body in the design uses yet.
    let first = band(s, p.line_width, z0, h, 0.0, None, false)?;
    let lattice = first["created_bodies"][0].as_str().ok_or_else(|| PluginError::Trap("no body created".into()))?.to_string();
    let existing: Vec<String> = first["bodies"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let prefix = (1..).map(|k| format!("WaveTube{k}")).find(|p| !existing.iter().any(|b| b.starts_with(p.as_str()))).unwrap();
    band(s, p.line_width, z0 + h, h, PI, None, true)?;

    // 2. Double the unit up to the largest power of two of pairs that fits;
    //    copy the smaller blocks above it for the rest.
    let k_max = usize::BITS - 1 - pairs.leading_zeros(); // 2^k_max ≤ pairs
    let mut pos = z0 + (1usize << k_max) as f64 * 2.0 * h;
    let mut tools: Vec<String> = Vec::new();
    for i in 0..k_max {
        let size = 1usize << i;
        if pairs & size != 0 {
            let name = format!("{prefix}-block{i}-{{i}}");
            run("solid.pattern.rectangular", json!({"bodies": [lattice], "dir1": [0, 0, 1], "count1": 2,
                "spacing1": (pos - z0).to_string(), "join": false, "body_name_template": name}))?;
            tools.push(format!("{prefix}-block{i}-1"));
            pos += size as f64 * 2.0 * h;
        }
        run("solid.pattern.rectangular", json!({"bodies": [lattice], "dir1": [0, 0, 1], "count1": 2,
            "spacing1": (size as f64 * 2.0 * h).to_string(), "join": true}))?;
    }

    // 3. The rest, joined in one combine.
    if odd {
        let name = format!("{prefix}-odd");
        band(s, p.line_width, z0 + 2.0 * pairs as f64 * h, h, 0.0, Some(&name), false)?;
        tools.push(name);
    }
    if p.top_wall > 0.0 {
        let overlay = format!("{prefix}-overlay");
        let phase = if (count - 2) % 2 == 1 { PI } else { 0.0 };
        band(s, p.line_width, z0 + (count - 1) as f64 * h, h, phase, Some(&overlay), false)?;
        tools.push(overlay);
        let top = format!("{prefix}-top");
        ring(z1, base + p.height - z1, s.r_in + p.top_inset, s.r_out - p.top_inset, &top)?;
        tools.push(top);
    }
    if p.bottom_wall > 0.0 {
        let bottom = format!("{prefix}-bottom");
        let grow = if bottom_inset > 0.0 { -bottom_inset } else { BOTTOM_GROW };
        ring(base, p.bottom_wall, s.r_in - grow, s.r_out + grow, &bottom)?;
        if let Some(txt) = label {
            // engraved while the ring is still a plain body of its own
            engrave_ring(&bottom, txt, s.r_out + grow, base, p.bottom_wall)?;
        }
        tools.push(bottom);
    }
    if p.floor > 0.0 {
        let floor = format!("{prefix}-floor");
        let radius = if p.bottom_wall > 0.0 { s.r_in + FLOOR_OVERLAP } else { s.r_out };
        run("solid.cylinder", json!({"radius": radius, "height": p.floor.to_string(), "base": [0, 0, base], "body_name": floor}))?;
        tools.push(floor);
    }
    if !tools.is_empty() {
        run("solid.combine", json!({"target": lattice, "tools": tools, "operation": "join"}))?;
    }

    Ok(json!({
        "body": lattice,
        "waves_per_turn": s.n,
        "waves_per_cm": (10.0 * s.n as f64 / (TAU * s.r_c) * 1000.0).round() / 1000.0,
        "wavelength_mm": (s.wavelength() * 100.0).round() / 100.0,
        "bands": count,
        "band_height_mm": (h * 1000.0).round() / 1000.0,
        "wall_depth_mm": ((s.r_out - s.r_in) * 100.0).round() / 100.0,
        "inner_diameter_mm": (2.0 * s.r_in * 100.0).round() / 100.0,
        "max_gap_mm": ((2.0 * s.a - p.line_width) * 100.0).round() / 100.0,
    }))
}

// ---- lids ---------------------------------------------------------------------
// The lid is a plate as wide as the tube with a plug that goes into the top
// wall (the "collar", inset by top_inset). Screw: a helical groove is cut into
// the inside of the collar (solid.coil of the thread profile) and a ridge runs
// around the plug. Snap: a groove in the collar, a bead and relief slots on
// the plug. Glue: a plain plug. The lid is built in print orientation (plate
// on the bed) beside the tube. All slopes are 45° or steeper; `fit` is the
// gap per side, measured across the flanks for the thread.

const SIN45: f64 = std::f64::consts::FRAC_1_SQRT_2;

struct LidGeom {
    co: f64,         // collar outside
    ci: f64,         // collar inside
    cr: f64,         // radial gap giving `fit` across a 45° flank
    r_plug: f64,
    r_plug_in: f64,
    groove_depth: f64,
    // thread profile
    pitch: f64,
    d: f64,
    a: f64,
    f: f64,
    ov: f64,
    half: f64,
}

impl LidGeom {
    fn new(s: &Spec, p: &Params, fit: f64) -> LidGeom {
        let l = &p.lid;
        let (co, ci) = (s.r_out - p.top_inset, s.r_in + p.top_inset);
        let cr = fit / SIN45;
        let pitch = l.pitch;
        let d = 0.3 * pitch; // thread depth; flanks rise 1.1·d (42° from vertical)
        let a = 1.1 * d;
        let f = (pitch - 2.0 * a) / 2.0;
        let ov = (0.05 * pitch).min(0.2);
        let r_plug = if l.kind == "screw" { ci - cr } else { ci - fit };
        let groove_depth = match l.kind.as_str() {
            "screw" => d,
            "snap" => l.bead + cr - fit,
            _ => 0.0,
        };
        LidGeom { co, ci, cr, r_plug, r_plug_in: r_plug - l.plug_wall, groove_depth, pitch, d, a, f, ov, half: f / 2.0 + a + 0.2 }
    }

    /// Thread profile (r, z) growing outward from r_base, centred at height zc.
    fn thread_profile(&self, r_base: f64, zc: f64) -> Vec<[f64; 2]> {
        let zi = self.f / 2.0 + self.a + self.ov * self.a / self.d;
        let ri = r_base - self.ov;
        vec![[ri, zc - zi], [r_base + self.d, zc - self.f / 2.0], [r_base + self.d, zc + self.f / 2.0], [ri, zc + zi], [ri, zc - zi]]
    }
}

/// A sketch in the XZ plane (sketch x = radius, sketch y = height).
fn sketch_rz() -> Result<Value, PluginError> {
    let reply = run("sketch.create", json!({"plane": {"origin": [0, 0, 0], "x_dir": [1, 0, 0], "y_dir": [0, 0, 1]}}))?;
    Ok(reply["sketch"].clone())
}

fn polyline(points: &[[f64; 2]]) -> Result<(), PluginError> {
    let pts: Vec<[f64; 2]> = points.iter().map(|p| [round5(p[0]), round5(p[1])]).collect();
    run("sketch.line", json!({"points": pts}))?;
    Ok(())
}

fn round5(v: f64) -> f64 {
    (v * 1e5).round() / 1e5
}

/// Revolve a closed (r, z) outline about Z: a new body or a cut/join into `target`.
fn revolve(outline: &[[f64; 2]], operation: &str, target: Option<&str>, name: Option<&str>) -> Result<Value, PluginError> {
    let sketch = sketch_rz()?;
    polyline(outline)?;
    let mut args = json!({"sketch": sketch, "axis": "Z", "operation": operation});
    if let Some(t) = target {
        args["targets"] = json!([t]);
    }
    if let Some(n) = name {
        args["body_name"] = json!(n);
    }
    run("solid.revolve", args)
}

/// Sweep the thread profile along a right-hand helix from height zc0.
fn coil(profile: &[[f64; 2]], pitch: f64, turns: f64, operation: &str, target: &str) -> Result<(), PluginError> {
    let sketch = sketch_rz()?;
    polyline(profile)?;
    run("solid.coil", json!({"sketch": sketch, "pitch": pitch, "turns": round5(turns), "axis": "Z", "operation": operation, "targets": [target]}))?;
    Ok(())
}

/// Closed rectangles (4 corners each) in one sketch at height z, extruded by
/// `height` as a cut from `target`.
fn cut_rects(z: f64, height: f64, rects: &[[[f64; 2]; 4]], target: &str) -> Result<(), PluginError> {
    if rects.is_empty() {
        return Ok(());
    }
    let sketch = sketch_at(z)?;
    for r in rects {
        polyline(&[r[0], r[1], r[2], r[3], r[0]])?;
    }
    run("solid.extrude", json!({"sketch": sketch, "distance": height.to_string(), "operation": "cut", "targets": [target]}))?;
    Ok(())
}

/// Parallel slits inside radius `r`, split by cross ribs so none is longer
/// than slit_length. Returns the rectangles and their open area.
fn slit_rects(r: f64, l: &Lid) -> (Vec<[[f64; 2]; 4]>, f64) {
    let (w, rib) = (l.slit_width, l.slit_rib);
    let mut out = Vec::new();
    let mut area = 0.0;
    if r <= w {
        return (out, 0.0);
    }
    let pitch = w + rib;
    let rows = ((2.0 * r - w) / pitch).floor() as i64 + 1;
    for j in 0..rows {
        let y = (j as f64 - (rows - 1) as f64 / 2.0) * pitch;
        let edge = y.abs() + w / 2.0;
        if edge >= r {
            continue;
        }
        let span = 2.0 * (r * r - edge * edge).sqrt();
        if span < 2.0 * w {
            continue;
        }
        let k = (((span + rib) / (l.slit_length + rib)).ceil() as usize).max(1);
        let len = (span - (k - 1) as f64 * rib) / k as f64;
        if len < w {
            continue;
        }
        for i in 0..k {
            let x = -span / 2.0 + i as f64 * (len + rib);
            out.push([[x, y - w / 2.0], [x + len, y - w / 2.0], [x + len, y + w / 2.0], [x, y + w / 2.0]]);
            area += len * w;
        }
    }
    (out, area)
}

/// Cut the lid's groove into the tube's top wall (top at height `top`).
fn cut_collar(g: &LidGeom, p: &Params, fit: f64, body: &str, top: f64) -> Result<(), PluginError> {
    let l = &p.lid;
    match l.kind.as_str() {
        "screw" => {
            // from the plug tip's depth up through the top face
            let zc0 = top - l.depth + g.half;
            coil(&g.thread_profile(g.ci, zc0), g.pitch, (top + g.pitch - zc0) / g.pitch, "cut", body)
        }
        "snap" => {
            let (zc, apex, r) = (top - l.depth / 2.0, g.ci - fit + l.bead + g.cr, g.ci - 0.5);
            revolve(&[[r, zc - (apex - r)], [apex, zc], [r, zc + (apex - r)], [r, zc - (apex - r)]], "cut", Some(body), None)?;
            Ok(())
        }
        _ => Ok(()),
    }
}

/// The lid in print orientation (plate on the bed at z = 0), centred on the
/// origin, then moved to x = `x`. `label` is engraved inside the plate.
fn build_lid(s: &Spec, p: &Params, fit: f64, name: &str, x: f64, label: Option<&str>, slits: bool) -> Result<f64, PluginError> {
    let l = &p.lid;
    let g = LidGeom::new(s, p, fit);
    let (t, dep) = (l.top, l.depth);
    run("solid.cylinder", json!({"radius": s.r_out, "height": t.to_string(), "body_name": name}))?;
    // plug, with a 45° chamfer at its tip so it finds the bore
    let m = if l.kind == "snap" { l.bead + 0.3 } else { 0.6 };
    revolve(&[[g.r_plug_in, t - 0.5], [g.r_plug, t - 0.5], [g.r_plug, t + dep - m], [g.r_plug - m, t + dep], [g.r_plug_in, t + dep], [g.r_plug_in, t - 0.5]], "join", Some(name), None)?;
    if l.kind == "screw" {
        // ridge from just above the plate to just below the tip
        let z0 = t + g.half;
        coil(&g.thread_profile(g.r_plug, z0), g.pitch, (dep - 2.0 * g.half) / g.pitch, "join", name)?;
    }
    if l.kind == "snap" {
        // flanks rise 1.1 per 1 out (42° from vertical), inside the 45° groove
        let (zc, b, r) = (t + dep / 2.0, l.bead, g.r_plug - 0.05);
        let hz = 1.1 * (b + 0.05);
        revolve(&[[r, zc - hz], [g.r_plug + b, zc], [r, zc + hz], [r, zc - hz]], "join", Some(name), None)?;
        // relief slots from the tip, 70 % of the depth
        let (w, len) = (1.5, 0.7 * dep);
        let rects: Vec<[[f64; 2]; 4]> = (0..l.slots).map(|i| {
            let th = TAU * i as f64 / l.slots as f64;
            let (c, sn) = (th.cos(), th.sin());
            let (r0, r1) = (g.r_plug_in - 1.0, g.r_plug + b + 1.0);
            let pt = |r: f64, u: f64| [r * c - u * sn, r * sn + u * c];
            [pt(r0, -w / 2.0), pt(r1, -w / 2.0), pt(r1, w / 2.0), pt(r0, w / 2.0)]
        }).collect();
        cut_rects(t + dep - len, len + 1.0, &rects, name)?;
    }
    let mut area = 0.0;
    if slits {
        let (rects, a) = slit_rects(g.r_plug_in - l.slit_rib, l);
        area = a;
        cut_rects(-0.5, t + 1.0, &rects, name)?;
    }
    if let Some(txt) = label {
        // engraved on the inside of the plate: faces up when printed (no bridges)
        let h = (0.3 * g.r_plug_in).min(8.0);
        let sketch = sketch_at(t)?;
        run("sketch.text", json!({"sketch": sketch, "text": txt, "at": [0, -h / 2.0], "height": h, "align": "center"}))?;
        run("solid.emboss", json!({"sketch": sketch, "depth": 0.5, "mode": "deboss", "face": [g.r_plug_in - 0.5, 0, t], "targets": [name]}))?;
    }
    if x != 0.0 {
        run("solid.move", json!({"bodies": [name], "translate": [x, 0, 0]}))?;
    }
    Ok(area)
}

/// Engrave `txt` 0.5 mm deep into the outside of ring `body` (outer radius r,
/// from height z, `h` tall), centred at −45° (the side the default view shows).
fn engrave_ring(body: &str, txt: &str, r: f64, z: f64, h: f64) -> Result<(), PluginError> {
    let th = (h - 1.6).min(10.0);
    let ang = -std::f64::consts::FRAC_PI_4;
    let (c, sn) = (ang.cos(), ang.sin());
    let sketch = run("sketch.create", json!({"plane": {"origin": [round5(r * c), round5(r * sn), z], "x_dir": [-sn, c, 0], "y_dir": [0, 0, 1]}}))?["sketch"].clone();
    run("sketch.text", json!({"sketch": sketch, "text": txt, "at": [0, (h - th) / 2.0], "height": th, "align": "center"}))?;
    let pick = ang - 0.35; // beside the text, on the ring's outer wall
    run("solid.emboss", json!({"sketch": sketch, "depth": 0.5, "mode": "deboss", "face": [r * pick.cos(), r * pick.sin(), z + h / 2.0], "targets": [body]}))?;
    Ok(())
}

fn build_tube(p: &Params, s: &Spec) -> Result<Value, PluginError> {
    let mut reply = build_lattice(p, s, 0.0, 0.0, None)?;
    let body = reply["body"].as_str().unwrap_or_default().to_string();
    let l = &p.lid;
    if l.floor_slits && p.floor > 0.0 {
        let (rects, area) = slit_rects(s.r_in - l.slit_rib, l);
        cut_rects(-0.5, p.floor + 1.0, &rects, &body)?;
        reply["floor_slits_mm2"] = json!(area.round());
    }
    if l.kind != "none" && p.top_wall > 0.0 {
        let g = LidGeom::new(s, p, l.fit);
        cut_collar(&g, p, l.fit, &body, p.height)?;
        let lid = format!("{body} lid");
        let area = build_lid(s, p, l.fit, &lid, 2.0 * s.r_out + 10.0, None, l.lid_slits)?;
        reply["lid"] = json!({
            "body": lid, "type": l.kind, "plate_diameter_mm": round2(2.0 * s.r_out), "plug_diameter_mm": round2(2.0 * g.r_plug),
            "height_mm": round2(l.depth + l.top), "slits_mm2": area.round(),
            "note": "printed plate down, beside the tube",
        });
    }
    Ok(reply)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

// ---- lid fit test -----------------------------------------------------------------
// A short ring of the top wall (with the groove) and one lid per clearance,
// each engraved with its fit, in a row.

fn build_fit_test(params: &Value) -> Result<Value, PluginError> {
    let mut p = read(params)?;
    if p.lid.kind == "none" {
        return Err(invalid("lid_type", "choose screw, snap or glue"));
    }
    let (from, to, step) = (num(params, "fit_from", 0.15)?, num(params, "fit_to", 0.35)?, num(params, "fit_step", 0.05)?);
    if from <= 0.0 || to <= 0.0 || step <= 0.0 {
        return Err(invalid("fit_step", "fits and step must be greater than 0"));
    }
    let (lo, hi) = (from.min(to), from.max(to));
    let fits: Vec<f64> = (0..).map(|i| ((lo + i as f64 * step) * 1000.0).round() / 1000.0).take_while(|v| *v <= hi + 1e-9).take(9).collect();
    if fits.len() > 8 {
        return Err(invalid("fit_step", "more than 8 lids: raise the step or narrow the range"));
    }
    // only the top wall matters: check with a tube whose top wall is the ring
    p.top_wall = p.top_wall.max(p.lid.depth);
    let s = check(&p)?;
    for f in [fits[0], fits[fits.len() - 1]] {
        let mut q = Params { lid: p.lid.clone(), ..p };
        q.lid.fit = f;
        check_lid(&q, &s)?;
    }
    let hc = snap(p.lid.depth + 3.0);
    let g = LidGeom::new(&s, &p, fits[0]);
    let ring_name = "Fit test ring";
    revolve(&[[g.ci, 0.0], [g.co, 0.0], [g.co, hc], [g.ci, hc], [g.ci, 0.0]], "new", None, Some(ring_name))?;
    cut_collar(&g, &p, fits[0], ring_name, hc)?;
    let mut lids = Vec::new();
    for (i, f) in fits.iter().enumerate() {
        let name = format!("Fit test lid {f:.2}");
        build_lid(&s, &p, *f, &name, (i + 1) as f64 * (2.0 * s.r_out + 10.0), Some(&format!("{f:.2}")), false)?;
        lids.push(json!({"body": name, "fit_mm": f}));
    }
    Ok(json!({"ring": ring_name, "ring_height_mm": hc, "lids": lids}))
}

// ---- calibration tower -------------------------------------------------------------
// Sections of falling waves per cm, densest at the bottom, separated by rings
// engraved with each section's actual value, by thin rings or by nothing.

fn build_tower(params: &Value) -> Result<Value, PluginError> {
    let base = read(params)?;
    let (from, to, step) = (num(params, "tower_from", 1.0)?, num(params, "tower_to", 0.4)?, num(params, "tower_step", 0.1)?);
    let (section, label_ring, thin) = (num(params, "tower_section", 10.0)?, num(params, "label_ring", 6.0)?, num(params, "thin_ring", 1.0)?);
    let style = text(params, "rings", "label");
    if from <= 0.0 || to <= 0.0 || step <= 0.0 {
        return Err(invalid("tower_step", "values and step must be greater than 0"));
    }
    if section < 2.0 * base.band_height {
        return Err(invalid("tower_section", "must hold at least two bands"));
    }
    match style.as_str() {
        "label" if label_ring < 3.0 => return Err(invalid("label_ring", "use at least 3 mm so the value can be read")),
        "thin" if thin < 0.4 => return Err(invalid("thin_ring", "use at least 0.4 mm (two print layers)")),
        "label" | "thin" | "none" => {}
        _ => return Err(invalid("rings", "choose label, thin or none")),
    }
    let (lo, hi) = (from.min(to), from.max(to));
    let mut values: Vec<f64> = Vec::new();
    let mut v = hi;
    while v >= lo - 1e-9 && values.len() < 21 {
        values.push((v * 1000.0).round() / 1000.0);
        v -= step;
    }
    if values.len() > 20 {
        return Err(invalid("tower_step", "more than 20 sections: raise the step or narrow the range"));
    }
    // skip values that round to the wave count of the section below
    let mut sections: Vec<(f64, Spec)> = Vec::new();
    let mut skipped = Vec::new();
    for v in values {
        let q = Params { waves_per_cm: v, lid: base.lid.clone(), ..base };
        let s = spec(&q);
        if sections.iter().any(|(_, t)| t.n == s.n) {
            skipped.push(v);
            continue;
        }
        sections.push((v, s));
    }
    let n = sections.len();
    let mut z = 0.0;
    let mut bodies = Vec::new();
    let mut rows = Vec::new();
    for (i, (v, s)) in sections.iter().enumerate() {
        let last = i == n - 1;
        let (bot, top) = match style.as_str() {
            "label" => (snap(label_ring), if last { snap(label_ring / 2.0).max(2.0) } else { 1.0 }),
            "thin" => (if i == 0 { 2.0 } else { 0.0 }, if last { 2.0 } else { snap(thin) }),
            _ => (if i == 0 { 2.0 } else { 0.0 }, if last { 2.0 } else { 0.0 }),
        };
        let q = Params {
            waves_per_cm: *v, height: snap(bot + section + top), bottom_wall: bot, top_wall: top, floor: 0.0,
            lid: Lid { kind: "none".into(), floor_slits: false, ..base.lid.clone() }, ..base
        };
        check(&q).map_err(|_| invalid("tower_from", format!("{v} waves per cm is not possible for this line width and gap")))?;
        let inset = if i == 0 { 0.0 } else { q.top_inset };
        let actual = 10.0 * s.n as f64 / (TAU * s.r_c);
        let label = format!("{actual:.2}");
        let reply = build_lattice(&q, s, z, inset, if style == "label" { Some(label.as_str()) } else { None })?;
        let body = reply["body"].as_str().unwrap_or_default().to_string();
        rows.push(json!({"waves_per_cm": round2(actual), "asked": v, "waves_per_turn": s.n,
            "z_mm": [round2(z), round2(z + q.height)], "bridge_mm_approx": round2(TAU * s.r_c / s.n as f64 / 2.0)}));
        bodies.push(body);
        z += q.height;
    }
    if bodies.len() > 1 {
        run("solid.combine", json!({"target": bodies[0], "tools": bodies[1..], "operation": "join"}))?;
    }
    Ok(json!({"body": bodies[0], "height_mm": round2(z), "sections": rows, "skipped": skipped}))
}

struct Plugin;

impl Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let params: Value = serde_json::from_str(&params).map_err(|e| invalid("params", e))?;
        match entry.as_str() {
            "tube" => {
                let p = read(&params)?;
                let s = check(&p)?;
                Ok(build_tube(&p, &s)?.to_string())
            }
            "lid-fit-test" => Ok(build_fit_test(&params)?.to_string()),
            "calibration-tower" => Ok(build_tower(&params)?.to_string()),
            _ => Err(invalid("entry", format!("no entry `{entry}`"))),
        }
    }
}

fn invalid(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.to_string() })
}

export!(Plugin);

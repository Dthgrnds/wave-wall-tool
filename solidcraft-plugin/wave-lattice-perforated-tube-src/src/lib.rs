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

mod walls;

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
    Ok(s)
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

fn build(p: &Params, s: &Spec) -> Result<Value, PluginError> {
    let (z0, z1) = (p.bottom_wall, p.height - p.top_wall);
    let count = (((z1 - z0) / p.band_height).round() as usize).max(2);
    let h = (z1 - z0) / count as f64;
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
        ring(z1, p.top_wall, s.r_in + p.top_inset, s.r_out - p.top_inset, &top)?;
        tools.push(top);
    }
    if z0 > 0.0 {
        let bottom = format!("{prefix}-bottom");
        ring(0.0, z0, s.r_in - BOTTOM_GROW, s.r_out + BOTTOM_GROW, &bottom)?;
        tools.push(bottom);
    }
    if p.floor > 0.0 {
        let floor = format!("{prefix}-floor");
        let radius = if z0 > 0.0 { s.r_in + FLOOR_OVERLAP } else { s.r_out };
        run("solid.cylinder", json!({"radius": radius, "height": p.floor.to_string(), "body_name": floor}))?;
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

struct Plugin;

impl Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let params: Value = serde_json::from_str(&params).map_err(|e| invalid("params", e))?;
        match entry.as_str() {
            "tube" => {
                let p = read(&params)?;
                let s = check(&p)?;
                Ok(build(&p, &s)?.to_string())
            }
            "polygon" => Ok(polygon(&params)?.to_string()),
            "along" => Ok(along(&params)?.to_string()),
            _ => Err(invalid("entry", format!("no entry `{entry}`"))),
        }
    }
}

/// Lattice fields shared by the polygon and along-curve entries.
fn wall_params(params: &Value, height_default: f64, side: f64) -> Result<walls::WallParams, PluginError> {
    let p = walls::WallParams {
        height: num(params, "height", height_default)?, line: num(params, "line_width", 1.2)?, gap: num(params, "max_gap", 2.0)?,
        waves_per_cm: num(params, "waves_per_cm", 0.75)?, band: num(params, "band_height", 2.0)?,
        bottom: num(params, "bottom_wall", 4.0)?, floor: num(params, "floor", 0.0)?, top: num(params, "top_wall", 4.0)?,
        inset: num(params, "top_inset", 0.3)?, side,
    };
    for (k, v) in [("height", p.height), ("line_width", p.line), ("max_gap", p.gap), ("waves_per_cm", p.waves_per_cm), ("band_height", p.band)] {
        if v <= 0.0 { return Err(invalid(k, "must be greater than 0")); }
    }
    for (k, v) in [("bottom_wall", p.bottom), ("floor", p.floor), ("top_wall", p.top), ("top_inset", p.inset)] {
        if v < 0.0 { return Err(invalid(k, "must be 0 or more")); }
    }
    if p.floor > p.bottom && p.bottom > 0.0 { return Err(invalid("floor", "must not be thicker than the bottom wall")); }
    if p.top > 0.0 && 2.0 * p.inset >= p.gap + 2.0 * p.line { return Err(invalid("top_inset", "too large for the wall depth")); }
    if p.height - p.bottom - p.top < 2.0 * p.band { return Err(invalid("height", "the perforated zone (height − bottom wall − top wall) must hold at least two bands")); }
    Ok(p)
}

/// Polygon walls: a regular polygon with rounded corners; width and corner radius at the outer crests.
fn polygon(params: &Value) -> Result<Value, PluginError> {
    let sides = num(params, "sides", 4.0)?;
    if sides.fract() != 0.0 || !(3.0..=12.0).contains(&sides) { return Err(invalid("sides", "a whole number from 3 to 12")); }
    let width = num(params, "width", 90.0)?;
    let corner = num(params, "corner_radius", 12.0)?;
    let p = wall_params(params, 100.0, 1.0)?;
    let reach = (p.gap + p.line) / 2.0 + p.line / 2.0;
    let min_corner = 2.0 * reach + p.line / 2.0;
    if corner < min_corner { return Err(invalid("corner_radius", format!("at least {min_corner:.1} mm for this gap and line width, or the band folds at the corners"))); }
    if corner >= width / 2.0 { return Err(invalid("corner_radius", "must be less than half the width")); }
    // the path is the outer face (outer crests): apothem and corner radius as given
    let path = walls::rounded_polygon(sides as usize, width / 2.0, corner);
    walls::build_wall(&path, &walls::Frame::xy(), &p, "WavePolygon")
}

/// A wall along picked sketch curves: a closed profile or connected open curves.
fn along(params: &Value) -> Result<Value, PluginError> {
    let side = match params.get("curve_on").and_then(|v| v.as_str()).unwrap_or("outer") {
        "outer" => 1.0, "centre" => 0.0, "inner" => -1.0,
        other => return Err(invalid("curve_on", format!("unknown choice `{other}`"))),
    };
    let p = wall_params(params, 40.0, side)?;
    let (path, frame) = walls::path_from_picks(&params["path"])?;
    walls::build_wall(&path, &frame, &p, "WaveWall")
}

fn invalid(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.to_string() })
}

export!(Plugin);

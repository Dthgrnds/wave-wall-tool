# Wave-Lattice Perforated Tube for SolidCraft

A [SolidCraft](https://github.com/tangency-labs/solidcraft) plugin that builds
a perforated tube with a wave-lattice wall: stacked wavy bands, half a wave
apart, that touch where they cross and leave gaps between. Every layer prints
as closed loops (no retractions), with one short bridge per gap.

It makes the same tubes as the [browser tool](https://tools.tilvik.com) in
this repository, but as one solid SolidCraft body built from ordinary
sketches, extrudes and patterns, so you can fillet, cut or combine it like
any other body.

## Install

Requires SolidCraft 0.53 or later.

1. Download `wave-lattice-perforated-tube.zip` from this repository's
   [releases](https://github.com/Dthgrnds/wave-wall-tool/releases), or build
   it (see below).
2. In SolidCraft: **Preferences › Plugins › Install plugin…** and pick the
   `.zip`. The confirmation screen shows what it asks for: no folders, files
   or extra permissions, only the modelling commands listed in its
   `plugin.json`. **Install** approves it.
3. **Wave-Lattice Perforated Tube** appears in the **Model** tab and the
   **Plugins** menu.

## Entries

The plugin adds three commands to the **Model** tab and the **Plugins** menu:

- **tube** — a round tube (the fields below).
- **polygon** — polygon walls: a regular polygon with rounded corners, 3–12
  sides (4 = square). Width across flats and corner radius are measured at
  the outer wave crests; too sharp a corner is refused with the minimum
  radius for your gap and line width.
- **along** — a wall along **sketch curves you pick**: a closed profile
  (lines, arcs, circles, fit-point splines) gives a closed wall; connected
  open curves, picked in order, give a free-standing wall with solid end
  posts. **Curve on** chooses whether the curve is the wall's outer face, its
  centre or its inner face (for open curves, "outer" is the right-hand side
  looking along the curve as drawn). The wall rises from the picked sketch's
  plane. Splines are traced with SolidCraft's own construction (chord-length
  cubic, natural or periodic), measured to within 0.001 mm.

## Use

Run **Wave-Lattice Perforated Tube**, set the values and press OK. Each field
has a short explanation in the dialog.

| Field | Default | What it does |
|---|---|---|
| Outer diameter | 90 mm | Outside of the tube, at the tips of the outer wave crests. |
| Height | 205 mm | Total height, including the closed walls. |
| Line width | 1.2 mm | Width of each band. Use a whole multiple of your extrusion width. Wider lines make much stronger crossing points. |
| Max gap | 2.0 mm | Widest opening between two bands. Keep it below the smallest particle the wall must hold back. |
| Waves per cm | 0.75 | Wave density along the band, rounded to whole waves per turn. More waves: stronger wall, shorter bridges. |
| Band height | 2.0 mm | Height of one row of openings. Lower bands give more open area. |
| Bottom wall | 8 mm | Solid ring at the bottom. 0: the bands start on the bed. |
| Floor | 2 mm | Closed disc at the bottom. 0: an open tube. |
| Top wall | 25 mm | Solid ring at the top. 0: the tube ends with a band. |
| Top ring inset | 0.3 mm | Narrows the top ring so the crests run into it. |

The plugin's reply lists the actual waves per turn and per cm, the number of
bands, the wall depth and the inner diameter. For guidance on choosing
values, see the explanations in the browser tool and the test results in
the [main README](../README.md).

**Build time.** SolidCraft computes the joins, so a full Ø90 × 205 mm tube
takes about 1.5 minutes; a Ø51.5 × 30 mm test tube about 13 seconds. The
whole build is one undo step. To change a value, undo and run it again: the
wave shapes are fixed sketch points, not SolidCraft parameters.

**Limits.** At most 83 waves per turn (SolidCraft splines take 500 points);
the dialog refuses values that would fold a band over itself or leave no
room for two bands.

## How it builds

1. Two bands, one of each phase. Each is a sketch with two closed fit-point
   splines (the outer and inner edge of the band), extruded and joined.
2. That two-band body is doubled by patterning it upward with join
   (2 → 4 → 8 … bands). Joining whole bodies a few times is about three
   times faster than joining band by band. Copies of the smaller blocks fill
   up to the exact band count.
3. An odd last band, a band of the other phase in the top band (so the top
   ring only spans short pockets), the top ring, the bottom wall and the
   floor are joined in one final combine. The bottom ring is 0.05 mm wider
   than the wall on each side: crests that only touch its edge would make a
   tangent contact the boolean cannot close.

Checked: the default tube, a Ø51.5 test tube and a four-band ring are each
one closed body; the STL of the default tube is watertight, with no
overhangs over 45°, bridges up to 6.8 mm and line widths of at least
1.16 mm in every layer.

## Build from source

Needs Rust with the WebAssembly target (`rustup target add
wasm32-unknown-unknown`), `wasm-tools` and `solidcraft-cli`. In this folder:

```sh
./build.sh          # builds the component, checks it, writes wave-lattice-perforated-tube.zip
./build.sh --test   # also runs the test cases in wave-lattice-perforated-tube/tests on SolidCraft
```

`wave-lattice-perforated-tube-src/` is the Rust crate;
`wave-lattice-perforated-tube/` is the plugin package (`plugin.json`, the
built component and its tests).

## Licenses

- This plugin: MIT (the repository's `LICENSE`).
- `wave-lattice-perforated-tube-src/wit/plugin.wit` is SolidCraft's plugin
  interface (v0.53.0), Apache-2.0, copied unchanged; see
  `wave-lattice-perforated-tube-src/wit/LICENSE-Apache-2.0`.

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

## Use

The plugin adds three commands to the **Model** tab. Each field has a short
explanation in its dialog.

### Wave-Lattice Perforated Tube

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
| Lid | none | `screw`, `snap` or `glue`: a lid that plugs into the top wall, as wide as the tube. It is placed beside the tube, plate down, ready to print. |
| Lid depth | 12 mm | How far the plug reaches into the top wall (at most the top wall). |
| Plug wall, Lid top | 2.4, 2 mm | Wall of the plug and thickness of the plate. |
| Fit clearance | 0.25 mm | Gap per side (across the thread flanks for a screw lid). |
| Thread pitch | 3 mm | Screw lid: a groove 0.3 × pitch deep with 42° flanks is cut into the inside of the top wall; a matching ridge runs around the plug. |
| Snap bead, Relief slots | 0.6 mm, 8 | Snap lid: a groove inside the top wall, a bead on the plug, and slots so the plug flexes. |
| Slits in the floor / lid | off | Parallel slits for circulation, with slit width, rib and max length. |

### Lid Fit Test

A short ring of the top wall (with its thread or snap groove) and one lid per
clearance (**Fit from / to / step**, at most 8), each engraved with its fit on
the inside of the plate. Print them to find the fit that suits your printer
before printing the whole tube.

### Wave Calibration Tower

Sections of falling waves per cm (**From**, **To**, **Step**, **Section
height**), densest at the bottom. **Between sections**: `label` (a ring
engraved with each section's actual waves per cm), `thin` (a plain thin
ring) or `none`. The reply lists each section's waves per turn, height range
and approximate bridge length.

The plugin's reply lists the actual waves per turn and per cm, the number of
bands, the wall depth and the inner diameter. For guidance on choosing
values, see the explanations in the browser tool and the test results in
the [main README](../README.md).

**Build time.** SolidCraft computes the joins, so a full Ø90 × 205 mm tube
takes about 1.5 minutes; a Ø51.5 × 30 mm test tube about 13 seconds, with a
lid about 9 seconds more; a three-section Ø51.5 tower 15–35 seconds. Each
run is one undo step. To change a value, undo and run it again: the wave
shapes are fixed sketch points, not SolidCraft parameters.

**Limits.** At most 83 waves per turn (SolidCraft splines take 500 points);
the dialog refuses values that would fold a band over itself, leave no room
for two bands, or leave less than 1.2 mm of top wall behind a lid groove.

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

4. Lids: the screw groove and ridge are the thread profile swept along a
   helix (`solid.coil`), the snap groove and bead and the plug are revolves,
   slits and relief slots are extruded cuts, the fit is engraved with
   `sketch.text` and `solid.emboss`. Tower labels are engraved into each
   label ring before it is joined to its section.

Checked: the default tube, a Ø51.5 test tube and a four-band ring are each
one closed body; the lid, fit-test and tower cases are closed bodies within
0.3–1 % of the browser tool's volumes, with no overhangs over 45° (except the
0.5 mm-deep undersides of engraved tower digits); the STL of the default tube is watertight, with no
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

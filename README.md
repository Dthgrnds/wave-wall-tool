# Wave Tube Generator

Generate wave-lattice tubes in your browser and download them as STL:
perforated tube walls built from stacked wavy bands, half a wave apart, that
touch where they cross and leave gaps between. Every layer prints as closed
loops (no retractions), with one short bridge per gap. 

**'This means that perforated walls can print around 30% faster than ordinary designs'**

<img width="1007" height="699" alt="Untitled" src="https://github.com/user-attachments/assets/25c13aa2-a7cb-4c0e-9ad2-670b21aa8e8a" />

**Use it:** https://tools.tilvik.com, or download `index.html` and open it
locally. It is a single static file (HTML, JavaScript and WebAssembly) and
needs no server or internet connection.

Set the diameter, height, line width, maximum gap, waves per cm, band height
and the closed bottom/top sections. The tool reports bridge length, open
area, contact per band joint and volume, and warns about values outside the
range tested in PETG prints.

## Polygon walls

Choose **Shape › Polygon walls** for a tube whose cross-section is a regular
polygon with rounded corners (4 sides makes square walls, up to 12 sides).
The wave runs along the whole outline, around the corners too, and is
rounded to a whole number of waves so each loop closes. Corners must be
rounded enough that the inner edge of the band does not fold; the tool gives
the minimum corner radius for the chosen gap and line width.

## Domes

Choose **Shape › Dome** to generate a hemispherical wave-lattice dome. The
bands follow the dome and are spaced along its surface; each band takes the
whole wave count nearest the target density, so counts drop one at a time
towards the top without flat transition rings, and the spots where
neighbouring counts line up are spread round the dome by the golden angle.
Above the lattice, upright layers step inward to a rounded polygon around the
top opening, with deeper inner waves for support.

Domes are not checked for printability yet: above about 45° latitude the wall
leans too far and the top layers overhang inward, so print with supports. The
dome rules were worked out on a Ø100 mm dome.

## Also as a SolidCraft plugin

**Wave-Lattice Perforated Tube** builds the same tubes inside
[SolidCraft](https://github.com/tangency-labs/solidcraft) (0.53 or later),
as one solid, editable body instead of an STL mesh. Download
`wave-lattice-perforated-tube.zip` from the
[releases](https://github.com/Dthgrnds/wave-wall-tool/releases) and install
it under **Preferences › Plugins › Install plugin…**. Source, build steps and
details: [`solidcraft-plugin/`](solidcraft-plugin/). Besides round tubes it builds polygon walls and walls along
sketch curves you pick (closed profiles or open curves).

## Why a wave wall? Test results

The tool came out of the need to make perforated walls for a 3D-printed activated-carbon filter, which needs a
perforated tube that holds back loose active charcoal granules but lets air through. A
conventional slotted wall prints slowly: through every row of slots each
layer breaks into dozens of separate ribs, and the nozzle has to travel and
retract between them. The wave wall was designed so that every layer is a
few continuous closed loops instead. The design was inspired from the user Psychprod at https://cults3d.com/en/3d-model/tool/fast-print-in-spool-desiccant-silica-gel-container-with-hygrometer and updated to allow different numbers of waves per centimeters.

### What was compared, and why

All variants were sliced and printed as short rings of the same diameter
and height (a solid foot plus a perforated zone), with the **same open
area**, so the only difference is the wall pattern.

| Variant | Why it was included |
|---|---|
| **Dense wave** (the tool's default) | Many short bridges and many crossing points: the candidate for a strong wall. |
| **Medium wave** | Between dense and sparse, to find where strength runs out. |
| **Sparse wave** | Longer bridges, fewer crossing points. |
| **Very sparse wave** | Bridges about twice as long as the dense wave's, to find the bridging limit. |
| **Thin slotted wall** | A conventional wall with vertical slots, as thin as can be printed (two lines) with the narrowest printable ribs. This is the closest a slotted wall gets to the wave's small layer-to-layer contact. |
| **Thick slotted wall** | A slotted wall three lines thick, so it uses about the same material as the wave walls. |


<img width="520" height="215" alt="Screenshot 2026-12-01 at 10 07 49" src="https://github.com/user-attachments/assets/127a880a-d0dd-4dac-b2bf-03203d723927" />

*(data from test printings)*



A slotted wall cannot be as thin as a wave wall at its weakest layer: its
ribs would have to be far narrower than one printed line. Even the thin
slotted wall keeps roughly twice the wave's contact area where its layers
join. The two slotted variants therefore bracket the wave from both sides:
the thinnest printable slotted wall, and one with the same material.

### Results

Print time of the perforated zone only (the identical foot subtracted),
from slicer estimates, relative to the dense wave:

| Variant | Zone print time | Travel moves | Filament |
|---|---|---|---|
| Dense wave | 100 % | low | about the same for all waves |
| Medium wave | 96 % | low | about the same |
| Sparse wave | 91 % | low | about the same |
| Very sparse wave | 92 % | low | about the same |
| Thin slotted wall | 141 % | about 4× the wave's | about 15 % less |
| Thick slotted wall | 156 % | about 4× the wave's | about the same as the waves |

- **The wave wall prints about a third faster** than either slotted wall.
  The slotted walls lose the time to travel between the separate ribs in
  every slotted layer; the thick one also needs gap infill between its
  lines.
- **The wave's own cost is its bridges.** Slicers print the unsupported
  stretches slowly, as overhangs. That time is about the same at every
  density.
- **More waves cost little time.** Going from the very sparse to the dense
  wave adds under a tenth to the zone time with tuned (faster, hotter)
  settings, and about a fifth with slower default settings.

### Bridging and strength

- Every density bridged without sagging in PETG, including the very sparse
  wave with the longest bridges.
- Strength limits the wall, not bridging: rings break at the crossing
  points, where one band rests on the next. The sparse and very sparse
  waves broke too easily; the medium wave is the minimum and the dense wave
  is preferred.
- Better layer adhesion (hotter printing, less cooling) helps. A wider line
  helps most: the contact at each crossing point grows roughly with the
  square of the line width.
- Density is set in **waves per cm along the band** rather than per turn, so
  a tested value carries over to any diameter.

### Decisions

1. **A wave wall instead of a slotted wall:** about a third faster to print,
   with no retractions, at the same open area and similar material.
2. **Dense waves as the default:** strength comes from the number of
   crossing points, and with tuned settings the extra waves cost very little
   time.
3. **Short bridges are accepted:** a wall made of closed loops cannot have
   openings without them, and they printed cleanly at every tested length.

Test conditions: PETG, 0.6 mm nozzle, 0.18 mm layers, one printer and one
slicer (OrcaSlicer with a Flashforge profile). Times are slicer estimates:
use them to compare variants, not as absolute times. Not yet tested:
full-height tubes, measured breaking loads, and a 0.4 mm nozzle.

## Licenses
- This tool and the SolidCraft plugin: MIT (`LICENSE`).
- The plugin's copy of SolidCraft's plugin interface (`plugin.wit`):
  Apache-2.0, see `solidcraft-plugin/wave-lattice-perforated-tube-src/wit/`.
- Bundled: [three.js](https://threejs.org) r128 (MIT) and
  [manifold-3d](https://github.com/elalish/manifold) 3.5.5 (Apache-2.0); see
  `licenses/`.

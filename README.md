# Wave Tube Generator

Generate wave-lattice tubes in your browser and download them as STL:
perforated tube walls built from stacked wavy bands, half a wave apart, that
touch where they cross and leave gaps between. Every layer prints as closed
loops (no retractions), with one short bridge per gap.

**Use it:** https://tools.tilvik.com, or download `index.html` and open it
locally. It is a single static file (HTML, JavaScript and WebAssembly) and
needs no server or internet connection.

Set the diameter, height, line width, maximum gap, waves per cm, band height
and the closed bottom/top sections. The tool reports bridge length, open
area, contact per band joint and volume, and warns about values outside the
range tested in PETG prints.

## Licenses
- This tool: MIT (`LICENSE`).
- Bundled: [three.js](https://threejs.org) r128 (MIT) and
  [manifold-3d](https://github.com/elalish/manifold) 3.5.5 (Apache-2.0); see
  `licenses/`.

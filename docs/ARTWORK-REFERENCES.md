# Artwork references and influences

This document records the external work consulted while rebuilding Bowser's
new-tab artwork for Phase 3.1, what was taken from each source, and what was
deliberately not taken. It exists so the provenance of the artwork subsystem
is clear: every animation in Bowser is generated at runtime by Bowser's own
code, and no third-party source file, art asset or character drawing is
bundled, downloaded or copied into this repository.

## Principles

1. **No copied code or art.** Reference projects were read for technique,
   composition and terminology. Bowser's renderer and every mode were written
   independently against its own framebuffer (see
   [ARCHITECTURE.md](ARCHITECTURE.md), "ASCII artwork").
2. **Techniques, not assets.** Classic computer graphics, simulation and
   procedural-noise techniques are reimplemented from their mathematical
   descriptions, not from any particular program.
3. **No runtime network.** Artwork never fetches a reference, an asset, a
   font or a character set. Fonts are whatever the user's system already has
   (the configured monospace family).
4. **Attribution where attribution is due.** The projects below are credited
   here and in the source comments even when only their ideas were used.

## Visual and interaction references

| Source | Author / licence | What was examined | What influenced Bowser | What was not reused |
| --- | --- | --- | --- | --- |
| [cmatrix](https://github.com/abishekvashok/cmatrix) | Abishek V Ashok and contributors; GPL-3.0-or-later | Falling glyph columns, bright leading characters, uneven column speeds, half-width katakana and digits | The *Matrix* mode: per-column head positions, faded trails, a distinct leading glyph, and a time-based fall speed | No code, no bundled character art. Bowser draws from the user's glyph ramp instead of katakana, using its own grid framebuffer. |
| [pipes.sh](https://github.com/pipeseroni/pipes.sh) | Original concept and first version by Matthew Simpson (2010, released into the public domain); maintained version by Yu-Jie Lin and contributors, MIT | Box-drawing pipe system: pipes enter from an edge, travel in straight runs, make random 90° turns, wrap around the screen, and vary in speed and character set | The *Pipes* mode: box-drawing glyphs, right-angle turns chosen by probability, edge wrapping, multiple pipes, and the look of one pipe crossing another | No shell code or predefined layout. Bowser uses its own random walk, per-pipe state machine and turn-chance parameter. |
| [asciiquarium](https://robobunny.com/projects/asciiquarium/) | Kirk Baucom (2003); GPL-2.0-or-later. Original ASCII art by Joan Stark and others | Aquarium composition: fish at several sizes, a large predator, seaweed, bubbles, a sand/gravel floor, fish turning at the tank edges | The *Aquarium* mode: layered scene (dunes, swaying plants, bubbles, fish and a shark), horizontal swimming with edge turnaround and depth-ordered drawing | None of the ASCII drawings were copied or traced. Every fish, shark, plant and bubble in Bowser is drawn procedurally from the framebuffer primitives. |
| [Donut math: how donut.c works](https://www.a1k0n.net/2011/07/20/donut-math.html) | Andy Sloane (2011) | The article and the classic `donut.c` idea: a 3D torus rotated on two axes, a 12-character luminance ramp `.,-~:;=!*#$@`, and a z-buffer to hide occluded cells | The decision to give 3D forms a proper luminance ramp and depth buffer; the overall idea of a rotating torus as a readable terminal art subject | The torus mode is not a port of `donut.c`. Bowser ray-marches a signed-distance torus with an analytic normal and computes diffuse, specular and rim lighting, rather than projecting sampled surface points. The ramp is Bowser's own and is configurable. |
| [cbonsai](https://gitlab.com/jallbrit/cbonsai) | James Allbritton; GPL-3.0-or-later | Procedural growth of a terminal tree with branches, leaves and a pot | Considered during research as a possible organic-growth animation; **not used** in Phase 3.1 | No code, growth rules or art were reused; the mode list does not include a bonsai. |
| [nyancat](https://github.com/klange/nyancat) | Kevin Lange; NCSA/UIUC-style licence | Scrolling pixel-art rainbow with a character sprite | Considered as an example of an iconic scrolling set piece; **not used** | No sprite, palette or scrolling rainbow code was reused. |
| [sl](https://github.com/mtoyoda/sl) | Toyoda Masashi | The famous train animation; examined as a reference for narrative terminal animation | **Not used.** Its licensing status has been disputed, and the train is not a good fit for a calm new-tab background | No code or art. |
| ASCII fluid projects (e.g. [ascii-fluid](https://github.com/takumi-matsumoto/ascii-fluid), MIT, and IOCCC 2012 `endoh1` by Shinichiro Hamaji) | Respective authors; the IOCCC entry is a contest submission under IOCCC rules | Character-cell fluid simulations used as a research example for density fields and contour rendering | **Not used.** The *Plasma* and *Ocean* modes use their own analytic wave fields instead of a fluid solver, keeping the CPU cost predictable | No solver, constants or code were reused. |

## Classic techniques reimplemented independently

These are mathematical or algorithmic ideas, not borrowed programs:

* **Perspective projection and painter's/depth ordering** — used by
  `wireframe`, `city`, `sphere`, `waves` and `ocean`. Wireframe faces are
  depth-sorted and back edges are dashed; the 3D forms use a proper
  z-buffer/luminance test (after the general z-buffer technique described by
  Andy Sloane and in every graphics text).
* **Ray-marching a signed-distance field** (sphere tracing; concepts
  popularised by Inigo Quilez's articles on distance functions and
  lighting) — `torus` and `sphere` evaluate oriented ellipsoids/tori along
  a per-cell ray, with an analytic or numerical normal, diffuse/specular
  lighting and a glossy ground reflection for the spheres.
* **Phong/Blinn-style lighting** — diffuse, specular and rim terms for the
  3D modes. Named for Bui Tuong Phong's 1975 shading model; the formulas
  used here are the standard textbook ones.
* **Midpoint-displacement / fractal terrain** — `horizon`, `terrain` and the
  ridge silhouettes in `aurora` and `rain` build ridge lines from the
  deterministic midpoint displacement method (four-corner or one-dimensional
  midpoint displacement), seeded per scene.
* **Value noise and fractal Brownian motion (fBm)** — `plasma`, `waves`,
  `ocean`, `glitch` and cloud layers sum a hashed value-noise lattice at
  several octaves; a standard procedural-noise technique associated with
  Ken Perlin's noise work.
* **Mandelbrot set and smooth escape-time colouring** — `fractal` evaluates
  the quadratic iteration over a zooming viewport and maps smooth iteration
  counts to glyph brightness and colour tier. The set was described by
  Benoit Mandelbrot (1980); the iteration itself is public mathematics.
* **Conway's Game of Life** — `life` runs the B3/S23 cellular automaton on a
  toroidal grid with fading trails and automatic reseeding, after John
  Horton Conway's 1970 puzzle. Seeds come from a deterministic PRNG.
* **Bresenham-style integer line drawing** — the framebuffer's line
  primitive steps one cell at a time along the dominant axis.
* **Moiré interference** — `moire` draws genuinely overlapping procedural
  concentric-ring and straight-line gratings, letting the beat pattern
  emerge from the geometry rather than drawing bands directly.
* **Terminal box-drawing characters** — Unicode block U+2500–U+257F, used by
  `pipes` as a glyph set. Unicode is a standard, not a borrowed art asset.
* **Luminance-to-glyph mapping** — mapping brightness into a user-supplied
  character ramp by index is the standard ASCII-art convention; Bowser's
  default ramp (` .:-=+*#%@`) is its own and is fully configurable.

No code from the reference projects was copied, and no reference text or
diagram was reproduced. Where a project is GPL-licensed, only ideas and
general visual conventions were taken, which does not make Bowser a
derivative of those programs.

## How the references map to the final 26 modes

| Mode | Technique family | Primary reference or influence |
| --- | --- | --- |
| `horizon` | Layered midpoint-displacement ridges, sun disc, haze | None specific; classic landscape composition |
| `radar` | Polar plot: range rings, sweep beam, fading contacts | None specific; plan-position indicator convention |
| `stars` | Parallax star layers, twinkle, Milky Way haze band | None specific |
| `static` | Zone plate + test card, never animates | None specific; broadcast test-card convention |
| `matrix` | Column rain with bright heads and trails | cmatrix (idea only) |
| `hyperspace` | Perspective star streaks toward a vanishing point | None specific; tunnel-flight convention |
| `torus` | Ray-marched SDF torus, diffuse/specular/rim | Donut math (idea of a lit rotating torus and z-buffering) |
| `waves` | Layered additive sine swells, foam at crests | None specific |
| `terrain` | Height-field flyover with ridge shading | Classic fractal-landscape technique |
| `vortex` | Tilted logarithmic spiral arms, orbiting motes | None specific; accretion-disc imagery |
| `rain` | Slanted depth rain, puddle ripples, rooftop silhouette | None specific |
| `fire` | Cellular heat diffusion and cooling, palette by temperature | Classic `fire.c` demoscene technique, reimplemented |
| `plasma` | Sum of interfering sinusoids and fBm | Classic demoscene plasma |
| `life` | Conway B3/S23 with trails and reseeding | Conway's Game of Life |
| `glitch` | Slice tearing, channel-like inversion, scanline roll | None specific; terminal corruption aesthetic |
| `orbit` | Tilted elliptical orbits, trail arcs, moons | None specific; orrery convention |
| `fractal` | Smooth-iteration Mandelbrot set | Mandelbrot set mathematics |
| `tunnel` | Perspective rings and spokes, brightness pulses | None specific |
| `aurora` | Curtain noise, star field, layered ridges | None specific |
| `moire` | Ring and line gratings that physically overlap | Moiré geometry |
| `wireframe` | Perspective polyhedra, depth sorting, dashed back edges | Classic wireframe display convention |
| `sphere` | Ray-traced glossy ellipsoids over a perspective grid | Ray-marching/lighting literature (see above) |
| `ocean` | Perspective swell with fBm detail, foam and glitter path | None specific |
| `city` | Skyline layers, lit windows, water reflections, skyline haze | None specific |
| `pipes` | Box-drawing random walk with turns, wrapping and splits | pipes.sh (idea only) |
| `aquarium` | Dunes, swaying plants, bubbles, fish and a shark | asciiquarium (scene idea only; no art reused) |

## Keeping this document honest

If a future change adapts code or art from a new source, add a row above
naming the author, licence, URL, the exact material reused and where it
lives in the tree. Until then, the statement at the top of this document
holds: no third-party code or artwork ships in Bowser's artwork subsystem.

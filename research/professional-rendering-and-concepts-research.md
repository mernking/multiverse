# Professional Rendering + Concepts Inspiration — Research Notes

**Date:** 2026-12-13
**Sources:** concepts.app/en/features + concepts.app/en/manual (accessed today),
linebender/vello repository, docs.rs / lib.rs crate pages.
**Purpose:** brainstorm input — where our drawing/rendering looks "rusty"
compared to Concepts, and which Rust packages get us to a professional result.

---

## 1. Diagnosis: why our rendering looks unprofessional today

Grounded in the current code (`apps/desktop/src/canvas_view.rs` is the live
renderer; the `renderer`/`renderer-wgpu`/`renderer-software` crates exist but
the desktop does not draw through them):

| Gap | Evidence in code | User-visible symptom |
|---|---|---|
| Canvas is Iced's 2D `canvas` widget (basic strokes/fills) | `stroke_with_finish` draws 1–3 offset stroke passes | No real blend modes, gradients, dashes, texture; pencil/brush "finishes" are translucent multi-passes, not grain/texture |
| Layer blend modes ignored when drawing | `draw_geometry` multiplies opacity only, never applies `blend_mode` | Multiply/Screen/etc. layers look identical to Normal on canvas |
| Uniform-width centreline strokes (except new Pen outlines) | `StrokeStyle.width` single value; variable width only for Pen-finish presets via filled outline | Brush/Marker/Airbrush can't swell; no tapering ends, no dry-brush breakup |
| No pressure from real stylus on desktop | Iced canvas mouse events carry no pressure; we synthesise 1.0 | Pressure brushes behave identically with mouse/stylus (velocity works, pressure doesn't) |
| Eraser deletes whole objects | `erase_at_points` removes hit objects entirely | No vector slice eraser — one touch erases a whole stroke (Concepts' Slice is a headline tool) |
| Text is `canvas::fill_text` | No shaping, wrapping, alignment, font choice | Text objects look like debug labels |
| No export pipeline | Save writes `.ceng` JSON only | No PNG/SVG/PDF out — the app can't ship artwork anywhere |
| Images are axis-aligned quads | `draw_image(rect.min..max)` | Rotated/scaled-skewed images shear wrong; no crop/mask |
| Thumbnails re-render geometry live | `thumb.rs` walks objects every frame | Fixed for accuracy recently, but still CPU geometry walk per row per frame |

Conclusion: the *engine* (document, geometry, brushes with dynamics) is in
decent shape; the *last mile* (compositing/rendering) is Iced-canvas-basic.
Professional result = a real 2D rendering backend for the canvas surface,
plus export rasterisation. That is exactly what the Linebender stack provides.

---

## 2. Concepts (concepts.app) — features to steal, prioritised

From the official feature list + manual (iOS 6.37 / Windows 2026.10):

### P0 — core feel (we partially have these; finish them)
- **Tool Wheel with configurable slots + middle-ring sliders.** Concepts:
  tap a rim tool to select, tap it *again* for the brush menu; the middle
  ring carries size/opacity/smoothing sliders (tap symbols or drag); the
  **centre shows the active colour — tap centre for the colour wheel**.
  We have hover-flip pizza + leaf sliders; missing: centre-tap → colour,
  tap-active-tool-again → brush menu, configurable slots.
- **Hover brush preview** — cursor shows current brush size while hovering.
  Cheap to add in our canvas draw (cursor position is available).
- **Tap + hold colour picker** on canvas (and tap-and-hold selection).
  We have eyedropper tool + right-click; long-press is the Concepts way.
- **Live smoothing 0–100%** (100% = straight line). Done (brush smoothing).
- **Infinite layers + drag reorder + focus mode; automatic layering**
  (sort strokes by tool into layers as you draw; manual tap switches mode).
  We just implemented manual PS-style + grip drag; auto-layering is a toggle away.

### P1 — precision & editing depth (biggest "wow, it's professional" jump)
- **Slice tool** (vector eraser): cuts strokes where the eraser crosses,
  splitting geometry instead of deleting objects. Our eraser must become this.
- **Nudge tool:** push/pull stroke points directly (fix a curve without redrawing).
- **Shape guides** (Arc, Line, Angle, Rectangle, Ellipse digital rulers),
  **shape recognition** (hold at stroke end → recognised shape), **snap**,
  **measurement + scale**, **custom grids**. We now have grid *types*
  incl. perspective; guides/snap/recognition/measurement are missing.
- **Advanced transforms:** aspect lock, non-linear, skew, distort,
  perspective transform. We have move/scale/rotate gizmo only.
- **Lasso + item picker with add/subtract, highlight selection.** We have
  lasso-ish rect-select + single-tap; add/subtract + highlight dimming is missing.
- **Hard & Soft masks** (non-destructive hiding vs Slice's destructive cut).

### P2 — ecosystem & completeness
- **Gallery first:** projects/folders/grouping/sorting/search, open-in-place.
  ("You are taken to the Gallery"… "+ for new drawing".) We open straight
  into one Untitled document — gallery is a P1 in practice for usability.
- **Object Library + Make Your Own Objects + Pexels search.**
  We have import-image; a built-in shape/symbol library reusing our
  geometry is cheap and high-value.
- **Export:** PNG/JPG/PDF/SVG/DXF/PSD, 72–600 ppi, artboards + selections
  + screenshots; **PDF import** (multi-page, annotate, re-export) and
  **PSD import** (flattened). SVG export-only in Concepts — we can beat
  that with SVG import via resvg/usvg.
- **Custom brushes + packs** (iOS-only in Concepts; Windows missing it —
  we can leapfrog: our `BrushLibrary` serde already exists, needs UI).
- **Watercolor brush** (transparent flowing washes) — needs stamp/texture rendering.
- **Presentation mode, fullscreen, dark mode** (we are light-only),
  customizable gestures/shortcuts, finger-vs-stylus modes.

---

## 3. Rust packages for a professional renderer

| Crate / project | What it gives us | Maturity signal | License* | Fit / effort |
|---|---|---|---|---|
| **Vello** (`linebender/vello`, 4.6k★) | Skia-class 2D rendering: paths, gradients, images, text, blend modes, clipping/masks. Three engines sharing Sparse Strips architecture: `vello_cpu` (most mature, multithreaded+SIMD CPU), `vello_gpu` (CPU path prep + GPU raster, no compute shaders needed; intended production GPU path), compute `vello` (experimental research) | Active; used by Linebender ecosystem (Xilem etc.) | MIT/Apache-2.0 | **The endgame renderer.** MSRV 1.89 (we're on 1.82 toolchain pin — bump). Latest `vello` targets wgpu 29 → our workspace wgpu 0.20 + Iced 0.14's wgpu need a version plan (see Risks) |
| **kurbo** (Linebender) | Bézier math, arc/circle, flattening, **stroke outline generation** (caps/joins/dashes), path area/segments | Mature, already in our workspace deps (0.9) | Apache-2.0/MIT | Quick win: proper stroke outlines (round joins/caps, tapering via per-point widths we already compute) instead of Iced's stroke rendering |
| **lyon** | Path tessellation for GPU fill (triangulation with AA future) | Mature; already a workspace dep | MIT/Apache-2.0 | If we write our own wgpu renderer instead of Vello |
| **tiny-skia** | CPU rasteriser: gradients, dashes, blend modes, masks, blur — Skia subset, tiny binary | Very mature (79M downloads; latest 0.12 — we're pinned 0.8) | BSD-3-Clause | **Best incremental step:** offscreen pixmaps per layer (dirty-layer cache) + export PNG; textured brush stamps; accurate thumbnails. Upgrade 0.8 → 0.12 first |
| **resvg + usvg** | SVG → raster (render) and SVG parsing to paths (import); also SVG *export* is usvg writing (we generate path data ourselves) | Mature (0.40+) | MPL-2.0 (verify) | SVG import/export + PDF-adjacent workflows; pairs with tiny-skia (resvg renders into tiny-skia pixmaps) |
| **parley** (Linebender) | Text shaping, bidi, line-breaking, layout → glyph runs; `glifo` feeds Vello | Active, pre-1.0 | Apache-2.0/MIT | Professional text objects once Vello is in; pairs with Vello GPU/CPU |
| **cosmic-text** (Pop!_OS) | Font discovery/fallback, shaping, layout, rasterisation; already in our tree via Iced | Mature 0.11+ | Apache-2.0/MIT (verify) | Interim text improvement without Vello: shaped/wrapped text, real metrics |
| **fontdue** | Simple fast glyph rasterisation to bitmaps | Stable, small | MIT/Apache (verify) | Fallback if we hand-roll text into pixmaps |
| **palette** | Colour spaces (HSL/HSV/Lab/OKLCH), gradients, grading maths | Mature | MIT/Apache-2.0 | Richer colour grading (OKLCH gradients, dynamic palettes), replaces ad-hoc RGB math |
| **rstar** | Spatial index (already used) | Mature, already dep | Apache-2.0/MIT | Hit-testing at scale; keep |
| **image** | Decode/encode PNG/JPG/WebP… (already dep) | Mature | MIT/Apache | Keep for import/export |

\* Verify exact license text before adopting MPL/GPL-adjacent crates
(resvg/usvg) into the distributed binary.

### Not recommended as the primary path
- **Hand-rolled wgpu pipeline** (our `renderer-wgpu` stub): reinventing
  tessellation+AA+blend+text that Vello already solves. Lyon retained only
  as fallback.
- **skia-safe / safeskia (real Skia bindings):** heavier native deps,
  packaging pain on Linux; tiny-skia/Vello cover the feature set we need.

---

## 4. Recommended phased plan

**R1 — cheap professional polish (keep Iced canvas), ~days**
1. kurbo stroke outlines for all strokes (joins/caps/dashes; tapered ends
   from our per-point widths) — kills the "marker on glass" look.
2. Fix Slice vs Eraser split: eraser with size → slice geometry at eraser
   path (split polyline segments), keep whole-object delete as modifier.
3. Hover brush preview circle; tap-hold eyedropper; hub centre-tap → Colour leaf.
4. Dashed/dotted stroke styles via kurbo dash pattern in outlines.

**R2 — tiny-skia layer cache (the big quality jump), ~1–2 weeks**
1. Upgrade tiny-skia 0.8 → 0.12. Render each layer to a pixmap with
   gradients/blend modes/texture stamps (pencil grain, airbrush spray,
   watercolor washes via stamp brushes); cache dirty layers only, blit
   via canvas `draw_image`. Accurate thumbnails come free (downscale pixmap).
2. Export: PNG (72–600 ppi) from pixmaps; SVG export from geometry;
   SVG import via usvg → editable paths.
3. Text objects via cosmic-text shaping into the pixmap (wrapped, aligned).

**R3 — Vello spike (evaluate replacing R2's rasteriser), ~1 week spike**
1. vello_cpu pixmap behind the same layer-cache interface as R2
   (swap rasteriser, keep architecture). Benchmark 10k-object scenes.
2. If green: vello_gpu via Iced `widget::shader` primitive for the live
   canvas (GPU path, no CPU pixmap blit), keeping tiny-skia for export.
   Requires wgpu version alignment work (see Risks) — do this spike only
   after R2 lands so there's always a shippable renderer.
3. parley + glifo for text inside Vello.

**R4 — input & tools depth**
1. Stylus pressure plumbing: Iced canvas events expose no pressure;
   spike winit stylus events via a custom subscription/`window::run`
   hook (unverified — timebox it). Until then velocity dynamics carry feel.
2. Shape recognition (hold-to-recognise heuristics on kurbo-flattened points),
   shape guides + snap, measurement/scale, nudge tool, masks.
3. Custom brush editor UI on existing `BrushLibrary` serde; brush packs import.

### Risks / unknowns to resolve in spikes
- **wgpu versions:** workspace pins wgpu 0.20; current Vello wants wgpu 29
  API generation. Iced 0.14 internally pins its own wgpu — running Vello
  *inside* an Iced shader primitive may need matching versions or a
  separate-device render-to-texture approach. vello_cpu avoids this entirely.
- **Toolchain:** Vello MSRV 1.89 > our `rust-toolchain.toml` (check pin).
- **Performance:** per-layer pixmap caches must be tiled for huge canvases
  (infinite canvas!) — tile size ~512px, only render visible tiles.
- **Licensing:** resvg/usvg MPL-2.0 — confirm acceptable for distribution.

---

## 5. Brainstorm shortlist (pick next sprint)

1. Slice eraser + Nudge (editing feel — users feel this daily)
2. Hover brush preview + tap-hold picker (5-minute wins, pro gestalt)
3. tiny-skia R2 layer cache + PNG/SVG export (app becomes shippable)
4. Gallery (projects/folders) replacing single Untitled doc
5. Shape guides + snap + recognition (precision identity vs Concepts)
6. Custom brush editor UI (finished engine feature, missing surface)
7. Hub centre-tap → colour wheel with COPIC/HSL/RGB modes (Concepts signature)

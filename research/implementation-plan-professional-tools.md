# Implementation Plan — Professional Tools & Rendering

**Date:** 2026-12-13 · **Companion:** `professional-rendering-and-concepts-research.md`
**Goal:** move from "working prototype" to a professional-feel drawing tool,
in shippable increments. Each phase ends with: workspace tests green,
app smoke-launches, one commit.

---

## Phase 0 — Radial & interaction polish (this session)
Apple-feel motion + no cropped labels, because every tool lives in the wheel.

- [x] Bigger wheel geometry: icon orbit radius 84→96, disc 220→260px,
      hub 64→72, slots 42→46px hit area (≈27px glyphs).
- [x] Labels placed **radially outward** from their icon at fixed label
      radius (not screen-down offset): bottom labels were being clipped
      by the disc edge; side labels drifted toward neighbouring wedges.
      Short labels already in place ("Pen", "Pressure", …).
- [x] Spring animation replacing stepped ticks: semi-implicit spring
      (stiffness 320, damping 26, ζ≈0.73) integrated at 120 Hz (8 ms
      subscription tick while animating), gentle ease-out-back overshoot
      (~4%) in slot radius, wedge/label fade-in tied to per-slot progress,
      rotation reduced to a subtle −12° settle (was −55° spin + −35° swirl).
- [x] Wheel clamp margins updated for the 260px disc.

**Acceptance:** open/flip wheel 10× — no clipped labels at any level;
motion settles in ~0.45s with one soft overshoot, no visible tick steps;
dragging still tracks pointer 1:1.

## Phase 1 — R1 quick wins (this session, after Phase 0)
1. **Hover brush preview:** ring at cursor sized to the active brush
   (diameter = brush width × zoom, finish-aware) while a drawing tool
   is active. File: `canvas_view.rs` draw (cursor is already passed in).
2. **Hub centre-tap = Colour:** tapping the hub at root level opens the
   Colour leaf instead of closing the wheel (Concepts signature:
   centre of wheel = active colour). Hub click in submenu still goes back.
3. **Slice eraser (v1):** Eraser tool slices centreline strokes at the
   eraser path (flatten → drop points within radius → refit runs as new
   geometry, undoable for the single-run case) instead of deleting whole
   objects. Filled-outline (variable-width Pen), shapes, text and images
   still delete whole-object in v1 — documented limitation, v2 needs
   polygon slicing (kurbo area ops / Sutherland–Hodgman vs swept eraser).
4. **Dashed strokes:** `StrokeStyle.dash_pattern` plumbed to rendering
   outlines for suitable presets (Technical/Fixed) — kurbo `Stroke`
   handles dashing when outlines are generated via kurbo (Phase 2).

**Acceptance:** preview ring follows cursor at all zooms; hub tap opens
Colour; eraser cuts a pencil stroke in two and one Ctrl+Z restores it;
new tests for slice geometry.

## Phase 2 — tiny-skia layer cache + export (the quality jump)
1. Upgrade tiny-skia 0.8 → 0.12 (workspace dep; check API breaks).
2. Per-layer pixmap cache (tiled, 512px tiles, dirty-tiled on edit):
   render layer geometry incl. **blend modes, gradients, dash, joins**
   into pixmap; desktop blits visible tiles as images, live stroke
   still drawn as vector on top. Thumbnails = downscaled pixmap.
3. Textured brush stamps on pixmap: pencil grain (noise-alpha stamps),
   airbrush (soft radial stamps along path), marker (chisel stamp),
   watercolor (low-alpha wide stamps, `Multiply` build-up).
4. Export: PNG/JPG at 72/150/300/600 ppi from pixmap composition;
   SVG export from geometry (stroke outlines as paths); SVG import
   via usvg → editable vector objects. Export UI in radial Edit level
   (replaces/augments Save .ceng).

**Acceptance:** Multiply layer visibly multiplies; 300ppi PNG export of a
mixed drawing matches canvas; pan/zoom of 10k-stroke doc stays ≥50fps
(cache hit path); round-trip SVG export→import preserves strokes.

## Phase 3 — Vello evaluation spike (timeboxed 3 days)
1. vello_cpu pixmap behind the Phase-2 layer-cache interface (swap
   rasteriser, keep architecture); snapshot-compare vs tiny-skia output.
2. Benchmarks: 1k/10k/100k strokes, image-heavy doc, zoom/pan latency.
3. If vello_cpu ≥ tiny-skia quality/perf: evaluate vello_gpu inside an
   Iced `widget::shader` primitive for the live canvas. **Risk:** wgpu
   version alignment (workspace wgpu 0.20 vs Vello's current wgpu 29;
   Iced 0.14 pins its own) and toolchain (Vello MSRV 1.89 — our pin is
   `stable`, verify installed version ≥1.89 before starting).
4. Text via parley (+ glifo glyph runs) replacing cosmic-text interim.

**Acceptance:** written spike report in `research/`; go/no-go decision
recorded; no production code switched unless benchmarks win.

## Phase 4 — input & tool depth
1. Stylus pressure: spike winit stylus events through Iced (custom
   subscription / `window::run` event hook). Until then, mouse velocity
   dynamics carry the feel; engine already accepts real pressure.
2. Shape recognition (hold at stroke end → shape, on flattened points),
   shape guides (line/arc/angle/rect/ellipse rulers), snap to grid/guides,
   measurement + drawing scale.
3. Nudge tool (push stroke points), masks (hard/soft), advanced transforms
   (aspect-lock scale is in; skew/perspective/distort next).
4. Custom brush editor UI over the existing `BrushLibrary` serde
   (import/export/share brush packs as JSON files).
5. Gallery (projects/folders, thumbnails from Phase-2 pixmaps) replacing
   the single Untitled document; open/recent/save-as via native dialogs.
6. Dark theme following system; Presentation mode (hide all chrome);
   keyboard shortcut remapping (settings file).

**Acceptance:** pressure from a real stylus varies stroke width live on
desktop; slice/nudge/guides usable in the radial Select/Shapes levels;
brush pack JSON round-trips through the UI.

## Cross-cutting rules

- **Never regress the layer model:** Photoshop semantics (bottom→top
  render order, top-first panel, drag grip reorder) are locked by tests.
- **Preview = commit:** any rendering change lands in both the live
  preview and the committed geometry path (hand-drawn wobble rule).
- **Tests per phase:** engine behaviour in crate tests, pure UI math
  (spring, easing, drag targets) in desktop unit tests, smoke-launch
  (splash → main, no panic) before every commit.
- **Formatting:** rustfmt touched files only (workspace has dense
  one-liner files that predate formatting).
- **One commit per phase** with the acceptance results in the message.

## Milestone order (recommended sprint sequence)

| Order | Phase | Why first |
|---|---|---|
| 1 | 0 Radial/spring | Every other tool is reached through the wheel |
| 2 | 1 Slice/hover/hub-colour | Daily-use feel, small diffs |
| 3 | 2 tiny-skia cache + export | App becomes shippable/professional |
| 4 | 3 Vello spike | Decide the long-term renderer with data |
| 5 | 4 Stylus/guides/gallery | Depth and identity vs Concepts |


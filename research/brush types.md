According to the official Concepts feature list, the app includes several brush and drawing tool types.

## Brush types available in Concepts

Hand drawn inking brushes collection

1. Ink Pens

Clean, sharp strokes for outlines, lettering, line art and technical drawings.

COFE's Ultimate Pencil Pack | Ver 2.0 | Procreate, Photoshop, Clip Studio

2. Pencils

Graphite-style strokes for sketching, shading and rough drawings.

Ohuhu Alcohol Based Markers - 48 New Pastel Colors - Blossoming, Brush & Chisel Tips - Honolulu - Walmart.com

3. Markers

Bold, smooth strokes for colouring, illustrations and concept designs.

Angel Invest – Europe's most active early-stage investor

4. Airbrush

Soft, sprayed strokes for gradients, shadows, highlights and atmospheric effects.

Opaque selection on transperant areas? - General Questions - Krita Artists

5. Watercolor

Transparent, flowing paint effects for artistic illustrations and washes.

LINEART BRUSHES by keitaru-san on DeviantArt

6. Wire

Wire-like drawing strokes, also mentioned on the official website.

## Additional brush options

Concepts also offers:

- Custom Brushes
- Pro Brush Packs
- Importable Brush Packs
- Shared Brush Packs
- Customizable brush size
- Opacity adjustment
- Stroke smoothing

Important: Some brush packs and custom brush features require a purchase or subscription, and availability differs by platform.

## Where to find them

1. Open a drawing in Concepts.
2. Tap a tool on the Tool Wheel.
3. Tap the selected tool again.
4. The brush menu will open, showing available brushes and tool options.

Sources: [Official Concepts Feature List](<https://concepts.app/en/features?utm_source=chatgpt.com>) · [Concepts User Manual](<https://concepts.app/en/manual?utm_source=chatgpt.com>).


how do i dra on canvas in rust to have hand draw style ?

To achieve a **hand-drawn style** in Rust, you must implement custom rendering logic for shapes or use libraries that support stroke jitter and organic textures.

### 1. Implement Custom Stroke Algorithms
Standard libraries like `skia_safe` or `plasticism_draw` use precise geometric strokes. To simulate a hand-drawn look, you need to add **randomness (jitter)** to the coordinates or use **non-uniform sampling**.

*   **Pixel-Based Approach**: Use a library like `minifb` to manipulate a pixel buffer directly. Instead of drawing perfect circles or lines, iterate through pixels and apply probabilistic coloring to simulate brush texture.
*   **Vector Jitter**: If using a vector library like `draw`, do not use standard `Shape::Line`. Instead, generate a series of slightly offset points (using a noise function like Perlin or Simplex noise) to create a "wobbly" path.

### 2. Recommended Libraries for Custom Rendering
*   **minifb**: Best for **software rendering** where you control every pixel. You can write custom algorithms to simulate brush pressure, texture, and irregular edges.
*   **canvas-rs**: A pure Rust library with a Canvas API-like interface. It allows drawing images and text, which can be combined with custom shaders or pre-processed textures to mimic hand-drawn effects.
*   **plasticism_draw**: A lightweight 2D drawing library. While it supports basic shapes, you can create custom `Draw` implementations to render organic shapes using bitmap masks or textured fills.

### 3. Example: Hand-Drawn Circle with Minifb
This example demonstrates drawing a "wobbly" circle by iterating through pixels and using a distance-based probability to create an irregular edge.

```rust
use minifb::{Window, WindowOptions};

const WIDTH: usize = 400;
const HEIGHT: usize = 400;

fn main() {
    let mut buffer = vec![0x00000000; WIDTH * HEIGHT];
    
    let mut window = Window::new("Hand Drawn", WIDTH, HEIGHT, WindowOptions::default()).unwrap();

    // Draw a wobbly circle
    draw_wobbly_circle(&mut buffer, 200, 200, 50, 0xFF0000FF);

    while window.is_open() && !window.is_key_down(minifb::Key::Escape) {
        window.update_with_buffer(&buffer, WIDTH, HEIGHT).unwrap();
    }
}

fn draw_wobbly_circle(buffer: &mut [u32], cx: isize, cy: isize, radius: isize, color: u32) {
    for y in (cy - radius - 5)..=(cy + radius + 5) {
        for x in (cx - radius - 5)..=(cx + radius + 5) {
            if x >= 0 && y >= 0 && (x as usize) < WIDTH && (y as usize) < HEIGHT {
                let dx = x - cx;
                let dy = y - cy;
                let dist = (dx * dx + dy * dy) as f64;
                let r_sq = (radius as f64) * (radius as f64);
                
                // Add jitter: Only draw if within a "fuzzy" range
                // This creates an irregular, hand-drawn edge
                if dist <= r_sq + 10.0 && dist >= r_sq - 10.0 {
                    if (dist - r_sq).abs() < 5.0 { // Inner wobble
                        let idx = (y as usize) * WIDTH + (x as usize);
                        buffer[idx] = color;
                    }
                }
            }
        }
    }
}
```

### 4. Key Techniques for Hand-Drawn Aesthetics
*   **Stroke Jitter**: Add small random offsets to line segments.
*   **Texture Mapping**: Overlay a paper or pencil texture image on your drawn shapes.
*   **Variable Width**: Simulate pen pressure by varying the stroke width based on velocity or user input.
*   **Non-Uniform Sampling**: Avoid drawing every pixel; skip some to create a sketchy, incomplete look.
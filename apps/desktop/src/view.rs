//! Workspace layout: full-window paper canvas with Concepts-style floating
//! chrome — a top command bar, a radial tool wheel (expandable, two pages),
//! a colour strip, and a layers panel.

use iced::widget::{
    button, checkbox, column, container, mouse_area, opaque, pick_list, pin, row, scrollable,
    slider, space, stack, svg, text, text_input,
};
use iced::{alignment, Color, Element, Length};

use crate::icons;
use crate::message::Message;
use crate::state::AppState;
use crate::theme;
use creative_domain::{BlendMode, LayerId};

/// Splash intro: the app icon spinning a full turn (ease-out) in the
/// transparent frameless window, scaling up slightly as it settles.
fn splash_view(state: &AppState) -> Element<'_, Message> {
    use iced::widget::canvas::{Canvas, Frame, Geometry, Program};
    use iced::{mouse, Radians, Rectangle, Renderer, Vector};

    struct Splash {
        angle: f32,
        icon_size: f32,
        handle: iced::widget::image::Handle,
    }

    impl<Message> Program<Message> for Splash {
        type State = ();

        fn draw(
            &self,
            _state: &Self::State,
            renderer: &Renderer,
            _theme: &iced::Theme,
            bounds: Rectangle,
            _cursor: mouse::Cursor,
        ) -> Vec<Geometry> {
            let mut frame = Frame::new(renderer, bounds.size());
            let center = bounds.center();
            let half = self.icon_size / 2.0;
            frame.with_save(|frame| {
                frame.translate(Vector::new(center.x, center.y));
                frame.rotate(Radians(self.angle));
                frame.draw_image(
                    Rectangle {
                        x: -half,
                        y: -half,
                        width: self.icon_size,
                        height: self.icon_size,
                    },
                    &self.handle,
                );
            });
            vec![frame.into_geometry()]
        }
    }

    let progress = state.splash.unwrap_or(1.0);
    let eased = crate::radial::ease_out_cubic(progress);
    let angle = eased * std::f32::consts::TAU;
    let icon_size = 150.0 + 45.0 * eased;
    Canvas::new(Splash {
        angle,
        icon_size,
        handle: crate::state::app_icon_handle(),
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// The whole workspace.
///
/// The top bar is added last so it always paints on top: floating panels
/// can never hide it. Tool wheel and color swatch are rendered above the
/// layers panel so they remain accessible when the panel is open.
pub fn view(state: &AppState) -> Element<'_, Message> {
    // Splash intro: rotating app icon in the frameless transparent
    // window, until the handover to the main window completes.
    if state.splash.is_some() {
        return splash_view(state);
    }
    // No toolbar: every top-bar command lives in the radial wheel now.
    // A slim status pill (bottom-left) keeps doc name / zoom / status visible.
    let mut layers = vec![
        crate::canvas_view::CanvasView::view(state),
        layers_panel(state),        // Bottom-most floating panel
        copic_palette(state),       // Palette above layers panel
        tool_wheel(state),          // Radial wheel (with leaf panels) above palette
        object_context_menu(state), // Right-click object menu on top
        status_pill(state),         // Status always on top
    ];
    if let Some(overlay) = wheel_drag_overlay(state) {
        layers.push(overlay);
    }
    if let Some(overlay) = palette_drag_overlay(state) {
        layers.push(overlay);
    }
    if let Some(overlay) = panel_resize_overlay(state) {
        layers.push(overlay);
    }
    if let Some(overlay) = layer_drag_overlay(state) {
        layers.push(overlay);
    }
    // Note: layers_panel must NOT be opaque() because it contains live
    // thumbnails that update during drawing. The stack order ensures it
    // renders above the canvas but below the tool wheel/color swatch.
    stack(layers).into()
}

// ---------------------------------------------------------------- status pill

/// Slim floating status strip (bottom-left): document name, zoom and the
/// latest status message. Replaces the old top bar — all of its commands
/// now live in the radial wheel (see `crate::radial`).
fn status_pill(state: &AppState) -> Element<'_, Message> {
    let doc_name = state
        .document
        .and_then(|id| state.engine.document(id))
        .map(|doc_state| doc_state.document.meta.name.clone())
        .unwrap_or_else(|| String::from("No document"));
    let zoom_percent = state
        .document
        .and_then(|id| state.engine.document(id))
        .map(|doc_state| doc_state.canvas.state().camera.zoom * 100.0)
        .unwrap_or(100.0);

    let pill = container(
        row![
            text(doc_name).size(11).color(theme::TEXT),
            text(format!("{zoom_percent:.0}%"))
                .size(10)
                .color(theme::TEXT_MUTED),
            text(state.status.clone()).size(10).color(theme::TEXT_MUTED),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center),
    )
    .padding([4.0, 10.0])
    .style(theme::panel_style);

    let y = (state.canvas_size.1 - 38.0).max(8.0);
    pin(opaque(pill)).x(8.0).y(y).into()
}

// ------------------------------------------------------------- left overlay

/// Nested radial tool wheel (MorningDAW-style), anchored anywhere.
///
/// Collapsed: a single dark round hub showing the active tool.
/// Expanded: a dark disc with eight smaller slots blooming out around
/// the hub (staggered fly-out animation). Clicking a category flips the
/// wheel into its submenu; Colour/Brush spread leaf panels beside the
/// wheel instead. The hub drags the wheel anywhere; a plain hub click
/// toggles it at root, or returns to root from a submenu.
///
/// Every button sits in its own `pin` so only the button itself
/// intercepts pointer events; the rest of the window stays live.
fn tool_wheel(state: &AppState) -> Element<'_, Message> {
    const RADIUS: f32 = 96.0;
    const HUB_SIZE: f32 = 72.0;
    const SLOT_SIZE: f32 = 46.0;
    const DISC_SIZE: f32 = 260.0;

    let (cx, cy) = state.wheel_pos;
    let mut pins: Vec<Element<'_, Message>> = Vec::new();

    if state.wheel_open {
        // MorningDAW pizza: one wedge slice per slot, separated by thin
        // gaps over a dark disc. Hovered slice = orange, active = blue.
        // Slices bloom outward with the same staggered progress as the
        // slot buttons, which sit transparently on top of their slice.
        use iced::widget::canvas::{Canvas, Frame, Geometry, Path, Program, Stroke, Text};
        use iced::{mouse, Point, Rectangle, Renderer};

        struct Wedge {
            center_angle: f32,
            progress: f32,
            half_span: f32,
            fill: Color,
            label: String,
            label_offset: (f32, f32),
        }

        struct WheelDisc {
            wedges: Vec<Wedge>,
            disc_radius: f32,
            global_progress: f32,
            active_color: Color,
        }

        impl<Message> Program<Message> for WheelDisc {
            type State = ();

            fn draw(
                &self,
                _state: &Self::State,
                renderer: &Renderer,
                _theme: &iced::Theme,
                bounds: Rectangle,
                _cursor: mouse::Cursor,
            ) -> Vec<Geometry> {
                let mut frame = Frame::new(renderer, bounds.size());
                let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
                let disc_r = self.disc_radius * crate::radial::ease_out_cubic(self.global_progress);
                if disc_r > 1.0 {
                    frame.fill(&Path::circle(center, disc_r), theme::WHEEL_DISC);
                }
                const R_IN: f32 = 40.0;
                for wedge in &self.wedges {
                    if wedge.progress <= 0.01 {
                        continue;
                    }
                    let r_out = R_IN + (self.disc_radius - R_IN) * wedge.progress;
                    let half = wedge.half_span * (0.25 + 0.75 * wedge.progress);
                    let a0 = wedge.center_angle - half;
                    let a1 = wedge.center_angle + half;
                    let steps = 14;
                    let mut pts: Vec<Point> = Vec::with_capacity(steps * 2 + 2);
                    for k in 0..=steps {
                        let a = a0 + (a1 - a0) * k as f32 / steps as f32;
                        pts.push(Point::new(
                            center.x + r_out * a.cos(),
                            center.y + r_out * a.sin(),
                        ));
                    }
                    for k in (0..=steps).rev() {
                        let a = a0 + (a1 - a0) * k as f32 / steps as f32;
                        pts.push(Point::new(
                            center.x + R_IN * a.cos(),
                            center.y + R_IN * a.sin(),
                        ));
                    }
                    let path = Path::new(|b| {
                        for (i, p) in pts.iter().enumerate() {
                            if i == 0 {
                                b.move_to(*p);
                            } else {
                                b.line_to(*p);
                            }
                        }
                        b.close();
                    });
                    let mut fill = wedge.fill;
                    fill.a *= 0.35 + 0.65 * wedge.progress.clamp(0.0, 1.0);
                    frame.fill(&path, fill);

                    // Wedge label under the icon, fading in as it settles.
                    let label_alpha = ((wedge.progress - 0.6) / 0.4).clamp(0.0, 1.0);
                    if label_alpha > 0.0 && !wedge.label.is_empty() {
                        let mut color = theme::WHEEL_GLYPH;
                        color.a *= label_alpha;
                        frame.fill_text(Text {
                            content: wedge.label.clone(),
                            position: Point::new(
                                center.x + wedge.label_offset.0,
                                center.y + wedge.label_offset.1,
                            ),
                            size: iced::Pixels(9.5),
                            color,
                            align_x: iced::alignment::Horizontal::Center.into(),
                            ..Text::default()
                        });
                    }
                }
                // Outer ring in the ACTIVE brush colour, so the current
                // colour is readable from the wheel at a glance.
                if disc_r > 1.0 {
                    frame.stroke(
                        &Path::circle(center, disc_r - 1.5),
                        Stroke::default()
                            .with_width(3.0)
                            .with_color(self.active_color),
                    );
                }
                vec![frame.into_geometry()]
            }
        }

        let slots_now =
            crate::radial::slots(state.wheel_level, state.active_layer, state.brush_size);
        let count_now = slots_now.len();
        let step_now = 360.0 / count_now.max(1) as f32;
        let spin = (1.0 - crate::radial::ease_out_cubic(state.wheel_anim)) * -12.0;
        let wedges: Vec<Wedge> = slots_now
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                let progress = crate::radial::slot_progress(state.wheel_anim, index, count_now);
                let angle = -90.0_f32 + step_now * index as f32;
                let rad = (angle + spin - 10.0 * (1.0 - progress)).to_radians();
                let hovered = state.wheel_hover == Some(index);
                let (_, active, enabled) = slot_message(state, slot);
                let mut fill = if hovered {
                    theme::WHEEL_ACCENT
                } else if active {
                    theme::ACCENT
                } else {
                    theme::WHEEL_SLICE
                };
                if !enabled {
                    fill.a *= 0.45;
                }
                Wedge {
                    center_angle: rad,
                    progress,
                    half_span: (step_now / 2.0).to_radians() - 0.028,
                    fill,
                    label: slot.label.to_string(),
                    label_offset: (
                        (DISC_SIZE / 2.0 - 18.0) * rad.cos(),
                        (DISC_SIZE / 2.0 - 18.0) * rad.sin(),
                    ),
                }
            })
            .collect();

        let disc_canvas = Canvas::new(WheelDisc {
            wedges,
            disc_radius: DISC_SIZE / 2.0,
            global_progress: state.wheel_anim,
            active_color: theme::to_iced(state.brush_color),
        })
        .width(DISC_SIZE)
        .height(DISC_SIZE);
        pins.push(
            pin(disc_canvas)
                .x(cx - DISC_SIZE / 2.0)
                .y(cy - DISC_SIZE / 2.0)
                .into(),
        );
    }

    // Hub: press-drag moves the wheel; a plain click toggles it (root) or
    // returns to root (submenu). See update.rs. The hub shows the active
    // tool/level ICON (names overflowed the centre) with a border in the
    // active brush colour, like the disc ring.
    let hub_icon_name = match state.wheel_level {
        crate::message::WheelLevel::Root => active_tool_icon(state.active_tool),
        level => crate::radial::level_icon(level),
    };
    let dots = if state.wheel_level == crate::message::WheelLevel::Root {
        "\u{25CF} \u{25CB}"
    } else {
        "\u{25CB} \u{25CF}"
    };
    let active_color = theme::to_iced(state.brush_color);
    let hub = mouse_area(
        container(
            column![
                svg(icons::icon(hub_icon_name))
                    .width(30.0)
                    .height(30.0)
                    .style(theme::icon_style(theme::WHEEL_GLYPH)),
                text(dots).size(7).color(theme::WHEEL_ACCENT),
            ]
            .spacing(2)
            .align_x(alignment::Horizontal::Center),
        )
        .width(HUB_SIZE)
        .height(HUB_SIZE)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center)
        .style(move |_theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(theme::WHEEL_BG)),
            border: iced::Border {
                color: active_color,
                width: 2.0,
                radius: (HUB_SIZE / 2.0).into(),
            },
            text_color: Some(theme::WHEEL_GLYPH),
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.22),
                offset: iced::Vector::new(0.0, 2.0),
                blur_radius: 6.0,
            },
            snap: false,
        }),
    )
    .on_press(Message::WheelPress)
    .on_move(|point| Message::WheelDrag(point.x, point.y))
    .on_release(Message::WheelRelease)
    // Returning the pointer to the centre flips back to root (and
    // dismisses leaf panels) — no click needed.
    .on_enter(Message::WheelHome);

    pins.push(
        pin(hub)
            .x(cx - HUB_SIZE / 2.0)
            .y(cy - HUB_SIZE / 2.0)
            .into(),
    );

    if state.wheel_open {
        let slots = crate::radial::slots(state.wheel_level, state.active_layer, state.brush_size);
        let count = slots.len();
        let spin = (1.0 - crate::radial::ease_out_cubic(state.wheel_anim)) * -12.0;
        for (index, slot) in slots.iter().enumerate() {
            let progress = crate::radial::slot_progress(state.wheel_anim, index, count);
            let step = 360.0 / count.max(1) as f32;
            let angle = -90.0_f32 + step * index as f32 + spin;
            // Slots swirl slightly into place as they bloom outward.
            let rad = (angle - 10.0 * (1.0 - progress)).to_radians();
            let sx = cx + RADIUS * progress * rad.cos();
            let sy = cy + RADIUS * progress * rad.sin();

            let hovered = state.wheel_hover == Some(index);
            let (message, _active, _enabled) = slot_message(state, slot);
            let slot_btn = match message {
                Some(msg) => {
                    round_icon_button(slot.icon, msg, SLOT_SIZE, theme::wedge_slot_style(), true)
                }
                None => round_icon_button(
                    slot.icon,
                    Message::WheelHover(None),
                    SLOT_SIZE,
                    theme::wedge_slot_style(),
                    false,
                ),
            };
            let slot_area = mouse_area(slot_btn)
                .on_enter(Message::WheelHover(Some(index)))
                .on_exit(Message::WheelHover(None));

            pins.push(
                pin(slot_area)
                    .x(sx - SLOT_SIZE / 2.0)
                    .y(sy - SLOT_SIZE / 2.0)
                    .into(),
            );

            // Colour wedge carries a dot of the active colour (the merged
            // swatch: MorningDAW's Color wedge has the same indicator).
            if matches!(
                slot.action,
                crate::radial::SlotAction::Leaf(crate::message::WheelLeaf::Color)
            ) {
                let dot =
                    container(space::horizontal().width(11.0).height(11.0)).style(move |_theme| {
                        iced::widget::container::Style {
                            background: Some(iced::Background::Color(theme::to_iced(
                                state.brush_color,
                            ))),
                            border: iced::Border {
                                color: Color::WHITE,
                                width: 1.5,
                                radius: 6.0.into(),
                            },
                            text_color: None,
                            shadow: Default::default(),
                            snap: false,
                        }
                    });
                pins.push(pin(opaque(dot)).x(sx + 9.0).y(sy - 16.0).into());
            }

            // Hovered slot label, floating just outside its wedge.
            if hovered && progress > 0.9 {
                let label_x = (sx + (RADIUS + 30.0) * rad.cos() - 34.0)
                    .clamp(6.0, (state.canvas_size.0 - 120.0).max(6.0));
                let label_y = (sy + (RADIUS + 30.0) * rad.sin() - 11.0)
                    .clamp(6.0, (state.canvas_size.1 - 30.0).max(6.0));
                let pill = container(text(slot.label).size(11).color(theme::TEXT))
                    .padding([3.0, 9.0])
                    .style(theme::panel_style);
                pins.push(pin(opaque(pill)).x(label_x).y(label_y).into());
            }
        }

        // Leaf panels spread beside *their own slot* (outward from the
        // wedge, like MorningDAW's colour fan), so the pointer travels
        // straight from the slot onto the panel without crossing other
        // slots — a fixed right-of-wheel panel was unreachable from
        // left-side slots because crossing a slot dismissed it.
        if let Some(leaf) = state.wheel_leaf {
            let (panel, panel_w, panel_h) = match leaf {
                crate::message::WheelLeaf::Color => (color_fan_panel(state), 232.0, 224.0),
                crate::message::WheelLeaf::Brush => (brush_settings_panel(state), 232.0, 224.0),
            };
            // Locate this leaf's slot and spread outward from it.
            let (desired_x, desired_y) = match slots
                .iter()
                .position(|s| matches!(s.action, crate::radial::SlotAction::Leaf(l) if l == leaf))
            {
                Some(index) => {
                    let progress = crate::radial::slot_progress(state.wheel_anim, index, count);
                    let step = 360.0 / count.max(1) as f32;
                    let spin = (1.0 - crate::radial::ease_out_cubic(state.wheel_anim)) * -12.0;
                    let angle = -90.0_f32 + step * index as f32 + spin;
                    let rad = (angle - 10.0 * (1.0 - progress)).to_radians();
                    let (dir_x, dir_y) = (rad.cos(), rad.sin());
                    let sx = cx + RADIUS * progress * dir_x;
                    let sy = cy + RADIUS * progress * dir_y;
                    let gap = SLOT_SIZE / 2.0 + 14.0;
                    let dx = if dir_x >= 0.3 {
                        sx + gap
                    } else if dir_x <= -0.3 {
                        sx - panel_w - gap
                    } else {
                        sx - panel_w / 2.0
                    };
                    let dy = if dir_y <= -0.3 {
                        sy - panel_h - gap
                    } else if dir_y >= 0.3 {
                        sy + gap
                    } else {
                        sy - panel_h / 2.0
                    };
                    (dx, dy)
                }
                None => (cx + RADIUS + 34.0, cy - panel_h / 2.0),
            };
            let (px, py) = crate::radial::clamp_floating_pos(
                desired_x,
                desired_y,
                panel_w,
                panel_h,
                state.canvas_size.0,
                state.canvas_size.1,
            );
            let panel_area = mouse_area(panel)
                .on_enter(Message::WheelHover(Some(usize::MAX)))
                .on_exit(Message::WheelLeafClear);
            pins.push(pin(opaque(panel_area)).x(px).y(py).into());
        }
    }

    stack(pins).into()
}

/// Resolve a slot's action to the message it sends and whether it is the
/// currently active tool/preset (highlighted wedge).
fn slot_message(state: &AppState, slot: &crate::radial::Slot) -> (Option<Message>, bool, bool) {
    use crate::radial::SlotAction;
    match &slot.action {
        SlotAction::Tool(tool) => (Some(Message::Tool(*tool)), *tool == state.active_tool, true),
        SlotAction::Navigate(level) => (Some(Message::WheelNavigate(*level)), false, true),
        SlotAction::Leaf(leaf) => (
            Some(Message::WheelLeafShow(*leaf)),
            state.wheel_leaf == Some(*leaf),
            true,
        ),
        SlotAction::Preset(name) => (
            Some(Message::BrushPreset(name.to_string())),
            active_preset_name(state) == *name,
            true,
        ),
        SlotAction::Msg(message) => {
            // Highlight the currently active grid type in the Grids level.
            let grid_active = match message {
                Some(Message::SetGridType(gt)) => state
                    .document
                    .and_then(|id| state.engine.document(id))
                    .map(|doc| doc.canvas.grid_type() == *gt)
                    .unwrap_or(false),
                _ => false,
            };
            (message.clone(), grid_active, message.is_some())
        }
    }
}

/// Name of the engine's active brush preset, if any.
fn active_preset_name(state: &AppState) -> String {
    state
        .document
        .and_then(|id| state.engine.document(id))
        .and_then(|doc| doc.active_brush)
        .and_then(|id| {
            state
                .document
                .and_then(|doc_id| state.engine.document(doc_id))
                .and_then(|doc| doc.brush_engine.get_preset(id))
                .map(|p| p.name.clone())
        })
        .unwrap_or_default()
}

/// Hub icon for a tool (the centre shows icons, not names).
fn active_tool_icon(tool: creative_canvas::Tool) -> &'static str {
    use creative_canvas::{ShapeTool, Tool};
    match tool {
        Tool::Select => "mouse-pointer",
        Tool::Pan => "hand",
        Tool::Pen => "pen-tool",
        Tool::Pencil => "pencil",
        Tool::Brush => "brush",
        Tool::Eraser => "eraser",
        Tool::Shape(ShapeTool::Rectangle) => "square",
        Tool::Shape(ShapeTool::Ellipse) => "circle",
        Tool::Shape(ShapeTool::Line) => "slash",
        Tool::Shape(ShapeTool::Polygon) => "triangle",
        Tool::Shape(ShapeTool::Path) => "pen-line",
        Tool::Measure => "ruler",
        Tool::Text => "type",
        Tool::Eyedropper => "pipette",
        Tool::Zoom => "zoom-in",
        Tool::Rotate => "rotate-ccw",
    }
}

/// Short hub label for a tool.
#[allow(dead_code)]
fn tool_label(tool: creative_canvas::Tool) -> &'static str {
    use creative_canvas::{ShapeTool, Tool};
    match tool {
        Tool::Select => "SELECT",
        Tool::Pan => "PAN",
        Tool::Zoom => "ZOOM",
        Tool::Rotate => "ROTATE",
        Tool::Pen => "PEN",
        Tool::Pencil => "PENCIL",
        Tool::Brush => "BRUSH",
        Tool::Eraser => "ERASER",
        Tool::Shape(ShapeTool::Rectangle) => "RECTANGLE",
        Tool::Shape(ShapeTool::Ellipse) => "ELLIPSE",
        Tool::Shape(ShapeTool::Line) => "LINE",
        Tool::Shape(ShapeTool::Polygon) => "POLYGON",
        Tool::Shape(ShapeTool::Path) => "PATH",
        Tool::Text => "TEXT",
        Tool::Eyedropper => "EYEDROPPER",
        Tool::Measure => "MEASURE",
    }
}

/// Colour leaf panel: quick swatches spread beside the wheel, plus the
/// full Copic palette, native picker and eyedropper entries.
fn color_fan_panel(state: &AppState) -> Element<'_, Message> {
    const QUICK: [(u8, u8, u8); 18] = [
        (0xE5, 0x39, 0x35),
        (0xFB, 0x8C, 0x00),
        (0xFD, 0xD8, 0x16),
        (0x43, 0xA0, 0x47),
        (0x00, 0xAC, 0xC1),
        (0x1E, 0x6F, 0xEB),
        (0x8E, 0x24, 0xAA),
        (0xEC, 0x40, 0x99),
        (0x5D, 0x40, 0x37),
        (0x00, 0x00, 0x00),
        (0xFF, 0xFF, 0xFF),
        (0x9E, 0x9E, 0x9E),
        (0x6D, 0x4C, 0x41),
        (0x26, 0xA6, 0x9A),
        (0x5C, 0x6B, 0xC0),
        (0xFB, 0xC0, 0x2D),
        (0xEF, 0x83, 0x6B),
        (0x7C, 0xB3, 0x42),
    ];
    let mut rows: Vec<Element<'_, Message>> = Vec::new();
    for chunk in QUICK.chunks(6) {
        let mut row = row![].spacing(6);
        for (r, g, b) in chunk {
            let color = crate::copic::to_color(*r, *g, *b);
            let selected = color == state.brush_color;
            row = row.push(
                mouse_area(
                    container(space::horizontal().height(24.0))
                        .width(24.0)
                        .style(move |_theme| iced::widget::container::Style {
                            background: Some(iced::Background::Color(theme::to_iced(color))),
                            border: iced::Border {
                                color: if selected {
                                    theme::ACCENT
                                } else {
                                    theme::PANEL_BORDER
                                },
                                width: if selected { 2.0 } else { 1.0 },
                                radius: 6.0.into(),
                            },
                            text_color: None,
                            shadow: Default::default(),
                            snap: false,
                        }),
                )
                .on_press(Message::Color(color)),
            );
        }
        rows.push(row.into());
    }

    let leaf_button = |label: &'static str, msg: Message| -> Element<'_, Message> {
        button(text(label).size(11).color(theme::TEXT))
            .padding([5.0, 9.0])
            .style(
                |_theme: &iced::Theme, status: button::Status| button::Style {
                    background: Some(iced::Background::Color(match status {
                        button::Status::Hovered | button::Status::Pressed => {
                            Color::from_rgba(0.0, 0.0, 0.0, 0.08)
                        }
                        _ => Color::TRANSPARENT,
                    })),
                    text_color: theme::TEXT,
                    border: iced::Border {
                        color: theme::PANEL_BORDER,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    shadow: Default::default(),
                    snap: false,
                },
            )
            .on_press(msg)
            .into()
    };

    container(
        column![
            row![
                svg(icons::icon("palette"))
                    .width(14.0)
                    .height(14.0)
                    .style(theme::icon_style(theme::TEXT_MUTED)),
                text("Colour").size(12).color(theme::TEXT),
            ]
            .spacing(6)
            .align_y(alignment::Vertical::Center),
            // Active colour preview (the merged swatch): click to open the
            // full Copic palette; the pipette picks from the canvas.
            row![
                mouse_area(
                    container(space::horizontal().height(26.0))
                        .width(26.0)
                        .style(|_theme| iced::widget::container::Style {
                            background: Some(iced::Background::Color(theme::to_iced(
                                state.brush_color
                            ))),
                            border: iced::Border {
                                color: theme::PANEL_BORDER,
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            text_color: None,
                            shadow: Default::default(),
                            snap: false,
                        })
                )
                .on_press(Message::TogglePalette),
                text(
                    crate::copic::find_code(&state.brush_color)
                        .map(String::from)
                        .unwrap_or_else(|| {
                            format!(
                                "#{:02X}{:02X}{:02X}",
                                (state.brush_color.r * 255.0) as u8,
                                (state.brush_color.g * 255.0) as u8,
                                (state.brush_color.b * 255.0) as u8,
                            )
                        })
                )
                .size(11)
                .color(theme::TEXT),
                space::horizontal().width(Length::Fill),
                leaf_button(
                    "Eyedropper",
                    Message::Tool(creative_canvas::Tool::Eyedropper)
                ),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center),
            column(rows).spacing(6),
            row![
                leaf_button("Full Copic palette", Message::TogglePalette),
                leaf_button("Custom…", Message::PickColor),
            ]
            .spacing(6),
        ]
        .spacing(10),
    )
    .padding(12)
    .width(232)
    .style(theme::panel_style)
    .into()
}

/// Brush leaf panel: the settings that used to live in the top bar
/// (size, opacity) plus smoothing and the hand-drawn amount.
fn brush_settings_panel(state: &AppState) -> Element<'_, Message> {
    let slider_row = |label: &'static str,
                      value: String,
                      range: std::ops::RangeInclusive<f32>,
                      current: f32,
                      msg: fn(f32) -> Message,
                      step: f32| {
        row![
            text(label).size(11).color(theme::TEXT_MUTED).width(74),
            slider(range, current, msg).width(Length::Fill).step(step),
            text(value).size(10).color(theme::TEXT).width(38),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center)
    };

    container(
        column![
            row![
                svg(icons::icon("sliders-horizontal"))
                    .width(14.0)
                    .height(14.0)
                    .style(theme::icon_style(theme::TEXT_MUTED)),
                text("Brush").size(12).color(theme::TEXT),
                text(active_preset_name(state))
                    .size(10)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(6)
            .align_y(alignment::Vertical::Center),
            slider_row(
                "Size",
                format!("{:.0}px", state.brush_size),
                1.0..=64.0,
                state.brush_size,
                Message::BrushSize,
                0.5
            ),
            slider_row(
                "Opacity",
                format!("{:.0}%", state.brush_opacity * 100.0),
                0.0..=1.0,
                state.brush_opacity,
                Message::BrushOpacity,
                0.05
            ),
            slider_row(
                "Smoothing",
                format!("{:.0}%", state.brush_smoothing * 100.0),
                0.0..=1.0,
                state.brush_smoothing,
                Message::BrushSmoothing,
                0.05
            ),
            slider_row(
                "Hand-drawn",
                format!("{:.0}%", state.hand_drawn * 100.0),
                0.0..=1.0,
                state.hand_drawn,
                Message::BrushHandDrawn,
                0.05
            ),
            text("Hand-drawn 0% = ruled straight, 100% = loose sketch")
                .size(9)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(10),
    )
    .padding(12)
    .width(232)
    .style(theme::panel_style)
    .into()
}

/// Round dark button holding an icon glyph (glyph dimmed when disabled)
fn round_icon_button(
    icon_name: &str,
    message: Message,
    size: f32,
    style: impl Fn(&iced::Theme, button::Status) -> button::Style + 'static,
    enabled: bool,
) -> Element<'static, Message> {
    let glyph = svg(icons::icon(icon_name))
        .width(size * 0.58)
        .height(size * 0.58)
        .style(theme::icon_style(theme::WHEEL_GLYPH))
        .opacity(if enabled { 1.0 } else { 0.3_f32 });

    let btn = button(glyph).width(size).height(size).style(style);
    match enabled {
        true => btn.on_press(message).into(),
        false => btn.into(),
    }
}

/// Small square icon button for the top bar / panels
fn icon_button(icon_name: &str, message: Message, active: bool) -> Element<'static, Message> {
    let glyph = svg(icons::icon(icon_name))
        .width(15.0)
        .height(15.0)
        .style(theme::icon_style(if active {
            theme::ACCENT
        } else {
            theme::TEXT
        }));

    button(
        container(glyph)
            .width(28)
            .height(28)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center),
    )
    .padding(0)
    .style(move |_theme, _status| {
        if active {
            button::Style {
                background: Some(iced::Background::Color(theme::ACCENT)),
                text_color: Color::WHITE,
                border: iced::Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 6.0.into(),
                },
                shadow: Default::default(),
                snap: false,
            }
        } else {
            button::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    0.94, 0.92, 0.86, 1.0,
                ))),
                text_color: theme::TEXT,
                border: iced::Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 6.0.into(),
                },
                shadow: Default::default(),
                snap: false,
            }
        }
    })
    .on_press(message)
    .into()
}

/// Copic palette panel: every Copic family with its swatch rows, floating
/// beside the colour strip. Clicking a swatch sets the brush colour; the
/// footer shows the Copic code of the current colour.
fn copic_palette(state: &AppState) -> Element<'_, Message> {
    if !state.palette_open {
        return space::horizontal().width(0.0).height(0.0).into();
    }

    let mut family_rows: Vec<Element<'_, Message>> = Vec::new();
    for family in crate::copic::FAMILIES {
        let mut swatch_row = row![text(family.code).size(9).color(theme::TEXT_MUTED)]
            .spacing(3)
            .align_y(alignment::Vertical::Center);

        for (_code, (r, g, b)) in family.swatches {
            let color = crate::copic::to_color(*r, *g, *b);
            let selected = color == state.brush_color;
            swatch_row = swatch_row.push(
                mouse_area(
                    container(space::horizontal().height(16.0))
                        .width(16.0)
                        .style(move |_theme| iced::widget::container::Style {
                            background: Some(iced::Background::Color(theme::to_iced(color))),
                            border: iced::Border {
                                color: if selected {
                                    theme::ACCENT
                                } else {
                                    theme::PANEL_BORDER
                                },
                                width: if selected { 2.0 } else { 1.0 },
                                radius: 3.0.into(),
                            },
                            text_color: None,
                            shadow: Default::default(),
                            snap: false,
                        }),
                )
                .on_press(Message::Color(color)),
            );
        }

        family_rows.push(swatch_row.into());
    }

    // Footer: Copic code of the current colour (if it is a Copic colour)
    let current_code = crate::copic::find_code(&state.brush_color)
        .map(String::from)
        .unwrap_or_else(|| String::from("custom"));

    // Drag grip: press-drag moves the whole palette (like the wheel hub
    // and the colour swatch); clicking swatches still just picks a colour.
    let grip = mouse_area(
        container(
            svg(icons::icon("grip-vertical"))
                .width(14.0)
                .height(14.0)
                .style(theme::icon_style(theme::TEXT_MUTED)),
        )
        .width(22)
        .height(24)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center),
    )
    .on_press(Message::PalettePress)
    .on_move(|point| Message::PaletteDrag(point.x, point.y))
    .on_release(Message::PaletteRelease);

    let header = row![
        grip,
        container(
            svg(icons::icon("palette"))
                .width(13.0)
                .height(13.0)
                .style(theme::icon_style(theme::TEXT_MUTED))
        ),
        text("Copic").size(12).color(theme::TEXT),
        space::horizontal().width(Length::Fill),
        icon_button("x", Message::TogglePalette, false),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);

    let panel = container(
        column![
            header,
            scrollable(column(family_rows).spacing(5)).height(Length::Fill),
            row![
                text("Color:").size(10).color(theme::TEXT_MUTED),
                text(current_code).size(10).color(theme::TEXT),
            ]
            .spacing(4),
        ]
        .spacing(6),
    )
    .padding(8)
    .width(210)
    .height(340)
    .style(theme::panel_style);

    let (px, py) = crate::radial::clamp_floating_pos(
        state.palette_pos.0,
        state.palette_pos.1,
        210.0,
        340.0,
        state.canvas_size.0,
        state.canvas_size.1,
    );
    pin(opaque(panel)).x(px).y(py).into()
}

/// Full-window transparent layer that keeps receiving pointer events while
/// the wheel is being dragged (so the drag continues outside the hub)
fn wheel_drag_overlay(state: &AppState) -> Option<Element<'_, Message>> {
    state.wheel_drag.as_ref().map(|_| {
        opaque(
            mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
                .on_move(|point| Message::WheelDrag(point.x, point.y))
                .on_release(Message::WheelRelease),
        )
    })
}

/// Full-window transparent layer that keeps receiving pointer events while
/// the Copic palette is being dragged by its grip
fn palette_drag_overlay(state: &AppState) -> Option<Element<'_, Message>> {
    state.palette_drag.as_ref().map(|_| {
        opaque(
            mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
                .on_move(|point| Message::PaletteDrag(point.x, point.y))
                .on_release(Message::PaletteRelease),
        )
    })
}

/// Right-click object context menu: move to layer, recolour vector
/// objects, grade imported images (saturation/brightness/RGB tint),
/// and delete. Opened from `ObjectContextAt` (canvas right-click hit).
fn object_context_menu(state: &AppState) -> Element<'_, Message> {
    let Some((object_id, (mx, my))) = state.context_menu else {
        return space::horizontal().width(0.0).height(0.0).into();
    };
    let Some(document) = state.document else {
        return space::horizontal().width(0.0).height(0.0).into();
    };
    let Some(doc_state) = state.engine.document(document) else {
        return space::horizontal().width(0.0).height(0.0).into();
    };
    let Some(geometry) = doc_state.canvas.geometries().get(&object_id) else {
        return space::horizontal().width(0.0).height(0.0).into();
    };

    let (kind, is_image) = match geometry {
        creative_geometry::Geometry::Image(_) => ("Image", true),
        creative_geometry::Geometry::Path(_) => ("Stroke", false),
        creative_geometry::Geometry::Shape(_) => ("Shape", false),
        creative_geometry::Geometry::Text(_) => ("Text", false),
        creative_geometry::Geometry::Group(_) => ("Group", false),
    };
    let current_layer = doc_state
        .layer_tree
        .all_layers()
        .iter()
        .find(|l| l.object_ids.contains(&object_id))
        .map(|l| (l.id, l.name.clone()));

    let mut sections: Vec<Element<'_, Message>> = Vec::new();

    // Header
    sections.push(
        row![
            text(kind).size(12).color(theme::TEXT),
            text(
                current_layer
                    .as_ref()
                    .map(|(_, n)| n.clone())
                    .unwrap_or_default()
            )
            .size(10)
            .color(theme::TEXT_MUTED),
            space::horizontal().width(Length::Fill),
            icon_button("x", Message::ContextClose, false),
        ]
        .spacing(6)
        .align_y(alignment::Vertical::Center)
        .into(),
    );

    if is_image {
        // Colour grading sliders (simple saturation / brightness / RGB tint)
        let adj = state
            .image_adjustments
            .get(&object_id)
            .copied()
            .unwrap_or_default();
        let slider_row =
            |label: &'static str,
             value: String,
             range: std::ops::RangeInclusive<f32>,
             current: f32,
             make: fn(crate::state::ImageAdjustment, f32) -> crate::state::ImageAdjustment|
             -> Element<'_, Message> {
                row![
                    text(label).size(11).color(theme::TEXT_MUTED).width(82),
                    slider(range, current, move |v| Message::ImageAdjust(
                        object_id,
                        make(adj, v)
                    ))
                    .width(Length::Fill)
                    .step(0.05),
                    text(value).size(10).color(theme::TEXT).width(40),
                ]
                .spacing(8)
                .align_y(alignment::Vertical::Center)
                .into()
            };
        sections.push(
            text("Colour grading")
                .size(11)
                .color(theme::TEXT_MUTED)
                .into(),
        );
        sections.push(slider_row(
            "Saturation",
            format!("{:.0}%", adj.saturation * 100.0),
            0.0..=2.0,
            adj.saturation,
            |mut a, v| {
                a.saturation = v;
                a
            },
        ));
        sections.push(slider_row(
            "Brightness",
            format!("{:+.0}", adj.brightness * 100.0),
            -1.0..=1.0,
            adj.brightness,
            |mut a, v| {
                a.brightness = v;
                a
            },
        ));
        sections.push(slider_row(
            "Tint R",
            format!("{:+.0}", adj.tint_r * 100.0),
            -0.5..=0.5,
            adj.tint_r,
            |mut a, v| {
                a.tint_r = v;
                a
            },
        ));
        sections.push(slider_row(
            "Tint G",
            format!("{:+.0}", adj.tint_g * 100.0),
            -0.5..=0.5,
            adj.tint_g,
            |mut a, v| {
                a.tint_g = v;
                a
            },
        ));
        sections.push(slider_row(
            "Tint B",
            format!("{:+.0}", adj.tint_b * 100.0),
            -0.5..=0.5,
            adj.tint_b,
            |mut a, v| {
                a.tint_b = v;
                a
            },
        ));
        sections.push(
            button(text("Reset grading").size(11).color(theme::TEXT))
                .padding([4.0, 10.0])
                .style(
                    |_theme: &iced::Theme, status: button::Status| button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => {
                                Color::from_rgba(0.0, 0.0, 0.0, 0.08)
                            }
                            _ => Color::TRANSPARENT,
                        })),
                        text_color: theme::TEXT,
                        border: iced::Border {
                            color: theme::PANEL_BORDER,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    },
                )
                .on_press(Message::ImageAdjust(object_id, Default::default()))
                .into(),
        );
    } else {
        // Vector recolour: quick swatches + native picker
        const QUICK: [(u8, u8, u8); 8] = [
            (0xE5, 0x39, 0x35),
            (0xFB, 0x8C, 0x00),
            (0xFD, 0xD8, 0x16),
            (0x43, 0xA0, 0x47),
            (0x1E, 0x6F, 0xEB),
            (0x8E, 0x24, 0xAA),
            (0x00, 0x00, 0x00),
            (0xFF, 0xFF, 0xFF),
        ];
        let mut swatches = row![].spacing(5);
        for (r, g, b) in QUICK {
            let color = crate::copic::to_color(r, g, b);
            swatches = swatches.push(
                mouse_area(
                    container(space::horizontal().height(20.0))
                        .width(20.0)
                        .style(move |_theme| iced::widget::container::Style {
                            background: Some(iced::Background::Color(theme::to_iced(color))),
                            border: iced::Border {
                                color: theme::PANEL_BORDER,
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            text_color: None,
                            shadow: Default::default(),
                            snap: false,
                        }),
                )
                .on_press(Message::ObjectSetColor(object_id, color)),
            );
        }
        sections.push(text("Colour").size(11).color(theme::TEXT_MUTED).into());
        sections.push(swatches.into());
        sections.push(
            button(text("Custom colour…").size(11).color(theme::TEXT))
                .padding([4.0, 10.0])
                .style(
                    |_theme: &iced::Theme, status: button::Status| button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => {
                                Color::from_rgba(0.0, 0.0, 0.0, 0.08)
                            }
                            _ => Color::TRANSPARENT,
                        })),
                        text_color: theme::TEXT,
                        border: iced::Border {
                            color: theme::PANEL_BORDER,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    },
                )
                .on_press(Message::ObjectPickColor(object_id))
                .into(),
        );
    }

    // Move to layer (top layer first, like the layers panel)
    sections.push(
        text("Move to layer")
            .size(11)
            .color(theme::TEXT_MUTED)
            .into(),
    );
    let root = doc_state.layer_tree.root_id();
    for layer in doc_state.layer_tree.render_layers().iter().rev() {
        if layer.id == root {
            continue;
        }
        let is_current = current_layer.as_ref().map(|(id, _)| *id) == Some(layer.id);
        let label = if is_current {
            format!("\u{25CF} {}", layer.name)
        } else {
            format!("   {}", layer.name)
        };
        sections.push(
            button(text(label).size(11).color(theme::TEXT))
                .padding([4.0, 8.0])
                .width(Length::Fill)
                .style(
                    move |_theme: &iced::Theme, status: button::Status| button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => Color::from_rgba(
                                theme::ACCENT.r,
                                theme::ACCENT.g,
                                theme::ACCENT.b,
                                0.12,
                            ),
                            _ => Color::TRANSPARENT,
                        })),
                        text_color: theme::TEXT,
                        border: iced::Border {
                            color: Color::TRANSPARENT,
                            width: 0.0,
                            radius: 6.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    },
                )
                .on_press(Message::ObjectMoveToLayer(object_id, layer.id))
                .into(),
        );
    }

    // Delete
    sections.push(
        button(
            row![
                svg(icons::icon("trash"))
                    .width(13.0)
                    .height(13.0)
                    .style(theme::icon_style(theme::ERROR)),
                text("Delete").size(11).color(theme::ERROR),
            ]
            .spacing(6),
        )
        .padding([5.0, 10.0])
        .width(Length::Fill)
        .style(
            |_theme: &iced::Theme, status: button::Status| button::Style {
                background: Some(iced::Background::Color(match status {
                    button::Status::Hovered | button::Status::Pressed => {
                        Color::from_rgba(1.0, 0.2, 0.2, 0.18)
                    }
                    _ => Color::from_rgba(1.0, 0.2, 0.2, 0.08),
                })),
                text_color: theme::ERROR,
                border: iced::Border {
                    color: theme::ERROR,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: Default::default(),
                snap: false,
            },
        )
        .on_press(Message::ObjectDelete(object_id))
        .into(),
    );

    let panel = container(column(sections).spacing(8))
        .padding(12)
        .width(248)
        .style(theme::panel_style);

    let (px, py) = crate::radial::clamp_floating_pos(
        mx,
        my,
        248.0,
        400.0,
        state.canvas_size.0,
        state.canvas_size.1,
    );
    pin(opaque(panel)).x(px).y(py).into()
}

/// Layer Panel — Professional right-side workspace panel
///
/// Implements the full Multiverse layer panel specification:
/// - Hierarchical layer list with expand/collapse
/// - Thumbnail previews
/// - Visibility, Lock, Opacity, Blend Mode per layer
/// - Search and filtering
/// - Selected layer properties
/// - Drag-drop reordering (via buttons for now)
/// - Groups support
/// - Bottom toolbar with quick actions
fn layers_panel(state: &AppState) -> Element<'_, Message> {
    if !state.layers_panel_open {
        return space::horizontal().width(0.0).height(0.0).into();
    }

    let Some(document) = state.document else {
        return space::horizontal().width(0.0).height(0.0).into();
    };
    let Some(doc_state) = state.engine.document(document) else {
        return space::horizontal().width(0.0).height(0.0).into();
    };

    // Stable geometry: width clamped, height = exact window height.
    let width = state.layer_panel_width.clamp(240.0, 420.0);
    let panel_x = (state.canvas_size.0 - width).max(0.0);
    let panel_h = state.canvas_size.1.max(1.0);

    let content = container(
        column![
            layer_panel_header(state),
            layer_panel_search_filter(state),
            layer_panel_selected_properties(state, doc_state),
            layer_panel_list(state, doc_state),
            layer_panel_bottom_toolbar(state),
        ]
        .spacing(0),
    )
    .width((width - 8.0).max(120.0))
    .height(panel_h)
    .style(theme::panel_solid_style);

    // Draggable resize edge on the panel's left border (inside the pin).
    let resize_edge = mouse_area(container(space::horizontal().width(8.0).height(panel_h)))
        .on_press(Message::PanelResizePress)
        .on_move(|point: iced::Point| Message::PanelResizeDrag(point.x))
        .on_release(Message::PanelResizeRelease);

    // Single opaque pin: wrapping in opaque() gives the panel its own
    // layer in the window stack. Without it the panel background was
    // lost behind the canvas layer (transparent panel, hidden features)
    // — the always-visible top bar used the same opaque pattern.
    // (Thumbnails still redraw: every pointer message rebuilds the view.)
    pin(opaque(row![resize_edge, content]))
        .x(panel_x)
        .y(0.0)
        .into()
}

/// Full-window transparent layer that keeps receiving pointer events while
/// a layer row grip is being dragged (so the drag continues outside the grip)
fn layer_drag_overlay(state: &AppState) -> Option<Element<'_, Message>> {
    state.layer_drag.as_ref().map(|_| {
        opaque(
            mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
                .on_move(|point: iced::Point| Message::LayerGripDrag(point.y))
                .on_release(Message::LayerGripRelease),
        )
    })
}

/// Full-window transparent layer that keeps receiving pointer events while
/// the layers panel edge is being dragged wider/narrower
fn panel_resize_overlay(state: &AppState) -> Option<Element<'_, Message>> {
    state.panel_resize.as_ref().map(|_| {
        opaque(
            mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
                .on_move(|point: iced::Point| Message::PanelResizeDrag(point.x))
                .on_release(Message::PanelResizeRelease),
        )
    })
}

/// Build filtered and sorted layer list for display
fn build_filtered_layer_list(
    state: &AppState,
    doc_state: &creative_application::DocumentState,
) -> Vec<LayerDisplayInfo> {
    let mut layers = Vec::new();
    let search = state.layer_search_filter.to_lowercase();
    let filter = state.layer_visibility_filter;

    // Get render layers (includes effective properties)
    for render_layer in doc_state.layer_tree.render_layers().iter().rev() {
        // Skip root
        if render_layer.id == doc_state.layer_tree.root_id() {
            continue;
        }

        // Search filter
        if !search.is_empty() && !render_layer.name.to_lowercase().contains(&search) {
            continue;
        }

        // Visibility filter
        let visible = render_layer.visible;
        let locked = render_layer.locked;
        let is_group = doc_state.layer_tree.children(render_layer.id).len() > 0;
        let has_objects = !render_layer.object_ids.is_empty();

        let matches_filter = match filter {
            crate::message::LayerVisibilityFilter::All => true,
            crate::message::LayerVisibilityFilter::Visible => visible,
            crate::message::LayerVisibilityFilter::Hidden => !visible,
            crate::message::LayerVisibilityFilter::Locked => locked,
            crate::message::LayerVisibilityFilter::Unlocked => !locked,
            crate::message::LayerVisibilityFilter::Groups => is_group,
            crate::message::LayerVisibilityFilter::Drawing => has_objects, // Simplified
            crate::message::LayerVisibilityFilter::Image => false,         // Would need layer type
            crate::message::LayerVisibilityFilter::Text => false,          // Would need layer type
        };

        if !matches_filter {
            continue;
        }

        // Position among siblings (for the up/down reorder buttons):
        // children are appended bottom→top, so index+1 raises the layer.
        let (sibling_index, sibling_count) = doc_state
            .layer_tree
            .get_layer(render_layer.id)
            .and_then(|l| l.parent)
            .map(|parent| {
                let siblings = doc_state.layer_tree.children(parent);
                let index = siblings
                    .iter()
                    .position(|id| *id == render_layer.id)
                    .unwrap_or(0);
                (index, siblings.len())
            })
            .unwrap_or((0, 1));

        layers.push(LayerDisplayInfo {
            id: render_layer.id,
            name: render_layer.name.clone(),
            visible,
            blend_mode: render_layer.blend_mode,
            locked,
            is_group,
            selected: state.active_layer == Some(render_layer.id),
            multi_selected: state.selected_layers.contains(&render_layer.id),
            indent_level: calculate_indent_level(doc_state, render_layer.id),
            expanded: doc_state
                .layer_tree
                .get_group(render_layer.id)
                .map(|g| g.expanded)
                .unwrap_or(true),
            sibling_index,
            sibling_count,
        });
    }

    layers
}

#[derive(Debug, Clone)]
struct LayerDisplayInfo {
    id: LayerId,
    name: String,
    visible: bool,
    blend_mode: BlendMode,
    locked: bool,
    is_group: bool,
    selected: bool,
    multi_selected: bool,
    indent_level: usize,
    expanded: bool,
    sibling_index: usize,
    sibling_count: usize,
}

/// Calculate indent level for hierarchy display
fn calculate_indent_level(
    doc_state: &creative_application::DocumentState,
    layer_id: LayerId,
) -> usize {
    let ancestors = doc_state.layer_tree.ancestors(layer_id);
    ancestors.len().saturating_sub(1) // Subtract root
}

/// Layer panel header with title and actions
fn layer_panel_header(_state: &AppState) -> Element<'_, Message> {
    container(
        row![
            // Panel title
            row![
                svg(icons::icon("layers"))
                    .width(16.0)
                    .height(16.0)
                    .style(theme::icon_style(theme::TEXT)),
                text("Layers").size(14).color(theme::TEXT),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center),
            space::horizontal().width(Length::Fill),
            // Actions: new layer, new group, close. (Import lives in the
            // radial wheel's Edit level; the old duplicate menu/collapse
            // buttons both just closed the panel.)
            container(icon_button("plus", Message::AddLayer, false)).padding(2),
            container(icon_button("folder-plus", Message::AddLayerGroup, false)).padding(2),
            container(icon_button("x", Message::ToggleLayersPanel, false)).padding(2),
        ]
        .spacing(4)
        .align_y(alignment::Vertical::Center),
    )
    .padding([8.0, 12.0])
    .width(Length::Fill)
    .style(theme::panel_header_style)
    .into()
}

/// Search and filter bar
fn layer_panel_search_filter(state: &AppState) -> Element<'_, Message> {
    container(
        column![
            // Search field
            row![
                svg(icons::icon("search"))
                    .width(14.0)
                    .height(14.0)
                    .style(theme::icon_style(theme::TEXT_MUTED)),
                text_input("Search layers...", &state.layer_search_filter)
                    .on_input(Message::SetLayerSearchFilter)
                    .padding(6)
                    .size(12)
                    .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center),
            // Filter dropdown (simplified as a row of filter chips)
            row![
                filter_chip(
                    "All",
                    state.layer_visibility_filter == crate::message::LayerVisibilityFilter::All,
                    Message::SetLayerVisibilityFilter(crate::message::LayerVisibilityFilter::All)
                ),
                filter_chip(
                    "Visible",
                    state.layer_visibility_filter == crate::message::LayerVisibilityFilter::Visible,
                    Message::SetLayerVisibilityFilter(
                        crate::message::LayerVisibilityFilter::Visible
                    )
                ),
                filter_chip(
                    "Hidden",
                    state.layer_visibility_filter == crate::message::LayerVisibilityFilter::Hidden,
                    Message::SetLayerVisibilityFilter(
                        crate::message::LayerVisibilityFilter::Hidden
                    )
                ),
                filter_chip(
                    "Locked",
                    state.layer_visibility_filter == crate::message::LayerVisibilityFilter::Locked,
                    Message::SetLayerVisibilityFilter(
                        crate::message::LayerVisibilityFilter::Locked
                    )
                ),
                filter_chip(
                    "Groups",
                    state.layer_visibility_filter == crate::message::LayerVisibilityFilter::Groups,
                    Message::SetLayerVisibilityFilter(
                        crate::message::LayerVisibilityFilter::Groups
                    )
                ),
            ]
            .spacing(4)
            .wrap(),
        ]
        .spacing(8),
    )
    .padding([8.0, 12.0])
    .width(Length::Fill)
    .into()
}

/// Filter chip button
fn filter_chip<'a>(label: &'a str, active: bool, message: Message) -> Element<'a, Message> {
    button(
        text(label)
            .size(10)
            .color(if active { Color::WHITE } else { theme::TEXT }),
    )
    .padding([4.0, 8.0])
    .style(move |_theme, _status| button::Style {
        background: Some(iced::Background::Color(if active {
            theme::ACCENT
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.05)
        })),
        text_color: if active { Color::WHITE } else { theme::TEXT },
        border: iced::Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 12.0.into(),
        },
        shadow: Default::default(),
        snap: false,
    })
    .on_press(message)
    .into()
}

/// Selected layer properties section
fn layer_panel_selected_properties<'a>(
    state: &'a AppState,
    doc_state: &'a creative_application::DocumentState,
) -> Element<'a, Message> {
    let selected_id = state.active_layer;
    let selected_count = state.selected_layers.len();

    if selected_id.is_none() && selected_count == 0 {
        return container(text("No layer selected").size(11).color(theme::TEXT_MUTED))
            .padding([8.0, 12.0])
            .width(Length::Fill)
            .into();
    }

    // If multiple selected, show batch properties
    if selected_count > 1 {
        return container(
            column![
                text(format!("{} layers selected", selected_count))
                    .size(12)
                    .color(theme::TEXT),
                text("Batch operations available via right-click")
                    .size(10)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(4),
        )
        .padding([8.0, 12.0])
        .width(Length::Fill)
        .style(theme::panel_section_style)
        .into();
    }

    let Some(layer_id) = selected_id else {
        return space::horizontal().width(Length::Fill).height(0.0).into();
    };

    let Some(layer) = doc_state.layer_tree.get_layer(layer_id) else {
        return space::horizontal().width(Length::Fill).height(0.0).into();
    };

    let is_group = doc_state.layer_tree.children(layer_id).len() > 0;

    container(
        column![
            // Name editor
            row![
                text("Name").size(11).color(theme::TEXT_MUTED).width(60),
                text_input(&layer.name, &layer.name)
                    .on_input(move |v| Message::RenameLayer(layer_id, v))
                    .padding(4)
                    .size(11)
                    .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center),
            // Opacity
            row![
                text("Opacity").size(11).color(theme::TEXT_MUTED).width(60),
                row![
                    slider(0.0..=1.0, layer.opacity, move |v| Message::SetLayerOpacity(
                        layer_id, v
                    ))
                    .width(Length::Fill)
                    .step(0.01_f32),
                    text(format!("{:.0}%", layer.opacity * 100.0))
                        .size(10)
                        .color(theme::TEXT_MUTED)
                        .width(40),
                ]
                .spacing(8)
                .align_y(alignment::Vertical::Center),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center),
            // Blend Mode
            row![
                text("Blend").size(11).color(theme::TEXT_MUTED).width(60),
                pick_list(
                    vec![
                        "Normal".to_string(),
                        "Multiply".to_string(),
                        "Screen".to_string(),
                        "Overlay".to_string(),
                        "Darken".to_string(),
                        "Lighten".to_string(),
                        "Color Dodge".to_string(),
                        "Color Burn".to_string(),
                        "Hard Light".to_string(),
                        "Soft Light".to_string(),
                        "Difference".to_string(),
                        "Exclusion".to_string(),
                    ],
                    Some(blend_mode_name(layer.blend_mode).to_string()),
                    move |v| {
                        let mode = match v.as_str() {
                            "Normal" => BlendMode::Normal,
                            "Multiply" => BlendMode::Multiply,
                            "Screen" => BlendMode::Screen,
                            "Overlay" => BlendMode::Overlay,
                            "Darken" => BlendMode::Darken,
                            "Lighten" => BlendMode::Lighten,
                            "Color Dodge" => BlendMode::ColorDodge,
                            "Color Burn" => BlendMode::ColorBurn,
                            "Hard Light" => BlendMode::HardLight,
                            "Soft Light" => BlendMode::SoftLight,
                            "Difference" => BlendMode::Difference,
                            "Exclusion" => BlendMode::Exclusion,
                            _ => BlendMode::Normal,
                        };
                        Message::SetLayerBlendMode(layer_id, mode)
                    },
                )
                .width(Length::Fill)
                .text_size(11)
                .placeholder("Blend Mode"),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center),
            // Lock & Visibility toggles
            row![
                row![
                    checkbox(layer.locked)
                        .on_toggle(move |_| Message::SetLayerLocked(layer_id))
                        .size(14)
                        .text_size(11)
                        .spacing(8),
                    text("Lock").size(11).color(theme::TEXT),
                ]
                .spacing(8)
                .align_y(alignment::Vertical::Center),
                row![
                    checkbox(layer.visible)
                        .on_toggle(move |_| Message::ToggleLayerVisible(layer_id))
                        .size(14)
                        .text_size(11)
                        .spacing(8),
                    text("Visible").size(11).color(theme::TEXT),
                ]
                .spacing(8)
                .align_y(alignment::Vertical::Center),
            ]
            .spacing(16)
            .align_y(alignment::Vertical::Center),
            // Layer info
            text(format!(
                "Type: {}",
                if is_group { "Group" } else { "Layer" }
            ))
            .size(10)
            .color(theme::TEXT_MUTED),
            text(format!("Objects: {}", layer.object_ids.len()))
                .size(10)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(10),
    )
    .padding([8.0, 12.0])
    .width(Length::Fill)
    .style(theme::panel_section_style)
    .into()
}

/// Layer list with hierarchical display
fn layer_panel_list<'a>(
    state: &'a AppState,
    doc_state: &'a creative_application::DocumentState,
) -> Element<'a, Message> {
    // Build filtered layer list inside this function so it lives long enough
    let filtered_layers = build_filtered_layer_list(state, doc_state);

    let scrollable_content = scrollable(
        column(
            filtered_layers
                .into_iter()
                .map(|info| layer_row(state, doc_state, info))
                .collect::<Vec<_>>(),
        )
        .spacing(1),
    )
    .height(Length::Fill)
    .width(Length::Fill);

    container(scrollable_content)
        .padding([0.0, 12.0])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Individual layer row.
///
/// Stable by construction: fixed 38px height, no per-row slider (opacity
/// lives in the properties section), and the row is a `mouse_area` rather
/// than a `button` wrapping other buttons — inner eye/lock/reorder
/// buttons now receive their clicks reliably instead of competing with
/// the outer selection button.
fn layer_row<'a>(
    state: &'a AppState,
    _doc_state: &'a creative_application::DocumentState,
    info: LayerDisplayInfo,
) -> Element<'a, Message> {
    let LayerDisplayInfo {
        id,
        name,
        visible,
        blend_mode,
        locked,
        is_group,
        selected,
        multi_selected,
        indent_level,
        expanded,
        sibling_index,
        sibling_count,
    } = info;

    let indent = indent_level as f32 * 16.0;
    let is_selected = selected || multi_selected;

    // Small transparent icon button used for every row control.
    let row_icon_button = |icon: &str, color: Color, msg: Option<Message>| {
        let btn = button(
            container(
                svg(icons::icon(icon))
                    .width(14.0)
                    .height(14.0)
                    .style(theme::icon_style(color)),
            )
            .width(22)
            .height(22)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center),
        )
        .padding(0)
        .style(|_theme, _status| button::Style {
            background: None,
            text_color: theme::TEXT,
            border: iced::Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 4.0.into(),
            },
            shadow: Default::default(),
            snap: false,
        });
        match msg {
            Some(m) => btn.on_press(m).into(),
            None => btn.into(),
        }
    };

    // Expand/collapse button for groups (or a spacer keeping alignment)
    let expand_btn: Element<'a, Message> = if is_group {
        row_icon_button(
            if expanded {
                "chevron-down"
            } else {
                "chevron-right"
            },
            theme::TEXT_MUTED,
            Some(Message::SetGroupExpanded(id, !expanded)),
        )
    } else {
        space::horizontal().width(22).into()
    };

    // Drag grip (before the eye): drag vertically to reorder the layer.
    let is_dragging = state.layer_drag.map(|d| d.layer_id) == Some(id);
    let grip_btn = mouse_area(
        container(
            svg(icons::icon("grip-vertical"))
                .width(14.0)
                .height(20.0)
                .style(theme::icon_style(if is_dragging {
                    theme::ACCENT
                } else {
                    theme::TEXT_MUTED
                })),
        )
        .width(20)
        .height(28)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center),
    )
    .on_press(Message::LayerGripPress(id))
    .on_move(|point: iced::Point| Message::LayerGripDrag(point.y))
    .on_release(Message::LayerGripRelease);

    let eye_btn = row_icon_button(
        if visible { "eye" } else { "eye-off" },
        if visible {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        },
        Some(Message::ToggleLayerVisible(id)),
    );

    let lock_btn = row_icon_button(
        if locked { "lock" } else { "lock-open" },
        if locked {
            theme::ACCENT
        } else {
            theme::TEXT_MUTED
        },
        Some(Message::SetLayerLocked(id)),
    );

    // Reorder within the parent: children are bottom→top, so +1 raises.
    let up_btn = row_icon_button(
        "chevron-up",
        theme::TEXT_MUTED,
        (sibling_index + 1 < sibling_count).then(|| Message::ReorderLayer(id, sibling_index + 1)),
    );
    let down_btn = row_icon_button(
        "chevron-down",
        theme::TEXT_MUTED,
        (sibling_index > 0).then(|| Message::ReorderLayer(id, sibling_index - 1)),
    );

    // Thumbnail
    let thumb = container(crate::thumb::LayerThumb::view(state, id))
        .width(44)
        .height(28)
        .style(move |_theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(Color::WHITE)),
            border: iced::Border {
                color: if is_selected {
                    theme::ACCENT
                } else {
                    theme::PANEL_BORDER
                },
                width: if is_selected { 2.0 } else { 1.0 },
                radius: 4.0.into(),
            },
            text_color: None,
            shadow: Default::default(),
            snap: false,
        });

    let display_name = if blend_mode != BlendMode::Normal {
        format!("{name} · {}", blend_mode_name(blend_mode))
    } else {
        name
    };

    let mut row_children: Vec<Element<'a, Message>> = vec![];
    if indent > 0.0 {
        row_children.push(space::horizontal().width(indent).into());
    }
    row_children.extend([
        expand_btn,
        grip_btn.into(),
        eye_btn,
        thumb.into(),
        container(text(display_name).size(11).color(theme::TEXT))
            .width(Length::Fill)
            .into(),
        lock_btn,
        up_btn,
        down_btn,
    ]);

    let row_content = row(row_children)
        .spacing(4)
        .align_y(alignment::Vertical::Center);

    container(mouse_area(row_content).on_press(Message::SelectLayer(id)))
        .height(38)
        .width(Length::Fill)
        .padding([2.0, 6.0])
        .style(move |_theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(if is_selected {
                Color::from_rgba(theme::ACCENT.r, theme::ACCENT.g, theme::ACCENT.b, 0.12)
            } else {
                Color::TRANSPARENT
            })),
            text_color: Some(theme::TEXT),
            border: iced::Border {
                color: if is_selected {
                    theme::ACCENT
                } else {
                    Color::TRANSPARENT
                },
                width: if is_selected { 1.0 } else { 0.0 },
                radius: 6.0.into(),
            },
            shadow: Default::default(),
            snap: false,
        })
        .into()
}

/// Blend mode display name
fn blend_mode_name(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "Normal",
        BlendMode::Multiply => "Multiply",
        BlendMode::Screen => "Screen",
        BlendMode::Overlay => "Overlay",
        BlendMode::Darken => "Darken",
        BlendMode::Lighten => "Lighten",
        BlendMode::ColorDodge => "Color Dodge",
        BlendMode::ColorBurn => "Color Burn",
        BlendMode::HardLight => "Hard Light",
        BlendMode::SoftLight => "Soft Light",
        BlendMode::Difference => "Difference",
        BlendMode::Exclusion => "Exclusion",
    }
}

/// Bottom toolbar with quick actions
fn layer_panel_bottom_toolbar(state: &AppState) -> Element<'_, Message> {
    let has_selection = state.active_layer.is_some() || !state.selected_layers.is_empty();

    container(
        row![
            button(
                row![
                    svg(icons::icon("plus"))
                        .width(14.0)
                        .height(14.0)
                        .style(theme::icon_style(theme::TEXT)),
                    text("New").size(11).color(theme::TEXT),
                ]
                .spacing(6)
            )
            .padding([6.0, 12.0])
            .style(move |_theme, status| button::Style {
                background: Some(iced::Background::Color(match status {
                    button::Status::Hovered | button::Status::Pressed =>
                        Color::from_rgba(0.0, 0.0, 0.0, 0.1),
                    _ => Color::TRANSPARENT,
                })),
                text_color: theme::TEXT,
                border: iced::Border {
                    color: theme::PANEL_BORDER,
                    width: 1.0,
                    radius: 4.0.into()
                },
                shadow: Default::default(),
                snap: false,
            })
            .on_press(Message::AddLayer),
            button(
                row![
                    svg(icons::icon("copy"))
                        .width(14.0)
                        .height(14.0)
                        .style(theme::icon_style(theme::TEXT)),
                    text("Duplicate").size(11).color(theme::TEXT),
                ]
                .spacing(6)
            )
            .padding([6.0, 12.0])
            .style(move |_theme, status| {
                if has_selection {
                    button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => {
                                Color::from_rgba(0.0, 0.0, 0.0, 0.1)
                            }
                            _ => Color::TRANSPARENT,
                        })),
                        text_color: theme::TEXT,
                        border: iced::Border {
                            color: theme::PANEL_BORDER,
                            width: 1.0,
                            radius: 4.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    }
                } else {
                    button::Style {
                        background: Some(iced::Background::Color(Color::TRANSPARENT)),
                        text_color: theme::TEXT_MUTED,
                        border: iced::Border {
                            color: Color::TRANSPARENT,
                            width: 0.0,
                            radius: 4.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    }
                }
            })
            .on_press_maybe(if has_selection {
                state.active_layer.map(Message::DuplicateLayer)
            } else {
                None
            }),
            button(
                row![
                    svg(icons::icon("merge"))
                        .width(14.0)
                        .height(14.0)
                        .style(theme::icon_style(theme::TEXT)),
                    text("Merge").size(11).color(theme::TEXT),
                ]
                .spacing(6)
            )
            .padding([6.0, 12.0])
            .style(move |_theme, status| {
                if has_selection {
                    button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => {
                                Color::from_rgba(0.0, 0.0, 0.0, 0.1)
                            }
                            _ => Color::TRANSPARENT,
                        })),
                        text_color: theme::TEXT,
                        border: iced::Border {
                            color: theme::PANEL_BORDER,
                            width: 1.0,
                            radius: 4.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    }
                } else {
                    button::Style {
                        background: Some(iced::Background::Color(Color::TRANSPARENT)),
                        text_color: theme::TEXT_MUTED,
                        border: iced::Border {
                            color: Color::TRANSPARENT,
                            width: 0.0,
                            radius: 4.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    }
                }
            })
            .on_press_maybe(if has_selection {
                state.active_layer.map(Message::MergeLayerDown)
            } else {
                None
            }),
            button(
                row![
                    svg(icons::icon("trash"))
                        .width(14.0)
                        .height(14.0)
                        .style(theme::icon_style(theme::ERROR)),
                    text("Delete").size(11).color(theme::ERROR),
                ]
                .spacing(6)
            )
            .padding([6.0, 12.0])
            .style(move |_theme, status| {
                if has_selection {
                    button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => {
                                Color::from_rgba(1.0, 0.2, 0.2, 0.2)
                            }
                            _ => Color::from_rgba(1.0, 0.2, 0.2, 0.1),
                        })),
                        text_color: theme::ERROR,
                        border: iced::Border {
                            color: theme::ERROR,
                            width: 1.0,
                            radius: 4.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    }
                } else {
                    button::Style {
                        background: Some(iced::Background::Color(Color::TRANSPARENT)),
                        text_color: theme::TEXT_MUTED,
                        border: iced::Border {
                            color: Color::TRANSPARENT,
                            width: 0.0,
                            radius: 4.0.into(),
                        },
                        shadow: Default::default(),
                        snap: false,
                    }
                }
            })
            .on_press_maybe(if has_selection {
                state.active_layer.map(Message::DeleteLayer)
            } else {
                None
            }),
        ]
        .spacing(4)
        .align_y(alignment::Vertical::Center),
    )
    .padding([8.0, 12.0])
    .width(Length::Fill)
    .style(theme::panel_footer_style)
    .into()
}

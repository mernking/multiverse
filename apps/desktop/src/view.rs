//! Workspace layout: full-window paper canvas with Concepts-style floating
//! chrome — a top command bar, a radial tool wheel (expandable, two pages),
//! a colour strip, and a layers panel.

use iced::widget::{button, column, container, mouse_area, opaque, pin, row, scrollable, slider, space, stack, svg, text};
use iced::{Color, Element, Length, alignment};

use crate::icons;
use crate::message::Message;
use crate::state::AppState;
use crate::theme;

/// The whole workspace.
///
/// The top bar is added last so it always paints on top: floating panels
/// can never hide it. Tool wheel and color swatch are rendered above the
/// layers panel so they remain accessible when the panel is open.
pub fn view(state: &AppState) -> Element<'_, Message> {
    let mut layers = vec![
        crate::canvas_view::CanvasView::view(state),
        layers_panel(state),      // Bottom-most floating panel
        copic_palette(state),     // Palette above layers panel
        tool_wheel(state),        // Tool wheel above palette
        color_swatch(state),      // Color swatch on top
        top_bar(state),           // Top bar always on top
    ];
    if let Some(overlay) = wheel_drag_overlay(state) {
        layers.push(overlay);
    }
    if let Some(overlay) = color_drag_overlay(state) {
        layers.push(overlay);
    }
    stack(layers).into()
}

// ---------------------------------------------------------------- top bar

/// Command bar: document name on the left, actions on the right
fn top_bar(state: &AppState) -> Element<'_, Message> {
    let document_name = state
        .document
        .and_then(|id| state.engine.document(id))
        .map(|doc_state| doc_state.document.meta.name.clone())
        .unwrap_or_else(|| String::from("No document"));

    let grid_on = state
        .document
        .and_then(|id| state.engine.document(id))
        .map(|doc_state| doc_state.canvas.show_grid())
        .unwrap_or(true);

    let left = row![text(document_name).size(14).color(theme::TEXT)]
        .spacing(8)
        .align_y(alignment::Vertical::Center);

    let right = row![
        grid_button(grid_on),
        icon_button("image-plus", Message::ImportMedia, false),
        icon_button("undo", Message::Undo, false),
        icon_button("redo", Message::Redo, false),
        icon_button("save", Message::Save, false),
        space::horizontal().width(6.0),
        zoom_label(state),
        icon_button("minus", Message::ZoomOut, false),
        icon_button("plus", Message::ZoomIn, false),
        icon_button("maximize", Message::FitAll, false),
        icon_button("rotate-ccw", Message::ResetView, false),
        icon_button("layers", Message::ToggleLayersPanel, state.layers_panel_open),
        // Pen/brush radius, always at hand in the top bar
        row![
            text(format!("{:.0}px", state.brush_size))
                .size(10)
                .color(theme::TEXT_MUTED),
            slider(1.0..=64.0, state.brush_size, Message::BrushSize).width(110.0),
        ]
        .spacing(4)
        .align_y(alignment::Vertical::Center),
    ]
    .spacing(4)
    .align_y(alignment::Vertical::Center);

    let status = text(state.status.clone())
        .size(10)
        .color(theme::TEXT_MUTED);

    let bar = container(
        row![
            container(row![left, status].spacing(10))
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Left),
            right,
        ]
        .align_y(alignment::Vertical::Center),
    )
    .padding([6.0, 10.0])
    .width(Length::Fill)
    .height(Length::Shrink)
    .style(theme::panel_style);

    container(opaque(bar))
        .padding(8)
        .width(Length::Fill)
        .height(Length::Shrink)
        .into()
}

/// Current zoom percentage label
fn zoom_label(state: &AppState) -> Element<'_, Message> {
    let zoom_percent = state
        .document
        .and_then(|id| state.engine.document(id))
        .map(|doc_state| doc_state.canvas.state().camera.zoom * 100.0)
        .unwrap_or(100.0);

    container(text(format!("{:.0}%", zoom_percent)).size(11).color(theme::TEXT_MUTED))
        .padding([2.0, 6.0])
        .into()
}

// ------------------------------------------------------------- left overlay

/// Radial tool wheel, anchored below the top bar on the left edge.
///
/// Collapsed: a single dark round button showing the active tool.
/// Expanded: eight slots around the hub; page 1 holds drawing tools,
/// page 2 holds shapes/navigation, with chevron slots to switch.
///
/// The whole wheel can be dragged anywhere by its hub; a short press on
/// the hub expands/collapses it. Every button sits in its own `pin` so
/// only the button itself (a few dozen pixels) intercepts pointer events;
/// the rest of the window stays live for the canvas underneath.
fn tool_wheel(state: &AppState) -> Element<'_, Message> {
    const RADIUS: f32 = 78.0;
    const HUB_SIZE: f32 = 52.0;
    const SLOT_SIZE: f32 = 40.0;

    let (cx, cy) = state.wheel_pos;
    let mut pins: Vec<Element<'_, Message>> = Vec::new();

    // Hub: shows the active tool. Press-drag moves the wheel; a plain
    // click (release without movement) toggles it (see update.rs).
    let hub_glyph = svg(icons::icon(active_tool_icon(state.active_tool)))
        .width(HUB_SIZE * 0.52)
        .height(HUB_SIZE * 0.52)
        .style(theme::icon_style(theme::WHEEL_GLYPH));
    let hub = mouse_area(
        container(hub_glyph)
            .width(HUB_SIZE)
            .height(HUB_SIZE)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center)
            .style(theme::wheel_hub_style),
    )
    .on_press(Message::WheelPress)
    .on_move(|point| Message::WheelDrag(point.x, point.y))
    .on_release(Message::WheelRelease);

    pins.push(
        pin(hub)
            .x(cx - HUB_SIZE / 2.0)
            .y(cy - HUB_SIZE / 2.0)
            .into(),
    );

    if state.wheel_open {
        let slots = wheel_slots(state.wheel_page);
        for (index, (icon_name, message)) in slots.iter().enumerate() {
            let angle = -90.0_f32 + 45.0 * index as f32;
            let rad = angle.to_radians();
            let sx = cx + RADIUS * rad.cos();
            let sy = cy + RADIUS * rad.sin();

            let is_active = match message {
                Message::Tool(tool) => *tool == state.active_tool,
                _ => false,
            };

            let slot = round_icon_button(
                *icon_name,
                message.clone(),
                SLOT_SIZE,
                theme::wheel_slot_style(is_active),
            );

            pins.push(
                pin(slot)
                    .x(sx - SLOT_SIZE / 2.0)
                    .y(sy - SLOT_SIZE / 2.0)
                    .into(),
            );
        }
    }

    stack(pins).into()
}

/// Full-window transparent layer that keeps receiving pointer events while
/// the wheel is being dragged (so the drag continues outside the hub)
fn wheel_drag_overlay(state: &AppState) -> Option<Element<'_, Message>> {
    state.wheel_drag.map(|_| {
        opaque(
            mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
                .on_move(|point| Message::WheelDrag(point.x, point.y))
                .on_release(Message::WheelRelease),
        )
    })
}

/// The eight wheel slots for a page: (icon, message)
fn wheel_slots(page: usize) -> Vec<( &'static str, Message)> {
    use creative_canvas::{ShapeTool, Tool};
    match page {
        1 => vec![
            ("square", Message::Tool(Tool::Shape(ShapeTool::Rectangle))),
            ("circle", Message::Tool(Tool::Shape(ShapeTool::Ellipse))),
            ("slash", Message::Tool(Tool::Shape(ShapeTool::Line))),
            ("type", Message::Tool(Tool::Text)),
            ("pipette", Message::Tool(Tool::Eyedropper)),
            ("zoom-in", Message::Tool(Tool::Zoom)),
            ("rotate-ccw", Message::Tool(Tool::Rotate)),
            ("chevron-left", Message::WheelPage(0)),
        ],
        _ => vec![
            ("mouse-pointer", Message::Tool(Tool::Select)),
            ("hand", Message::Tool(Tool::Pan)),
            ("pen-tool", Message::Tool(Tool::Pen)),
            ("pencil", Message::Tool(Tool::Pencil)),
            ("brush", Message::Tool(Tool::Brush)),
            ("eraser", Message::Tool(Tool::Eraser)),
            ("ruler", Message::Tool(Tool::Measure)),
            ("chevron-right", Message::WheelPage(1)),
        ],
    }
}

/// Lucide icon name for a tool (shown in the wheel hub)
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
        Tool::Measure => "ruler",
        Tool::Text => "type",
        Tool::Eyedropper => "pipette",
        Tool::Zoom => "zoom-in",
        Tool::Rotate => "rotate-ccw",
        _ => "pen-tool",
    }
}

/// Round dark button holding an icon glyph
fn round_icon_button(
    icon_name: &str,
    message: Message,
    size: f32,
    style: impl Fn(&iced::Theme, button::Status) -> button::Style + 'static,
) -> Element<'static, Message> {
    let glyph = svg(icons::icon(icon_name))
        .width(size * 0.52)
        .height(size * 0.52)
        .style(theme::icon_style(theme::WHEEL_GLYPH));

    button(glyph)
        .width(size)
        .height(size)
        .style(style)
        .on_press(message)
        .into()
}

/// Shared neutral styling for small square icon buttons
fn neutral_button_style() -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_theme, _status| button::Style {
        background: Some(iced::Background::Color(Color::from_rgba(0.94, 0.92, 0.86, 1.0))),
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

/// Grid switch: grid icon, dimmed when the grid is off
fn grid_button(grid_on: bool) -> Element<'static, Message> {
    let glyph = svg(icons::icon("grid-3x3"))
        .width(15.0)
        .height(15.0)
        .style(theme::icon_style(if grid_on { theme::TEXT } else { theme::TEXT_MUTED }))
        .opacity(if grid_on { 1.0 } else { 0.35_f32 });

    button(
        container(glyph)
            .width(28)
            .height(28)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center),
    )
    .padding(0)
    .style(neutral_button_style())
    .on_press(Message::ToggleGrid)
    .into()
}

/// Small square icon button for the top bar / panels
fn icon_button(icon_name: &str, message: Message, active: bool) -> Element<'static, Message> {
    let glyph = svg(icons::icon(icon_name))
        .width(15.0)
        .height(15.0)
        .style(theme::icon_style(if active { theme::ACCENT } else { theme::TEXT }));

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
                background: Some(iced::Background::Color(Color::from_rgba(0.94, 0.92, 0.86, 1.0))),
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

/// Floating colour swatch: one round dot showing the active brush colour.
/// Clicking it opens the floating Copic palette panel. Can be dragged like the tool wheel.
fn color_swatch(state: &AppState) -> Element<'_, Message> {
    const SWATCH_SIZE: f32 = 40.0;

    let (cx, cy) = state.color_drag.as_ref().map(|d| d.origin).unwrap_or((16.0, 100.0));

    let dot = mouse_area(
        container(space::horizontal().height(SWATCH_SIZE))
            .width(SWATCH_SIZE)
            .height(SWATCH_SIZE)
            .style(move |_theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(theme::to_iced(state.brush_color))),
                border: iced::Border {
                    color: if state.palette_open {
                        theme::ACCENT
                    } else {
                        Color::from_rgba(0.0, 0.0, 0.0, 0.25)
                    },
                    width: 2.0,
                    radius: (SWATCH_SIZE / 2.0).into(),
                },
                text_color: None,
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.15),
                    offset: iced::Vector::new(0.0, 1.0),
                    blur_radius: 4.0,
                },
                snap: false,
            }),
    )
    .on_press(Message::ColorPress)
    .on_move(|point| Message::ColorDrag(point.x, point.y))
    .on_release(Message::ColorRelease);

    pin(opaque(dot))
        .x(cx)
        .y(cy)
        .into()
}

/// Full-window transparent layer that keeps receiving pointer events while
/// the color swatch is being dragged
fn color_drag_overlay(state: &AppState) -> Option<Element<'_, Message>> {
    state.color_drag.map(|_| {
        opaque(
            mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
                .on_move(|point| Message::ColorDrag(point.x, point.y))
                .on_release(Message::ColorRelease),
        )
    })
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

    let header = row![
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

    pin(opaque(panel))
        .x(70.0)
        .y(100.0)
        .into()
}

/// Layers panel floating under the colour swatch
///
/// Concepts-style: a "+ New Layer" action, then one row per layer with an
/// eye toggle and a live thumbnail preview; clicking a thumbnail selects
/// the layer (highlighted with an accent border) as the target for new
/// content.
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

    // Display top layer first (render_order is top-to-bottom)
    let rows: Vec<Element<'_, Message>> = doc_state
        .layer_tree
        .render_order()
        .iter()
        .filter_map(|layer_id| {
            let layer = doc_state.layer_tree.get_layer(*layer_id)?;
            if layer.parent.is_none() {
                return None; // skip the invisible root
            }
            let layer_id = *layer_id;
            // Use effective visibility (considers parent hierarchy)
            let visible = doc_state.layer_tree.is_layer_visible(layer_id);
            let selected = state.active_layer == Some(layer_id);

            let eye_icon = if visible { "eye" } else { "eye-off" };
            let eye = button(
                container(
                    svg(icons::icon(eye_icon))
                        .width(13.0)
                        .height(13.0)
                        .style(theme::icon_style(if visible {
                            theme::TEXT
                        } else {
                            theme::TEXT_MUTED
                        }))
                        .opacity(if visible { 1.0 } else { 0.5_f32 }),
                )
                .width(20)
                .height(24)
                .align_x(alignment::Horizontal::Center)
                .align_y(alignment::Vertical::Center),
            )
            .padding(0)
            .style(move |_theme, _status| button::Style {
                background: None,
                text_color: theme::TEXT,
                border: iced::Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 4.0.into(),
                },
                shadow: Default::default(),
                snap: false,
            })
            .on_press(Message::ToggleLayerVisible(layer_id));

            // The whole row is one button: a single, stable click target
            // for selecting the layer (no accidental toggles while
            // scrolling the panel)
            let row_btn = button(
                row![
                    eye,
                    container(crate::thumb::LayerThumb::view(state, layer_id))
                        .style(move |_theme| iced::widget::container::Style {
                            background: Some(iced::Background::Color(Color::WHITE)),
                            border: iced::Border {
                                color: if selected {
                                    theme::ACCENT
                                } else {
                                    theme::PANEL_BORDER
                                },
                                width: if selected { 2.0 } else { 1.0 },
                                radius: 4.0.into(),
                            },
                            text_color: None,
                            shadow: Default::default(),
                            snap: false,
                        }),
                    column![
                        text(layer.name.clone()).size(11).color(theme::TEXT),
                        text(format!("{} objects", layer.object_ids.len()))
                            .size(9)
                            .color(theme::TEXT_MUTED),
                    ]
                    .spacing(1),
                ]
                .spacing(6)
                .align_y(alignment::Vertical::Center),
            )
            .padding(2.0)
            .width(Length::Fill)
            .style(move |_theme, status| button::Style {
                background: Some(iced::Background::Color(match status {
                    button::Status::Hovered | button::Status::Pressed => {
                        Color::from_rgba(0.0, 0.0, 0.0, 0.05)
                    }
                    _ => Color::TRANSPARENT,
                })),
                text_color: theme::TEXT,
                border: iced::Border {
                    color: if selected { theme::ACCENT } else { Color::TRANSPARENT },
                    width: if selected { 1.5 } else { 0.0 },
                    radius: 4.0.into(),
                },
                shadow: Default::default(),
                snap: false,
            })
            .on_press(Message::SelectLayer(layer_id));

            Some(row_btn.into())
        })
        .collect();

    let header = row![
        container(
            svg(icons::icon("layers"))
                .width(13.0)
                .height(13.0)
                .style(theme::icon_style(theme::TEXT_MUTED))
        ),
        text("Layers").size(12).color(theme::TEXT),
        space::horizontal().width(Length::Fill),
        icon_button("x", Message::ToggleLayersPanel, false),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);

    let new_layer = button(
        row![
            svg(icons::icon("plus"))
                .width(11.0)
                .height(11.0)
                .style(theme::icon_style(theme::TEXT)),
            text("New Layer").size(11).color(theme::TEXT),
        ]
        .spacing(4),
    )
    .padding([3.0, 6.0])
    .style(neutral_button_style())
    .on_press(Message::AddLayer);

    let panel = container(
        column![
            header,
            new_layer,
            scrollable(column(rows).spacing(3)).height(Length::Fill),
        ]
        .spacing(6),
    )
    .padding(8)
    .width(160)
    .height(260)
    .style(theme::panel_style);

    // Pin the panel below the colour strip; only the panel's own bounds
    // intercept pointer events, the rest stays canvas
    pin(opaque(panel))
        .x(12.0)
        .y(336.0)
        .into()
}

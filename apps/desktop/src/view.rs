//! Workspace layout: full-window paper canvas with Concepts-style floating
//! chrome — a top command bar, a radial tool wheel (expandable, two pages),
//! a colour strip, and a layers panel.

use iced::widget::{button, column, container, mouse_area, opaque, row, scrollable, slider, space, stack, svg, text};
use iced::{Color, Element, Length, alignment};

use crate::icons;
use crate::message::Message;
use crate::state::AppState;
use crate::theme;
use crate::update::SWATCHES;

/// The whole workspace
pub fn view(state: &AppState) -> Element<'_, Message> {
    stack![
        crate::canvas_view::CanvasView::view(state),
        top_bar(state),
        left_overlay(state),
    ]
    .into()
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
        icon_button("eye", Message::ToggleGrid, grid_on),
        icon_button("undo", Message::Undo, false),
        icon_button("redo", Message::Redo, false),
        icon_button("save", Message::Save, false),
        space::horizontal().width(6.0),
        zoom_label(state),
        icon_button("minus", Message::ZoomOut, false),
        icon_button("plus", Message::ZoomIn, false),
        icon_button("maximize", Message::FitAll, false),
        icon_button("rotate-ccw", Message::ResetView, false),
    ]
    .spacing(4)
    .align_y(alignment::Vertical::Center);

    let bar = container(
        row![
            container(left).width(Length::Fill).align_x(alignment::Horizontal::Left),
            right,
        ]
        .align_y(alignment::Vertical::Center),
    )
    .padding([6.0, 10.0])
    .width(Length::Fill)
    .style(theme::panel_style);

    container(opaque(bar))
        .padding(8)
        .width(Length::Fill)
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

/// Everything docked to the left edge: tool wheel, colour strip, layers
fn left_overlay(state: &AppState) -> Element<'_, Message> {
    stack![
        tool_wheel(state),
        color_strip(state),
        layers_panel(state),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Radial tool wheel, anchored below the top bar on the left edge.
///
/// Collapsed: a single dark round button showing the active tool.
/// Expanded: eight slots around the hub; page 1 holds drawing tools,
/// page 2 holds shapes/navigation, with chevron slots to switch.
fn tool_wheel(state: &AppState) -> Element<'_, Message> {
    const CENTER: (f32, f32) = (64.0, 150.0);
    const RADIUS: f32 = 78.0;
    const HUB_SIZE: f32 = 52.0;
    const SLOT_SIZE: f32 = 40.0;

    let mut layers: Vec<Element<'_, Message>> = Vec::new();

    // Hub button: shows the active tool; press toggles the wheel
    let hub = round_icon_button(
        active_tool_icon(state.active_tool),
        Message::ToggleWheel,
        HUB_SIZE,
        theme::wheel_slot_style(false),
    );
    layers.push(
        container(hub)
            .padding(iced::Padding {
                left: CENTER.0 - HUB_SIZE / 2.0,
                top: CENTER.1 - HUB_SIZE / 2.0,
                ..iced::Padding::default()
            })
            .into(),
    );

    if state.wheel_open {
        let slots = wheel_slots(state.wheel_page);
        for (index, (icon_name, message)) in slots.iter().enumerate() {
            let angle = -90.0_f32 + 45.0 * index as f32;
            let rad = angle.to_radians();
            let cx = CENTER.0 + RADIUS * rad.cos();
            let cy = CENTER.1 + RADIUS * rad.sin();

            let is_active = match message {
                Message::Tool(tool) => *tool == state.active_tool,
                _ => false,
            };

            let slot = round_icon_button(
                *icon_name,
                *message,
                SLOT_SIZE,
                theme::wheel_slot_style(is_active),
            );

            layers.push(
                container(slot)
                    .padding(iced::Padding {
                        left: cx - SLOT_SIZE / 2.0,
                        top: cy - SLOT_SIZE / 2.0,
                        ..iced::Padding::default()
                    })
                    .into(),
            );
        }
    }

    opaque(
        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .into()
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

/// Colour swatches + brush size, floating under the wheel
fn color_strip(state: &AppState) -> Element<'_, Message> {
    let swatches = SWATCHES.iter().map(|color| {
        let color = *color;
        let selected = color == state.brush_color;
        let dot = container(space::horizontal().height(16.0))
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
                    radius: 8.0.into(),
                },
                text_color: None,
                shadow: Default::default(),
                snap: false,
            });

        mouse_area(dot).on_press(Message::Color(color)).into()
    });

    let strip = container(
        column![
            row(swatches.collect::<Vec<_>>()).spacing(4),
            row![
                text(format!("{:.0}px", state.brush_size))
                    .size(10)
                    .color(theme::TEXT_MUTED),
                slider(1.0..=64.0, state.brush_size, Message::BrushSize).width(96.0),
            ]
            .spacing(6)
            .align_y(alignment::Vertical::Center),
        ]
        .spacing(6),
    )
    .padding(8)
    .style(theme::panel_style);

    container(opaque(strip))
        .padding(iced::Padding {
            left: 12.0,
            top: 256.0,
            ..iced::Padding::default()
        })
        .into()
}

/// Layers panel floating under the colour strip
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
            let visible = layer.visible;

            let eye_icon = if visible { "eye" } else { "eye-off" };
            let row = row![
                container(
                    svg(icons::icon(eye_icon))
                        .width(13.0)
                        .height(13.0)
                        .style(theme::icon_style(if visible {
                            theme::TEXT
                        } else {
                            theme::TEXT_MUTED
                        }))
                )
                .width(24)
                .align_x(alignment::Horizontal::Center),
                text(layer.name.clone()).size(12).color(theme::TEXT).width(Length::Fill),
                text(format!("{}", layer.object_ids.len()))
                    .size(10)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(4)
            .align_y(alignment::Vertical::Center);

            Some(
                mouse_area(container(row).padding([2.0, 4.0]))
                    .on_press(Message::ToggleLayerVisible(layer_id))
                    .into(),
            )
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
        icon_button("eye", Message::ToggleLayersPanel, false),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);

    let panel = container(
        column![
            header,
            scrollable(column(rows).spacing(2)).height(Length::Fill),
            icon_button("plus", Message::AddLayer, false),
        ]
        .spacing(6),
    )
    .padding(8)
    .width(200)
    .height(240)
    .style(theme::panel_style);

    container(opaque(panel))
        .padding(iced::Padding {
            left: 12.0,
            top: 336.0,
            ..iced::Padding::default()
        })
        .into()
}

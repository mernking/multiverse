//! Workspace layout: full-window paper canvas with Concepts-style floating
//! chrome — a top command bar, a radial tool wheel (expandable, two pages),
//! a colour strip, and a layers panel.

use iced::widget::{button, checkbox, column, container, mouse_area, opaque, pick_list, pin, row, scrollable, slider, space, stack, svg, text, text_input};
use iced::{Color, Element, Length, alignment};

use crate::icons;
use crate::message::Message;
use crate::state::AppState;
use crate::theme;
use creative_domain::{BlendMode, LayerId};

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
    // Note: layers_panel must NOT be opaque() because it contains live
    // thumbnails that update during drawing. The stack order ensures it
    // renders above the canvas but below the tool wheel/color swatch.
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
        // Brush opacity slider
        row![
            text(format!("{:.0}%", state.brush_opacity * 100.0))
                .size(10)
                .color(theme::TEXT_MUTED),
            slider(0.0..=1.0, state.brush_opacity, Message::BrushOpacity)
                .width(80.0)
                .step(0.05_f32),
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
    .style(move |_theme, status| button::Style {
        background: Some(iced::Background::Color(match status {
            button::Status::Hovered | button::Status::Pressed => Color::from_rgba(0.0, 0.0, 0.0, 0.1),
            _ => Color::TRANSPARENT,
        })),
        text_color: theme::TEXT,
        border: iced::Border { color: theme::PANEL_BORDER, width: 1.0, radius: 4.0.into() },
        shadow: Default::default(),
        snap: false,
    })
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
/// Right-click (or Ctrl+click) opens the OS native color picker.
fn color_swatch(state: &AppState) -> Element<'_, Message> {
    const SWATCH_SIZE: f32 = 40.0;

    let (cx, cy) = state.color_drag.as_ref().map(|d| d.origin).unwrap_or(state.color_pos);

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

    // Add a small native color picker button overlay (top-right of swatch)
    let picker_btn = container(
        button(
            svg(icons::icon("pipette"))
                .width(12.0)
                .height(12.0)
                .style(theme::icon_style(theme::TEXT)),
        )
        .padding(2)
        .style(move |_theme, _status| button::Style {
            background: Some(iced::Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.5))),
            text_color: theme::TEXT,
            border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 10.0.into() },
            shadow: Default::default(),
            snap: false,
        })
        .on_press(Message::PickColor),
    )
    .width(24)
    .height(24)
    .align_x(alignment::Horizontal::Right)
    .align_y(alignment::Vertical::Top);

    let content = stack![
        pin(opaque(dot)).x(cx).y(cy),
        pin(opaque(picker_btn)).x(cx + SWATCH_SIZE - 24.0).y(cy),
    ];

    content.into()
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
    if !state.layers_panel_open || state.layer_panel_collapsed {
        return space::horizontal().width(0.0).height(0.0).into();
    }

    let Some(document) = state.document else {
        return space::horizontal().width(0.0).height(0.0).into();
    };
    let Some(doc_state) = state.engine.document(document) else {
        return space::horizontal().width(0.0).height(0.0).into();
    };

    // Panel positioned on the right side
    let panel_x = state.canvas_size.0 - state.layer_panel_width;

    let panel = container(
        column![
            // Header
            layer_panel_header(state),
            // Search & Filter
            layer_panel_search_filter(state),
            // Selected Layer Properties
            layer_panel_selected_properties(state, doc_state),
            // Layer List
            layer_panel_list(state, doc_state),
            // Bottom Toolbar
            layer_panel_bottom_toolbar(state),
        ]
        .spacing(0),
    )
    .width(state.layer_panel_width)
    .height(Length::Fill)
    .style(theme::panel_style);

    // NOTE: Do NOT wrap in opaque() - the panel contains live thumbnails
    // that must update during drawing. opaque() prevents re-rendering.
    pin(panel)
        .x(panel_x)
        .y(0.0)
        .into()
}

/// Build filtered and sorted layer list for display
fn build_filtered_layer_list(state: &AppState, doc_state: &creative_application::DocumentState) -> Vec<LayerDisplayInfo> {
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
            crate::message::LayerVisibilityFilter::Image => false, // Would need layer type
            crate::message::LayerVisibilityFilter::Text => false, // Would need layer type
        };

        if !matches_filter {
            continue;
        }

        layers.push(LayerDisplayInfo {
            id: render_layer.id,
            name: render_layer.name.clone(),
            visible,
            opacity: render_layer.opacity,
            blend_mode: render_layer.blend_mode,
            locked,
            is_group,
            selected: state.active_layer == Some(render_layer.id),
            multi_selected: state.selected_layers.contains(&render_layer.id),
            indent_level: calculate_indent_level(doc_state, render_layer.id),
            expanded: doc_state.layer_tree.get_group(render_layer.id).map(|g| g.expanded).unwrap_or(true),
        });
    }

    layers
}

#[derive(Debug, Clone)]
struct LayerDisplayInfo {
    id: LayerId,
    name: String,
    visible: bool,
    opacity: f32,
    blend_mode: BlendMode,
    locked: bool,
    is_group: bool,
    selected: bool,
    multi_selected: bool,
    indent_level: usize,
    expanded: bool,
}

/// Calculate indent level for hierarchy display
fn calculate_indent_level(doc_state: &creative_application::DocumentState, layer_id: LayerId) -> usize {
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

            // Actions
            container(icon_button("plus", Message::AddLayer, false)).padding(4),
            container(icon_button("folder-plus", Message::AddLayerGroup, false)).padding(4),
            container(icon_button("image-plus", Message::ImportMedia, false)).padding(4),
            // More options menu (simplified as buttons for now)
            container(icon_button("menu", Message::ToggleLayersPanel, false)).padding(4),
            // Collapse button
            container(icon_button("chevron-left", Message::ToggleLayersPanel, false)).padding(4),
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
                filter_chip("All", state.layer_visibility_filter == crate::message::LayerVisibilityFilter::All, Message::SetLayerVisibilityFilter(crate::message::LayerVisibilityFilter::All)),
                filter_chip("Visible", state.layer_visibility_filter == crate::message::LayerVisibilityFilter::Visible, Message::SetLayerVisibilityFilter(crate::message::LayerVisibilityFilter::Visible)),
                filter_chip("Hidden", state.layer_visibility_filter == crate::message::LayerVisibilityFilter::Hidden, Message::SetLayerVisibilityFilter(crate::message::LayerVisibilityFilter::Hidden)),
                filter_chip("Locked", state.layer_visibility_filter == crate::message::LayerVisibilityFilter::Locked, Message::SetLayerVisibilityFilter(crate::message::LayerVisibilityFilter::Locked)),
                filter_chip("Groups", state.layer_visibility_filter == crate::message::LayerVisibilityFilter::Groups, Message::SetLayerVisibilityFilter(crate::message::LayerVisibilityFilter::Groups)),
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
        text(label).size(10).color(if active { Color::WHITE } else { theme::TEXT }),
    )
    .padding([4.0, 8.0])
    .style(move |_theme, _status| button::Style {
        background: Some(iced::Background::Color(if active { theme::ACCENT } else { Color::from_rgba(0.0, 0.0, 0.0, 0.05) })),
        text_color: if active { Color::WHITE } else { theme::TEXT },
        border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 12.0.into() },
        shadow: Default::default(),
        snap: false,
    })
    .on_press(message)
    .into()
}

/// Selected layer properties section
fn layer_panel_selected_properties<'a>(state: &'a AppState, doc_state: &'a creative_application::DocumentState) -> Element<'a, Message> {
    let selected_id = state.active_layer;
    let selected_count = state.selected_layers.len();

    if selected_id.is_none() && selected_count == 0 {
        return container(
            text("No layer selected").size(11).color(theme::TEXT_MUTED)
        )
        .padding([8.0, 12.0])
        .width(Length::Fill)
        .into();
    }

    // If multiple selected, show batch properties
    if selected_count > 1 {
        return container(
            column![
                text(format!("{} layers selected", selected_count)).size(12).color(theme::TEXT),
                text("Batch operations available via right-click").size(10).color(theme::TEXT_MUTED),
            ]
            .spacing(4)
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
                    slider(0.0..=1.0, layer.opacity, move |v| Message::SetLayerOpacity(layer_id, v))
                        .width(Length::Fill)
                        .step(0.01_f32),
                    text(format!("{:.0}%", layer.opacity * 100.0)).size(10).color(theme::TEXT_MUTED).width(40),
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
            text(format!("Type: {}", if is_group { "Group" } else { "Layer" }))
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
fn layer_panel_list<'a>(state: &'a AppState, doc_state: &'a creative_application::DocumentState) -> Element<'a, Message> {
    // Build filtered layer list inside this function so it lives long enough
    let filtered_layers = build_filtered_layer_list(state, doc_state);
    
    let scrollable_content = scrollable(
        column(filtered_layers.into_iter().map(|info| layer_row(state, doc_state, info)).collect::<Vec<_>>())
            .spacing(1)
    )
    .height(Length::Fill)
    .width(Length::Fill);

    container(scrollable_content)
        .padding([0.0, 12.0])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Individual layer row
fn layer_row<'a>(state: &'a AppState, _doc_state: &'a creative_application::DocumentState, info: LayerDisplayInfo) -> Element<'a, Message> {
    let LayerDisplayInfo {
        id,
        name,
        visible,
        opacity,
        blend_mode,
        locked,
        is_group,
        selected,
        multi_selected,
        indent_level,
        expanded,
    } = info;

    let indent = indent_level as f32 * 16.0;
    let is_selected = selected || multi_selected;

    // Expand/collapse button for groups
    let expand_btn = if is_group {
        Some(
            button(
                svg(icons::icon(if expanded { "chevron-down" } else { "chevron-right" }))
                    .width(12.0)
                    .height(12.0)
                    .style(theme::icon_style(theme::TEXT_MUTED)),
            )
            .padding(0)
            .style(move |_theme, _status| button::Style {
                background: None,
                text_color: theme::TEXT,
                border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
                shadow: Default::default(),
                snap: false,
            })
            .on_press(Message::SetGroupExpanded(id, !expanded))
        )
    } else {
        None
    };

    // Visibility (eye) button
    let eye_icon = if visible { "eye" } else { "eye-off" };
    let eye_btn = button(
        container(
            svg(icons::icon(eye_icon))
                .width(14.0)
                .height(14.0)
                .style(theme::icon_style(if visible { theme::TEXT } else { theme::TEXT_MUTED })),
        )
        .width(24)
        .height(24)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center),
    )
    .padding(0)
    .style(move |_theme, _status| button::Style {
        background: None,
        text_color: theme::TEXT,
        border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
        shadow: Default::default(),
        snap: false,
    })
    .on_press(Message::ToggleLayerVisible(id));

    // Lock button
    let lock_icon = if locked { "lock" } else { "lock-open" };
    let lock_btn = button(
        container(
            svg(icons::icon(lock_icon))
                .width(14.0)
                .height(14.0)
                .style(theme::icon_style(if locked { theme::ACCENT } else { theme::TEXT_MUTED })),
        )
        .width(24)
        .height(24)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center),
    )
    .padding(0)
    .style(move |_theme, _status| button::Style {
        background: None,
        text_color: theme::TEXT,
        border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
        shadow: Default::default(),
        snap: false,
    })
    .on_press(Message::SetLayerLocked(id));

    // Thumbnail
    let thumb = container(crate::thumb::LayerThumb::view(state, id))
        .width(32)
        .height(24)
        .style(move |_theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(Color::WHITE)),
            border: iced::Border {
                color: if is_selected { theme::ACCENT } else { theme::PANEL_BORDER },
                width: if is_selected { 2.0 } else { 1.0 },
                radius: 4.0.into(),
            },
            text_color: None,
            shadow: Default::default(),
            snap: false,
        });

    // Name with blend mode indicator
    let blend_indicator = if blend_mode != BlendMode::Normal {
        Some(text(format!(" [{}]", blend_mode_name(blend_mode))).size(9).color(theme::TEXT_MUTED))
    } else {
        None
    };

    let name_col = column![
        row![
            text(name).size(11).color(theme::TEXT),
            blend_indicator.unwrap_or_else(|| text(" ").size(1).color(Color::TRANSPARENT).into()),
        ]
        .spacing(4),
        // Opacity slider (compact)
        slider(0.0..=1.0, opacity, move |v| Message::SetLayerOpacity(id, v))
            .width(Length::Fill)
            .step(0.01_f32)
            .height(16),
    ]
    .spacing(2);

    // Build row with proper indentation
    let mut row_children: Vec<Element<'a, Message>> = vec![];

    // Indentation
    if indent > 0.0 {
        row_children.push(space::horizontal().width(indent).into());
    }

    // Expand button or spacer
    if let Some(btn) = expand_btn {
        row_children.push(btn.into());
    } else {
        row_children.push(space::horizontal().width(24).into());
    }

    // Eye, Lock, Thumbnail, Name
    row_children.extend(vec![
        eye_btn.into(),
        lock_btn.into(),
        thumb.into(),
        container(name_col).width(Length::Fill).into(),
    ]);

    // More menu (right side)
    row_children.push(
        button(
            svg(icons::icon("ellipsis-vertical"))
                .width(14.0)
                .height(14.0)
                .style(theme::icon_style(theme::TEXT_MUTED)),
        )
        .padding(4)
        .style(move |_theme, _status| button::Style {
            background: None,
            text_color: theme::TEXT,
            border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
            shadow: Default::default(),
            snap: false,
        })
        .into()
    );

    let row_content = row(row_children)
        .spacing(4)
        .align_y(alignment::Vertical::Center);

    // Wrap in a button for selection
    let row_btn = button(row_content)
        .padding([4.0, 8.0])
        .width(Length::Fill)
        .style(move |_theme, status| button::Style {
            background: Some(iced::Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Color::from_rgba(0.0, 0.0, 0.0, 0.05)
                }
                _ => {
                    if is_selected {
                        Color::from_rgba(theme::ACCENT.r, theme::ACCENT.g, theme::ACCENT.b, 0.1)
                    } else {
                        Color::TRANSPARENT
                    }
                }
            })),
            text_color: theme::TEXT,
            border: iced::Border {
                color: if is_selected { theme::ACCENT } else { Color::TRANSPARENT },
                width: if is_selected { 1.5 } else { 0.0 },
                radius: 4.0.into(),
            },
            shadow: Default::default(),
            snap: false,
        })
        .on_press(Message::SelectLayer(id));

    row_btn.into()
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
                    svg(icons::icon("plus")).width(14.0).height(14.0).style(theme::icon_style(theme::TEXT)),
                    text("New").size(11).color(theme::TEXT),
                ].spacing(6)
            )
            .padding([6.0, 12.0])
            .style(move |_theme, status| button::Style {
                background: Some(iced::Background::Color(match status {
                    button::Status::Hovered | button::Status::Pressed => Color::from_rgba(0.0, 0.0, 0.0, 0.1),
                    _ => Color::TRANSPARENT,
                })),
                text_color: theme::TEXT,
                border: iced::Border { color: theme::PANEL_BORDER, width: 1.0, radius: 4.0.into() },
                shadow: Default::default(),
                snap: false,
            })
            .on_press(Message::AddLayer),

            button(
                row![
                    svg(icons::icon("copy")).width(14.0).height(14.0).style(theme::icon_style(theme::TEXT)),
                    text("Duplicate").size(11).color(theme::TEXT),
                ].spacing(6)
            )
            .padding([6.0, 12.0])
            .style(move |_theme, status| {
                if has_selection {
                    button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => Color::from_rgba(0.0, 0.0, 0.0, 0.1),
                            _ => Color::TRANSPARENT,
                        })),
                        text_color: theme::TEXT,
                        border: iced::Border { color: theme::PANEL_BORDER, width: 1.0, radius: 4.0.into() },
                        shadow: Default::default(),
                        snap: false,
                    }
                } else {
                    button::Style {
                        background: Some(iced::Background::Color(Color::TRANSPARENT)),
                        text_color: theme::TEXT_MUTED,
                        border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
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
                    svg(icons::icon("merge")).width(14.0).height(14.0).style(theme::icon_style(theme::TEXT)),
                    text("Merge").size(11).color(theme::TEXT),
                ].spacing(6)
            )
            .padding([6.0, 12.0])
            .style(move |_theme, status| {
                if has_selection {
                    button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => Color::from_rgba(0.0, 0.0, 0.0, 0.1),
                            _ => Color::TRANSPARENT,
                        })),
                        text_color: theme::TEXT,
                        border: iced::Border { color: theme::PANEL_BORDER, width: 1.0, radius: 4.0.into() },
                        shadow: Default::default(),
                        snap: false,
                    }
                } else {
                    button::Style {
                        background: Some(iced::Background::Color(Color::TRANSPARENT)),
                        text_color: theme::TEXT_MUTED,
                        border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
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
                    svg(icons::icon("trash")).width(14.0).height(14.0).style(theme::icon_style(theme::ERROR)),
                    text("Delete").size(11).color(theme::ERROR),
                ].spacing(6)
            )
            .padding([6.0, 12.0])
            .style(move |_theme, status| {
                if has_selection {
                    button::Style {
                        background: Some(iced::Background::Color(match status {
                            button::Status::Hovered | button::Status::Pressed => Color::from_rgba(1.0, 0.2, 0.2, 0.2),
                            _ => Color::from_rgba(1.0, 0.2, 0.2, 0.1),
                        })),
                        text_color: theme::ERROR,
                        border: iced::Border { color: theme::ERROR, width: 1.0, radius: 4.0.into() },
                        shadow: Default::default(),
                        snap: false,
                    }
                } else {
                    button::Style {
                        background: Some(iced::Background::Color(Color::TRANSPARENT)),
                        text_color: theme::TEXT_MUTED,
                        border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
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

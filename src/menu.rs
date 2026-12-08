//! A menu-bar title with a real floating dropdown.
//!
//! iced widgets cannot draw outside their layout bounds, so the v2 bar first
//! grew a second row under the titles. That pushed the toolbar down and read
//! like a ribbon. This module draws the title itself and hangs the items off
//! the bar as an `overlay::Overlay` - the same mechanism `pick_list` uses -
//! so the menu floats over the window like a standard drop-down. Disabled
//! rows (entries whose action is `None`) stay greyed out and inert, as in v1.

use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse::{self, Interaction};
use iced::advanced::overlay::{self, Overlay};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Renderer as _, Text};
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::{
    Background, Border, Color, Event, Length, Pixels, Point, Rectangle, Renderer, Shadow, Size,
    Theme, Vector,
};

const TITLE_TEXT: f32 = 13.0;
const ROW_TEXT: f32 = 12.0;
const TITLE_PAD_X: f32 = 8.0;
const TITLE_PAD_Y: f32 = 4.0;
const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 5.0;
const MIN_WIDTH: f32 = 140.0;

/// Menu labels carry their accelerator after a tab; the dropdown shows it as
/// spacing, the same way the old bar did.
pub fn label_of(raw: &str) -> String {
    raw.replace('\t', "        ")
}

fn line_height(size: f32) -> f32 {
    f32::from(text::LineHeight::default().to_absolute(Pixels(size)))
}

fn row_height() -> f32 {
    line_height(ROW_TEXT) + PAD_Y * 2.0
}

fn text_width(renderer: &Renderer, content: &str, size: f32) -> f32 {
    use iced::advanced::text::paragraph::Paragraph as _;
    let paragraph = <Renderer as text::Renderer>::Paragraph::with_text(Text {
        content,
        bounds: Size::new(f32::INFINITY, f32::INFINITY),
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font: renderer.default_font(),
        align_x: text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::Basic,
        wrapping: text::Wrapping::None,
    });
    paragraph.min_width()
}

/// Where a menu of `menu` size lands relative to its title: below when there
/// is room, above otherwise, clamped to stay inside the window.
fn dropdown_pos(target: Point, target_h: f32, menu: Size, window: Size) -> Point {
    let below = target.y + target_h;
    let room_below = window.height - below;
    let y = if room_below >= menu.height {
        below
    } else if target.y >= menu.height {
        target.y - menu.height
    } else {
        // Neither side fits: pick the roomier one and clamp.
        room_below.max(0.0).min(window.height - menu.height)
    };
    let x = target.x.min((window.width - menu.width).max(0.0));
    Point::new(x, y.max(0.0))
}

pub struct MenuTitle<'a, Message> {
    label: String,
    entries: Vec<(String, Option<Message>)>,
    open: bool,
    on_press: Message,
    on_pick: Box<dyn Fn(usize) -> Message + 'a>,
}

/// One menu-bar title. `entries` are `(label, action)`; a `None` action is
/// drawn greyed out and produces nothing.
pub fn menu_title<'a, Message>(
    label: &str,
    entries: Vec<(String, Option<Message>)>,
    open: bool,
    on_press: Message,
    on_pick: impl Fn(usize) -> Message + 'a,
) -> MenuTitle<'a, Message> {
    MenuTitle {
        label: label.into(),
        entries,
        open,
        on_press,
        on_pick: Box::new(on_pick),
    }
}

/// The row hovered in this title's dropdown, kept in the widget tree so it
/// survives view rebuilds (like pick_list keeps its menu state).
struct TitleState {
    hovered: Option<usize>,
}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for MenuTitle<'a, Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<TitleState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(TitleState { hovered: None })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _tree: &mut Tree, renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        let width = text_width(renderer, &self.label, TITLE_TEXT) + TITLE_PAD_X * 2.0;
        let height = line_height(TITLE_TEXT) + TITLE_PAD_Y * 2.0;
        layout::Node::new(Size::new(width, height))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if !self.open {
            tree.state.downcast_mut::<TitleState>().hovered = None;
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if cursor.is_over(layout.bounds()) {
                shell.publish(self.on_press.clone());
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> Interaction {
        if cursor.is_over(layout.bounds()) {
            Interaction::Pointer
        } else {
            Interaction::None
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let palette = theme.extended_palette();
        if self.open {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border::default(),
                    shadow: Shadow::default(),
                    ..renderer::Quad::default()
                },
                palette.primary.base.color,
            );
        } else if cursor.is_over(bounds) {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border::default(),
                    shadow: Shadow::default(),
                    ..renderer::Quad::default()
                },
                palette.background.weak.color,
            );
        }
        let color = if self.open {
            palette.primary.base.text
        } else {
            defaults.text_color
        };
        renderer.fill_text(
            Text {
                content: self.label.as_str().into(),
                bounds: Size::new(f32::INFINITY, line_height(TITLE_TEXT) + TITLE_PAD_Y * 2.0),
                size: Pixels(TITLE_TEXT),
                line_height: text::LineHeight::default(),
                font: renderer.default_font(),
                align_x: text::Alignment::Default,
                align_y: iced::alignment::Vertical::Center,
                shaping: text::Shaping::Basic,
                wrapping: text::Wrapping::None,
            },
            Point::new(bounds.x + TITLE_PAD_X, bounds.center_y()),
            color,
            *viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        if !self.open {
            return None;
        }
        // `hovered` is cleared when the menu closes (in update), not here:
        // the engine poll rebuilds the view several times a second.
        let state = tree.state.downcast_mut::<TitleState>();
        Some(overlay::Element::new(Box::new(Dropdown {
            entries: &self.entries,
            on_pick: &*self.on_pick,
            hovered: &mut state.hovered,
            position: layout.position() + translation,
            target_height: layout.bounds().height,
        })))
    }
}

/// The floating item list. Draws its own panel, highlights the hovered row,
/// greys the inert ones, and swallows presses that land inside it.
struct Dropdown<'a, Message> {
    entries: &'a [(String, Option<Message>)],
    on_pick: &'a dyn Fn(usize) -> Message,
    hovered: &'a mut Option<usize>,
    position: Point,
    target_height: f32,
}

impl<Message> Overlay<Message, Theme, Renderer> for Dropdown<'_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let width = self
            .entries
            .iter()
            .fold(MIN_WIDTH, |w, (label, _)| {
                w.max(text_width(renderer, label, ROW_TEXT) + PAD_X * 2.0)
            });
        let height = row_height() * self.entries.len() as f32;
        let size = Size::new(width, height);
        layout::Node::new(size).move_to(dropdown_pos(self.position, self.target_height, size, bounds))
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        _defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();
        let panel = theme.extended_palette().background.strong;
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    width: 1.0,
                    color: Color {
                        r: panel.color.r * 0.55,
                        g: panel.color.g * 0.55,
                        b: panel.color.b * 0.55,
                        a: 1.0,
                    },
                    radius: 3.0.into(),
                },
                shadow: Shadow {
                    color: Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.35,
                    },
                    offset: Vector::new(2.0, 4.0),
                    blur_radius: 8.0,
                },
                ..renderer::Quad::default()
            },
            Background::Color(panel.color),
        );

        let hover = theme.extended_palette().primary.base;
        let height = row_height();
        for (i, (label, action)) in self.entries.iter().enumerate() {
            let row = Rectangle {
                x: bounds.x,
                y: bounds.y + height * i as f32,
                width: bounds.width,
                height,
            };
            let hot = *self.hovered == Some(i) && action.is_some();
            if hot {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: row,
                        border: Border::default(),
                        shadow: Shadow::default(),
                        ..renderer::Quad::default()
                    },
                    hover.color,
                );
            }
            // Greyed out, like v1's disabled menu rows.
            let color = if hot {
                hover.text
            } else if action.is_some() {
                panel.text
            } else {
                Color {
                    r: panel.text.r * 0.35 + panel.color.r * 0.65,
                    g: panel.text.g * 0.35 + panel.color.g * 0.65,
                    b: panel.text.b * 0.35 + panel.color.b * 0.65,
                    a: 1.0,
                }
            };
            renderer.fill_text(
                Text {
                    content: label.as_str().into(),
                    bounds: Size::new(f32::INFINITY, height),
                    size: Pixels(ROW_TEXT),
                    line_height: text::LineHeight::default(),
                    font: renderer.default_font(),
                    align_x: text::Alignment::Default,
                    align_y: iced::alignment::Vertical::Center,
                    shaping: text::Shaping::Basic,
                    wrapping: text::Wrapping::None,
                },
                Point::new(row.x + PAD_X, row.center_y()),
                color,
                bounds,
            );
        }
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                *self.hovered = cursor.position_in(bounds).map(|p| {
                    ((p.y / row_height()) as usize).min(self.entries.len().saturating_sub(1))
                });
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if cursor.position_in(bounds).is_some() {
                    if let Some(i) = *self.hovered {
                        if let Some((_, Some(_))) = self.entries.get(i) {
                            shell.publish((self.on_pick)(i));
                        }
                    }
                    // Clicks inside the menu never reach the window below.
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &Renderer) -> Interaction {
        if cursor.is_over(layout.bounds()) {
            Interaction::Pointer
        } else {
            Interaction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn the_dropdown_hangs_below_the_title_when_there_is_room() {
        let p = dropdown_pos(pt(200.0, 30.0), 24.0, Size::new(150.0, 220.0), Size::new(1200.0, 800.0));
        assert_eq!((p.x, p.y), (200.0, 54.0));
    }

    #[test]
    fn it_flips_above_when_the_bottom_edge_is_close() {
        let p = dropdown_pos(pt(200.0, 700.0), 24.0, Size::new(150.0, 220.0), Size::new(1200.0, 800.0));
        assert_eq!((p.x, p.y), (200.0, 480.0));
    }

    #[test]
    fn it_stays_inside_the_right_edge() {
        let p = dropdown_pos(pt(1150.0, 30.0), 24.0, Size::new(150.0, 100.0), Size::new(1200.0, 800.0));
        assert_eq!(p.x, 1050.0);
    }

    #[test]
    fn labels_spread_their_accelerator_column() {
        assert_eq!(label_of("Run Script\tF5"), "Run Script        F5");
    }
}

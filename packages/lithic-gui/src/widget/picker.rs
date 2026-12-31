//! A drop-down like `pick_list`, with options that can be disabled and shown
//! greyed out without being selectable.
#![expect(
  clippy::cast_precision_loss,
  clippy::cast_possible_truncation,
  clippy::cast_sign_loss,
  reason = "menu geometry is calculated in pixel coordinates"
)]

use iced::{
  Element,
  Event,
  Length,
  Padding,
  Pixels,
  Point,
  Rectangle,
  Size,
  Theme,
  Vector,
  advanced::{
    Clipboard,
    Layout,
    Renderer,
    Shell,
    Widget,
    layout,
    mouse,
    overlay,
    renderer,
    text::{self, Renderer as _, Text, paragraph},
    widget::tree::{self, Tree},
  },
  alignment,
  border,
  overlay::menu,
  touch,
  widget::{pick_list, scrollable::Scrollable},
};

use crate::style::{self, Tone};

/// One entry in a [`Picker`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerOption<T> {
  pub value:   T,
  pub label:   String,
  pub enabled: bool,
}

impl<T> PickerOption<T> {
  pub fn new(value: T, label: impl Into<String>) -> Self {
    Self {
      value,
      label: label.into(),
      enabled: true,
    }
  }

  #[must_use]
  pub fn disabled(mut self, label: impl Into<String>) -> Self {
    self.label = label.into();
    self.enabled = false;
    self
  }
}

/// A drop-down with enabled and greyed-out, non-selectable options.
pub struct Picker<'a, T, Message> {
  options:     Vec<PickerOption<T>>,
  selected:    Option<T>,
  placeholder: Option<String>,
  width:       Length,
  padding:     Padding,
  on_select:   Box<dyn Fn(T) -> Message + 'a>,
}

pub fn picker<'a, T, Message>(
  options: impl Into<Vec<PickerOption<T>>>,
  selected: Option<T>,
  on_select: impl Fn(T) -> Message + 'a,
) -> Picker<'a, T, Message> {
  Picker {
    options: options.into(),
    selected,
    placeholder: None,
    width: Length::Shrink,
    padding: Padding::from([7, 10]),
    on_select: Box::new(on_select),
  }
}

impl<T, Message> Picker<'_, T, Message> {
  pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
    self.placeholder = Some(placeholder.into());
    self
  }

  pub fn width(mut self, width: impl Into<Length>) -> Self {
    self.width = width.into();
    self
  }
}

type ParagraphOf = <iced::Renderer as text::Renderer>::Paragraph;

struct State {
  menu:           Tree,
  is_open:        bool,
  status:         pick_list::Status,
  hovered_option: Option<usize>,
  options:        Vec<paragraph::Plain<ParagraphOf>>,
  placeholder:    paragraph::Plain<ParagraphOf>,
}

impl Default for State {
  fn default() -> Self {
    Self {
      menu:           Tree::empty(),
      is_open:        false,
      status:         pick_list::Status::Active,
      hovered_option: None,
      options:        Vec::new(),
      placeholder:    paragraph::Plain::default(),
    }
  }
}

impl<T, Message> Widget<Message, Theme, iced::Renderer>
  for Picker<'_, T, Message>
where
  T: Clone + PartialEq + ToString,
{
  fn tag(&self) -> tree::Tag {
    tree::Tag::of::<State>()
  }

  fn state(&self) -> tree::State {
    tree::State::new(State::default())
  }

  fn size(&self) -> Size<Length> {
    Size {
      width:  self.width,
      height: Length::Shrink,
    }
  }

  fn layout(
    &mut self,
    tree: &mut Tree,
    renderer: &iced::Renderer,
    limits: &layout::Limits,
  ) -> layout::Node {
    let state = tree.state.downcast_mut::<State>();
    let text_size = Pixels(14.0);
    let line_height = text::LineHeight::default();
    let font = renderer.default_font();

    state
      .options
      .resize_with(self.options.len(), Default::default);
    let template = Text {
      content: "",
      bounds: Size::new(
        f32::INFINITY,
        line_height.to_absolute(text_size).into(),
      ),
      size: text_size,
      line_height,
      font,
      align_x: text::Alignment::Default,
      align_y: alignment::Vertical::Center,
      shaping: text::Shaping::default(),
      wrapping: text::Wrapping::default(),
    };
    for (option, paragraph) in self.options.iter().zip(state.options.iter_mut())
    {
      let _ = paragraph.update(Text {
        content: &option.label,
        ..template
      });
    }
    if let Some(placeholder) = &self.placeholder {
      let _ = state.placeholder.update(Text {
        content: placeholder,
        ..template
      });
    }

    let max_width = match self.width {
      Length::Shrink => {
        state
          .options
          .iter()
          .fold(0.0_f32, |width, paragraph| {
            f32::max(width, paragraph.min_width())
          })
          .max(
            self
              .placeholder
              .as_ref()
              .map_or(0.0, |_| state.placeholder.min_width()),
          )
      },
      _ => 0.0,
    };
    let size = Size::new(
      max_width + f32::from(text_size) + self.padding.left,
      f32::from(line_height.to_absolute(text_size)) + self.padding.y(),
    );
    layout::Node::new(
      limits
        .width(self.width)
        .shrink(self.padding)
        .resolve(self.width, Length::Shrink, size)
        .expand(self.padding),
    )
  }

  fn update(
    &mut self,
    tree: &mut Tree,
    event: &Event,
    layout: Layout<'_>,
    cursor: mouse::Cursor,
    _renderer: &iced::Renderer,
    _clipboard: &mut dyn Clipboard,
    shell: &mut Shell<'_, Message>,
    _viewport: &Rectangle,
  ) {
    let state = tree.state.downcast_mut::<State>();
    match event {
      Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
      | Event::Touch(touch::Event::FingerPressed { .. }) => {
        if state.is_open {
          state.is_open = false;
          shell.capture_event();
        } else if cursor.is_over(layout.bounds()) {
          state.is_open = true;
          state.hovered_option = self
            .selected
            .as_ref()
            .and_then(|selected| {
              self
                .options
                .iter()
                .position(|option| &option.value == selected)
            })
            .filter(|&index| self.options[index].enabled);
          shell.capture_event();
        }
      },
      _ => {},
    }
    let is_hovered = cursor.is_over(layout.bounds());
    state.status = if state.is_open {
      pick_list::Status::Opened { is_hovered }
    } else if is_hovered {
      pick_list::Status::Hovered
    } else {
      pick_list::Status::Active
    };
  }

  fn mouse_interaction(
    &self,
    _tree: &Tree,
    layout: Layout<'_>,
    cursor: mouse::Cursor,
    _viewport: &Rectangle,
    _renderer: &iced::Renderer,
  ) -> mouse::Interaction {
    if cursor.is_over(layout.bounds()) {
      mouse::Interaction::Pointer
    } else {
      mouse::Interaction::default()
    }
  }

  fn draw(
    &self,
    tree: &Tree,
    renderer: &mut iced::Renderer,
    theme: &Theme,
    _style: &renderer::Style,
    layout: Layout<'_>,
    _cursor: mouse::Cursor,
    viewport: &Rectangle,
  ) {
    let state = tree.state.downcast_ref::<State>();
    let bounds = layout.bounds();
    let style = style::select(theme, state.status);
    renderer.fill_quad(
      renderer::Quad {
        bounds,
        border: style.border,
        ..renderer::Quad::default()
      },
      style.background,
    );

    let arrow_size = 14.0;
    renderer.fill_text(
      Text {
        content:     iced::Renderer::ARROW_DOWN_ICON.to_string(),
        size:        Pixels(arrow_size),
        line_height: text::LineHeight::default(),
        font:        iced::Renderer::ICON_FONT,
        bounds:      Size::new(bounds.width, arrow_size),
        align_x:     text::Alignment::Right,
        align_y:     alignment::Vertical::Center,
        shaping:     text::Shaping::Basic,
        wrapping:    text::Wrapping::default(),
      },
      Point::new(
        bounds.x + bounds.width - self.padding.right,
        bounds.center_y(),
      ),
      style.handle_color,
      *viewport,
    );

    let selected = self.selected.as_ref().map(|selected| {
      self
        .options
        .iter()
        .find(|option| &option.value == selected)
        .map_or_else(|| selected.to_string(), |option| option.label.clone())
    });
    let (label, color) = match selected.or_else(|| self.placeholder.clone()) {
      Some(label) => {
        let color = if self.selected.is_some() {
          style.text_color
        } else {
          style.placeholder_color
        };
        (label, color)
      },
      None => return,
    };
    let size = 14.0;
    renderer.fill_text(
      Text {
        content:     label,
        size:        Pixels(size),
        line_height: text::LineHeight::default(),
        font:        renderer.default_font(),
        bounds:      Size::new(
          bounds.width - self.padding.x(),
          f32::from(text::LineHeight::default().to_absolute(Pixels(size))),
        ),
        align_x:     text::Alignment::Default,
        align_y:     alignment::Vertical::Center,
        shaping:     text::Shaping::default(),
        wrapping:    text::Wrapping::default(),
      },
      Point::new(bounds.x + self.padding.left, bounds.center_y()),
      color,
      *viewport,
    );
  }

  fn overlay<'b>(
    &'b mut self,
    tree: &'b mut Tree,
    layout: Layout<'_>,
    _renderer: &iced::Renderer,
    viewport: &Rectangle,
    translation: Vector,
  ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
    let state = tree.state.downcast_mut::<State>();
    if !state.is_open {
      return None;
    }
    let bounds = layout.bounds();
    let on_select = &self.on_select;
    let list = Scrollable::new(OptionList {
      options:        &self.options,
      hovered_option: &mut state.hovered_option,
      on_selected:    Box::new(|option: &PickerOption<T>| {
        state.is_open = false;
        (on_select)(option.value.clone())
      }),
      padding:        self.padding,
    })
    .height(Length::Shrink);
    let mut menu = MenuOverlay {
      position: layout.position() + translation,
      viewport: *viewport,
      tree: &mut state.menu,
      list,
      width: bounds.width,
      target_height: bounds.height,
    };
    menu.sync();
    Some(overlay::Element::new(Box::new(menu)))
  }
}

impl<'a, T, Message> From<Picker<'a, T, Message>>
  for Element<'a, Message, Theme, iced::Renderer>
where
  T: Clone + PartialEq + ToString + 'a,
  Message: 'a,
{
  fn from(picker: Picker<'a, T, Message>) -> Self {
    Self::new(picker)
  }
}

type SelectHandler<'a, T, Message> =
  Box<dyn FnMut(&PickerOption<T>) -> Message + 'a>;

struct OptionList<'a, T, Message> {
  options:        &'a [PickerOption<T>],
  hovered_option: &'a mut Option<usize>,
  on_selected:    SelectHandler<'a, T, Message>,
  padding:        Padding,
}

impl<'a, T, Message> From<OptionList<'a, T, Message>>
  for Element<'a, Message, Theme, iced::Renderer>
where
  T: Clone + 'a,
  Message: 'a,
{
  fn from(list: OptionList<'a, T, Message>) -> Self {
    Self::new(list)
  }
}

impl<T, Message> Widget<Message, Theme, iced::Renderer>
  for OptionList<'_, T, Message>
where
  T: Clone,
{
  fn tag(&self) -> tree::Tag {
    tree::Tag::of::<ListState>()
  }

  fn state(&self) -> tree::State {
    tree::State::new(ListState { is_hovered: None })
  }

  fn size(&self) -> Size<Length> {
    Size {
      width:  Length::Fill,
      height: Length::Shrink,
    }
  }

  fn layout(
    &mut self,
    _tree: &mut Tree,
    _renderer: &iced::Renderer,
    limits: &layout::Limits,
  ) -> layout::Node {
    let height = (14.0 + self.padding.y()) * self.options.len() as f32;
    let size =
      limits.resolve(Length::Fill, Length::Shrink, Size::new(0.0, height));
    layout::Node::new(size)
  }

  fn update(
    &mut self,
    tree: &mut Tree,
    event: &Event,
    layout: Layout<'_>,
    cursor: mouse::Cursor,
    _renderer: &iced::Renderer,
    _clipboard: &mut dyn Clipboard,
    shell: &mut Shell<'_, Message>,
    _viewport: &Rectangle,
  ) {
    let option_height = 14.0 + self.padding.y();
    match event {
      Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
        if let Some(position) = cursor.position_in(layout.bounds()) {
          let index = (position.y / option_height) as usize;
          if let Some(option) = self.options.get(index)
            && option.enabled
          {
            *self.hovered_option = Some(index);
            shell.publish((self.on_selected)(option));
            shell.capture_event();
          }
        }
      },
      Event::Mouse(mouse::Event::CursorMoved { .. }) => {
        let hovered = cursor.position_in(layout.bounds()).and_then(|p| {
          let index = (p.y / option_height) as usize;
          self.options.get(index).filter(|o| o.enabled).map(|_| index)
        });
        if *self.hovered_option != hovered {
          *self.hovered_option = hovered;
          shell.request_redraw();
        }
      },
      Event::Touch(touch::Event::FingerPressed { .. }) => {
        if let Some(position) = cursor.position_in(layout.bounds()) {
          let index = (position.y / option_height) as usize;
          if let Some(option) = self.options.get(index)
            && option.enabled
          {
            shell.publish((self.on_selected)(option));
            shell.capture_event();
          }
        }
      },
      _ => {},
    }
    let state = tree.state.downcast_mut::<ListState>();
    let is_hovered = cursor.is_over(layout.bounds());
    if state.is_hovered != Some(is_hovered) {
      state.is_hovered = Some(is_hovered);
      shell.request_redraw();
    }
  }

  fn mouse_interaction(
    &self,
    _tree: &Tree,
    layout: Layout<'_>,
    cursor: mouse::Cursor,
    _viewport: &Rectangle,
    _renderer: &iced::Renderer,
  ) -> mouse::Interaction {
    let option_height = 14.0 + self.padding.y();
    let enabled = cursor.position_in(layout.bounds()).is_some_and(|p| {
      self
        .options
        .get((p.y / option_height) as usize)
        .is_some_and(|o| o.enabled)
    });
    if enabled {
      mouse::Interaction::Pointer
    } else {
      mouse::Interaction::default()
    }
  }

  fn draw(
    &self,
    _tree: &Tree,
    renderer: &mut iced::Renderer,
    theme: &Theme,
    _style: &renderer::Style,
    layout: Layout<'_>,
    _cursor: mouse::Cursor,
    viewport: &Rectangle,
  ) {
    let style = menu::default(theme);
    let bounds = layout.bounds();
    let option_height = 14.0 + self.padding.y();
    let offset = viewport.y - bounds.y;
    let len = self.options.len();
    let start = ((offset / option_height) as usize).min(len);
    let end = (((offset + viewport.height) / option_height).ceil() as usize)
      .clamp(start, len);
    let visible = &self.options[start..end];
    let disabled = Tone::Neutral.color(theme);

    for (i, option) in visible.iter().enumerate() {
      let i = start + i;
      let is_hovered = option.enabled && *self.hovered_option == Some(i);
      let rect = Rectangle {
        x:      bounds.x,
        y:      bounds.y + option_height * i as f32,
        width:  bounds.width,
        height: option_height,
      };
      if is_hovered {
        renderer.fill_quad(
          renderer::Quad {
            bounds: Rectangle {
              x: rect.x + style.border.width,
              width: style.border.width.mul_add(-2.0, rect.width),
              ..rect
            },
            border: border::rounded(style.border.radius),
            ..renderer::Quad::default()
          },
          style.selected_background,
        );
      }
      renderer.fill_text(
        Text {
          content:     option.label.clone(),
          bounds:      Size::new(f32::INFINITY, rect.height),
          size:        Pixels(14.0),
          line_height: text::LineHeight::default(),
          font:        renderer.default_font(),
          align_x:     text::Alignment::Default,
          align_y:     alignment::Vertical::Center,
          shaping:     text::Shaping::default(),
          wrapping:    text::Wrapping::default(),
        },
        Point::new(rect.x + self.padding.left, rect.center_y()),
        if !option.enabled {
          disabled
        } else if is_hovered {
          style.selected_text_color
        } else {
          style.text_color
        },
        *viewport,
      );
    }
  }
}

struct ListState {
  is_hovered: Option<bool>,
}

struct MenuOverlay<'a, Message> {
  position:      Point,
  viewport:      Rectangle,
  tree:          &'a mut Tree,
  list:          Scrollable<'a, Message, Theme, iced::Renderer>,
  width:         f32,
  target_height: f32,
}

impl<Message> MenuOverlay<'_, Message> {
  fn sync(&mut self) {
    self
      .tree
      .diff(&self.list as &dyn Widget<Message, Theme, iced::Renderer>);
  }
}

impl<Message> overlay::Overlay<Message, Theme, iced::Renderer>
  for MenuOverlay<'_, Message>
{
  fn layout(
    &mut self,
    renderer: &iced::Renderer,
    bounds: Size,
  ) -> layout::Node {
    let space_below = bounds.height - (self.position.y + self.target_height);
    let space_above = self.position.y;
    let limits = layout::Limits::new(
      Size::ZERO,
      Size::new(
        bounds.width - self.position.x,
        if space_below > space_above {
          space_below
        } else {
          space_above
        },
      ),
    )
    .width(self.width);
    let node = self.list.layout(self.tree, renderer, &limits);
    let size = node.size();
    node.move_to(if space_below > space_above {
      self.position + Vector::new(0.0, self.target_height)
    } else {
      self.position - Vector::new(0.0, size.height)
    })
  }

  fn update(
    &mut self,
    event: &Event,
    layout: Layout<'_>,
    cursor: mouse::Cursor,
    renderer: &iced::Renderer,
    clipboard: &mut dyn Clipboard,
    shell: &mut Shell<'_, Message>,
  ) {
    let bounds = layout.bounds();
    self.list.update(
      self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds,
    );
  }

  fn mouse_interaction(
    &self,
    layout: Layout<'_>,
    cursor: mouse::Cursor,
    renderer: &iced::Renderer,
  ) -> mouse::Interaction {
    self.list.mouse_interaction(
      self.tree,
      layout,
      cursor,
      &self.viewport,
      renderer,
    )
  }

  fn draw(
    &self,
    renderer: &mut iced::Renderer,
    theme: &Theme,
    defaults: &renderer::Style,
    layout: Layout<'_>,
    cursor: mouse::Cursor,
  ) {
    let bounds = layout.bounds();
    let style = menu::default(theme);
    renderer.fill_quad(
      renderer::Quad {
        bounds,
        border: style.border,
        shadow: style.shadow,
        ..renderer::Quad::default()
      },
      style.background,
    );
    self.list.draw(
      self.tree, renderer, theme, defaults, layout, cursor, &bounds,
    );
  }
}

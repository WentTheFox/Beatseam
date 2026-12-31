//! Text input for GPUI, adapted from Zed's `input` example at the pinned revision with accessibility attributes, a
//! change callback and a programmatic value setter. One line by default; [`TextInput::multiline`] wraps and scrolls.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable,
    GlobalElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, Rgba, Role, ScrollHandle,
    ShapedLine, SharedString, Style, TextRun, WrappedLine, UTF16Selection, UnderlineStyle, Window, actions, div, fill, hsla, point, prelude::*, px, relative, rgba, size,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    text_input,
    [
        Backspace, Delete, Left, Right, SelectLeft, SelectRight, SelectAll, Home, End, ShowCharacterPalette, Paste, Cut, Copy,
        Up, Down, SelectUp, SelectDown, Enter, Escape,
    ]
);

pub type ChangeHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// One line of the text as typed (it may wrap onto several rows), as last laid out.
struct Row {
    /// Byte offset of its first character in the content.
    start: usize,
    /// Distance from the top of the text.
    top: Pixels,
    line: WrappedLine,
}

/// Whether the line wraps just before this offset, which starts a row of its own.
fn starts_wrapped_row(line: &WrappedLine, index: usize) -> bool {
    line.wrap_boundaries().iter().any(|b| line.unwrapped_layout.runs[b.run_ix].glyphs[b.glyph_ix].index == index)
}

impl Row {
    /// Where an offset within this line is, from the top left of the whole text.
    fn position(&self, index: usize, row_height: Pixels) -> Point<Pixels> {
        let mut position = self.line.position_for_index(index, row_height).unwrap_or_default();
        // GPUI puts the offset a line wraps at on the end of the row above; the cursor belongs to the row below.
        if starts_wrapped_row(&self.line, index) {
            position = point(px(0.), position.y + row_height);
        }
        point(position.x, position.y + self.top)
    }
}

pub struct TextInput {
    multiline: bool,
    rows: Vec<Row>,
    row_height: Pixels,
    scroll: ScrollHandle,
    /// Set when the cursor moved, so the next layout scrolls it into view.
    reveal_cursor: bool,
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    text_color: Rgba,
    placeholder_color: Rgba,
    cursor_color: Rgba,
    on_change: Option<ChangeHandler>,
    aria_label: SharedString,
}

impl TextInput {
    pub fn new(placeholder: &str, cx: &mut Context<Self>) -> Self {
        Self {
            multiline: false,
            rows: Vec::new(),
            row_height: px(20.),
            scroll: ScrollHandle::new(),
            reveal_cursor: false,
            focus_handle: cx.focus_handle(),
            content: "".into(),
            placeholder: placeholder.to_string().into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            text_color: gpui::rgb(0x111111),
            placeholder_color: hsla(0., 0., 0.45, 0.55).into(),
            cursor_color: gpui::rgb(0x6181b8),
            on_change: None,
            aria_label: placeholder.to_string().into(),
        }
    }

    pub fn multiline(mut self) -> Self {
        self.multiline = true;
        self
    }

    /// The offset nearest a point measured from the top left of the multiline text.
    fn index_at(&self, position: Point<Pixels>) -> usize {
        let Some(row) = self.rows.iter().rev().find(|row| row.top <= position.y).or_else(|| self.rows.first()) else { return 0 };
        let local = point(position.x.max(px(0.)), (position.y - row.top).max(px(0.)));
        let index = row.line.closest_index_for_position(local, self.row_height).unwrap_or_else(|nearest| nearest);
        // The layout can be a frame behind the content.
        let mut index = (row.start + index).min(self.content.len());
        while !self.content.is_char_boundary(index) {
            index -= 1;
        }
        index
    }

    /// Where an offset is, measured from the top left of the multiline text.
    fn position_of(&self, index: usize) -> Point<Pixels> {
        let Some(row) = self.rows.iter().rev().find(|row| row.start <= index).or_else(|| self.rows.first()) else { return point(px(0.), px(0.)) };
        row.position(index - row.start, self.row_height)
    }

    /// The offset a row up or down from the cursor.
    fn vertical_target(&self, rows: f32) -> usize {
        let at = self.position_of(self.cursor_offset());
        let y = at.y + self.row_height * (rows + 0.5);
        if y < px(0.) {
            return 0;
        }
        if self.rows.last().is_some_and(|row| y > row.top + row.line.size(self.row_height).height) {
            return self.content.len();
        }
        self.index_at(point(at.x, y))
    }

    /// The start or end of the row the cursor is on.
    fn row_edge(&self, end: bool) -> usize {
        let y = self.position_of(self.cursor_offset()).y + self.row_height * 0.5;
        let index = self.index_at(point(if end { px(1_000_000.) } else { px(0.) }, y));
        // The end of a wrapped row is the start of the next one; stop before the space it wrapped at.
        let wrapped = self.rows.iter().rev().find(|row| row.start <= index).is_some_and(|row| starts_wrapped_row(&row.line, index - row.start));
        if end && wrapped { self.previous_boundary(index) } else { index }
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.vertical_target(-1.), window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.vertical_target(1.), window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.vertical_target(-1.), window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.vertical_target(1.), window, cx);
    }

    /// A new line, or for a single line input the surrounding dialog's confirmation.
    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            self.replace_text_in_range(None, "\n", window, cx);
        } else {
            cx.propagate();
        }
    }

    pub fn with_label(mut self, label: &str) -> Self {
        self.aria_label = label.to_string().into();
        self
    }

    pub fn set_colors(&mut self, text: Rgba, placeholder: Rgba, cursor: Rgba) {
        self.text_color = text;
        self.placeholder_color = placeholder;
        self.cursor_color = cursor;
    }

    pub fn set_on_change(&mut self, handler: ChangeHandler) {
        self.on_change = Some(handler);
    }

    pub fn value(&self) -> &str {
        &self.content
    }

    pub fn set_value(&mut self, value: &str, cx: &mut Context<Self>) {
        if self.content.as_ref() == value {
            return;
        }
        self.content = value.to_owned().into();
        // A whole file is read from the top, a name is edited from its end.
        let len = if self.multiline { 0 } else { self.content.len() };
        self.selected_range = len..len;
        self.selection_reversed = false;
        self.marked_range = None;
        cx.notify();
    }

    fn emit_change(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handler) = self.on_change.as_ref() {
            let handler = handler.clone();
            handler(&self.content, window, cx);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.multiline { self.row_edge(false) } else { 0 };
        self.move_to(to, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.multiline { self.row_edge(true) } else { self.content.len() };
        self.move_to(to, window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.is_selecting = true;
        window.request_virtual_keyboard();
        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), window, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn show_character_palette(&mut self, _: &ShowCharacterPalette, window: &mut Window, _cx: &mut Context<Self>) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = text.replace("\r\n", "\n");
            let text = if self.multiline { text } else { text.replace('\n', " ") };
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected_range.clone()].to_string()));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected_range.clone()].to_string()));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.reveal_cursor = true;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed { self.selected_range.start } else { self.selected_range.end }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        if self.multiline {
            return self.last_bounds.map_or(0, |bounds| self.index_at(point(position.x - bounds.left(), position.y - bounds.top())));
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref()) else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        line.closest_index_for_x(position.x - bounds.left())
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.reveal_cursor = true;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content.grapheme_indices(true).rev().find_map(|(idx, _)| (idx < offset).then_some(idx)).unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content.grapheme_indices(true).find_map(|(idx, _)| (idx > offset).then_some(idx)).unwrap_or(self.content.len())
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selected_range), reversed: self.selection_reversed })
    }

    fn set_selected_text_range(&mut self, range_utf16: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range_utf16: Option<Range<usize>>, new_text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        self.content = (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        self.reveal_cursor = true;
        window.notify_text_input_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        self.content = (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;

        window.notify_text_input_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if self.multiline {
            let range = self.range_from_utf16(&range_utf16);
            let (from, to) = (self.position_of(range.start), self.position_of(range.end));
            return Some(Bounds::from_corners(bounds.origin + from, bounds.origin + point(to.x, to.y + self.row_height)));
        }
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.content {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(bounds.left() + last_layout.x_for_index(range.start), bounds.top()),
            point(bounds.left() + last_layout.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx).into_iter().collect()
    }

    fn character_index_for_point(&mut self, point: gpui::Point<Pixels>, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&point)?;
        if self.multiline {
            return Some(self.offset_to_utf16(self.index_at(line_point)));
        }
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.content {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x);
        Some(self.offset_to_utf16(utf8_index))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
    /// The multiline layout, and its selected rows.
    rows: Vec<Row>,
    row_selection: Vec<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let input = self.input.read(cx);
        if input.multiline {
            // The height depends on where the lines wrap, so it is only known once the width is.
            let content = input.content.clone();
            let text_style = window.text_style();
            let line_height = window.line_height();
            let layout = window.request_measured_layout(style, move |known, available, window, _| {
                let width = known.width.or(match available.width {
                    gpui::AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                });
                let font_size = text_style.font_size.to_pixels(window.rem_size());
                let run = text_style.to_run(content.len());
                let lines = window.text_system().shape_text(content.clone(), font_size, &[run], width, None).unwrap_or_default();
                let height = lines.iter().fold(px(0.), |height, line| height + line.size(line_height).height);
                size(width.unwrap_or_default(), height.max(line_height))
            });
            return (layout, ());
        }
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.content.clone();
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            (input.placeholder.clone(), input.placeholder_color)
        } else {
            (content, input.text_color)
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked_range) = input.marked_range.as_ref() {
            vec![
                TextRun { len: marked_range.start, ..run.clone() },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle { color: Some(run.color), thickness: px(1.0), wavy: false }),
                    ..run.clone()
                },
                TextRun { len: display_text.len() - marked_range.end, ..run },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        if input.multiline {
            return self.prepaint_rows(bounds, display_text, font_size, runs, window, cx);
        }
        let line = window.text_system().shape_line(display_text, font_size, &runs, None);

        let cursor_pos = line.x_for_index(cursor);
        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(point(bounds.left() + cursor_pos, bounds.top()), size(px(2.), bounds.bottom() - bounds.top())),
                    input.cursor_color,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(bounds.left() + line.x_for_index(selected_range.start), bounds.top()),
                        point(bounds.left() + line.x_for_index(selected_range.end), bounds.bottom()),
                    ),
                    rgba(0x3311ff30),
                )),
                None,
            )
        };
        PrepaintState { line: Some(line), cursor, selection, rows: Vec::new(), row_selection: Vec::new() }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(&focus_handle, ElementInputHandler::new(bounds, self.input.clone()), cx);
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection)
        }
        for quad in prepaint.row_selection.drain(..) {
            window.paint_quad(quad)
        }
        let line = prepaint.line.take();
        if let Some(line) = &line {
            let _ = line.paint(bounds.origin, window.line_height(), gpui::TextAlign::Left, None, window, cx);
        }
        for row in &prepaint.rows {
            let origin = point(bounds.left(), bounds.top() + row.top);
            let _ = row.line.paint(origin, window.line_height(), gpui::TextAlign::Left, Some(bounds), window, cx);
        }

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        let rows = std::mem::take(&mut prepaint.rows);
        self.input.update(cx, |input, _cx| {
            if input.multiline {
                input.rows = rows;
                input.row_height = window.line_height();
            }
            input.last_layout = line;
            input.last_bounds = Some(bounds);
        });
    }
}

impl TextElement {
    fn prepaint_rows(
        &mut self,
        bounds: Bounds<Pixels>,
        text: SharedString,
        font_size: Pixels,
        runs: Vec<TextRun>,
        window: &mut Window,
        cx: &mut App,
    ) -> PrepaintState {
        let line_height = window.line_height();
        let lines = window.text_system().shape_text(text, font_size, &runs, Some(bounds.size.width), None).unwrap_or_default();
        let (mut start, mut top) = (0, px(0.));
        let rows: Vec<Row> = lines
            .into_iter()
            .map(|line| {
                let row = Row { start, top, line };
                start += row.line.len() + 1;
                top += row.line.size(line_height).height;
                row
            })
            .collect();

        let input = self.input.read(cx);
        // While empty the rows are the placeholder's, which the cursor does not move through.
        let position = |index: usize| {
            if input.content.is_empty() {
                return point(px(0.), px(0.));
            }
            let row = rows.iter().rev().find(|row| row.start <= index);
            row.map(|row| row.position(index - row.start, line_height)).unwrap_or_default()
        };
        let selected = input.selected_range.clone();
        let caret = position(input.cursor_offset());
        let mut cursor = None;
        let mut row_selection = Vec::new();
        if selected.is_empty() {
            cursor = Some(fill(Bounds::new(bounds.origin + caret, size(px(2.), line_height)), input.cursor_color));
        } else {
            let (from, to) = (position(selected.start), position(selected.end));
            let mut y = from.y;
            while y <= to.y {
                let left = if y == from.y { from.x } else { px(0.) };
                let right = if y == to.y { to.x } else { bounds.size.width };
                row_selection.push(fill(
                    Bounds::from_corners(bounds.origin + point(left, y), bounds.origin + point(right, y + line_height)),
                    rgba(0x3311ff30),
                ));
                y += line_height;
            }
        }
        if input.reveal_cursor {
            let scroll = input.scroll.clone();
            let height = scroll.bounds().size.height;
            let offset = scroll.offset();
            if height > px(0.) {
                let y = if caret.y + offset.y < px(0.) {
                    -caret.y
                } else if caret.y + line_height + offset.y > height {
                    height - caret.y - line_height
                } else {
                    offset.y
                };
                if y != offset.y {
                    scroll.set_offset(point(offset.x, y));
                    window.request_animation_frame();
                }
            }
            self.input.update(cx, |input, _| input.reveal_cursor = false);
        }
        PrepaintState { line: None, cursor, selection: None, rows, row_selection }
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = TextElement { input: cx.entity() };
        div()
            .id("text-input")
            .role(if self.multiline { Role::MultilineTextInput } else { Role::TextInput })
            .aria_label(self.aria_label.clone())
            .aria_placeholder(self.placeholder.clone())
            .aria_value(self.content.clone())
            .flex()
            .key_context("TextInput")
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::show_character_palette))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::enter))
            .when(self.multiline, |d| {
                d.on_action(cx.listener(Self::up))
                    .on_action(cx.listener(Self::down))
                    .on_action(cx.listener(Self::select_up))
                    .on_action(cx.listener(Self::select_down))
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .size_full()
            .line_height(px(20.))
            .text_size(px(15.))
            .text_color(self.text_color)
            .map(|d| {
                if self.multiline {
                    d.child(div().id("text-scroll").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(text))
                } else {
                    d.items_center().child(div().h(px(20.)).w_full().child(text))
                }
            })
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

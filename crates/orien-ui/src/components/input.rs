use crate::{Icon, Theme};
use gpui::{
    App, AppContext, Bounds, ClipboardItem, ContentMask, Context, Element, ElementId, Entity,
    FocusHandle, Focusable, GlobalElementId, Hitbox, InspectorElementId, InteractiveElement,
    IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, Pixels, Point, Render, SharedString, Style, Styled, TextAlign, TextRun, Window,
    div, fill, px, size,
};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

type ChangeCallback = Box<dyn Fn(&str, &mut Window, &mut App) + 'static>;
type SubmitCallback = Box<dyn Fn(&str, &mut Window, &mut App) + 'static>;

const MAX_UNDO_HISTORY: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
struct InputSnapshot {
    value: String,
    anchor: usize,
    cursor: usize,
}

#[derive(Default)]
struct ViewportShared {
    scroll_x: Pixels,
    selecting: bool,
    last_bounds: Option<Bounds<Pixels>>,
    last_shaped: Option<gpui::ShapedLine>,
    display_to_value: Vec<usize>,
}

pub struct TextInput {
    pub focus_handle: FocusHandle,
    value: String,
    anchor: usize,
    cursor: usize,
    placeholder: SharedString,
    leading_icon: Option<Icon>,
    masked: bool,
    undo_stack: Vec<InputSnapshot>,
    redo_stack: Vec<InputSnapshot>,
    viewport: Rc<RefCell<ViewportShared>>,
    on_change: Option<ChangeCallback>,
    on_submit: Option<SubmitCallback>,
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>, placeholder: impl Into<SharedString>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            value: String::new(),
            anchor: 0,
            cursor: 0,
            placeholder: placeholder.into(),
            leading_icon: None,
            masked: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            viewport: Rc::new(RefCell::new(ViewportShared::default())),
            on_change: None,
            on_submit: None,
        }
    }

    pub fn set_leading_icon(&mut self, icon: Option<Icon>) {
        self.leading_icon = icon;
    }

    pub fn set_masked(&mut self, masked: bool) {
        self.masked = masked;
    }

    pub fn on_change(mut self, cb: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(cb));
        self
    }

    pub fn on_submit(mut self, cb: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Box::new(cb));
        self
    }

    pub fn text(&self) -> &str {
        &self.value
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.value = text.into();
        self.cursor = self.value.len();
        self.anchor = self.cursor;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.viewport.borrow_mut().scroll_x = px(0.0);
        cx.notify();
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.value.is_empty() {
            self.push_undo();
        }
        self.value.clear();
        self.cursor = 0;
        self.anchor = 0;
        self.viewport.borrow_mut().scroll_x = px(0.0);
        if let Some(ref cb) = self.on_change {
            let val = self.value.clone();
            cb(&val, window, cx);
        }
        cx.notify();
    }

    fn selected_range(&self) -> Range<usize> {
        let a = self.anchor.min(self.value.len());
        let b = self.cursor.min(self.value.len());
        a.min(b)..a.max(b)
    }

    fn has_selection(&self) -> bool {
        self.anchor != self.cursor
    }

    fn push_undo(&mut self) {
        let snap = InputSnapshot {
            value: self.value.clone(),
            anchor: self.anchor,
            cursor: self.cursor,
        };
        if self.undo_stack.last() == Some(&snap) {
            return;
        }
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
        self.redo_stack.clear();
    }

    fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(InputSnapshot {
            value: self.value.clone(),
            anchor: self.anchor,
            cursor: self.cursor,
        });
        let changed = prev.value != self.value;
        self.value = prev.value;
        self.anchor = prev.anchor.min(self.value.len());
        self.cursor = prev.cursor.min(self.value.len());
        changed
    }

    fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(InputSnapshot {
            value: self.value.clone(),
            anchor: self.anchor,
            cursor: self.cursor,
        });
        let changed = next.value != self.value;
        self.value = next.value;
        self.anchor = next.anchor.min(self.value.len());
        self.cursor = next.cursor.min(self.value.len());
        changed
    }

    fn replace_range_with(&mut self, range: Range<usize>, insert: &str) {
        self.push_undo();
        self.value.replace_range(range.clone(), insert);
        let new_pos = range.start + insert.len();
        self.cursor = new_pos;
        self.anchor = new_pos;
    }

    fn insert_text(&mut self, text: &str) {
        let range = if self.has_selection() {
            self.selected_range()
        } else {
            self.cursor..self.cursor
        };
        self.replace_range_with(range, text);
    }

    fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.value.len();
    }

    fn move_cursor(&mut self, pos: usize, extend_selection: bool) {
        self.cursor = pos.min(self.value.len());
        if !extend_selection {
            self.anchor = self.cursor;
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = ev.keystroke.modifiers;
        let ctrl = mods.control || mods.platform;
        let shift = mods.shift;
        let mut changed = false;

        if matches!(
            key,
            "escape" | "f11" | "up" | "down" | "pageup" | "pagedown" | "tab"
        ) {
            return;
        }

        if ctrl {
            match key {
                "a" => self.select_all(),
                "c" => {
                    if !self.masked && self.has_selection() {
                        let text = self.value[self.selected_range()].to_string();
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                }
                "x" => {
                    if self.has_selection() {
                        let range = self.selected_range();
                        if !self.masked {
                            let text = self.value[range.clone()].to_string();
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }
                        self.replace_range_with(range, "");
                        changed = true;
                    }
                }
                "v" => {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(paste) = item.text()
                    {
                        let clean: String =
                            paste.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                        if !clean.is_empty() || self.has_selection() {
                            self.insert_text(&clean);
                            changed = true;
                        }
                    }
                }
                "u" => {
                    if !self.value.is_empty() {
                        self.replace_range_with(0..self.value.len(), "");
                        changed = true;
                    }
                }
                "z" if shift => {
                    changed = self.redo();
                }
                "z" => {
                    changed = self.undo();
                }
                "y" => {
                    changed = self.redo();
                }
                "backspace" => {
                    if self.has_selection() {
                        self.replace_range_with(self.selected_range(), "");
                        changed = true;
                    } else if self.cursor > 0 {
                        let prev = prev_word_boundary(&self.value, self.cursor);
                        self.replace_range_with(prev..self.cursor, "");
                        changed = true;
                    }
                }
                "delete" => {
                    if self.has_selection() {
                        self.replace_range_with(self.selected_range(), "");
                        changed = true;
                    } else if self.cursor < self.value.len() {
                        let next = next_word_boundary(&self.value, self.cursor);
                        self.replace_range_with(self.cursor..next, "");
                        changed = true;
                    }
                }
                "left" => {
                    let target = prev_word_boundary(&self.value, self.cursor);
                    self.move_cursor(target, shift);
                }
                "right" => {
                    let target = next_word_boundary(&self.value, self.cursor);
                    self.move_cursor(target, shift);
                }
                "home" => self.move_cursor(0, shift),
                "end" => self.move_cursor(self.value.len(), shift),
                _ => return,
            }
        } else {
            match key {
                "backspace" => {
                    if self.has_selection() {
                        self.replace_range_with(self.selected_range(), "");
                        changed = true;
                    } else if self.cursor > 0 {
                        let prev = prev_char_boundary(&self.value, self.cursor);
                        self.replace_range_with(prev..self.cursor, "");
                        changed = true;
                    }
                }
                "delete" => {
                    if self.has_selection() {
                        self.replace_range_with(self.selected_range(), "");
                        changed = true;
                    } else if self.cursor < self.value.len() {
                        let next = next_char_boundary(&self.value, self.cursor);
                        self.replace_range_with(self.cursor..next, "");
                        changed = true;
                    }
                }
                "left" => {
                    if !shift && self.has_selection() {
                        let start = self.selected_range().start;
                        self.move_cursor(start, false);
                    } else {
                        let target = prev_char_boundary(&self.value, self.cursor);
                        self.move_cursor(target, shift);
                    }
                }
                "right" => {
                    if !shift && self.has_selection() {
                        let end = self.selected_range().end;
                        self.move_cursor(end, false);
                    } else {
                        let target = next_char_boundary(&self.value, self.cursor);
                        self.move_cursor(target, shift);
                    }
                }
                "home" => self.move_cursor(0, shift),
                "end" => self.move_cursor(self.value.len(), shift),
                "enter" => {
                    if let Some(ref cb) = self.on_submit {
                        let val = self.value.clone();
                        cb(&val, window, cx);
                    } else {
                        return;
                    }
                }
                _ => {
                    if !mods.alt {
                        let fallback_space = (key == "space").then_some(" ");
                        let ch_opt = ev
                            .keystroke
                            .key_char
                            .as_deref()
                            .filter(|s| !s.chars().any(char::is_control))
                            .or(fallback_space);
                        if let Some(ch) = ch_opt {
                            self.insert_text(ch);
                            changed = true;
                        }
                    }
                }
            }
        }

        if changed && let Some(ref cb) = self.on_change {
            let val = self.value.clone();
            cb(&val, window, cx);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn index_for_mouse_x(&self, mouse_x: Pixels) -> usize {
        let vp = self.viewport.borrow();
        let Some(bounds) = vp.last_bounds else {
            return self.value.len();
        };
        let Some(ref shaped) = vp.last_shaped else {
            return 0;
        };
        let local_x = (mouse_x - bounds.origin.x + vp.scroll_x).max(px(0.0));
        let display_idx = shaped.closest_index_for_x(local_x);
        if self.masked {
            vp.display_to_value
                .get(display_idx)
                .copied()
                .unwrap_or(self.value.len())
        } else {
            display_idx.min(self.value.len())
        }
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        let focused = self.focus_handle.is_focused(window);
        let border = if focused {
            theme.border_strong
        } else {
            theme.border_subtle
        };

        let (display_text, display_anchor, display_cursor, display_to_value) = if self.masked {
            let mut out = String::new();
            let mut map = Vec::new();
            let mut disp_anchor = 0usize;
            let mut disp_cursor = 0usize;
            for (byte_idx, _) in self.value.char_indices() {
                if byte_idx == self.anchor {
                    disp_anchor = out.len();
                }
                if byte_idx == self.cursor {
                    disp_cursor = out.len();
                }
                out.push('•');
                while map.len() <= out.len() {
                    map.push(byte_idx);
                }
            }
            if self.anchor >= self.value.len() {
                disp_anchor = out.len();
            }
            if self.cursor >= self.value.len() {
                disp_cursor = out.len();
            }
            if map.len() <= out.len() {
                map.resize(out.len() + 1, self.value.len());
            }
            (out, disp_anchor, disp_cursor, map)
        } else {
            (
                self.value.clone(),
                self.anchor.min(self.value.len()),
                self.cursor.min(self.value.len()),
                Vec::new(),
            )
        };

        let entity = cx.entity().clone();
        let entity_move = entity.clone();
        let entity_up = entity.clone();

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.focus_handle.focus(window, cx);
                    let idx = this.index_for_mouse_x(ev.position.x);
                    if ev.click_count >= 3 {
                        this.select_all();
                        this.viewport.borrow_mut().selecting = false;
                    } else if ev.click_count == 2 {
                        let (start, end) = word_range_at(&this.value, idx);
                        this.anchor = start;
                        this.cursor = end;
                        this.viewport.borrow_mut().selecting = false;
                    } else {
                        let extend = ev.modifiers.shift;
                        this.move_cursor(idx, extend);
                        this.viewport.borrow_mut().selecting = true;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_move(move |ev: &MouseMoveEvent, _win, cx| {
                if ev.pressed_button == Some(MouseButton::Left) {
                    entity_move.update(cx, |this, cx| {
                        if this.viewport.borrow().selecting {
                            let idx = this.index_for_mouse_x(ev.position.x);
                            this.move_cursor(idx, true);
                            cx.notify();
                        }
                    });
                }
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                entity_up.update(cx, |this, _| {
                    this.viewport.borrow_mut().selecting = false;
                });
            })
            .w_full()
            .h(px(32.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .bg(theme.surface_recessed)
            .border_1()
            .border_color(border)
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_text()
            .overflow_hidden()
            .when_some(self.leading_icon, |el, icon| {
                el.child(icon.svg(14.0, theme.text_muted))
            })
            .child(TextInputViewport {
                id: ("text-input-vp", cx.entity_id().as_u64() as usize).into(),
                display_text,
                placeholder: self.placeholder.clone(),
                anchor: display_anchor,
                cursor: display_cursor,
                focused,
                display_to_value,
                shared: Rc::clone(&self.viewport),
            })
    }
}

struct TextInputViewport {
    id: ElementId,
    display_text: String,
    placeholder: SharedString,
    anchor: usize,
    cursor: usize,
    focused: bool,
    display_to_value: Vec<usize>,
    shared: Rc<RefCell<ViewportShared>>,
}

impl Element for TextInputViewport {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = px(20.0).into();
        style.flex_grow = 1.0;
        style.flex_shrink = 1.0;
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme = Theme::get(cx).clone();
        let font_size = px(13.0);
        let line_height = px(18.0);
        let text_style = window.text_style();
        let font = text_style.font();

        let is_empty = self.display_text.is_empty();
        let (render_str, color) = if is_empty {
            (self.placeholder.to_string(), theme.text_muted)
        } else {
            (self.display_text.clone(), theme.text_primary)
        };

        let run = TextRun {
            len: render_str.len(),
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = window
            .text_system()
            .shape_line(render_str.into(), font_size, &[run], None);

        let caret_x = if is_empty {
            px(0.0)
        } else {
            shaped.x_for_index(self.cursor)
        };

        let mut scroll_x = self.shared.borrow().scroll_x;
        let view_w = (bounds.size.width - px(2.0)).max(px(1.0));
        if is_empty || shaped.width <= view_w {
            scroll_x = px(0.0);
        } else {
            if caret_x - scroll_x > view_w {
                scroll_x = caret_x - view_w;
            }
            if caret_x < scroll_x {
                scroll_x = caret_x;
            }
            scroll_x = scroll_x.min((shaped.width - view_w).max(px(0.0)));
        }

        {
            let mut st = self.shared.borrow_mut();
            st.scroll_x = scroll_x;
            st.last_bounds = Some(bounds);
            st.display_to_value = std::mem::take(&mut self.display_to_value);
            st.last_shaped = if is_empty { None } else { Some(shaped.clone()) };
        }

        let origin_y = bounds.origin.y + (bounds.size.height - line_height) * 0.5;
        let text_origin = Point::new(bounds.origin.x - scroll_x, origin_y);

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if !is_empty && self.focused && self.anchor != self.cursor {
                let sel_start = self.anchor.min(self.cursor);
                let sel_end = self.anchor.max(self.cursor);
                let x1 = shaped.x_for_index(sel_start);
                let x2 = shaped.x_for_index(sel_end);
                let sel_bounds = Bounds::new(
                    Point::new(bounds.origin.x + x1 - scroll_x, bounds.origin.y + px(1.0)),
                    size((x2 - x1).max(px(2.0)), bounds.size.height - px(2.0)),
                );
                window.paint_quad(fill(sel_bounds, theme.accent_primary.opacity(0.28)));
            }

            let _ = shaped.paint(text_origin, line_height, TextAlign::Left, None, window, cx);

            if self.focused {
                let cx_pos = bounds.origin.x + caret_x - scroll_x;
                let caret_bounds = Bounds::new(
                    Point::new(cx_pos, bounds.origin.y + px(2.0)),
                    size(px(1.5), bounds.size.height - px(4.0)),
                );
                window.paint_quad(fill(caret_bounds, theme.text_primary));
            }
        });
    }
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    if idx == 0 {
        return 0;
    }
    s[..idx.min(s.len())]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    s[idx..]
        .char_indices()
        .nth(1)
        .map(|(i, _)| idx + i)
        .unwrap_or(s.len())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn prev_word_boundary(s: &str, idx: usize) -> usize {
    let mut pos = idx.min(s.len());
    if pos == 0 {
        return 0;
    }
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        let ch = s[prev..pos].chars().next().unwrap();
        if !ch.is_whitespace() {
            break;
        }
        pos = prev;
    }
    if pos == 0 {
        return 0;
    }
    let first_prev = prev_char_boundary(s, pos);
    let first_is_word = s[first_prev..pos].chars().next().is_some_and(is_word_char);
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        let ch = s[prev..pos].chars().next().unwrap();
        if ch.is_whitespace() || is_word_char(ch) != first_is_word {
            break;
        }
        pos = prev;
    }
    pos
}

fn next_word_boundary(s: &str, idx: usize) -> usize {
    let mut pos = idx.min(s.len());
    let len = s.len();
    if pos >= len {
        return len;
    }
    let first_is_word = s[pos..].chars().next().is_some_and(is_word_char);
    let first_is_ws = s[pos..].chars().next().is_some_and(char::is_whitespace);
    if !first_is_ws {
        while pos < len {
            let ch = s[pos..].chars().next().unwrap();
            if ch.is_whitespace() || is_word_char(ch) != first_is_word {
                break;
            }
            pos = next_char_boundary(s, pos);
        }
    }
    while pos < len {
        let ch = s[pos..].chars().next().unwrap();
        if !ch.is_whitespace() {
            break;
        }
        pos = next_char_boundary(s, pos);
    }
    pos
}

fn word_range_at(s: &str, idx: usize) -> (usize, usize) {
    if s.is_empty() {
        return (0, 0);
    }
    let mut pos = idx.min(s.len());
    if pos == s.len() {
        pos = prev_char_boundary(s, pos);
    }
    let ch = s[pos..].chars().next().unwrap();
    let target_word = is_word_char(ch);
    let target_ws = ch.is_whitespace();

    let mut start = pos;
    while start > 0 {
        let prev = prev_char_boundary(s, start);
        let c = s[prev..start].chars().next().unwrap();
        if target_ws {
            if !c.is_whitespace() {
                break;
            }
        } else if c.is_whitespace() || is_word_char(c) != target_word {
            break;
        }
        start = prev;
    }

    let mut end = next_char_boundary(s, pos);
    while end < s.len() {
        let c = s[end..].chars().next().unwrap();
        if target_ws {
            if !c.is_whitespace() {
                break;
            }
        } else if c.is_whitespace() || is_word_char(c) != target_word {
            break;
        }
        end = next_char_boundary(s, end);
    }

    (start, end)
}

trait WhenExt: Sized {
    fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        if let Some(v) = opt { f(self, v) } else { self }
    }
}

impl<T> WhenExt for T {}

pub fn create_text_input(cx: &mut App, placeholder: impl Into<SharedString>) -> Entity<TextInput> {
    let placeholder = placeholder.into();
    cx.new(|cx| TextInput::new(cx, placeholder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_boundaries_and_ranges_handle_punctuation_and_utf8() {
        let s = "hello, world café!";
        assert_eq!(prev_word_boundary(s, s.len()), 18);
        assert_eq!(prev_word_boundary(s, 18), 13);
        assert_eq!(prev_word_boundary(s, 13), 7);
        assert_eq!(prev_word_boundary(s, 7), 5);
        assert_eq!(prev_word_boundary(s, 5), 0);

        assert_eq!(next_word_boundary(s, 0), 5);
        assert_eq!(next_word_boundary(s, 5), 7);
        assert_eq!(next_word_boundary(s, 7), 13);
        assert_eq!(next_word_boundary(s, 13), 18);
        assert_eq!(next_word_boundary(s, 18), s.len());

        let (ws, we) = word_range_at(s, 14);
        assert_eq!(&s[ws..we], "café");
    }
}

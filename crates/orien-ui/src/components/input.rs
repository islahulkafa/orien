use crate::{Icon, Theme};
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, SharedString, Styled, Window, div, px,
};

type ChangeCallback = Box<dyn Fn(&str, &mut Window, &mut App) + 'static>;
type SubmitCallback = Box<dyn Fn(&str, &mut Window, &mut App) + 'static>;

pub struct TextInput {
    pub focus_handle: FocusHandle,
    value: String,
    cursor: usize,
    placeholder: SharedString,
    leading_icon: Option<Icon>,
    masked: bool,
    on_change: Option<ChangeCallback>,
    on_submit: Option<SubmitCallback>,
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>, placeholder: impl Into<SharedString>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            value: String::new(),
            cursor: 0,
            placeholder: placeholder.into(),
            leading_icon: None,
            masked: false,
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
        cx.notify();
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.value.clear();
        self.cursor = 0;
        if let Some(ref cb) = self.on_change {
            let val = self.value.clone();
            cb(&val, window, cx);
        }
        cx.notify();
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = ev.keystroke.modifiers;
        let mut changed = false;

        if key == "escape" || key == "f11" {
            return;
        }
        if (mods.control || mods.platform) && !matches!(key, "v" | "u" | "a" | "c" | "x") {
            return;
        }

        if (mods.control || mods.platform) && key == "v" {
            if let Some(item) = cx.read_from_clipboard()
                && let Some(paste) = item.text()
            {
                let clean: String = paste.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                self.value.insert_str(self.cursor, &clean);
                self.cursor += clean.len();
                changed = true;
            }
        } else if (mods.control || mods.platform) && key == "u" {
            self.value.clear();
            self.cursor = 0;
            changed = true;
        } else {
            match key {
                "backspace" => {
                    if self.cursor > 0 {
                        let prev = self.value[..self.cursor]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        self.value.drain(prev..self.cursor);
                        self.cursor = prev;
                        changed = true;
                    }
                }
                "delete" => {
                    if self.cursor < self.value.len() {
                        let next = self.value[self.cursor..]
                            .char_indices()
                            .nth(1)
                            .map(|(i, _)| self.cursor + i)
                            .unwrap_or(self.value.len());
                        self.value.drain(self.cursor..next);
                        changed = true;
                    }
                }
                "left" => {
                    if self.cursor > 0 {
                        self.cursor = self.value[..self.cursor]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                    }
                }
                "right" => {
                    if self.cursor < self.value.len() {
                        self.cursor = self.value[self.cursor..]
                            .char_indices()
                            .nth(1)
                            .map(|(i, _)| self.cursor + i)
                            .unwrap_or(self.value.len());
                    }
                }
                "home" => self.cursor = 0,
                "end" => self.cursor = self.value.len(),
                "enter" => {
                    if let Some(ref cb) = self.on_submit {
                        let val = self.value.clone();
                        cb(&val, window, cx);
                    }
                }
                _ => {
                    if !mods.control
                        && !mods.alt
                        && !mods.platform
                        && let Some(ref ch) = ev.keystroke.key_char
                        && !ch.chars().any(char::is_control)
                    {
                        self.value.insert_str(self.cursor, ch);
                        self.cursor += ch.len();
                        changed = true;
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

        let (before, after) = if self.masked {
            (
                "•".repeat(self.value[..self.cursor].chars().count()),
                "•".repeat(self.value[self.cursor..].chars().count()),
            )
        } else {
            (
                self.value[..self.cursor].to_string(),
                self.value[self.cursor..].to_string(),
            )
        };

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.focus_handle.focus(window, cx);
                }),
            )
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
            .text_sm()
            .text_color(theme.text_primary)
            .overflow_hidden()
            .when_some(self.leading_icon, |el, icon| {
                el.child(icon.svg(14.0, theme.text_muted))
            })
            .child(if self.value.is_empty() && !focused {
                div()
                    .text_color(theme.text_muted)
                    .child(self.placeholder.clone())
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .child(before)
                    .when(focused, |el| {
                        el.child(div().w(px(1.5)).h(px(15.0)).bg(theme.text_primary))
                    })
                    .child(after)
                    .into_any_element()
            })
    }
}

trait WhenExt: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }

    fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self {
        if let Some(v) = opt { f(self, v) } else { self }
    }
}

impl<T> WhenExt for T {}

pub fn create_text_input(cx: &mut App, placeholder: impl Into<SharedString>) -> Entity<TextInput> {
    let placeholder = placeholder.into();
    cx.new(|cx| TextInput::new(cx, placeholder))
}

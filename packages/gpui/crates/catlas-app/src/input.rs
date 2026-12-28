//! A single-line editor. The browser's IME, selection and composition offsets
//! are UTF-16, so only convert to a Rust String for painting and committing.
use super::*;
use gpui::{Bounds, EntityInputHandler, KeyDownEvent, Pixels, Point, UTF16Selection};
use std::ops::Range;
type Submit = Box<dyn FnOnce(&mut Catlas, String, &mut Context<Catlas>)>;
pub struct Input {
    pub title: String,
    pub text: Vec<u16>,
    pub selection: Range<usize>,
    pub composing: Option<Range<usize>>,
    submit: Submit,
}
impl Input {
    fn clamp(&self, r: Range<usize>) -> Range<usize> {
        let n = self.text.len();
        let start = r.start.min(n);
        start..r.end.clamp(start, n)
    }
    fn replace(&mut self, r: Option<Range<usize>>, value: &str) -> Range<usize> {
        let marked = self.composing.take();
        let range = self.clamp(r.or(marked).unwrap_or_else(|| self.selection.clone()));
        let text = value.replace(['\r', '\n'], " ");
        let end = range.start + text.encode_utf16().count();
        self.text.splice(range.clone(), text.encode_utf16());
        self.selection = end..end;
        range.start..end
    }
}
impl Catlas {
    pub fn ask(
        &mut self,
        title: impl Into<String>,
        text: &str,
        submit: impl FnOnce(&mut Catlas, String, &mut Context<Self>) + 'static,
    ) {
        let text: Vec<u16> = text.encode_utf16().collect();
        self.input = Some(Input {
            title: title.into(),
            selection: 0..text.len(),
            text,
            composing: None,
            submit: Box::new(submit),
        })
    }
    pub fn submit(&mut self, cx: &mut Context<Self>) {
        if let Some(input) = self.input.take() {
            (input.submit)(self, String::from_utf16_lossy(&input.text), cx)
        }
        cx.notify()
    }
    pub fn input_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.input.as_mut() else {
            return;
        };
        if input.composing.is_some() {
            return;
        }
        let mods = e.keystroke.modifiers;
        let r = input.selection.clone();
        let n = input.text.len();
        let left = r.start.saturating_sub(
            if r.start >= 2 && (0xdc00..=0xdfff).contains(&input.text[r.start - 1]) {
                2
            } else {
                1
            },
        );
        let right = (r.end
            + if r.end < n && (0xd800..=0xdbff).contains(&input.text[r.end]) {
                2
            } else {
                1
            })
        .min(n);
        match e.keystroke.key.as_str() {
            "enter" => {
                w.prevent_default();
                cx.stop_propagation();
                self.submit(cx);
                return;
            }
            "escape" => self.input = None,
            "a" if mods.platform || mods.control => input.selection = 0..n,
            "home" => input.selection = 0..0,
            "end" => input.selection = n..n,
            "left" => {
                let p = if r.is_empty() { left } else { r.start };
                input.selection = p..p
            }
            "right" => {
                let p = if r.is_empty() { right } else { r.end };
                input.selection = p..p
            }
            "backspace" => {
                input.replace(Some(if r.is_empty() { left..r.end } else { r }), "");
            }
            "delete" => {
                input.replace(Some(if r.is_empty() { r.start..right } else { r }), "");
            }
            _ => return,
        }
        w.notify_text_input_changed(&self.shared.focus);
        w.prevent_default();
        cx.stop_propagation();
        cx.notify()
    }
}
impl EntityInputHandler for Catlas {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let input = self.input.as_ref()?;
        let r = input.clamp(r);
        *actual = Some(r.clone());
        Some(String::from_utf16_lossy(&input.text[r]))
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.input.as_ref()?.selection.clone(),
            reversed: false,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = &mut self.input {
            input.selection = input.clamp(r);
            w.notify_text_selection_changed(&self.shared.focus);
            cx.notify()
        }
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.input.as_ref()?.text.len())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.input.as_ref()?.composing.clone()
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = &mut self.input {
            input.composing = None;
            w.notify_text_input_changed(&self.shared.focus);
            cx.notify()
        }
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(input) = &mut self.input {
            input.replace(r, text);
            w.notify_text_input_changed(&self.shared.focus);
            cx.notify()
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(input) = &mut self.input {
            let inserted = input.replace(r, text);
            if let Some(s) = selection {
                input.selection = input.clamp(
                    inserted.start + s.start.min(inserted.len())
                        ..inserted.start + s.end.min(inserted.len()),
                )
            }
            input.composing = (!inserted.is_empty()).then_some(inserted);
            w.notify_text_input_changed(&self.shared.focus);
            cx.notify()
        }
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.input.as_ref()?.selection.end)
    }
}

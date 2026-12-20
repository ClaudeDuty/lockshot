//! Editing a text annotation while it is typed: `cosmic-text`'s own editor, on a buffer
//! shaped exactly as the renderer draws the text, so the caret and the selection sit on the
//! letters whatever the font, weight or alignment.
//!
//! On top of it: selecting with the keys (the anchor stays while Shift is held), whole words,
//! the clipboard's text, an undo history of the typing (a run of typed characters is one step),
//! and the input method's composition, shown at the caret but never part of the history.

use cosmic_text::{Action, Change, Cursor, Edit, Editor, Motion, Selection};
use lockshot_core::shape::TextFormat;

use crate::text::{TextRenderer, metrics};

/// Where a key moves the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    /// The start and end of the line.
    Home,
    End,
    /// The previous and next word.
    WordLeft,
    WordRight,
    /// The start and end of the whole text.
    Start,
    Finish,
}

impl Move {
    fn motion(self) -> Motion {
        match self {
            Move::Left => Motion::Left,
            Move::Right => Motion::Right,
            Move::Up => Motion::Up,
            Move::Down => Motion::Down,
            Move::Home => Motion::Home,
            Move::End => Motion::End,
            Move::WordLeft => Motion::LeftWord,
            Move::WordRight => Motion::RightWord,
            Move::Start => Motion::BufferStart,
            Move::Finish => Motion::BufferEnd,
        }
    }

    /// Whether the move goes back, so a selection collapses to its start.
    fn backwards(self) -> bool {
        matches!(
            self,
            Move::Left | Move::Up | Move::Home | Move::WordLeft | Move::Start
        )
    }
}

/// A box, relative to the text's top-left corner: x, y, width, height.
pub type TextBox = (f32, f32, f32, f32);

pub struct TextEdit {
    editor: Editor<'static>,
    format: TextFormat,
    /// Where the input method's composition sits in the buffer, while there is one.
    composing: Option<(Cursor, Cursor)>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// The last step was typed characters: the next typed ones join it.
    typing: bool,
}

impl std::fmt::Debug for TextEdit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TextEdit")
            .field("text", &self.text())
            .finish_non_exhaustive()
    }
}

impl TextEdit {
    /// Starts editing `text`, shaped as `format` says, with the caret at its end.
    pub fn new(text: &str, format: &TextFormat, renderer: &mut TextRenderer) -> Self {
        let buffer = renderer.shaped(text, format);
        let mut edit = Self {
            editor: Editor::new(buffer),
            format: format.clone(),
            composing: None,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: false,
        };
        edit.editor.set_cursor(edit.end());
        edit
    }

    /// The text as shown, the composition included.
    pub fn text(&self) -> String {
        self.editor.with_buffer(|buffer| {
            buffer
                .lines
                .iter()
                .map(|line| line.text())
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    /// The text's look changed (a property, the size): shape it again.
    pub fn set_format(&mut self, format: &TextFormat, renderer: &mut TextRenderer) {
        self.format = format.clone();
        self.reshape(renderer);
    }

    /// Types `text` over the selection. With `typing`, it joins the characters typed just
    /// before as one step to undo; a paste is a step of its own.
    pub fn insert(&mut self, text: &str, typing: bool, renderer: &mut TextRenderer) {
        // Control characters (from Ctrl shortcuts, Tab, Esc) never become text.
        let clean: String = text
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect();
        if clean.is_empty() {
            return;
        }
        let typing = typing && !clean.contains('\n');
        self.step(typing, renderer, |editor, _| {
            editor.insert_string(&clean, None)
        });
    }

    /// Backspace: the selection, or the character (or with `word`, the word) before the caret.
    pub fn backspace(&mut self, word: bool, renderer: &mut TextRenderer) {
        self.erase(word, Motion::LeftWord, Action::Backspace, renderer);
    }

    /// Delete: the selection, or the character (or with `word`, the word) after the caret.
    pub fn delete(&mut self, word: bool, renderer: &mut TextRenderer) {
        self.erase(word, Motion::RightWord, Action::Delete, renderer);
    }

    fn erase(&mut self, word: bool, motion: Motion, action: Action, renderer: &mut TextRenderer) {
        self.step(false, renderer, |editor, fonts| {
            if editor.delete_selection() {
                return;
            }
            if word {
                editor.set_selection(Selection::Normal(editor.cursor()));
                editor.action(fonts, Action::Motion(motion));
                editor.delete_selection();
            } else {
                editor.action(fonts, action);
            }
        });
    }

    /// Moves the caret; with `select`, the selection stretches from where it started. Without,
    /// a selection collapses to its start or end instead, as text boxes do.
    pub fn go(&mut self, to: Move, select: bool, renderer: &mut TextRenderer) {
        self.drop_composition(renderer);
        self.typing = false;
        let bounds = self.editor.selection_bounds();
        if select {
            if self.editor.selection() == Selection::None {
                self.editor
                    .set_selection(Selection::Normal(self.editor.cursor()));
            }
        } else if let Some((start, end)) = bounds {
            self.editor.set_selection(Selection::None);
            if matches!(to, Move::Left | Move::Right) {
                self.editor
                    .set_cursor(if to.backwards() { start } else { end });
                return;
            }
        }
        self.editor
            .action(renderer.fonts(), Action::Motion(to.motion()));
        // A selection back where it started is none.
        if self.editor.selection() == Selection::Normal(self.editor.cursor()) {
            self.editor.set_selection(Selection::None);
        }
    }

    /// Ctrl+A.
    pub fn select_all(&mut self, renderer: &mut TextRenderer) {
        self.drop_composition(renderer);
        self.typing = false;
        let end = self.end();
        if end != Cursor::new(0, 0) {
            self.editor
                .set_selection(Selection::Normal(Cursor::new(0, 0)));
        }
        self.editor.set_cursor(end);
    }

    /// The selected text, for Ctrl+C.
    pub fn selected(&self) -> Option<String> {
        self.editor.copy_selection().filter(|text| !text.is_empty())
    }

    /// Ctrl+X: the selected text, now removed.
    pub fn cut(&mut self, renderer: &mut TextRenderer) -> Option<String> {
        let text = self.selected()?;
        self.step(false, renderer, |editor, _| {
            editor.delete_selection();
        });
        Some(text)
    }

    /// A press of the mouse at (`x`, `y`) from the text's top-left corner: one click places the
    /// caret, two select a word, three select everything.
    pub fn click(&mut self, x: f32, y: f32, clicks: u8, renderer: &mut TextRenderer) {
        self.drop_composition(renderer);
        self.typing = false;
        let (x, y) = (x.round() as i32, y.round() as i32);
        match clicks {
            0 | 1 => self.editor.action(renderer.fonts(), Action::Click { x, y }),
            2 => self
                .editor
                .action(renderer.fonts(), Action::DoubleClick { x, y }),
            _ => self.select_all(renderer),
        }
    }

    /// The mouse moved with its button held, from a click inside the text.
    pub fn drag(&mut self, x: f32, y: f32, renderer: &mut TextRenderer) {
        let (x, y) = (x.round() as i32, y.round() as i32);
        self.editor.action(renderer.fonts(), Action::Drag { x, y });
    }

    /// Shows the input method's `composition` at the caret, in place of the previous one;
    /// empty removes it. It never enters the history.
    pub fn set_composition(&mut self, composition: &str, renderer: &mut TextRenderer) {
        self.drop_composition(renderer);
        if !composition.is_empty() {
            self.editor.delete_selection();
            let start = self.editor.cursor();
            let end = self.editor.insert_at(start, composition, None);
            self.editor.set_cursor(end);
            self.composing = Some((start, end));
        }
        self.reshape(renderer);
    }

    /// Ctrl+Z while typing: one step of the typing back. `false` when there is none.
    pub fn undo(&mut self, renderer: &mut TextRenderer) -> bool {
        self.drop_composition(renderer);
        let Some(change) = self.undo.pop() else {
            return false;
        };
        let mut reverse = change.clone();
        reverse.reverse();
        self.editor.set_selection(Selection::None);
        self.editor.apply_change(&reverse);
        self.redo.push(change);
        self.typing = false;
        self.reshape(renderer);
        true
    }

    /// Ctrl+Y or Ctrl+Shift+Z while typing: the step undone last, again.
    pub fn redo(&mut self, renderer: &mut TextRenderer) -> bool {
        self.drop_composition(renderer);
        let Some(change) = self.redo.pop() else {
            return false;
        };
        self.editor.set_selection(Selection::None);
        self.editor.apply_change(&change);
        self.undo.push(change);
        self.typing = false;
        self.reshape(renderer);
        true
    }

    /// Where the caret is drawn, from the text's top-left corner: x, top, height. `None` while
    /// something is selected (the selection shows instead) or before any layout.
    pub fn caret(&self) -> Option<(f32, f32, f32)> {
        if self.editor.selection_bounds().is_some() {
            return None;
        }
        let (x, y) = self.editor.cursor_position()?;
        Some((x as f32, y as f32, metrics(&self.format).line_height))
    }

    /// The selection's boxes, from the text's top-left corner: one for each line it covers, or
    /// more where left-to-right and right-to-left text mix. A selected line break widens its
    /// line a little, so an empty line can be seen selected.
    pub fn selection(&self) -> Vec<TextBox> {
        let Some((start, end)) = self.editor.selection_bounds() else {
            return Vec::new();
        };
        let line_break = (self.format.size * 0.3).max(2.0);
        self.editor.with_buffer(|buffer| {
            buffer
                .layout_runs()
                // `highlight` only looks at the columns, which mean nothing on other lines: it
                // would take those outside the selection as wholly selected.
                .filter(|run| (start.line..=end.line).contains(&run.line_i))
                .flat_map(|run| {
                    let (top, height) = (run.line_top, run.line_height);
                    let mut boxes: Vec<TextBox> = run
                        .highlight(start, end)
                        .map(|(x, width)| (x, top, width, height))
                        .collect();
                    if run.line_i < end.line {
                        let letters_end = run.glyphs.iter().map(|g| g.x + g.w).fold(0.0, f32::max);
                        match boxes.last_mut() {
                            // One box, not two side by side: rounded to pixels, they would
                            // overlap in a darker stripe.
                            Some((x, _, width, _)) if *x + *width >= letters_end - 0.5 => {
                                *width += line_break;
                            }
                            _ => boxes.push((letters_end, top, line_break, height)),
                        }
                    }
                    boxes
                })
                .collect()
        })
    }

    /// Runs an edit as one step of the history (or, with `typing`, as part of the last one if
    /// that was typing too), then shapes the text again.
    fn step(
        &mut self,
        typing: bool,
        renderer: &mut TextRenderer,
        edit: impl FnOnce(&mut Editor<'static>, &mut cosmic_text::FontSystem),
    ) {
        self.drop_composition(renderer);
        self.editor.start_change();
        edit(&mut self.editor, renderer.fonts());
        let change = self.editor.finish_change();
        if let Some(change) = change.filter(|change| !change.items.is_empty()) {
            self.redo.clear();
            match self.undo.last_mut() {
                Some(last) if typing && self.typing => last.items.extend(change.items),
                _ => self.undo.push(change),
            }
        }
        self.typing = typing;
        self.reshape(renderer);
    }

    fn drop_composition(&mut self, renderer: &mut TextRenderer) {
        if let Some((start, end)) = self.composing.take() {
            self.editor.delete_range(start, end);
            self.editor.set_cursor(start);
            self.reshape(renderer);
        }
    }

    fn reshape(&mut self, renderer: &mut TextRenderer) {
        let format = &self.format;
        self.editor
            .with_buffer_mut(|buffer| renderer.reshape(buffer, format));
    }

    /// The cursor at the very end of the text.
    fn end(&self) -> Cursor {
        self.editor.with_buffer(|buffer| {
            let line = buffer.lines.len().saturating_sub(1);
            let index = buffer.lines.get(line).map_or(0, |line| line.text().len());
            Cursor::new(line, index)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editing(text: &str) -> (TextEdit, TextRenderer) {
        let mut renderer = TextRenderer::new();
        let edit = TextEdit::new(text, &TextFormat::sized(20.0), &mut renderer);
        (edit, renderer)
    }

    #[test]
    fn types_and_erases_characters_and_words() {
        let (mut edit, mut r) = editing("");
        for c in "hello big world".chars() {
            edit.insert(&c.to_string(), true, &mut r);
        }
        assert_eq!(edit.text(), "hello big world");
        edit.backspace(true, &mut r);
        assert_eq!(edit.text(), "hello big ");
        edit.backspace(false, &mut r);
        assert_eq!(edit.text(), "hello big");
        edit.go(Move::Start, false, &mut r);
        edit.delete(true, &mut r);
        assert_eq!(edit.text(), " big");
        // Control characters never become text; line breaks do.
        edit.insert("\u{1}\t", true, &mut r);
        edit.insert("\n", true, &mut r);
        assert_eq!(edit.text(), "\n big");
    }

    #[test]
    fn shift_selects_and_typing_replaces_the_selection() {
        let (mut edit, mut r) = editing("one two");
        edit.go(Move::WordLeft, true, &mut r);
        assert_eq!(edit.selected().as_deref(), Some("two"));
        assert!(edit.caret().is_none(), "the selection shows instead");
        assert_eq!(edit.selection().len(), 1);
        edit.insert("three", false, &mut r);
        assert_eq!(edit.text(), "one three");
        // An arrow without Shift collapses a selection to its edge.
        edit.go(Move::Home, true, &mut r);
        edit.go(Move::Right, false, &mut r);
        assert_eq!(edit.selected(), None);
        edit.insert("!", true, &mut r);
        assert_eq!(edit.text(), "one three!");
    }

    #[test]
    fn select_all_cut_and_paste() {
        let (mut edit, mut r) = editing("first\nsecond");
        edit.select_all(&mut r);
        assert_eq!(edit.selected().as_deref(), Some("first\nsecond"));
        assert_eq!(edit.selection().len(), 2, "a box for each line");
        let cut = edit.cut(&mut r);
        assert_eq!(cut.as_deref(), Some("first\nsecond"));
        assert_eq!(edit.text(), "");
        edit.insert("pasted\ntext", false, &mut r);
        assert_eq!(edit.text(), "pasted\ntext");
    }

    /// The line each box of the selection is on, with the box.
    fn boxes(edit: &TextEdit) -> Vec<(usize, TextBox)> {
        let height = metrics(&edit.format).line_height;
        let line = |top: f32| (top / height).round() as usize;
        let boxes = edit.selection().into_iter();
        boxes.map(|found| (line(found.1), found)).collect()
    }

    #[test]
    fn only_the_lines_of_the_selection_show_it() {
        let (mut edit, mut r) = editing("first line\nsecond line\nthird line\nfourth line");
        let lines = |edit: &TextEdit| boxes(edit).iter().map(|(i, _)| *i).collect::<Vec<_>>();
        edit.go(Move::WordLeft, true, &mut r);
        assert_eq!(edit.selected().as_deref(), Some("line"));
        assert_eq!(lines(&edit), [3], "the last line");
        edit.go(Move::Start, false, &mut r);
        edit.go(Move::WordRight, true, &mut r);
        assert_eq!(lines(&edit), [0], "the first line");
        edit.go(Move::Start, false, &mut r);
        edit.go(Move::Down, false, &mut r);
        edit.go(Move::Down, true, &mut r);
        assert_eq!(edit.selected().as_deref(), Some("second line\n"));
        assert_eq!(lines(&edit), [1], "up to the start of the third");
        edit.go(Move::End, true, &mut r);
        assert_eq!(lines(&edit), [1, 2], "two lines in the middle");
    }

    #[test]
    fn a_selected_line_break_widens_its_line() {
        use lockshot_core::shape::TextAlign;
        for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            let mut r = TextRenderer::new();
            let format = TextFormat {
                align,
                ..TextFormat::sized(20.0)
            };
            let mut edit = TextEdit::new("short\n\na longer line", &format, &mut r);
            edit.go(Move::Start, false, &mut r);
            edit.go(Move::End, true, &mut r);
            let (_, (x, _, letters, _)) = boxes(&edit)[0];
            edit.select_all(&mut r);
            let all = boxes(&edit);
            assert_eq!(all.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1, 2]);
            assert_eq!(all[0].1.0, x);
            assert!(all[0].1.2 > letters, "{align:?}");
            assert!(all[1].1.2 > 0.0, "an empty line can be seen selected");
            // Only the line break selected: its box starts where the letters end.
            edit.go(Move::Start, false, &mut r);
            edit.go(Move::End, false, &mut r);
            edit.go(Move::Right, true, &mut r);
            let alone = boxes(&edit);
            assert_eq!(alone.len(), 1);
            assert!((alone[0].1.0 - (x + letters)).abs() < 0.01, "{align:?}");
        }
    }

    #[test]
    fn up_and_down_move_between_lines() {
        let (mut edit, mut r) = editing("abc\ndef");
        let (_, bottom, _) = edit.caret().unwrap();
        edit.go(Move::Up, false, &mut r);
        let (_, top, _) = edit.caret().unwrap();
        assert!(top < bottom);
        edit.go(Move::Down, true, &mut r);
        assert_eq!(edit.selected().as_deref(), Some("\ndef"));
    }

    #[test]
    fn undo_steps_through_the_typing() {
        let (mut edit, mut r) = editing("");
        for c in "abc".chars() {
            edit.insert(&c.to_string(), true, &mut r);
        }
        edit.insert(" pasted", false, &mut r);
        edit.backspace(false, &mut r);
        assert_eq!(edit.text(), "abc paste");
        assert!(edit.undo(&mut r));
        assert_eq!(edit.text(), "abc pasted");
        assert!(edit.undo(&mut r));
        assert_eq!(edit.text(), "abc", "a paste is its own step");
        assert!(edit.undo(&mut r));
        assert_eq!(edit.text(), "", "typed characters are one step");
        assert!(!edit.undo(&mut r));
        assert!(edit.redo(&mut r));
        assert_eq!(edit.text(), "abc");
        // Typing again forgets what could be redone.
        edit.insert("x", true, &mut r);
        assert!(!edit.redo(&mut r));
    }

    #[test]
    fn the_mouse_places_the_caret_and_selects() {
        let (mut edit, mut r) = editing("alpha beta");
        // A click at the far left puts the caret at the start.
        edit.click(0.0, 5.0, 1, &mut r);
        edit.insert(">", true, &mut r);
        assert_eq!(edit.text(), ">alpha beta");
        // A double click selects a word; a drag selects from the click.
        let (end_x, _, _) = edit.caret().unwrap();
        edit.go(Move::Finish, false, &mut r);
        let (finish_x, _, _) = edit.caret().unwrap();
        edit.click(finish_x - 5.0, 5.0, 2, &mut r);
        assert_eq!(edit.selected().as_deref(), Some("beta"));
        edit.click(end_x, 5.0, 1, &mut r);
        edit.drag(finish_x + 20.0, 5.0, &mut r);
        assert_eq!(edit.selected().as_deref(), Some("alpha beta"));
        edit.click(5.0, 5.0, 3, &mut r);
        assert_eq!(edit.selected().as_deref(), Some(">alpha beta"));
    }

    #[test]
    fn the_composition_shows_but_never_lands_in_the_history() {
        let (mut edit, mut r) = editing("a");
        edit.set_composition("ka", &mut r);
        assert_eq!(edit.text(), "aka");
        edit.set_composition("か", &mut r);
        assert_eq!(edit.text(), "aか");
        edit.set_composition("", &mut r);
        edit.insert("か", true, &mut r);
        assert_eq!(edit.text(), "aか");
        assert!(edit.undo(&mut r));
        assert_eq!(edit.text(), "a");
    }

    #[test]
    fn the_caret_follows_the_alignment() {
        let mut r = TextRenderer::new();
        let at = |align, r: &mut TextRenderer| {
            let format = TextFormat {
                align,
                ..TextFormat::sized(20.0)
            };
            let mut edit = TextEdit::new("WWWWWW\ni", &format, r);
            edit.go(Move::Home, false, r);
            edit.caret().unwrap().0
        };
        use lockshot_core::shape::TextAlign;
        let left = at(TextAlign::Left, &mut r);
        let right = at(TextAlign::Right, &mut r);
        assert!(right > left + 20.0, "{left} {right}");
    }
}

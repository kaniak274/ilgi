use anyhow::Result;
use crossterm::event::{self, Event};
use ratatui::DefaultTerminal;
use unicode_width::UnicodeWidthChar;

use crate::diff::FileDiff;
use crate::highlight::{HighlightedFile, Highlighter};
use crate::keys::{Action, Mapper, Motion};
use crate::ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Files,
    Old,
    New,
}

impl Focus {
    fn next(self) -> Self {
        match self {
            Focus::Files => Focus::Old,
            Focus::Old => Focus::New,
            Focus::New => Focus::Files,
        }
    }

    fn prev(self) -> Self {
        match self {
            Focus::Files => Focus::New,
            Focus::Old => Focus::Files,
            Focus::New => Focus::Old,
        }
    }

    fn is_diff(self) -> bool {
        matches!(self, Focus::Old | Focus::New)
    }
}

pub struct App {
    pub files: Vec<FileDiff>,
    pub highlights: Vec<HighlightedFile>,
    pub selected: usize,
    pub focus: Focus,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub scroll_y: usize,
    pub scroll_x: usize,
    pub file_scroll: usize,
    pub files_height: u16,
    pub diff_height: u16,
    pub diff_width: u16,
    mapper: Mapper,
}

impl App {
    pub fn new(files: Vec<FileDiff>) -> Self {
        let highlighter = Highlighter::new();
        let highlights = files
            .iter()
            .map(|file| highlighter.highlight(file))
            .collect();
        let mut app = Self {
            files,
            highlights,
            selected: 0,
            focus: Focus::Files,
            cursor_row: 0,
            cursor_col: 0,
            scroll_y: 0,
            scroll_x: 0,
            file_scroll: 0,
            files_height: 10,
            diff_height: 20,
            diff_width: 40,
            mapper: Mapper::default(),
        };
        app.clamp_cursor();
        app
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        self.event_loop(terminal)
    }

    fn event_loop(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        loop {
            terminal.draw(|frame| ui::render(frame, self))?;
            let event = event::read()?;
            if matches!(event, Event::Resize(_, _)) {
                continue;
            }
            if let Some(action) = self.mapper.handle_event(&event) {
                if matches!(action, Action::Quit) {
                    break;
                }
                self.apply(action);
            }
        }
        Ok(())
    }

    pub fn current_file(&self) -> Option<&FileDiff> {
        self.files.get(self.selected)
    }

    pub fn current_highlight(&self) -> Option<&HighlightedFile> {
        self.highlights.get(self.selected)
    }

    fn row_count(&self) -> usize {
        self.current_file()
            .map(|f| f.rows.len().max(1))
            .unwrap_or(1)
    }

    fn current_line_text(&self) -> &str {
        let Some(file) = self.current_file() else {
            return "";
        };
        let Some(row) = file.rows.get(self.cursor_row) else {
            return "";
        };
        match self.focus {
            Focus::Old => row.old_text(),
            Focus::New => row.new_text(),
            Focus::Files => "",
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Quit => {}
            Action::NextPane => self.focus = self.focus.next(),
            Action::PrevPane => self.focus = self.focus.prev(),
            Action::Move { motion, count } => self.apply_motion(motion, count),
        }
        self.clamp_cursor();
        self.ensure_visible();
    }

    fn apply_motion(&mut self, motion: Motion, count: Option<u32>) {
        if self.focus == Focus::Files {
            self.move_files(motion, count);
            return;
        }
        self.move_diff(motion, count);
    }

    fn move_files(&mut self, motion: Motion, count: Option<u32>) {
        if self.files.is_empty() {
            return;
        }
        let last = self.files.len() - 1;
        let n = count.unwrap_or(1).max(1) as usize;
        let page = self.files_height.max(1) as usize;
        let next = match motion {
            Motion::Up | Motion::WordBack | Motion::HunkPrev => self.selected.saturating_sub(n),
            Motion::Down | Motion::WordFwd | Motion::WordEnd | Motion::HunkNext => {
                (self.selected + n).min(last)
            }
            Motion::Top => count
                .map(|c| (c.max(1) as usize - 1).min(last))
                .unwrap_or(0),
            Motion::Bottom => count
                .map(|c| (c.max(1) as usize - 1).min(last))
                .unwrap_or(last),
            Motion::LineStart | Motion::FirstNonBlank => 0,
            Motion::LineEnd => last,
            Motion::PageUp | Motion::HalfPageUp => {
                let step = if matches!(motion, Motion::HalfPageUp) {
                    (page / 2).max(1)
                } else {
                    page.saturating_sub(1).max(1)
                };
                self.selected.saturating_sub(step * n)
            }
            Motion::PageDown | Motion::HalfPageDown => {
                let step = if matches!(motion, Motion::HalfPageDown) {
                    (page / 2).max(1)
                } else {
                    page.saturating_sub(1).max(1)
                };
                (self.selected + step * n).min(last)
            }
            Motion::Left | Motion::Right => self.selected,
        };
        if next != self.selected {
            self.selected = next;
            self.reset_diff_cursor();
        }
    }

    fn move_diff(&mut self, motion: Motion, count: Option<u32>) {
        let last_row = self.row_count().saturating_sub(1);
        let n = count.unwrap_or(1).max(1) as usize;
        let page = self.diff_height.max(1) as usize;
        match motion {
            Motion::Up => self.cursor_row = self.cursor_row.saturating_sub(n),
            Motion::Down => self.cursor_row = (self.cursor_row + n).min(last_row),
            Motion::Left => self.cursor_col = self.cursor_col.saturating_sub(n),
            Motion::Right => {
                let max = self.current_line_text().chars().count().saturating_sub(1);
                self.cursor_col = (self.cursor_col + n).min(max);
            }
            Motion::Top => {
                self.cursor_row = count
                    .map(|c| (c.max(1) as usize - 1).min(last_row))
                    .unwrap_or(0);
                self.cursor_col = 0;
            }
            Motion::Bottom => {
                self.cursor_row = count
                    .map(|c| (c.max(1) as usize - 1).min(last_row))
                    .unwrap_or(last_row);
                self.cursor_col = 0;
            }
            Motion::LineStart => self.cursor_col = 0,
            Motion::FirstNonBlank => {
                self.cursor_col = first_non_blank(self.current_line_text());
            }
            Motion::LineEnd => {
                self.cursor_col = self.current_line_text().chars().count().saturating_sub(1);
            }
            Motion::PageUp | Motion::HalfPageUp => {
                let step = if matches!(motion, Motion::HalfPageUp) {
                    (page / 2).max(1)
                } else {
                    page.saturating_sub(1).max(1)
                };
                self.cursor_row = self.cursor_row.saturating_sub(step * n);
            }
            Motion::PageDown | Motion::HalfPageDown => {
                let step = if matches!(motion, Motion::HalfPageDown) {
                    (page / 2).max(1)
                } else {
                    page.saturating_sub(1).max(1)
                };
                self.cursor_row = (self.cursor_row + step * n).min(last_row);
            }
            Motion::WordFwd => self.word_fwd(n),
            Motion::WordBack => self.word_back(n),
            Motion::WordEnd => self.word_end(n),
            Motion::HunkPrev => self.jump_hunk(false, n),
            Motion::HunkNext => self.jump_hunk(true, n),
        }
    }

    fn jump_hunk(&mut self, forward: bool, count: usize) {
        let Some(file) = self.current_file() else {
            return;
        };
        let mut row = self.cursor_row;
        for _ in 0..count {
            if forward {
                let next = (row + 1..file.rows.len()).find(|&i| file.is_hunk_header(i));
                if let Some(next) = next {
                    row = next;
                } else {
                    break;
                }
            } else {
                let prev = (0..row).rev().find(|&i| file.is_hunk_header(i));
                if let Some(prev) = prev {
                    row = prev;
                } else {
                    break;
                }
            }
        }
        self.cursor_row = row;
        self.cursor_col = 0;
    }

    fn word_fwd(&mut self, count: usize) {
        for _ in 0..count {
            let text = self.current_line_text().to_string();
            if let Some(col) = word_fwd(&text, self.cursor_col) {
                self.cursor_col = col;
            } else {
                let last = self.row_count().saturating_sub(1);
                if self.cursor_row < last {
                    self.cursor_row += 1;
                    self.cursor_col = 0;
                }
            }
        }
    }

    fn word_back(&mut self, count: usize) {
        for _ in 0..count {
            let text = self.current_line_text().to_string();
            if let Some(col) = word_back(&text, self.cursor_col) {
                self.cursor_col = col;
            } else if self.cursor_row > 0 {
                self.cursor_row -= 1;
                let prev = self.current_line_text().to_string();
                self.cursor_col = prev.chars().count().saturating_sub(1);
            }
        }
    }

    fn word_end(&mut self, count: usize) {
        for _ in 0..count {
            let text = self.current_line_text().to_string();
            if let Some(col) = word_end(&text, self.cursor_col) {
                self.cursor_col = col;
            } else {
                let last = self.row_count().saturating_sub(1);
                if self.cursor_row < last {
                    self.cursor_row += 1;
                    let next = self.current_line_text().to_string();
                    self.cursor_col = word_end(&next, 0).unwrap_or(0);
                }
            }
        }
    }

    fn reset_diff_cursor(&mut self) {
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.scroll_y = 0;
        self.scroll_x = 0;
    }

    fn clamp_cursor(&mut self) {
        if self.files.is_empty() {
            self.selected = 0;
            self.cursor_row = 0;
            self.cursor_col = 0;
            return;
        }
        self.selected = self.selected.min(self.files.len() - 1);
        let last_row = self.row_count().saturating_sub(1);
        self.cursor_row = self.cursor_row.min(last_row);
        let max_col = self.current_line_text().chars().count().saturating_sub(1);
        if self.focus.is_diff() {
            self.cursor_col = self.cursor_col.min(max_col);
        }
    }

    fn ensure_visible(&mut self) {
        let files_h = self.files_height.max(1) as usize;
        if self.selected < self.file_scroll {
            self.file_scroll = self.selected;
        } else if self.selected >= self.file_scroll + files_h {
            self.file_scroll = self.selected + 1 - files_h;
        }

        let diff_h = self.diff_height.max(1) as usize;
        if self.cursor_row < self.scroll_y {
            self.scroll_y = self.cursor_row;
        } else if self.cursor_row >= self.scroll_y + diff_h {
            self.scroll_y = self.cursor_row + 1 - diff_h;
        }

        let width = self.diff_width.max(1) as usize;
        let col_width = display_col(self.current_line_text(), self.cursor_col);
        if col_width < self.scroll_x {
            self.scroll_x = col_width;
        } else if col_width >= self.scroll_x + width {
            self.scroll_x = col_width + 1 - width;
        }
    }
}

fn first_non_blank(text: &str) -> usize {
    text.chars().position(|c| !c.is_whitespace()).unwrap_or(0)
}

fn display_col(text: &str, char_idx: usize) -> usize {
    text.chars()
        .take(char_idx)
        .map(|c| c.width().unwrap_or(0))
        .sum()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Blank,
    Word,
    Punct,
}

fn char_class(c: char) -> CharClass {
    if c.is_whitespace() {
        CharClass::Blank
    } else if c.is_alphanumeric() || c == '_' {
        CharClass::Word
    } else {
        CharClass::Punct
    }
}

fn word_fwd(text: &str, col: usize) -> Option<usize> {
    let cs: Vec<char> = text.chars().collect();
    if cs.is_empty() {
        return None;
    }
    let mut i = col.min(cs.len().saturating_sub(1));
    if i < cs.len() {
        let start = char_class(cs[i]);
        if start != CharClass::Blank {
            while i < cs.len() && char_class(cs[i]) == start {
                i += 1;
            }
        }
    }
    while i < cs.len() && char_class(cs[i]) == CharClass::Blank {
        i += 1;
    }
    if i < cs.len() { Some(i) } else { None }
}

fn word_back(text: &str, col: usize) -> Option<usize> {
    let cs: Vec<char> = text.chars().collect();
    if cs.is_empty() || col == 0 {
        return None;
    }
    let mut i = col.min(cs.len()).saturating_sub(1);
    while i > 0 && char_class(cs[i]) == CharClass::Blank {
        i -= 1;
    }
    let start = char_class(cs[i]);
    while i > 0 && char_class(cs[i - 1]) == start {
        i -= 1;
    }
    Some(i)
}

fn word_end(text: &str, col: usize) -> Option<usize> {
    let cs: Vec<char> = text.chars().collect();
    if cs.is_empty() {
        return None;
    }
    let mut i = col.min(cs.len().saturating_sub(1));
    if i + 1 < cs.len() {
        i += 1;
    } else {
        return None;
    }
    while i < cs.len() && char_class(cs[i]) == CharClass::Blank {
        i += 1;
    }
    if i >= cs.len() {
        return None;
    }
    let start = char_class(cs[i]);
    while i + 1 < cs.len() && char_class(cs[i + 1]) == start {
        i += 1;
    }
    Some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_motions_skip_punctuation_and_spaces() {
        let text = "hello, world";
        assert_eq!(word_fwd(text, 0), Some(5));
        assert_eq!(word_fwd(text, 5), Some(7));
        assert_eq!(word_back(text, 7), Some(5));
        assert_eq!(word_end(text, 0), Some(4));
    }
}

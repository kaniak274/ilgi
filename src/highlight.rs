use ratatui::style::{Color, Modifier, Style};
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};

use crate::diff::{DiffRow, FileDiff};

const DELETE_BG: Color = Color::Rgb(72, 28, 32);
const INSERT_BG: Color = Color::Rgb(28, 56, 36);
const HEADER_FG: Color = Color::Rgb(122, 162, 247);

pub struct Highlighter {
    syntax_set: SyntaxSet,
    theme: Theme,
}

#[derive(Debug, Clone)]
pub struct HighlightedFile {
    pub old_lines: Vec<Vec<(Style, String)>>,
    pub new_lines: Vec<Vec<(Style, String)>>,
}

impl Highlighter {
    pub fn new() -> Self {
        let mut themes = ThemeSet::load_defaults();
        let theme = themes
            .themes
            .remove("base16-ocean.dark")
            .unwrap_or_else(|| ThemeSet::load_defaults().themes["base16-ocean.dark"].clone());
        Self {
            syntax_set: SyntaxSet::load_defaults_newlines(),
            theme,
        }
    }

    pub fn highlight(&self, file: &FileDiff) -> HighlightedFile {
        if file.binary {
            let msg = vec![(
                Style::default().fg(Color::DarkGray),
                "Binary file".to_string(),
            )];
            return HighlightedFile {
                old_lines: vec![msg.clone()],
                new_lines: vec![msg],
            };
        }

        let syntax = self.syntax_for(&file.path);
        let mut old_h = HighlightLines::new(syntax, &self.theme);
        let mut new_h = HighlightLines::new(syntax, &self.theme);
        let mut old_lines = Vec::with_capacity(file.rows.len());
        let mut new_lines = Vec::with_capacity(file.rows.len());

        for row in &file.rows {
            match row {
                DiffRow::HunkHeader { text } => {
                    let spans = vec![(Style::default().fg(HEADER_FG), text.clone())];
                    old_lines.push(spans.clone());
                    new_lines.push(spans);
                }
                DiffRow::Context { text, .. } => {
                    old_lines.push(self.highlight_line(&mut old_h, text, None));
                    new_lines.push(self.highlight_line(&mut new_h, text, None));
                }
                DiffRow::Delete { text, .. } => {
                    old_lines.push(self.highlight_line(&mut old_h, text, Some(DELETE_BG)));
                    new_lines.push(Vec::new());
                }
                DiffRow::Insert { text, .. } => {
                    old_lines.push(Vec::new());
                    new_lines.push(self.highlight_line(&mut new_h, text, Some(INSERT_BG)));
                }
            }
        }

        HighlightedFile {
            old_lines,
            new_lines,
        }
    }

    fn syntax_for(&self, path: &str) -> &SyntaxReference {
        let ext = std::path::Path::new(path)
            .extension()
            .and_then(|s| s.to_str());
        ext.and_then(|ext| self.syntax_set.find_syntax_by_extension(ext))
            .or_else(|| self.syntax_set.find_syntax_by_path(path))
            .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text())
    }

    fn highlight_line(
        &self,
        highlighter: &mut HighlightLines<'_>,
        text: &str,
        bg: Option<Color>,
    ) -> Vec<(Style, String)> {
        let mut line = text.to_owned();
        line.push('\n');
        let ranges = highlighter
            .highlight_line(&line, &self.syntax_set)
            .unwrap_or_default();
        ranges
            .into_iter()
            .map(|(style, piece)| {
                let mut text = piece.to_string();
                if text.ends_with('\n') {
                    text.pop();
                }
                (syntect_style(style, bg), text)
            })
            .filter(|(_, text)| !text.is_empty() || bg.is_some())
            .collect()
    }
}

fn syntect_style(style: syntect::highlighting::Style, bg: Option<Color>) -> Style {
    let mut out = Style::default().fg(Color::Rgb(
        style.foreground.r,
        style.foreground.g,
        style.foreground.b,
    ));
    if let Some(bg) = bg {
        out = out.bg(bg);
    }
    if style.font_style.contains(FontStyle::BOLD) {
        out = out.add_modifier(Modifier::BOLD);
    }
    if style.font_style.contains(FontStyle::ITALIC) {
        out = out.add_modifier(Modifier::ITALIC);
    }
    if style.font_style.contains(FontStyle::UNDERLINE) {
        out = out.add_modifier(Modifier::UNDERLINED);
    }
    out
}

pub const fn delete_bg() -> Color {
    DELETE_BG
}

pub const fn insert_bg() -> Color {
    INSERT_BG
}

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use unicode_width::UnicodeWidthChar;

use crate::app::{App, Focus};
use crate::diff::DiffRow;
use crate::highlight::{delete_bg, insert_bg};

const GUTTER_WIDTH: u16 = 5;
const BORDER_FOCUS: Color = Color::Rgb(122, 162, 247);
const BORDER_IDLE: Color = Color::DarkGray;
const CURRENT_BG: Color = Color::Rgb(36, 42, 58);
const GUTTER_FG: Color = Color::DarkGray;

pub fn render(frame: &mut Frame<'_>, app: &mut App) {
    let [main, footer] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
    let [files, old, new] = Layout::horizontal([
        Constraint::Length(28),
        Constraint::Fill(1),
        Constraint::Fill(1),
    ])
    .areas(main);

    render_file_list(frame, app, files);
    render_diff_pane(frame, app, old, Focus::Old);
    render_diff_pane(frame, app, new, Focus::New);
    render_footer(frame, app, footer);
}

fn render_file_list(frame: &mut Frame<'_>, app: &mut App, area: Rect) {
    let focused = app.focus == Focus::Files;
    let block = pane_block(" Files ", focused);
    let inner = block.inner(area);
    app.files_height = inner.height;
    frame.render_widget(block, area);

    if app.files.is_empty() {
        frame.render_widget(
            Paragraph::new("No changes").style(Style::default().fg(Color::DarkGray)),
            inner,
        );
        return;
    }

    let height = inner.height as usize;
    let start = app.file_scroll;
    let mut lines: Vec<Line<'_>> = Vec::new();
    for (idx, file) in app.files.iter().enumerate().skip(start).take(height) {
        let selected = idx == app.selected;
        let mut style = Style::default();
        if selected {
            style = style.bg(CURRENT_BG).add_modifier(Modifier::BOLD);
            if focused {
                style = style.add_modifier(Modifier::REVERSED);
            }
        }
        let prefix = if selected { "> " } else { "  " };
        let counts = format!(" +{} -{}", file.added, file.removed);
        let name = file.display_name();
        let budget = inner.width.saturating_sub(2 + counts.len() as u16) as usize;
        let name = truncate_left(&name, budget);
        lines.push(Line::from(vec![
            Span::styled(format!("{prefix}{name}"), style),
            Span::styled(
                counts,
                style
                    .fg(Color::DarkGray)
                    .remove_modifier(Modifier::REVERSED),
            ),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_diff_pane(frame: &mut Frame<'_>, app: &mut App, area: Rect, focus: Focus) {
    let focused = app.focus == focus;
    let title = match focus {
        Focus::Old => " Old ",
        Focus::New => " New ",
        Focus::Files => " Files ",
    };
    let block = pane_block(title, focused);
    let inner = block.inner(area);
    app.diff_height = inner.height;
    app.diff_width = inner.width.saturating_sub(GUTTER_WIDTH);
    frame.render_widget(block, area);

    let Some(file) = app.current_file() else {
        frame.render_widget(
            Paragraph::new("No changes").style(Style::default().fg(Color::DarkGray)),
            inner,
        );
        return;
    };

    if file.binary {
        frame.render_widget(
            Paragraph::new("Binary file").style(Style::default().fg(Color::DarkGray)),
            inner,
        );
        return;
    }

    if file.rows.is_empty() {
        frame.render_widget(
            Paragraph::new("No hunks").style(Style::default().fg(Color::DarkGray)),
            inner,
        );
        return;
    }

    let highlighted = app.current_highlight();
    let is_old = focus == Focus::Old;
    let height = inner.height as usize;
    let start = app.scroll_y;
    let mut lines: Vec<Line<'_>> = Vec::new();

    for row_idx in start..file.rows.len().min(start + height) {
        let row = &file.rows[row_idx];
        let current = row_idx == app.cursor_row;
        let line_no = if is_old {
            row.old_line_no()
        } else {
            row.new_line_no()
        };
        let gutter = match row {
            DiffRow::HunkHeader { .. } => "  ▸ ".to_string(),
            _ => match line_no {
                Some(n) if n > 0 => format!("{n:>4} "),
                _ => "     ".to_string(),
            },
        };

        let row_bg = match row {
            DiffRow::Delete { .. } if is_old => Some(delete_bg()),
            DiffRow::Insert { .. } if !is_old => Some(insert_bg()),
            DiffRow::Delete { .. } if !is_old => Some(Color::Rgb(32, 20, 22)),
            DiffRow::Insert { .. } if is_old => Some(Color::Rgb(20, 32, 24)),
            _ if current => Some(CURRENT_BG),
            _ => None,
        };

        let mut spans = vec![Span::styled(
            gutter,
            Style::default()
                .fg(GUTTER_FG)
                .bg(row_bg.unwrap_or(Color::Reset)),
        )];

        let content = highlighted
            .map(|h| {
                if is_old {
                    h.old_lines.get(row_idx).cloned().unwrap_or_default()
                } else {
                    h.new_lines.get(row_idx).cloned().unwrap_or_default()
                }
            })
            .unwrap_or_default();

        let sliced = slice_spans(&content, app.scroll_x, app.diff_width as usize, row_bg);
        if sliced.is_empty() {
            let fill_style = Style::default().bg(row_bg.unwrap_or(Color::Reset));
            spans.push(Span::styled(" ", fill_style));
        } else {
            spans.extend(sliced);
        }

        if current
            && focused
            && let Some(first) = spans.first_mut()
        {
            first.style = first.style.add_modifier(Modifier::BOLD);
        }

        lines.push(Line::from(spans));
    }

    frame.render_widget(Clear, inner);
    frame.render_widget(Paragraph::new(lines), inner);

    if focused && inner.height > 0 {
        let y = app.cursor_row.saturating_sub(app.scroll_y);
        if y < inner.height as usize {
            let text = if is_old {
                file.rows
                    .get(app.cursor_row)
                    .map(|r| r.old_text())
                    .unwrap_or("")
            } else {
                file.rows
                    .get(app.cursor_row)
                    .map(|r| r.new_text())
                    .unwrap_or("")
            };
            let col = display_col(text, app.cursor_col).saturating_sub(app.scroll_x);
            let x = GUTTER_WIDTH as usize + col;
            if x < inner.width as usize {
                frame.set_cursor_position(Position::new(inner.x + x as u16, inner.y + y as u16));
            }
        }
    }
}

fn render_footer(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let (name, plus, minus) = match app.current_file() {
        Some(file) => (file.display_name(), file.added, file.removed),
        None => ("No changes".to_string(), 0, 0),
    };
    let pane = match app.focus {
        Focus::Files => "files",
        Focus::Old => "old",
        Focus::New => "new",
    };
    let help = " j/k or arrows  Shift+Up/Down page  Tab panes  ]c hunk  q/Esc quit ";
    let left = format!(" {name}  +{plus} -{minus}  {pane} ");
    let style = Style::default().bg(Color::Rgb(24, 28, 36)).fg(Color::Gray);
    let line = Line::from(vec![
        Span::styled(left, style.add_modifier(Modifier::BOLD)),
        Span::styled(help, style),
    ]);
    frame.render_widget(Paragraph::new(line).style(style), area);
}

fn pane_block(title: &str, focused: bool) -> Block<'_> {
    Block::new()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(if focused { BORDER_FOCUS } else { BORDER_IDLE }))
}

fn truncate_left(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    let width: usize = text.chars().map(|c| c.width().unwrap_or(0)).sum();
    if width <= max {
        return text.to_string();
    }
    if max <= 3 {
        return ".".repeat(max);
    }
    let keep = max - 3;
    let mut acc = 0usize;
    let mut chars: Vec<char> = Vec::new();
    for c in text.chars().rev() {
        let w = c.width().unwrap_or(0);
        if acc + w > keep {
            break;
        }
        acc += w;
        chars.push(c);
    }
    chars.reverse();
    format!("...{}", chars.into_iter().collect::<String>())
}

fn slice_spans(
    spans: &[(Style, String)],
    skip: usize,
    max_width: usize,
    row_bg: Option<Color>,
) -> Vec<Span<'static>> {
    let mut skipped = 0usize;
    let mut taken = 0usize;
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut buf = String::new();
    let mut buf_style: Option<Style> = None;

    let flush = |buf: &mut String, buf_style: &mut Option<Style>, out: &mut Vec<Span<'static>>| {
        if let Some(style) = buf_style.take()
            && !buf.is_empty()
        {
            out.push(Span::styled(std::mem::take(buf), style));
        }
    };

    for (style, text) in spans {
        let mut style = *style;
        if let Some(bg) = row_bg
            && style.bg.is_none()
        {
            style = style.bg(bg);
        }
        for ch in text.chars() {
            let w = ch.width().unwrap_or(0);
            if skipped < skip {
                skipped = skipped.saturating_add(w);
                continue;
            }
            if taken + w > max_width {
                flush(&mut buf, &mut buf_style, &mut out);
                return out;
            }
            if buf_style.is_some_and(|s| s != style) {
                flush(&mut buf, &mut buf_style, &mut out);
            }
            buf_style = Some(style);
            buf.push(ch);
            taken += w;
        }
    }
    flush(&mut buf, &mut buf_style, &mut out);
    out
}

fn display_col(text: &str, char_idx: usize) -> usize {
    text.chars()
        .take(char_idx)
        .map(|c| c.width().unwrap_or(0))
        .sum()
}

//! The expression list.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, Focus, Mode};
use crate::expr::ExprError;
use crate::model::Source;
use crate::theme::{GRAPHITE, RUST_RED, SLATE, STEEL, WARM_LIGHT};

use super::pane_block;

/// Columns taken by the marker before the text: " ● ".
const PREFIX_WIDTH: usize = 3;

pub fn render(frame: &mut Frame, area: Rect, app: &mut App) {
    let block = pane_block(" Expressions ".to_string(), app.focus == Focus::Panel);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if usize::from(inner.width) <= PREFIX_WIDTH + 1 || inner.height == 0 {
        return;
    }
    let text_width = usize::from(inner.width) - PREFIX_WIDTH;

    if app.project.series.is_empty() {
        let hint = Line::styled(" Press a to add one", Style::new().fg(STEEL.to_color()));
        frame.render_widget(Paragraph::new(hint), inner);
        return;
    }

    let editing = match &app.mode {
        Mode::Edit(edit) => Some(&edit.input),
        _ => None,
    };

    let mut lines: Vec<Line> = Vec::new();
    let mut selected_range = (0, 0);
    let mut starts: Vec<usize> = Vec::new();
    let mut cursor: Option<(usize, usize)> = None;

    for (index, series) in app.project.series.iter().enumerate() {
        let is_selected = index == app.selected;
        let start = lines.len();
        starts.push(start);

        let marker = if series.visible { "●" } else { "○" };
        let marker_color = if series.visible {
            series.color.to_color()
        } else {
            STEEL.to_color()
        };
        let text_style = if series.visible {
            Style::new().fg(WARM_LIGHT.to_color())
        } else {
            Style::new()
                .fg(STEEL.to_color())
                .add_modifier(Modifier::DIM)
        };

        let text = match (&series.source, is_selected, editing) {
            (Source::Expression(_), true, Some(input)) => {
                let (shown, cursor_x) = window(input.text(), input.cursor(), text_width);
                cursor = Some((lines.len(), PREFIX_WIDTH + cursor_x));
                shown
            }
            (Source::Dataset(data), ..) => truncate(
                &format!("{} ({} pts)", data.name, data.points.len()),
                text_width,
            ),
            _ => truncate(series.label(), text_width),
        };

        let mut row = Line::from(vec![
            Span::raw(" "),
            Span::styled(marker, Style::new().fg(marker_color)),
            Span::raw(" "),
            Span::styled(text, text_style),
        ]);
        if is_selected {
            row = row.style(Style::new().bg(SLATE.to_color()));
        }
        lines.push(row);

        if let Some(err) = series.error().filter(|err| **err != ExprError::Empty) {
            let message = truncate(&format!("✗ {err}"), text_width);
            lines.push(Line::from(vec![
                Span::raw("   "),
                Span::styled(message, Style::new().fg(RUST_RED.to_color())),
            ]));
        }
        if is_selected {
            selected_range = (start, lines.len());
        }
    }

    // Keep the selected row (and its error line) inside the viewport.
    let height = usize::from(inner.height);
    let mut scroll = app.panel_scroll;
    if selected_range.1 > scroll + height {
        scroll = selected_range.1 - height;
    }
    scroll = scroll
        .min(selected_range.0)
        .min(lines.len().saturating_sub(1));
    app.panel_scroll = scroll;
    for (index, &start) in starts.iter().enumerate() {
        if start >= scroll && start - scroll < height {
            let y = inner.y + u16::try_from(start - scroll).unwrap_or(0);
            app.hits.push(
                Rect::new(inner.x, y, inner.width, 1),
                crate::app::Hit::Series(index),
            );
            app.hits
                .push(Rect::new(inner.x, y, 3, 1), crate::app::Hit::Toggle(index));
        }
    }

    let visible: Vec<Line> = lines.into_iter().skip(scroll).take(height).collect();
    frame.render_widget(
        Paragraph::new(visible).style(Style::new().bg(GRAPHITE.to_color())),
        inner,
    );

    if let Some((line, column)) = cursor
        && line >= scroll
        && line - scroll < height
    {
        frame.set_cursor_position(Position::new(
            inner.x + u16::try_from(column).unwrap_or(0),
            inner.y + u16::try_from(line - scroll).unwrap_or(0),
        ));
    }
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_string()
    } else {
        let kept: String = text.chars().take(width.saturating_sub(1)).collect();
        format!("{kept}…")
    }
}

/// The slice of `text` that fits in `width` columns with the cursor visible,
/// and the cursor's column within that slice.
fn window(text: &str, cursor: usize, width: usize) -> (String, usize) {
    let width = width.max(2);
    // Leave one column free so the cursor can sit after the last character.
    let start = (cursor + 1).saturating_sub(width);
    let shown: String = text.chars().skip(start).take(width - 1).collect();
    (shown, cursor - start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_with_ellipsis() {
        assert_eq!(truncate("abcdef", 6), "abcdef");
        assert_eq!(truncate("abcdefg", 6), "abcde…");
    }

    #[test]
    fn window_follows_cursor() {
        assert_eq!(window("abc", 3, 10), ("abc".to_string(), 3));
        let (shown, cursor) = window("abcdefghij", 10, 5);
        assert_eq!(shown, "ghij");
        assert_eq!(cursor, 4);
        let (shown, cursor) = window("abcdefghij", 0, 5);
        assert_eq!(shown, "abcd");
        assert_eq!(cursor, 0);
    }
}

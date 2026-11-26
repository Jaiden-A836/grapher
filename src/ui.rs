//! Rendering: expression panel, plot, status line and key hints.

mod panel;
mod plot_view;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use forge_ui::kit::{Button, draw_buttons};

use crate::app::{App, Focus, Hit, Mode};
use crate::plot::{format_tick, tick_step};
use crate::theme::{BURNT_ORANGE, GRAPHITE, RUST_RED, SLATE, STEEL, WARM_LIGHT};

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    frame.render_widget(
        Block::new().style(
            Style::new()
                .bg(GRAPHITE.to_color())
                .fg(WARM_LIGHT.to_color()),
        ),
        area,
    );

    app.hits.clear();
    let [tools, main, status, hints] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let panel_width = (main.width / 3).clamp(24, 40);
    let [panel_area, plot_area] =
        Layout::horizontal([Constraint::Length(panel_width), Constraint::Min(0)]).areas(main);

    draw_toolbar(frame, tools, app);
    panel::render(frame, panel_area, app);
    draw_plot(frame, plot_area, app);
    draw_status(frame, status, app);
    draw_hints(frame, hints, app);
}

fn draw_toolbar(frame: &mut Frame, area: Rect, app: &mut App) {
    frame.render_widget(
        Block::new().style(Style::new().bg(forge_ui::theme::surface_raised())),
        area,
    );
    let has_series = !app.project.series.is_empty();
    let left = [
        Button::new("Add", Hit::Key('a')),
        Button::new("Edit", Hit::Key('e')).enabled(has_series),
        Button::new("Show", Hit::Key('t')).enabled(has_series),
        Button::new("Color", Hit::Key('c')).enabled(has_series),
        Button::new("Delete", Hit::Key('d')).enabled(has_series),
        Button::new("Zoom +", Hit::Key('+')),
        Button::new("Zoom \u{2212}", Hit::Key('-')),
        Button::new("Reset", Hit::Key('0')),
        Button::new("Grid", Hit::Key('g')).on(app.project.grid),
        Button::new("Bounds", Hit::Key('b')),
        Button::new("Open", Hit::Key('o')),
        Button::new("Save", Hit::Key('w')),
        Button::new("CSV in", Hit::Key('i')),
        Button::new("CSV out", Hit::Key('x')),
        Button::new("SVG", Hit::Key('v')),
    ];
    let right = [Button::new("Quit", Hit::Key('q'))];
    draw_buttons(frame, &mut app.hits, area, &left, &right);
}

fn pane_block(title: String, focused: bool) -> Block<'static> {
    let border = if focused { BURNT_ORANGE } else { SLATE };
    Block::new()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(border.to_color()))
        .title(Span::styled(
            title,
            Style::new().fg(if focused { BURNT_ORANGE } else { STEEL }.to_color()),
        ))
        .style(Style::new().bg(GRAPHITE.to_color()))
}

fn draw_plot(frame: &mut Frame, area: Rect, app: &mut App) {
    let block = pane_block(" Graph ".to_string(), app.focus == Focus::Plot);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    app.set_plot_size(
        inner.width.saturating_mul(2),
        inner.height.saturating_mul(4),
    );
    frame.render_widget(plot_view::PlotView::new(&app.project), inner);
    app.plot_rect = inner;
    app.hits.push(inner, Hit::Plot);
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    let error_style = Style::new()
        .fg(RUST_RED.to_color())
        .add_modifier(Modifier::BOLD);
    let info_style = Style::new().fg(WARM_LIGHT.to_color());

    if let Mode::Prompt(prompt) = &app.mode {
        let label = format!("{}: ", prompt.kind.label());
        let offset = label.chars().count() + prompt.input.cursor();
        let line = Line::from(vec![
            Span::styled(label, Style::new().fg(BURNT_ORANGE.to_color())),
            Span::styled(prompt.input.text().to_string(), info_style),
        ]);
        frame.render_widget(Paragraph::new(line), area);
        let x = area.x + u16::try_from(offset).unwrap_or(u16::MAX);
        frame.set_cursor_position(Position::new(x.min(area.right().saturating_sub(1)), area.y));
        return;
    }

    let live_error = matches!(app.mode, Mode::Edit(_))
        .then(|| app.selected_series().and_then(|s| s.error()))
        .flatten()
        .filter(|err| **err != crate::expr::ExprError::Empty);
    let (left_text, left_style) = if let Some(err) = live_error {
        (format!("✗ {err}"), error_style)
    } else if let Some(status) = &app.status {
        let style = if status.is_error {
            error_style
        } else {
            info_style
        };
        (status.text.clone(), style)
    } else {
        (String::new(), info_style)
    };

    let view = &app.project.view;
    let x_step = tick_step(view.width(), 10);
    let y_step = tick_step(view.height(), 8);
    let name = app.path.as_deref().and_then(|p| p.file_name()).map_or_else(
        || "untitled".to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let right = format!(
        "x [{}, {}]  y [{}, {}]  {}{}",
        format_tick(view.x_min, x_step / 10.0),
        format_tick(view.x_max, x_step / 10.0),
        format_tick(view.y_min, y_step / 10.0),
        format_tick(view.y_max, y_step / 10.0),
        name,
        if app.dirty { "*" } else { "" },
    );
    let right_width = u16::try_from(right.chars().count()).unwrap_or(u16::MAX);
    let show_right = right_width + 20 < area.width;
    // Never let a long message run underneath the view summary.
    let left_width = if show_right {
        usize::from(area.width - right_width - 2)
    } else {
        usize::from(area.width)
    };
    frame.render_widget(
        Paragraph::new(Span::styled(truncate(&left_text, left_width), left_style)),
        area,
    );
    if show_right {
        frame.render_widget(
            Paragraph::new(Span::styled(right, Style::new().fg(STEEL.to_color())))
                .alignment(Alignment::Right),
            area,
        );
    }
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let kept: String = text.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}…")
}

fn draw_hints(frame: &mut Frame, area: Rect, app: &App) {
    // The status row is taken by a path prompt, so show its feedback here.
    if let (Mode::Prompt(_), Some(status)) = (&app.mode, &app.status) {
        let style = if status.is_error {
            Style::new()
                .fg(RUST_RED.to_color())
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(STEEL.to_color())
        };
        frame.render_widget(
            Paragraph::new(Span::styled(status.text.clone(), style)),
            area,
        );
        return;
    }
    let hints: &[(&str, &str)] = match (&app.mode, app.focus) {
        (Mode::Edit(_), _) => &[("Enter", "apply"), ("Esc", "cancel"), ("^U", "clear")],
        (Mode::Prompt(_), _) => &[("Enter", "confirm"), ("Esc", "cancel"), ("^U", "clear")],
        (Mode::Normal, Focus::Panel) => &[
            ("a", "add"),
            ("Enter", "edit"),
            ("Space", "show/hide"),
            ("d", "delete"),
            ("c", "color"),
            ("↑↓", "select"),
            ("Tab", "graph"),
            ("+/-", "zoom"),
            ("b", "bounds"),
            ("0", "reset"),
            ("w", "save"),
            ("o", "open"),
            ("i", "csv"),
            ("x/v", "export"),
            ("q", "quit"),
        ],
        (Mode::Normal, Focus::Plot) => &[
            ("←↑↓→", "pan"),
            ("+/-", "zoom"),
            ("b", "bounds"),
            ("0", "reset"),
            ("g", "grid"),
            ("Tab", "expressions"),
            ("a", "add"),
            ("w", "save"),
            ("o", "open"),
            ("i", "csv"),
            ("x/v", "export"),
            ("q", "quit"),
        ],
    };

    let key_style = Style::new().fg(BURNT_ORANGE.to_color());
    let text_style = Style::new().fg(STEEL.to_color());
    let mut spans = Vec::new();
    let mut used = 0usize;
    let width = usize::from(area.width);
    for (key, text) in hints {
        let needed = key.chars().count() + text.chars().count() + 3;
        if used + needed > width {
            break;
        }
        spans.push(Span::styled((*key).to_string(), key_style));
        spans.push(Span::styled(format!(" {text}  "), text_style));
        used += needed;
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

#[cfg(test)]
mod tests {
    use super::truncate;

    #[test]
    fn truncates_status_text() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("a long message", 6), "a lon…");
        assert_eq!(truncate("x", 0), "…");
    }
}

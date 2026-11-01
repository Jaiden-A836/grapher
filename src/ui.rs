//! Rendering: expression panel, plot, status line and key hints.

mod panel;
mod plot_view;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::{App, Focus, Mode};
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

    let [main, status, hints] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let panel_width = (main.width / 3).clamp(24, 40);
    let [panel_area, plot_area] =
        Layout::horizontal([Constraint::Length(panel_width), Constraint::Min(0)]).areas(main);

    panel::render(frame, panel_area, app);
    draw_plot(frame, plot_area, app);
    draw_status(frame, status, app);
    draw_hints(frame, hints, app);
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
    let left = if let Some(err) = live_error {
        Span::styled(format!("✗ {err}"), error_style)
    } else if let Some(status) = &app.status {
        Span::styled(
            status.text.clone(),
            if status.is_error {
                error_style
            } else {
                info_style
            },
        )
    } else {
        Span::raw("")
    };
    frame.render_widget(Paragraph::new(Line::from(left)), area);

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
    if right_width + 20 < area.width {
        frame.render_widget(
            Paragraph::new(Span::styled(right, Style::new().fg(STEEL.to_color())))
                .alignment(Alignment::Right),
            area,
        );
    }
}

fn draw_hints(frame: &mut Frame, area: Rect, app: &App) {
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

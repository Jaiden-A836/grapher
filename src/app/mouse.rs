//! Mouse handling: toolbar buttons, expression rows, dragging and zooming the plot.

use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use super::{App, Focus, Hit, Mode};

const DOUBLE_CLICK: Duration = Duration::from_millis(450);
const WHEEL_ZOOM_IN: f64 = 0.85;
const WHEEL_ZOOM_OUT: f64 = 1.0 / 0.85;

impl App {
    pub fn handle_mouse(&mut self, mouse: MouseEvent) {
        let (column, row) = (mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => self.press(column, row),
            MouseEventKind::Drag(MouseButton::Left) => self.drag_to(column, row),
            MouseEventKind::Up(MouseButton::Left) => self.drag = None,
            MouseEventKind::ScrollUp => self.wheel(column, row, true),
            MouseEventKind::ScrollDown => self.wheel(column, row, false),
            _ => {}
        }
    }

    /// Finish whatever is being typed, so a click elsewhere does not lose or strand it.
    fn settle_input(&mut self) {
        match self.mode {
            Mode::Edit(_) => self.commit_edit(),
            Mode::Prompt(_) => {
                self.mode = Mode::Normal;
                self.status = None;
            }
            Mode::Normal => {}
        }
    }

    fn press(&mut self, column: u16, row: u16) {
        let Some(hit) = self.hits.at(column, row).cloned() else {
            return;
        };
        self.settle_input();
        match hit {
            Hit::Key(c) => {
                // These keys act on the expression list.
                if matches!(c, 'e' | 't' | 'c' | 'd') {
                    self.focus = Focus::Panel;
                }
                self.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            }
            Hit::Series(index) => {
                self.focus = Focus::Panel;
                self.selected = index.min(self.project.series.len().saturating_sub(1));
                let again = self
                    .last_click
                    .is_some_and(|(at, last)| last == index && at.elapsed() < DOUBLE_CLICK);
                self.last_click = Some((Instant::now(), index));
                if again {
                    self.last_click = None;
                    self.begin_edit();
                }
            }
            Hit::Toggle(index) => {
                self.focus = Focus::Panel;
                self.selected = index.min(self.project.series.len().saturating_sub(1));
                self.toggle_selected();
            }
            Hit::Plot => {
                self.focus = Focus::Plot;
                self.drag = Some((column, row));
            }
        }
    }

    fn drag_to(&mut self, column: u16, row: u16) {
        let Some((last_column, last_row)) = self.drag else {
            return;
        };
        let area = self.plot_rect;
        if area.is_empty() {
            return;
        }
        let fraction_x = (f64::from(last_column) - f64::from(column)) / f64::from(area.width);
        let fraction_y = (f64::from(row) - f64::from(last_row)) / f64::from(area.height);
        self.project.view.pan(fraction_x, fraction_y);
        self.drag = Some((column, row));
    }

    fn wheel(&mut self, column: u16, row: u16, up: bool) {
        if !matches!(self.mode, Mode::Normal) {
            return;
        }
        match self.hits.at(column, row) {
            Some(Hit::Plot) => {
                let area = self.plot_rect;
                if area.is_empty() {
                    return;
                }
                let fx = (f64::from(column.saturating_sub(area.x)) + 0.5) / f64::from(area.width);
                let fy = (f64::from(row.saturating_sub(area.y)) + 0.5) / f64::from(area.height);
                let factor = if up { WHEEL_ZOOM_IN } else { WHEEL_ZOOM_OUT };
                self.project
                    .view
                    .zoom_at(factor, fx.clamp(0.0, 1.0), fy.clamp(0.0, 1.0));
            }
            Some(Hit::Series(_) | Hit::Toggle(_)) => {
                if up {
                    self.select_previous();
                } else {
                    self.select_next();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;

    use super::*;
    use crate::model::Project;

    fn app() -> App {
        let mut app = App::new(Project::default(), None, false);
        app.mode = Mode::Normal;
        app.plot_rect = Rect::new(20, 2, 40, 20);
        app.hits.push(app.plot_rect, Hit::Plot);
        app
    }

    fn event(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn dragging_the_plot_pans_the_view() {
        let mut app = app();
        let before = app.project.view;
        app.handle_mouse(event(MouseEventKind::Down(MouseButton::Left), 40, 10));
        app.handle_mouse(event(MouseEventKind::Drag(MouseButton::Left), 30, 10));
        app.handle_mouse(event(MouseEventKind::Up(MouseButton::Left), 30, 10));
        // Dragging left by a quarter of the width moves the view right by a quarter.
        let moved = app.project.view.x_min - before.x_min;
        assert!((moved - before.width() * 0.25).abs() < 1e-9);
        assert_eq!(app.project.view.y_min, before.y_min);
    }

    #[test]
    fn the_wheel_zooms_around_the_pointer() {
        let mut app = app();
        let before = app.project.view;
        // The pointer sits at the center, so the center stays put.
        app.handle_mouse(event(MouseEventKind::ScrollUp, 40, 12));
        let after = app.project.view;
        assert!(after.width() < before.width());
        let center_before = (before.x_min + before.x_max) / 2.0;
        let center_after = (after.x_min + after.x_max) / 2.0;
        assert!((center_before - center_after).abs() < 0.2);
    }
}

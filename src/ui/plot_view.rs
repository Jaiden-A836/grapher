//! The coordinate plane: grid, axes, tick labels and braille-drawn curves.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ratatui::widgets::Widget;

use crate::model::{Project, Source, View};
use crate::plot::{format_tick, series_segments, tick_step, ticks};
use crate::theme::{GRAPHITE, SLATE, STEEL};

/// Braille dot bits indexed by `[row within cell][column within cell]`.
const BRAILLE_DOTS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

pub struct PlotView<'a> {
    project: &'a Project,
}

impl<'a> PlotView<'a> {
    pub fn new(project: &'a Project) -> Self {
        Self { project }
    }
}

impl Widget for PlotView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let view = &self.project.view;
        if area.width < 4 || area.height < 2 || !view.is_valid() {
            return;
        }
        let mut grid = Grid::new(area, buf, *view);
        if self.project.grid {
            grid.draw_grid_lines();
        }
        grid.draw_axes();
        draw_curves(self.project, area, buf);
        // Labels go last so curves never obscure the numbers.
        Grid::new(area, buf, *view).draw_labels();
    }
}

/// Cell-level drawing in view coordinates.
struct Grid<'a> {
    area: Rect,
    buf: &'a mut Buffer,
    view: View,
    cols: usize,
    rows: usize,
}

impl<'a> Grid<'a> {
    fn new(area: Rect, buf: &'a mut Buffer, view: View) -> Self {
        Self {
            area,
            buf,
            view,
            cols: usize::from(area.width),
            rows: usize::from(area.height),
        }
    }

    fn col_of(&self, x: f64) -> Option<usize> {
        let col = ((x - self.view.x_min) / self.view.width() * self.cols as f64).floor();
        (col >= 0.0 && col < self.cols as f64).then_some(col as usize)
    }

    fn row_of(&self, y: f64) -> Option<usize> {
        let row = ((self.view.y_max - y) / self.view.height() * self.rows as f64).floor();
        (row >= 0.0 && row < self.rows as f64).then_some(row as usize)
    }

    fn symbol(&self, col: usize, row: usize) -> String {
        self.buf[(self.area.x + col as u16, self.area.y + row as u16)]
            .symbol()
            .to_string()
    }

    fn put(&mut self, col: usize, row: usize, text: &str, fg: Color, bold: bool) {
        let cell = &mut self.buf[(self.area.x + col as u16, self.area.y + row as u16)];
        cell.set_symbol(text).set_fg(fg).set_bg(GRAPHITE.to_color());
        if bold {
            cell.modifier.insert(Modifier::BOLD);
        }
    }

    fn put_str(&mut self, col: usize, row: usize, text: &str, fg: Color) {
        for (i, c) in text.chars().enumerate() {
            if col + i < self.cols {
                self.put(col + i, row, &c.to_string(), fg, false);
            }
        }
    }

    fn steps(&self) -> (f64, f64) {
        (
            tick_step(self.view.width(), (self.cols / 10).max(2)),
            tick_step(self.view.height(), (self.rows / 3).max(2)),
        )
    }

    fn draw_grid_lines(&mut self) {
        let (x_step, y_step) = self.steps();
        let color = SLATE.to_color();
        for x in ticks(self.view.x_min, self.view.x_max, x_step) {
            if let Some(col) = self.col_of(x) {
                for row in 0..self.rows {
                    self.put(col, row, "│", color, false);
                }
            }
        }
        for y in ticks(self.view.y_min, self.view.y_max, y_step) {
            if let Some(row) = self.row_of(y) {
                for col in 0..self.cols {
                    let symbol = if self.symbol(col, row) == "│" {
                        "┼"
                    } else {
                        "─"
                    };
                    self.put(col, row, symbol, color, false);
                }
            }
        }
    }

    fn axis_col(&self) -> Option<usize> {
        self.col_of(0.0)
    }

    fn axis_row(&self) -> Option<usize> {
        self.row_of(0.0)
    }

    fn draw_axes(&mut self) {
        let color = STEEL.to_color();
        if let Some(row) = self.axis_row() {
            for col in 0..self.cols {
                let symbol = if self.symbol(col, row) == "┃" {
                    "╋"
                } else {
                    "━"
                };
                self.put(col, row, symbol, color, false);
            }
        }
        if let Some(col) = self.axis_col() {
            for row in 0..self.rows {
                let symbol = if self.symbol(col, row) == "━" {
                    "╋"
                } else {
                    "┃"
                };
                self.put(col, row, symbol, color, false);
            }
        }
    }

    fn draw_labels(&mut self) {
        let (x_step, y_step) = self.steps();
        let color = STEEL.to_color();

        // Labels hug the axes, or the nearest edge when an axis is off screen.
        let x_label_row = match self.axis_row() {
            Some(row) if row + 1 < self.rows => row + 1,
            Some(row) => row.saturating_sub(1),
            None if self.view.y_max < 0.0 => 0,
            None => self.rows - 1,
        };

        let mut next_free = 0usize;
        for x in ticks(self.view.x_min, self.view.x_max, x_step) {
            let Some(col) = self.col_of(x) else { continue };
            let label = format_tick(x, x_step);
            let len = label.chars().count();
            let start = col
                .saturating_sub(len / 2)
                .min(self.cols.saturating_sub(len));
            if start < next_free || len > self.cols {
                continue;
            }
            self.put_str(start, x_label_row, &label, color);
            next_free = start + len + 1;
        }

        for y in ticks(self.view.y_min, self.view.y_max, y_step) {
            let Some(row) = self.row_of(y) else { continue };
            let label = format_tick(y, y_step);
            if row == x_label_row || label == "0" {
                continue;
            }
            let len = label.chars().count();
            let start = match self.axis_col() {
                Some(col) if col + 1 + len <= self.cols => col + 1,
                Some(col) => col.saturating_sub(len),
                None if self.view.x_max < 0.0 => self.cols.saturating_sub(len),
                None => 0,
            };
            self.put_str(start, row, &label, color);
        }

        if let Some(row) = self.axis_row() {
            self.put(self.cols - 1, row, "x", color, true);
        }
        if let Some(col) = self.axis_col() {
            self.put(col, 0, "y", color, true);
        }
    }
}

/// Dot-resolution canvas that is converted to braille characters.
struct DotCanvas {
    cols: usize,
    width: i32,
    height: i32,
    bits: Vec<u8>,
    colors: Vec<Option<Color>>,
}

impl DotCanvas {
    fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols,
            width: (cols * 2) as i32,
            height: (rows * 4) as i32,
            bits: vec![0; cols * rows],
            colors: vec![None; cols * rows],
        }
    }

    fn dot(&mut self, x: i32, y: i32, color: Color) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let cell = (y / 4) as usize * self.cols + (x / 2) as usize;
        self.bits[cell] |= BRAILLE_DOTS[(y % 4) as usize][(x % 2) as usize];
        self.colors[cell] = Some(color);
    }

    /// Bresenham line between two points that are already inside the canvas.
    fn line(&mut self, from: (i32, i32), to: (i32, i32), color: Color) {
        let (mut x, mut y) = from;
        let dx = (to.0 - x).abs();
        let dy = -(to.1 - y).abs();
        let sx = if x < to.0 { 1 } else { -1 };
        let sy = if y < to.1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.dot(x, y, color);
            if (x, y) == to {
                break;
            }
            let doubled = 2 * err;
            if doubled >= dy {
                err += dy;
                x += sx;
            }
            if doubled <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn draw_segment(&mut self, a: (f64, f64), b: (f64, f64), color: Color) {
        let Some((a, b)) = clip_segment(a, b, f64::from(self.width), f64::from(self.height)) else {
            return;
        };
        let to_dot = |(x, y): (f64, f64)| {
            (
                (x.floor() as i32).clamp(0, self.width - 1),
                (y.floor() as i32).clamp(0, self.height - 1),
            )
        };
        self.line(to_dot(a), to_dot(b), color);
    }

    fn marker(&mut self, at: (f64, f64), color: Color) {
        let (x, y) = (at.0.floor() as i32, at.1.floor() as i32);
        for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
            self.dot(x + dx, y + dy, color);
        }
    }

    fn braille(bits: u8) -> char {
        char::from_u32(0x2800 + u32::from(bits)).unwrap_or(' ')
    }
}

/// Clips a segment to the rectangle `[0, width) x [0, height)` (Liang–Barsky).
fn clip_segment(
    a: (f64, f64),
    b: (f64, f64),
    width: f64,
    height: f64,
) -> Option<((f64, f64), (f64, f64))> {
    let max_x = width - 1e-6;
    let max_y = height - 1e-6;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-dx, a.0), (dx, max_x - a.0), (-dy, a.1), (dy, max_y - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((
        (a.0 + t0 * dx, a.1 + t0 * dy),
        (a.0 + t1 * dx, a.1 + t1 * dy),
    ))
}

fn draw_curves(project: &Project, area: Rect, buf: &mut Buffer) {
    let view = &project.view;
    let cols = usize::from(area.width);
    let rows = usize::from(area.height);
    let mut canvas = DotCanvas::new(cols, rows);
    let (w, h) = (f64::from(canvas.width), f64::from(canvas.height));
    let to_dot_space = |(x, y): (f64, f64)| {
        (
            (x - view.x_min) / view.width() * w,
            (view.y_max - y) / view.height() * h,
        )
    };

    for series in project.series.iter().filter(|s| s.visible) {
        let color = series.color.to_color();
        let is_dataset = matches!(series.source, Source::Dataset(_));
        for segment in series_segments(series, view, canvas.width as usize) {
            let points: Vec<(f64, f64)> = segment.into_iter().map(to_dot_space).collect();
            if let [only] = points[..] {
                canvas.marker(only, color);
            }
            for pair in points.windows(2) {
                canvas.draw_segment(pair[0], pair[1], color);
            }
            if is_dataset {
                for &point in &points {
                    canvas.marker(point, color);
                }
            }
        }
    }

    for row in 0..rows {
        for col in 0..cols {
            let index = row * cols + col;
            let (bits, Some(color)) = (canvas.bits[index], canvas.colors[index]) else {
                continue;
            };
            buf[(area.x + col as u16, area.y + row as u16)]
                .set_char(DotCanvas::braille(bits))
                .set_fg(color)
                .set_bg(GRAPHITE.to_color());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Series;
    use crate::theme::SERIES_PALETTE;

    #[test]
    fn clips_to_rectangle() {
        let clipped = clip_segment((-10.0, 5.0), (30.0, 5.0), 20.0, 10.0).unwrap();
        assert_eq!(clipped.0, (0.0, 5.0));
        assert!((clipped.1.0 - 20.0).abs() < 1e-3);
        assert!(clip_segment((-5.0, -5.0), (-1.0, 50.0), 20.0, 10.0).is_none());
        assert!(clip_segment((1.0, 1.0), (2.0, 2.0), 20.0, 10.0).is_some());
        assert!(clip_segment((5.0, -3.0), (5.0, -1.0), 20.0, 10.0).is_none());
    }

    #[test]
    fn braille_encoding() {
        let mut canvas = DotCanvas::new(1, 1);
        canvas.dot(0, 0, Color::Red);
        canvas.dot(1, 3, Color::Red);
        assert_eq!(DotCanvas::braille(canvas.bits[0]), '\u{2881}');
        canvas.dot(5, 5, Color::Red);
        assert_eq!(canvas.bits[0], 0x81);
    }

    #[test]
    fn line_touches_both_ends() {
        let mut canvas = DotCanvas::new(5, 3);
        canvas.draw_segment((0.0, 0.0), (9.9, 11.9), Color::Red);
        assert_ne!(canvas.bits[0], 0);
        assert_ne!(*canvas.bits.last().unwrap(), 0);
    }

    fn render_text(project: &Project, width: u16, height: u16) -> Vec<String> {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        PlotView::new(project).render(area, &mut buf);
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn draws_axes_labels_and_curve() {
        let mut project = Project::default();
        project
            .series
            .push(Series::expression("y = x", SERIES_PALETTE[0]));
        let lines = render_text(&project, 60, 20);
        let text = lines.join("\n");
        assert!(text.contains('━'), "x axis");
        assert!(text.contains('┃'), "y axis");
        assert!(text.contains('⠁') || text.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)));
        assert!(text.contains("-10") || text.contains("-5"));
    }

    #[test]
    fn hidden_and_invalid_series_draw_nothing() {
        let mut project = Project::default();
        let mut hidden = Series::expression("y = x", SERIES_PALETTE[0]);
        hidden.visible = false;
        project.series.push(hidden);
        project
            .series
            .push(Series::expression("2z", SERIES_PALETTE[1]));
        let text = render_text(&project, 40, 12).join("");
        assert!(!text.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)));
    }

    #[test]
    fn grid_toggle_removes_grid_lines() {
        let mut project = Project::default();
        let with_grid = render_text(&project, 60, 20).join("");
        project.grid = false;
        let without = render_text(&project, 60, 20).join("");
        assert!(with_grid.matches('│').count() > without.matches('│').count());
    }

    #[test]
    fn tiny_areas_do_not_panic() {
        let project = Project::default();
        render_text(&project, 3, 1);
        render_text(&project, 5, 2);
    }
}

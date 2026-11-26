//! Core data types: the view window, series and the project that holds them.

use crate::expr::{Compiled, ExprError};
use crate::theme::{Rgb, SERIES_PALETTE};

const MIN_SPAN: f64 = 1e-9;
const MAX_SPAN: f64 = 1e9;

/// The rectangle of the plane currently shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            x_min: -10.0,
            x_max: 10.0,
            y_min: -10.0,
            y_max: 10.0,
        }
    }
}

impl View {
    pub fn width(&self) -> f64 {
        self.x_max - self.x_min
    }

    pub fn height(&self) -> f64 {
        self.y_max - self.y_min
    }

    /// Builds a view from user-supplied bounds, explaining what is wrong.
    pub fn from_bounds(x_min: f64, x_max: f64, y_min: f64, y_max: f64) -> Result<Self, String> {
        let view = Self {
            x_min,
            x_max,
            y_min,
            y_max,
        };
        if !view.is_valid() {
            return Err("bounds must be finite with min < max".to_string());
        }
        let in_range = |span: f64| (2.0 * MIN_SPAN..=2.0 * MAX_SPAN).contains(&span);
        if !in_range(view.width()) || !in_range(view.height()) {
            return Err("range is too small or too large".to_string());
        }
        Ok(view)
    }

    /// True when all bounds are finite and form a non-empty rectangle.
    pub fn is_valid(&self) -> bool {
        [self.x_min, self.x_max, self.y_min, self.y_max]
            .iter()
            .all(|v| v.is_finite())
            && self.width() > 0.0
            && self.height() > 0.0
    }

    /// Default view whose x-range is ±10, with y scaled so one unit is the
    /// same length on both axes for a plot area of `aspect` = height / width.
    pub fn with_aspect(aspect: f64) -> Self {
        let half_y = (10.0 * aspect).clamp(1.0, 1000.0);
        Self {
            y_min: -half_y,
            y_max: half_y,
            ..Self::default()
        }
    }

    /// Shifts the view by fractions of its current width and height.
    pub fn pan(&mut self, fraction_x: f64, fraction_y: f64) {
        let dx = self.width() * fraction_x;
        let dy = self.height() * fraction_y;
        self.x_min += dx;
        self.x_max += dx;
        self.y_min += dy;
        self.y_max += dy;
    }

    /// Multiplies the y-range around its center by `factor`.
    pub fn rescale_height(&mut self, factor: f64) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let cy = (self.y_min + self.y_max) / 2.0;
        let half = (self.height() * factor / 2.0).clamp(MIN_SPAN, MAX_SPAN);
        self.y_min = cy - half;
        self.y_max = cy + half;
    }

    /// Scales the view around the point at fractions (`fx` from the left, `fy` from the top)
    /// of the view, so that point stays under the pointer; `factor < 1` zooms in.
    pub fn zoom_at(&mut self, factor: f64, fx: f64, fy: f64) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let px = self.x_min + fx * self.width();
        let py = self.y_max - fy * self.height();
        let width = (self.width() * factor).clamp(2.0 * MIN_SPAN, 2.0 * MAX_SPAN);
        let height = (self.height() * factor).clamp(2.0 * MIN_SPAN, 2.0 * MAX_SPAN);
        self.x_min = px - fx * width;
        self.x_max = self.x_min + width;
        self.y_max = py + fy * height;
        self.y_min = self.y_max - height;
    }

    /// Scales the view around its center; `factor < 1` zooms in.
    pub fn zoom(&mut self, factor: f64) {
        let cx = (self.x_min + self.x_max) / 2.0;
        let cy = (self.y_min + self.y_max) / 2.0;
        let half_w = (self.width() * factor / 2.0).clamp(MIN_SPAN, MAX_SPAN);
        let half_h = (self.height() * factor / 2.0).clamp(MIN_SPAN, MAX_SPAN);
        self.x_min = cx - half_w;
        self.x_max = cx + half_w;
        self.y_min = cy - half_h;
        self.y_max = cy + half_h;
    }
}

/// A formula entered by the user, with its parse result.
#[derive(Debug)]
pub struct Expression {
    text: String,
    compiled: Result<Box<Compiled>, ExprError>,
}

impl Expression {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let compiled = Compiled::parse(&text).map(Box::new);
        Self { text, compiled }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        *self = Self::new(text);
    }

    pub fn compiled(&self) -> Result<&Compiled, &ExprError> {
        self.compiled.as_ref().map(|compiled| &**compiled)
    }
}

/// Imported coordinate pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    pub name: String,
    pub points: Vec<(f64, f64)>,
}

#[derive(Debug)]
pub enum Source {
    Expression(Expression),
    Dataset(Dataset),
}

#[derive(Debug)]
pub struct Series {
    pub source: Source,
    pub color: Rgb,
    pub visible: bool,
}

impl Series {
    pub fn expression(text: impl Into<String>, color: Rgb) -> Self {
        Self {
            source: Source::Expression(Expression::new(text)),
            color,
            visible: true,
        }
    }

    pub fn dataset(dataset: Dataset, color: Rgb) -> Self {
        Self {
            source: Source::Dataset(dataset),
            color,
            visible: true,
        }
    }

    /// Text shown in lists and legends.
    pub fn label(&self) -> &str {
        match &self.source {
            Source::Expression(expr) => expr.text(),
            Source::Dataset(data) => &data.name,
        }
    }

    /// The parse error of an expression series, if any.
    pub fn error(&self) -> Option<&ExprError> {
        match &self.source {
            Source::Expression(expr) => expr.compiled().err(),
            Source::Dataset(_) => None,
        }
    }
}

/// Everything saved in a `.graph` file.
#[derive(Debug)]
pub struct Project {
    pub series: Vec<Series>,
    pub view: View,
    pub grid: bool,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            series: Vec::new(),
            view: View::default(),
            grid: true,
        }
    }
}

impl Project {
    /// A color not yet used by the existing series where possible.
    pub fn next_color(&self) -> Rgb {
        SERIES_PALETTE
            .iter()
            .copied()
            .find(|color| self.series.iter().all(|s| s.color != *color))
            .unwrap_or(SERIES_PALETTE[self.series.len() % SERIES_PALETTE.len()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_center() {
        let mut view = View::default();
        view.pan(0.5, 0.0);
        let center = (view.x_min + view.x_max) / 2.0;
        view.zoom(0.5);
        assert!((view.width() - 10.0).abs() < 1e-9);
        assert!(((view.x_min + view.x_max) / 2.0 - center).abs() < 1e-9);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut view = View::default();
        for _ in 0..200 {
            view.zoom(0.1);
        }
        assert!(view.is_valid());
        assert!(view.width() >= 2.0 * MIN_SPAN * 0.999);
    }

    #[test]
    fn pan_moves_by_fraction() {
        let mut view = View::default();
        view.pan(0.1, -0.25);
        assert!((view.x_min - -8.0).abs() < 1e-9);
        assert!((view.y_max - 5.0).abs() < 1e-9);
    }

    #[test]
    fn invalid_views_are_detected() {
        let view = View {
            x_min: 1.0,
            x_max: 1.0,
            ..View::default()
        };
        assert!(!view.is_valid());
        let view = View {
            y_max: f64::NAN,
            ..View::default()
        };
        assert!(!view.is_valid());
    }

    #[test]
    fn from_bounds_validates() {
        assert!(View::from_bounds(-1.0, 1.0, -2.0, 2.0).is_ok());
        assert!(View::from_bounds(1.0, -1.0, 0.0, 1.0).is_err());
        assert!(View::from_bounds(f64::NAN, 1.0, 0.0, 1.0).is_err());
        assert!(View::from_bounds(0.0, 1e-12, 0.0, 1.0).is_err());
        assert!(View::from_bounds(0.0, 1e12, 0.0, 1.0).is_err());
    }

    #[test]
    fn next_color_avoids_used() {
        let mut project = Project::default();
        project
            .series
            .push(Series::expression("x", SERIES_PALETTE[0]));
        assert_eq!(project.next_color(), SERIES_PALETTE[1]);
    }

    #[test]
    fn expression_reports_error() {
        let series = Series::expression("2z", SERIES_PALETTE[0]);
        assert!(series.error().is_some());
        assert!(
            Series::expression("2x", SERIES_PALETTE[0])
                .error()
                .is_none()
        );
    }
}

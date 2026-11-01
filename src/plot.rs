//! Scaling and sampling shared by the terminal view and the exporters.

use crate::model::{Series, Source, View};

/// Number of x samples used when exporting expressions.
pub const EXPORT_SAMPLES: usize = 1000;

/// A "nice" tick spacing (1, 2 or 5 × 10^n) giving roughly `target` ticks.
pub fn tick_step(span: f64, target: usize) -> f64 {
    let raw = span / target.max(1) as f64;
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let magnitude = 10f64.powf(raw.log10().floor());
    let normalized = raw / magnitude;
    let nice = if normalized < 1.5 {
        1.0
    } else if normalized < 3.5 {
        2.0
    } else if normalized < 7.5 {
        5.0
    } else {
        10.0
    };
    nice * magnitude
}

/// Multiples of `step` inside `[min, max]`.
pub fn ticks(min: f64, max: f64, step: f64) -> Vec<f64> {
    if !(step.is_finite() && step > 0.0 && min.is_finite() && max.is_finite()) {
        return Vec::new();
    }
    let first = (min / step).ceil() as i64;
    let last = (max / step).floor() as i64;
    if last - first > 1000 {
        return Vec::new();
    }
    (first..=last).map(|i| i as f64 * step).collect()
}

/// Formats a tick value with only as many decimals as `step` needs.
pub fn format_tick(value: f64, step: f64) -> String {
    if value.abs() < step * 1e-6 {
        return "0".to_string();
    }
    if value.abs() >= 1e6 || value.abs() < 1e-4 {
        return format!("{value:.1e}");
    }
    let decimals = (-step.log10().floor()).max(0.0) as usize;
    format!("{value:.decimals$}")
}

/// Evaluates `f` at `samples + 1` evenly spaced x values in `[x_min, x_max]`.
pub fn sample_function(
    f: impl Fn(f64) -> f64,
    x_min: f64,
    x_max: f64,
    samples: usize,
) -> Vec<(f64, f64)> {
    let samples = samples.max(1);
    (0..=samples)
        .map(|i| {
            let x = x_min + (x_max - x_min) * i as f64 / samples as f64;
            (x, f(x))
        })
        .collect()
}

/// Splits sampled points into continuous runs.
///
/// Runs break at non-finite values and at sign-flipping jumps larger than the
/// view height (vertical asymptotes such as `tan(x)`). Values far outside the
/// view are clamped so that line rasterization stays cheap.
pub fn split_segments(points: &[(f64, f64)], view: &View) -> Vec<Vec<(f64, f64)>> {
    let height = view.height();
    let low = view.y_min - 10.0 * height;
    let high = view.y_max + 10.0 * height;
    let mut segments: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut current: Vec<(f64, f64)> = Vec::new();
    let mut previous: Option<(f64, f64)> = None;

    for &(x, y) in points {
        if !y.is_finite() {
            flush(&mut segments, &mut current);
            previous = None;
            continue;
        }
        if let Some((_, prev_y)) = previous
            && (y - prev_y).abs() > height
            && (y > 0.0) != (prev_y > 0.0)
        {
            flush(&mut segments, &mut current);
        }
        current.push((x, y.clamp(low, high)));
        previous = Some((x, y));
    }
    flush(&mut segments, &mut current);
    segments
}

fn flush(segments: &mut Vec<Vec<(f64, f64)>>, current: &mut Vec<(f64, f64)>) {
    if !current.is_empty() {
        segments.push(std::mem::take(current));
    }
}

/// Drawable runs of points for a series in the given view.
pub fn series_segments(series: &Series, view: &View, samples: usize) -> Vec<Vec<(f64, f64)>> {
    match &series.source {
        Source::Expression(expr) => match expr.compiled() {
            Ok(compiled) => {
                let points = sample_function(|x| compiled.eval(x), view.x_min, view.x_max, samples);
                split_segments(&points, view)
            }
            Err(_) => Vec::new(),
        },
        Source::Dataset(data) => {
            if data.points.is_empty() {
                Vec::new()
            } else {
                vec![data.points.clone()]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_nice() {
        assert_eq!(tick_step(20.0, 10), 2.0);
        assert_eq!(tick_step(10.0, 10), 1.0);
        assert_eq!(tick_step(100.0, 8), 10.0);
        assert!((tick_step(0.3, 6) - 0.05).abs() < 1e-12);
    }

    #[test]
    fn ticks_cover_range() {
        let values = ticks(-10.0, 10.0, 5.0);
        assert_eq!(values, vec![-10.0, -5.0, 0.0, 5.0, 10.0]);
        assert!(ticks(0.0, 1.0, 0.0).is_empty());
        assert!(ticks(0.0, 1e9, 1.0).is_empty());
    }

    #[test]
    fn tick_labels_are_compact() {
        assert_eq!(format_tick(2.0, 1.0), "2");
        assert_eq!(format_tick(0.25, 0.05), "0.25");
        assert_eq!(format_tick(-0.0, 1.0), "0");
        assert_eq!(format_tick(3e-17, 1.0), "0");
        assert_eq!(format_tick(2_000_000.0, 500_000.0), "2.0e6");
    }

    #[test]
    fn sampling_includes_both_ends() {
        let points = sample_function(|x| x, 0.0, 1.0, 4);
        assert_eq!(points.len(), 5);
        assert_eq!(points[0], (0.0, 0.0));
        assert_eq!(points[4], (1.0, 1.0));
    }

    #[test]
    fn breaks_at_non_finite_values() {
        let view = View::default();
        let points = [(0.0, 1.0), (1.0, f64::NAN), (2.0, 2.0), (3.0, 3.0)];
        let segments = split_segments(&points, &view);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[1].len(), 2);
    }

    #[test]
    fn breaks_at_asymptotes() {
        let view = View::default();
        let points = [(-0.1, -50.0), (0.1, 50.0)];
        assert_eq!(split_segments(&points, &view).len(), 2);
        let steep_same_side = [(0.0, 15.0), (0.1, 45.0)];
        assert_eq!(split_segments(&steep_same_side, &view).len(), 1);
    }

    #[test]
    fn huge_values_are_clamped() {
        let view = View::default();
        let segments = split_segments(&[(0.0, 1e12), (1.0, 1e12)], &view);
        assert!(segments[0][0].1 <= 10.0 + 10.0 * 20.0);
    }
}

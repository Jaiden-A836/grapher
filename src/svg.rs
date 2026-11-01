//! SVG export of the current view.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;

use crate::fsutil::write_atomic;
use crate::model::{Project, Series, Source};
use crate::plot::{format_tick, series_segments, tick_step, ticks};
use crate::theme::{GRAPHITE, SLATE, STEEL, WARM_LIGHT};

const WIDTH: f64 = 800.0;
const HEIGHT: f64 = 600.0;
const MARGIN_LEFT: f64 = 56.0;
const MARGIN_RIGHT: f64 = 16.0;
const MARGIN_TOP: f64 = 16.0;
const MARGIN_BOTTOM: f64 = 36.0;
const SAMPLES: usize = 1000;
const MAX_LEGEND_ENTRIES: usize = 10;

/// Renders visible series over the project's view as a standalone SVG.
pub fn render(project: &Project) -> String {
    let view = &project.view;
    let left = MARGIN_LEFT;
    let top = MARGIN_TOP;
    let plot_w = WIDTH - MARGIN_LEFT - MARGIN_RIGHT;
    let plot_h = HEIGHT - MARGIN_TOP - MARGIN_BOTTOM;
    let map_x = |x: f64| left + (x - view.x_min) / view.width() * plot_w;
    let map_y = |y: f64| top + (view.y_max - y) / view.height() * plot_h;

    let mut svg = String::new();
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}" font-family="monospace" font-size="12">"#
    );
    let _ = writeln!(
        svg,
        r#"<rect width="{WIDTH}" height="{HEIGHT}" fill="{GRAPHITE}"/>"#
    );
    let _ = writeln!(
        svg,
        r#"<clipPath id="plot"><rect x="{left}" y="{top}" width="{plot_w}" height="{plot_h}"/></clipPath>"#
    );

    let x_step = tick_step(view.width(), 10);
    let y_step = tick_step(view.height(), 8);
    let x_ticks = ticks(view.x_min, view.x_max, x_step);
    let y_ticks = ticks(view.y_min, view.y_max, y_step);

    if project.grid {
        let _ = writeln!(svg, r#"<g stroke="{SLATE}" stroke-width="1">"#);
        for &x in &x_ticks {
            let px = map_x(x);
            let _ = writeln!(
                svg,
                r#"<line x1="{px:.2}" y1="{top}" x2="{px:.2}" y2="{:.2}"/>"#,
                top + plot_h
            );
        }
        for &y in &y_ticks {
            let py = map_y(y);
            let _ = writeln!(
                svg,
                r#"<line x1="{left}" y1="{py:.2}" x2="{:.2}" y2="{py:.2}"/>"#,
                left + plot_w
            );
        }
        svg.push_str("</g>\n");
    }

    let _ = writeln!(svg, r#"<g stroke="{STEEL}" stroke-width="1.5">"#);
    if (view.x_min..=view.x_max).contains(&0.0) {
        let px = map_x(0.0);
        let _ = writeln!(
            svg,
            r#"<line x1="{px:.2}" y1="{top}" x2="{px:.2}" y2="{:.2}"/>"#,
            top + plot_h
        );
    }
    if (view.y_min..=view.y_max).contains(&0.0) {
        let py = map_y(0.0);
        let _ = writeln!(
            svg,
            r#"<line x1="{left}" y1="{py:.2}" x2="{:.2}" y2="{py:.2}"/>"#,
            left + plot_w
        );
    }
    svg.push_str("</g>\n");

    let _ = writeln!(svg, r#"<g fill="{STEEL}" stroke="none">"#);
    for &x in &x_ticks {
        let _ = writeln!(
            svg,
            r#"<text x="{:.2}" y="{:.2}" text-anchor="middle">{}</text>"#,
            map_x(x),
            top + plot_h + 18.0,
            escape(&format_tick(x, x_step))
        );
    }
    for &y in &y_ticks {
        let _ = writeln!(
            svg,
            r#"<text x="{:.2}" y="{:.2}" text-anchor="end">{}</text>"#,
            left - 6.0,
            map_y(y) + 4.0,
            escape(&format_tick(y, y_step))
        );
    }
    svg.push_str("</g>\n");

    let _ = writeln!(
        svg,
        r#"<g clip-path="url(#plot)" fill="none" stroke-width="2" stroke-linejoin="round" stroke-linecap="round">"#
    );
    let visible: Vec<&Series> = project.series.iter().filter(|s| s.visible).collect();
    for series in &visible {
        let color = series.color;
        for segment in series_segments(series, view, SAMPLES) {
            let points: Vec<String> = segment
                .iter()
                .map(|&(x, y)| format!("{:.2},{:.2}", map_x(x), map_y(y)))
                .collect();
            let _ = writeln!(
                svg,
                r#"<polyline stroke="{color}" points="{}"/>"#,
                points.join(" ")
            );
            if matches!(series.source, Source::Dataset(_)) {
                for &(x, y) in &segment {
                    let _ = writeln!(
                        svg,
                        r#"<circle cx="{:.2}" cy="{:.2}" r="3" fill="{color}" stroke="none"/>"#,
                        map_x(x),
                        map_y(y)
                    );
                }
            }
        }
    }
    svg.push_str("</g>\n");

    let entries: Vec<&&Series> = visible
        .iter()
        .filter(|s| s.error().is_none())
        .take(MAX_LEGEND_ENTRIES)
        .collect();
    if !entries.is_empty() {
        let longest = entries
            .iter()
            .map(|s| s.label().chars().count())
            .max()
            .unwrap_or(0);
        let box_w = (longest as f64 * 7.3 + 46.0).min(plot_w - 16.0);
        let _ = writeln!(
            svg,
            r#"<rect x="{:.2}" y="{:.2}" width="{box_w:.2}" height="{:.2}" rx="3" fill="{GRAPHITE}" fill-opacity="0.85" stroke="{SLATE}"/>"#,
            left + 6.0,
            top + 6.0,
            entries.len() as f64 * 18.0 + 6.0
        );
    }
    let _ = writeln!(svg, r#"<g fill="{WARM_LIGHT}">"#);
    for (row, series) in entries.iter().enumerate() {
        let y = top + 16.0 + row as f64 * 18.0;
        let x = left + 12.0;
        let _ = writeln!(
            svg,
            r#"<rect x="{x}" y="{:.2}" width="14" height="4" fill="{}"/><text x="{:.2}" y="{y:.2}">{}</text>"#,
            y - 7.0,
            series.color,
            x + 22.0,
            escape(series.label())
        );
    }
    svg.push_str("</g>\n</svg>\n");
    svg
}

pub fn export(project: &Project, path: &Path) -> Result<()> {
    write_atomic(path, render(project).as_bytes())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Dataset, View};
    use crate::theme::SERIES_PALETTE;

    fn project() -> Project {
        let mut project = Project::default();
        project
            .series
            .push(Series::expression("y = x^2", SERIES_PALETTE[0]));
        let mut hidden = Series::expression("y = x", SERIES_PALETTE[1]);
        hidden.visible = false;
        project.series.push(hidden);
        project.series.push(Series::dataset(
            Dataset {
                name: "a<b&c.csv".into(),
                points: vec![(0.0, 0.0), (1.0, 1.0)],
            },
            SERIES_PALETTE[2],
        ));
        project
            .series
            .push(Series::expression("2z", SERIES_PALETTE[3]));
        project.view = View::default();
        project
    }

    #[test]
    fn renders_visible_series_only() {
        let svg = render(&project());
        assert!(svg.starts_with("<svg "));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains(&SERIES_PALETTE[0].to_string()));
        assert!(svg.contains(&SERIES_PALETTE[2].to_string()));
        assert!(!svg.contains(&SERIES_PALETTE[1].to_string()));
        assert_eq!(svg.matches("<circle").count(), 2);
    }

    #[test]
    fn escapes_labels_and_skips_invalid_series() {
        let svg = render(&project());
        assert!(svg.contains("a&lt;b&amp;c.csv"));
        assert!(!svg.contains(">2z<"));
    }

    #[test]
    fn legend_has_a_backdrop_and_is_well_formed() {
        let svg = render(&project());
        assert!(svg.contains(r#"fill-opacity="0.85""#));
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
        assert_eq!(svg.matches("<g").count(), svg.matches("</g>").count());
    }

    #[test]
    fn grid_can_be_disabled() {
        let mut project = project();
        let with_grid = render(&project).matches("<line").count();
        project.grid = false;
        assert!(render(&project).matches("<line").count() < with_grid);
    }
}

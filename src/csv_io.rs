//! CSV import of coordinate datasets and CSV export of graph data.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::model::{Dataset, Project, Source};
use crate::plot::{EXPORT_SAMPLES, sample_function};

/// Reads a dataset from a CSV file. The dataset is named after the file.
pub fn import(path: &Path) -> Result<Dataset> {
    let file = File::open(path).with_context(|| format!("could not open {}", path.display()))?;
    let name = path
        .file_name()
        .map_or_else(|| "data".to_string(), |n| n.to_string_lossy().into_owned());
    parse(file, name).with_context(|| format!("could not import {}", path.display()))
}

/// Parses CSV text with one `x,y` pair per row. A single column is plotted
/// against its row index, and a non-numeric first row is treated as a header.
pub fn parse(reader: impl Read, name: String) -> Result<Dataset> {
    let mut csv = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(reader);

    let mut points = Vec::new();
    let mut first_row = true;
    for record in csv.records() {
        let record = record.context("malformed CSV")?;
        let line = record.position().map_or(0, |p| p.line());
        if record.iter().all(str::is_empty) {
            continue;
        }
        let numbers: Option<Vec<f64>> = record.iter().map(|f| f.parse::<f64>().ok()).collect();
        let is_header = first_row
            && record
                .iter()
                .next()
                .is_some_and(|f| f.parse::<f64>().is_err());
        first_row = false;
        if is_header {
            continue;
        }
        let Some(numbers) = numbers.filter(|n| n.iter().all(|v| v.is_finite())) else {
            bail!("line {line}: expected numeric values");
        };
        match numbers[..] {
            [y] => points.push((points.len() as f64, y)),
            [x, y, ..] => points.push((x, y)),
            [] => {}
        }
    }
    if points.is_empty() {
        bail!("no numeric data rows found");
    }
    Ok(Dataset { name, points })
}

/// Writes `series,x,y` rows for every visible series. Expressions are sampled
/// across the project's current x-range; non-finite samples are skipped.
pub fn write(project: &Project, writer: impl Write) -> Result<()> {
    let mut csv = csv::Writer::from_writer(writer);
    csv.write_record(["series", "x", "y"])?;
    for series in project.series.iter().filter(|s| s.visible) {
        let points = match &series.source {
            Source::Expression(expr) => match expr.compiled() {
                Ok(compiled) => sample_function(
                    |x| compiled.eval(x),
                    project.view.x_min,
                    project.view.x_max,
                    EXPORT_SAMPLES,
                ),
                Err(_) => continue,
            },
            Source::Dataset(data) => data.points.clone(),
        };
        for (x, y) in points.into_iter().filter(|(_, y)| y.is_finite()) {
            csv.write_record([series.label(), &x.to_string(), &y.to_string()])?;
        }
    }
    csv.flush()?;
    Ok(())
}

pub fn export(project: &Project, path: &Path) -> Result<()> {
    let mut buffer = Vec::new();
    write(project, &mut buffer)?;
    fs::write(path, buffer).with_context(|| format!("could not write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Series, View};
    use crate::theme::SERIES_PALETTE;

    fn parse_str(text: &str) -> Result<Dataset> {
        parse(text.as_bytes(), "test.csv".into())
    }

    #[test]
    fn parses_pairs_with_header() {
        let data = parse_str("x,y\n0,1\n1.5,-2\n\n2,3e1\n").unwrap();
        assert_eq!(data.points, vec![(0.0, 1.0), (1.5, -2.0), (2.0, 30.0)]);
    }

    #[test]
    fn parses_without_header_and_extra_columns() {
        assert!(parse_str(" 1 , 2 , label\n3,4\n").is_err());
        let data = parse_str("1,2\n3,4,5\n").unwrap();
        assert_eq!(data.points, vec![(1.0, 2.0), (3.0, 4.0)]);
    }

    #[test]
    fn single_column_uses_index() {
        let data = parse_str("5\n7\n").unwrap();
        assert_eq!(data.points, vec![(0.0, 5.0), (1.0, 7.0)]);
    }

    #[test]
    fn reports_bad_rows() {
        let err = parse_str("x,y\n1,2\n3,oops\n").unwrap_err().to_string();
        assert!(err.contains("line 3"), "{err}");
        assert!(parse_str("x,y\n").is_err());
        assert!(parse_str("1,inf\n").is_err());
    }

    #[test]
    fn export_writes_visible_series() {
        let mut project = Project {
            view: View {
                x_min: 0.0,
                x_max: 1.0,
                ..View::default()
            },
            ..Project::default()
        };
        project
            .series
            .push(Series::expression("y = 2x", SERIES_PALETTE[0]));
        let mut hidden = Series::expression("x", SERIES_PALETTE[1]);
        hidden.visible = false;
        project.series.push(hidden);
        project.series.push(Series::dataset(
            Dataset {
                name: "a,b".into(),
                points: vec![(1.0, 2.0)],
            },
            SERIES_PALETTE[2],
        ));

        let mut out = Vec::new();
        write(&project, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "series,x,y");
        assert_eq!(lines.len(), 1 + EXPORT_SAMPLES + 1 + 1);
        assert_eq!(lines[1], "y = 2x,0,0");
        assert_eq!(lines.last().unwrap(), &"\"a,b\",1,2");
    }
}

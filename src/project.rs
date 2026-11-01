//! The native, versioned `.graph` project format (TOML).

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::fsutil::write_atomic;
use crate::model::{Dataset, Project, Series, Source, View};
use crate::theme::Rgb;

/// Format version written by this build; newer files are rejected.
pub const FORMAT_VERSION: u32 = 1;

const FILE_HEADER: &str = "# Grapher project\n";

#[derive(Serialize, Deserialize)]
struct ProjectFile {
    version: u32,
    view: ViewFile,
    #[serde(default, rename = "series")]
    series: Vec<SeriesFile>,
}

#[derive(Serialize, Deserialize)]
struct ViewFile {
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    #[serde(default = "default_grid")]
    grid: bool,
}

fn default_grid() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct SeriesFile {
    #[serde(flatten)]
    source: SourceFile,
    color: String,
    #[serde(default = "default_visible")]
    visible: bool,
}

fn default_visible() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum SourceFile {
    Expression { text: String },
    Dataset { name: String, points: Vec<[f64; 2]> },
}

#[derive(Deserialize)]
struct VersionOnly {
    version: u32,
}

/// Serializes a project to `.graph` text.
pub fn to_string(project: &Project) -> Result<String> {
    let file = ProjectFile {
        version: FORMAT_VERSION,
        view: ViewFile {
            x_min: project.view.x_min,
            x_max: project.view.x_max,
            y_min: project.view.y_min,
            y_max: project.view.y_max,
            grid: project.grid,
        },
        series: project
            .series
            .iter()
            .map(|series| SeriesFile {
                source: match &series.source {
                    Source::Expression(expr) => SourceFile::Expression {
                        text: expr.text().to_string(),
                    },
                    Source::Dataset(data) => SourceFile::Dataset {
                        name: data.name.clone(),
                        points: data.points.iter().map(|&(x, y)| [x, y]).collect(),
                    },
                },
                color: series.color.to_string(),
                visible: series.visible,
            })
            .collect(),
    };
    let body = toml::to_string(&file).context("could not encode project")?;
    Ok(format!("{FILE_HEADER}{body}"))
}

/// Parses `.graph` text.
pub fn from_str(text: &str) -> Result<Project> {
    let VersionOnly { version } = toml::from_str(text).context("not a valid .graph file")?;
    if version == 0 || version > FORMAT_VERSION {
        bail!("unsupported .graph version {version} (this build reads up to {FORMAT_VERSION})");
    }
    let file: ProjectFile = toml::from_str(text).context("not a valid .graph file")?;

    let view = View::from_bounds(
        file.view.x_min,
        file.view.x_max,
        file.view.y_min,
        file.view.y_max,
    )
    .map_err(|reason| anyhow::anyhow!("invalid view in .graph file: {reason}"))?;

    let series = file
        .series
        .into_iter()
        .map(|entry| {
            let color: Rgb = entry.color.parse().map_err(anyhow::Error::msg)?;
            let mut series = match entry.source {
                SourceFile::Expression { text } => Series::expression(text, color),
                SourceFile::Dataset { name, points } => {
                    if points.iter().flatten().any(|v| !v.is_finite()) {
                        bail!("dataset '{name}' contains a non-finite value");
                    }
                    Series::dataset(
                        Dataset {
                            name,
                            points: points.into_iter().map(|[x, y]| (x, y)).collect(),
                        },
                        color,
                    )
                }
            };
            series.visible = entry.visible;
            Ok(series)
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(Project {
        series,
        view,
        grid: file.view.grid,
    })
}

pub fn save(project: &Project, path: &Path) -> Result<()> {
    let text = to_string(project)?;
    write_atomic(path, text.as_bytes())
}

pub fn load(path: &Path) -> Result<Project> {
    let text =
        fs::read_to_string(path).with_context(|| format!("could not read {}", path.display()))?;
    from_str(&text).with_context(|| format!("could not load {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::SERIES_PALETTE;

    fn sample_project() -> Project {
        let mut hidden = Series::expression("y = sin(x)", SERIES_PALETTE[1]);
        hidden.visible = false;
        Project {
            series: vec![
                Series::expression("y = x^2", SERIES_PALETTE[0]),
                hidden,
                Series::dataset(
                    Dataset {
                        name: "data.csv".into(),
                        points: vec![(0.0, 1.5), (1.0, -2.25)],
                    },
                    SERIES_PALETTE[2],
                ),
            ],
            view: View {
                x_min: -3.5,
                x_max: 12.0,
                y_min: -1.0,
                y_max: 8.25,
            },
            grid: false,
        }
    }

    #[test]
    fn round_trip_preserves_everything() {
        let original = sample_project();
        let loaded = from_str(&to_string(&original).unwrap()).unwrap();

        assert_eq!(loaded.view, original.view);
        assert!(!loaded.grid);
        assert_eq!(loaded.series.len(), 3);
        assert_eq!(loaded.series[0].label(), "y = x^2");
        assert_eq!(loaded.series[0].color, SERIES_PALETTE[0]);
        assert!(loaded.series[0].visible);
        assert!(!loaded.series[1].visible);
        match &loaded.series[2].source {
            Source::Dataset(data) => {
                assert_eq!(data.name, "data.csv");
                assert_eq!(data.points, vec![(0.0, 1.5), (1.0, -2.25)]);
            }
            Source::Expression(_) => panic!("expected dataset"),
        }
    }

    #[test]
    fn file_is_human_readable() {
        let text = to_string(&sample_project()).unwrap();
        assert!(text.contains("version = 1"));
        assert!(text.contains("text = \"y = x^2\""));
        assert!(text.contains("color = \"#4FB3E8\""));
    }

    #[test]
    fn rejects_future_versions() {
        let text = "version = 99\n[view]\nx_min=0\nx_max=1\ny_min=0\ny_max=1\n";
        let err = from_str(text).unwrap_err().to_string();
        assert!(err.contains("unsupported"), "{err}");
    }

    #[test]
    fn rejects_bad_files() {
        assert!(from_str("this is not toml = = =").is_err());
        assert!(from_str("[view]\nx_min=0").is_err());
        let bad_view = "version = 1\n[view]\nx_min=1\nx_max=1\ny_min=0\ny_max=1\n";
        assert!(from_str(bad_view).is_err());
        let bad_color = "version = 1\n[view]\nx_min=0\nx_max=1\ny_min=0\ny_max=1\n\
            [[series]]\nkind=\"expression\"\ntext=\"x\"\ncolor=\"red\"\n";
        assert!(from_str(bad_color).is_err());
    }

    #[test]
    fn rejects_non_finite_dataset_values_and_extreme_views() {
        let head = "version = 1\n[view]\nx_min=0\nx_max=1\ny_min=0\ny_max=1\n";
        let nan = format!(
            "{head}[[series]]\nkind=\"dataset\"\nname=\"d\"\npoints=[[0.0, nan]]\ncolor=\"#4FB3E8\"\n"
        );
        let err = from_str(&nan).unwrap_err().to_string();
        assert!(err.contains("non-finite"), "{err}");
        let tiny = "version = 1\n[view]\nx_min=0\nx_max=1e-12\ny_min=0\ny_max=1\n";
        assert!(from_str(tiny).is_err());
    }

    #[test]
    fn save_and_load_use_files() {
        let path = std::env::temp_dir().join(format!("grapher-test-{}.graph", std::process::id()));
        save(&sample_project(), &path).unwrap();
        let loaded = load(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(loaded.series.len(), 3);
        assert!(load(&path).is_err());
    }
}

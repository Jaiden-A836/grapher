//! Application state and the operations the key bindings trigger.

mod keys;
mod mouse;

use std::env;
use std::path::{Path, PathBuf};

use anyhow::Result;
use forge_ui::kit::HitMap;
use ratatui::layout::Rect;
use std::time::Instant;

use crate::input::TextInput;
use crate::model::{Project, Series, Source, View};
use crate::theme::next_series_color;
use crate::{csv_io, project, svg};

const PAN_STEP: f64 = 0.1;
const ZOOM_IN: f64 = 0.8;
const ZOOM_OUT: f64 = 1.25;

/// What a pressed region of the screen does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    /// The same as pressing this key in normal mode.
    Key(char),
    /// An expression row.
    Series(usize),
    /// The show/hide marker of an expression row.
    Toggle(usize),
    /// The plot area.
    Plot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Panel,
    Plot,
}

#[derive(Debug)]
pub struct EditState {
    pub input: TextInput,
    /// Text to restore on cancel; `None` for an expression that was just added.
    original: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    Open,
    SaveAs,
    ImportCsv,
    ExportCsv,
    ExportSvg,
    SetBounds,
}

impl PromptKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open .graph",
            Self::SaveAs => "Save as",
            Self::ImportCsv => "Import CSV",
            Self::ExportCsv => "Export CSV",
            Self::ExportSvg => "Export SVG",
            Self::SetBounds => "Bounds x_min x_max y_min y_max",
        }
    }
}

#[derive(Debug)]
pub struct PromptState {
    pub kind: PromptKind,
    pub input: TextInput,
    /// Set once the user was warned that the target file already exists.
    overwrite_warned: bool,
}

impl PromptState {
    /// An edit invalidates the "file exists" warning for the old path.
    pub(super) fn reset_overwrite_warning(&mut self) {
        self.overwrite_warned = false;
    }
}

#[derive(Debug)]
pub enum Mode {
    Normal,
    Edit(EditState),
    Prompt(PromptState),
}

/// A destructive action waiting for a second key press to confirm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Armed {
    Quit,
    Open,
}

#[derive(Debug, Clone)]
pub struct Status {
    pub text: String,
    pub is_error: bool,
}

pub struct App {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub selected: usize,
    pub focus: Focus,
    pub mode: Mode,
    pub status: Option<Status>,
    pub dirty: bool,
    pub should_quit: bool,
    /// Rows scrolled off the top of the expression panel (managed by the UI).
    pub panel_scroll: usize,
    /// Action awaiting a repeat key press to confirm.
    armed: Option<Armed>,
    /// The action that was armed when the current key arrived.
    confirm: Option<Armed>,
    /// Height / width of the plot area in braille dots, reported by the UI.
    plot_aspect: f64,
    plot_size: (u16, u16),
    fit_pending: bool,
    pub hits: HitMap<Hit>,
    /// The plot's cells, as drawn last frame.
    pub plot_rect: Rect,
    drag: Option<(u16, u16)>,
    last_click: Option<(Instant, usize)>,
}

impl App {
    /// A fresh session. With an empty project the first expression is opened
    /// for editing right away.
    pub fn new(project: Project, path: Option<PathBuf>, fit_view: bool) -> Self {
        let mut app = Self {
            project,
            path,
            selected: 0,
            focus: Focus::Panel,
            mode: Mode::Normal,
            status: None,
            dirty: false,
            should_quit: false,
            panel_scroll: 0,
            armed: None,
            confirm: None,
            plot_aspect: 0.6,
            plot_size: (0, 0),
            fit_pending: fit_view,
            hits: HitMap::default(),
            plot_rect: Rect::default(),
            drag: None,
            last_click: None,
        };
        if app.project.series.is_empty() {
            app.add_expression();
        }
        app
    }

    pub fn set_status(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            is_error: false,
        });
    }

    pub fn set_error(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            is_error: true,
        });
    }

    fn report(&mut self, result: Result<String>) {
        match result {
            Ok(message) => self.set_status(message),
            Err(err) => self.set_error(format!("{err:#}")),
        }
    }

    // --- view -------------------------------------------------------------

    /// Called by the UI each frame with the plot area size in braille dots.
    pub fn set_plot_size(&mut self, width: u16, height: u16) {
        if width == 0 || height == 0 {
            return;
        }
        let old_aspect = self.plot_aspect;
        self.plot_aspect = f64::from(height) / f64::from(width);
        if self.fit_pending {
            self.project.view = View::with_aspect(self.plot_aspect);
            self.fit_pending = false;
        } else if self.plot_size != (0, 0) && self.plot_size != (width, height) {
            // Keep the x-range and the unit ratio when the terminal is resized.
            self.project
                .view
                .rescale_height(self.plot_aspect / old_aspect);
        }
        self.plot_size = (width, height);
    }

    pub fn pan(&mut self, fraction_x: f64, fraction_y: f64) {
        self.project
            .view
            .pan(fraction_x * PAN_STEP, fraction_y * PAN_STEP);
    }

    /// Pans by half a screen.
    pub fn pan_page(&mut self, fraction_x: f64, fraction_y: f64) {
        self.project.view.pan(fraction_x * 0.5, fraction_y * 0.5);
    }

    pub fn zoom_in(&mut self) {
        self.project.view.zoom(ZOOM_IN);
    }

    pub fn zoom_out(&mut self) {
        self.project.view.zoom(ZOOM_OUT);
    }

    pub fn reset_view(&mut self) {
        self.project.view = View::with_aspect(self.plot_aspect);
        self.set_status("View reset");
    }

    /// Shows the whole selected dataset with a small margin.
    pub fn fit_view_to_selected_dataset(&mut self) {
        let Some(Source::Dataset(data)) = self.selected_series().map(|s| &s.source) else {
            return;
        };
        let bounds = |values: &mut dyn Iterator<Item = f64>| {
            let (min, max) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
            let margin = if max > min { (max - min) * 0.05 } else { 1.0 };
            (min - margin, max + margin)
        };
        let (x_min, x_max) = bounds(&mut data.points.iter().map(|p| p.0));
        let (y_min, y_max) = bounds(&mut data.points.iter().map(|p| p.1));
        let view = View {
            x_min,
            x_max,
            y_min,
            y_max,
        };
        if view.is_valid() {
            self.project.view = view;
            self.fit_pending = false;
        }
    }

    pub fn toggle_grid(&mut self) {
        self.project.grid = !self.project.grid;
        self.dirty = true;
    }

    // --- series -----------------------------------------------------------

    pub fn selected_series(&self) -> Option<&Series> {
        self.project.series.get(self.selected)
    }

    pub fn select_next(&mut self) {
        if self.selected + 1 < self.project.series.len() {
            self.selected += 1;
        }
    }

    pub fn select_previous(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    /// Appends an empty expression and starts editing it.
    pub fn add_expression(&mut self) {
        let color = self.project.next_color();
        self.project.series.push(Series::expression("", color));
        self.selected = self.project.series.len() - 1;
        self.focus = Focus::Panel;
        self.mode = Mode::Edit(EditState {
            input: TextInput::default(),
            original: None,
        });
    }

    pub fn begin_edit(&mut self) {
        let Some(Source::Expression(expr)) = self.selected_series().map(|s| &s.source) else {
            if self.selected_series().is_some() {
                self.set_error("Datasets cannot be edited");
            }
            return;
        };
        let text = expr.text().to_string();
        self.mode = Mode::Edit(EditState {
            input: TextInput::new(text.clone()),
            original: Some(text),
        });
    }

    /// Pushes the edit buffer into the expression so the graph updates live.
    pub fn apply_edit(&mut self) {
        let Mode::Edit(edit) = &self.mode else { return };
        let text = edit.input.text().to_string();
        if let Some(Source::Expression(expr)) = self
            .project
            .series
            .get_mut(self.selected)
            .map(|s| &mut s.source)
        {
            expr.set_text(text);
        }
    }

    pub fn commit_edit(&mut self) {
        let Mode::Edit(edit) = std::mem::replace(&mut self.mode, Mode::Normal) else {
            return;
        };
        let text = edit.input.text().trim().to_string();
        if text.is_empty() {
            self.remove_selected();
            if edit.original.is_some() {
                self.set_status("Removed empty expression");
            }
            return;
        }
        if edit.original.as_deref() != Some(text.as_str()) {
            self.dirty = true;
        }
        if let Some(Source::Expression(expr)) = self
            .project
            .series
            .get_mut(self.selected)
            .map(|s| &mut s.source)
        {
            expr.set_text(text);
        }
        match self.selected_series().and_then(Series::error) {
            Some(err) => {
                let message = err.to_string();
                self.set_error(message);
            }
            None => self.status = None,
        }
    }

    pub fn cancel_edit(&mut self) {
        let Mode::Edit(edit) = std::mem::replace(&mut self.mode, Mode::Normal) else {
            return;
        };
        match edit.original {
            None => self.remove_selected(),
            Some(text) => {
                if let Some(Source::Expression(expr)) = self
                    .project
                    .series
                    .get_mut(self.selected)
                    .map(|s| &mut s.source)
                {
                    expr.set_text(text);
                }
            }
        }
    }

    pub fn remove_selected(&mut self) {
        if self.selected < self.project.series.len() {
            self.project.series.remove(self.selected);
            self.dirty = true;
        }
        self.selected = self
            .selected
            .min(self.project.series.len().saturating_sub(1));
    }

    pub fn toggle_selected(&mut self) {
        if let Some(series) = self.project.series.get_mut(self.selected) {
            series.visible = !series.visible;
            self.dirty = true;
        }
    }

    pub fn cycle_selected_color(&mut self) {
        if let Some(series) = self.project.series.get_mut(self.selected) {
            series.color = next_series_color(series.color);
            self.dirty = true;
        }
    }

    // --- files ------------------------------------------------------------

    /// Starts a path prompt, pre-filled with a sensible default.
    pub fn begin_prompt(&mut self, kind: PromptKind) {
        let default = match kind {
            PromptKind::Open | PromptKind::ImportCsv => String::new(),
            PromptKind::SaveAs => self
                .path
                .as_deref()
                .map_or_else(|| "graph.graph".to_string(), display_path),
            PromptKind::ExportCsv => self.sibling_name("csv"),
            PromptKind::ExportSvg => self.sibling_name("svg"),
            PromptKind::SetBounds => {
                let v = &self.project.view;
                [v.x_min, v.x_max, v.y_min, v.y_max]
                    .map(format_number)
                    .join(" ")
            }
        };
        self.status = None;
        self.mode = Mode::Prompt(PromptState {
            kind,
            input: TextInput::suggested(default),
            overwrite_warned: false,
        });
    }

    fn sibling_name(&self, extension: &str) -> String {
        self.path.as_deref().map_or_else(
            || format!("graph.{extension}"),
            |path| display_path(&path.with_extension(extension)),
        )
    }

    pub fn finish_prompt(&mut self) {
        let Mode::Prompt(prompt) = std::mem::replace(&mut self.mode, Mode::Normal) else {
            return;
        };
        let raw = prompt.input.text().trim();
        if raw.is_empty() {
            return;
        }
        if prompt.kind == PromptKind::SetBounds {
            let result = parse_bounds(raw).map_err(anyhow::Error::msg).map(|view| {
                self.project.view = view;
                self.fit_pending = false;
                "View updated".to_string()
            });
            if result.is_err() {
                // Keep the prompt open so the numbers can be corrected.
                self.mode = Mode::Prompt(prompt);
            }
            self.report(result);
            return;
        }
        let path = expand_home(raw);
        let path = if prompt.kind == PromptKind::SaveAs {
            with_default_extension(path, "graph")
        } else {
            path
        };
        let writes_file = matches!(
            prompt.kind,
            PromptKind::SaveAs | PromptKind::ExportCsv | PromptKind::ExportSvg
        );
        let is_current_project =
            prompt.kind == PromptKind::SaveAs && self.path.as_deref() == Some(path.as_path());
        if writes_file && !prompt.overwrite_warned && !is_current_project && path.exists() {
            let message = format!(
                "{} exists. Enter again to overwrite, Esc to cancel",
                path.display()
            );
            self.mode = Mode::Prompt(PromptState {
                overwrite_warned: true,
                ..prompt
            });
            self.set_error(message);
            return;
        }
        let result = match prompt.kind {
            PromptKind::Open => self.open_file(&path),
            PromptKind::SaveAs => self.save_to(path),
            PromptKind::SetBounds => unreachable!("handled above"),
            PromptKind::ImportCsv => self.import_csv(&path),
            PromptKind::ExportCsv => csv_io::export(&self.project, &path)
                .map(|()| format!("Exported {}", path.display())),
            PromptKind::ExportSvg => {
                svg::export(&self.project, &path).map(|()| format!("Exported {}", path.display()))
            }
        };
        self.report(result);
    }

    fn open_file(&mut self, path: &Path) -> Result<String> {
        let loaded = project::load(path)?;
        self.project = loaded;
        self.path = Some(path.to_path_buf());
        self.selected = 0;
        self.dirty = false;
        self.fit_pending = false;
        Ok(format!("Opened {}", path.display()))
    }

    fn import_csv(&mut self, path: &Path) -> Result<String> {
        let dataset = csv_io::import(path)?;
        let count = dataset.points.len();
        let color = self.project.next_color();
        self.project.series.push(Series::dataset(dataset, color));
        self.selected = self.project.series.len() - 1;
        self.dirty = true;
        self.fit_view_to_selected_dataset();
        Ok(format!("Imported {count} points from {}", path.display()))
    }

    fn save_to(&mut self, path: PathBuf) -> Result<String> {
        project::save(&self.project, &path)?;
        let message = format!("Saved {}", path.display());
        self.path = Some(path);
        self.dirty = false;
        Ok(message)
    }

    /// Saves to the current path, asking for one if there is none.
    pub fn save(&mut self) {
        match self.path.clone() {
            Some(path) => {
                let result = self.save_to(path);
                self.report(result);
            }
            None => self.begin_prompt(PromptKind::SaveAs),
        }
    }

    pub fn request_open(&mut self) {
        if self.confirm_discard(Armed::Open, "open another file") {
            self.begin_prompt(PromptKind::Open);
        }
    }

    pub fn request_quit(&mut self) {
        if self.confirm_discard(Armed::Quit, "quit") {
            self.should_quit = true;
        }
    }

    /// True when the action may proceed; otherwise asks for a repeat key press.
    fn confirm_discard(&mut self, action: Armed, verb: &str) -> bool {
        if !self.dirty || self.confirm == Some(action) {
            return true;
        }
        self.armed = Some(action);
        self.set_error(format!(
            "Unsaved changes. Press the same key again to {verb} anyway, or w to save"
        ));
        false
    }
}

fn format_number(value: f64) -> String {
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn parse_bounds(raw: &str) -> Result<View, String> {
    let numbers: Result<Vec<f64>, _> = raw
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .map(str::parse::<f64>)
        .collect();
    match numbers.as_deref() {
        Ok(&[x_min, x_max, y_min, y_max]) => View::from_bounds(x_min, x_max, y_min, y_max),
        Ok(_) => Err("expected four numbers: x_min x_max y_min y_max".to_string()),
        Err(_) => Err("bounds must be numbers".to_string()),
    }
}

fn display_path(path: &Path) -> String {
    path.display().to_string()
}

fn expand_home(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

fn with_default_extension(path: PathBuf, extension: &str) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension(extension)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::SERIES_PALETTE;
    use ratatui::crossterm::event::{KeyCode, KeyEvent};

    fn app_with(texts: &[&str]) -> App {
        let mut project = Project::default();
        for (i, text) in texts.iter().enumerate() {
            project
                .series
                .push(Series::expression(*text, SERIES_PALETTE[i % 6]));
        }
        App::new(project, None, false)
    }

    fn type_text(app: &mut App, text: &str) {
        if let Mode::Edit(edit) = &mut app.mode {
            for c in text.chars() {
                edit.input.insert(c);
            }
        }
        app.apply_edit();
    }

    #[test]
    fn empty_project_starts_editing_new_expression() {
        let app = App::new(Project::default(), None, true);
        assert!(matches!(app.mode, Mode::Edit(_)));
        assert_eq!(app.project.series.len(), 1);
    }

    #[test]
    fn adding_and_committing_an_expression() {
        let mut app = app_with(&["x"]);
        app.add_expression();
        type_text(&mut app, "y = x^2");
        assert!(app.selected_series().unwrap().error().is_none());
        app.commit_edit();
        assert_eq!(app.project.series.len(), 2);
        assert_eq!(app.project.series[1].label(), "y = x^2");
        assert!(app.dirty);
        assert!(matches!(app.mode, Mode::Normal));
    }

    #[test]
    fn cancelling_new_expression_removes_it() {
        let mut app = app_with(&["x"]);
        app.add_expression();
        type_text(&mut app, "x^3");
        app.cancel_edit();
        assert_eq!(app.project.series.len(), 1);
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn cancelling_edit_restores_text() {
        let mut app = app_with(&["x"]);
        app.begin_edit();
        type_text(&mut app, "+1");
        assert_eq!(app.project.series[0].label(), "x+1");
        app.cancel_edit();
        assert_eq!(app.project.series[0].label(), "x");
        assert!(!app.dirty);
    }

    #[test]
    fn invalid_expression_reports_status() {
        let mut app = app_with(&["x"]);
        app.add_expression();
        type_text(&mut app, "2z");
        app.commit_edit();
        let status = app.status.as_ref().unwrap();
        assert!(status.is_error);
        assert!(status.text.contains("unknown name 'z'"));
    }

    #[test]
    fn toggle_remove_and_color() {
        let mut app = app_with(&["x", "x^2"]);
        let before = app.project.series[0].color;
        app.cycle_selected_color();
        assert_ne!(app.project.series[0].color, before);
        app.toggle_selected();
        assert!(!app.project.series[0].visible);
        app.remove_selected();
        assert_eq!(app.project.series.len(), 1);
        assert_eq!(app.project.series[0].label(), "x^2");
    }

    #[test]
    fn selection_is_bounded() {
        let mut app = app_with(&["x", "x^2"]);
        app.select_previous();
        assert_eq!(app.selected, 0);
        app.select_next();
        app.select_next();
        assert_eq!(app.selected, 1);
    }

    #[test]
    fn reset_view_uses_plot_aspect() {
        let mut app = app_with(&["x"]);
        app.set_plot_size(200, 100);
        app.pan(1.0, 1.0);
        app.zoom_in();
        app.reset_view();
        assert_eq!(app.project.view, View::with_aspect(0.5));
    }

    #[test]
    fn import_csv_fits_view_to_data() {
        let path = env::temp_dir().join(format!("grapher-app-{}.csv", std::process::id()));
        std::fs::write(&path, "x,y\n0,100\n10,200\n").unwrap();
        let mut app = app_with(&["x"]);
        app.begin_prompt(PromptKind::ImportCsv);
        if let Mode::Prompt(prompt) = &mut app.mode {
            prompt.input = TextInput::new(path.display().to_string());
        }
        app.finish_prompt();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(app.project.series.len(), 2);
        assert!(app.dirty);
        let view = app.project.view;
        assert!(view.x_min < 0.0 && view.x_max > 10.0);
        assert!(view.y_min < 100.0 && view.y_max > 200.0);
    }

    #[test]
    fn quit_requires_confirmation_when_dirty() {
        let mut app = app_with(&["x"]);
        app.dirty = true;
        app.handle_key(KeyEvent::from(KeyCode::Char('q')));
        assert!(!app.should_quit);
        app.handle_key(KeyEvent::from(KeyCode::Char('q')));
        assert!(app.should_quit);
    }

    #[test]
    fn other_key_cancels_quit_confirmation() {
        let mut app = app_with(&["x"]);
        app.dirty = true;
        app.handle_key(KeyEvent::from(KeyCode::Char('q')));
        app.handle_key(KeyEvent::from(KeyCode::Char('g')));
        app.handle_key(KeyEvent::from(KeyCode::Char('q')));
        assert!(!app.should_quit);
    }

    #[test]
    fn save_and_open_round_trip() {
        let path = env::temp_dir().join(format!("grapher-app-{}.graph", std::process::id()));
        let mut app = app_with(&["x^2", "sin(x)"]);
        app.toggle_selected();
        app.path = Some(path.clone());
        app.save();
        assert!(!app.dirty);

        let mut other = app_with(&["x"]);
        other.begin_prompt(PromptKind::Open);
        if let Mode::Prompt(prompt) = &mut other.mode {
            prompt.input = TextInput::new(path.display().to_string());
        }
        other.finish_prompt();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(other.project.series.len(), 2);
        assert!(!other.project.series[0].visible);
        assert_eq!(other.path.as_deref(), Some(path.as_path()));
    }

    #[test]
    fn opening_a_missing_file_reports_error() {
        let mut app = app_with(&["x"]);
        app.begin_prompt(PromptKind::Open);
        if let Mode::Prompt(prompt) = &mut app.mode {
            prompt.input = TextInput::new("/nonexistent/none.graph");
        }
        app.finish_prompt();
        assert!(app.status.as_ref().unwrap().is_error);
        assert_eq!(app.project.series.len(), 1);
    }

    fn submit_prompt(app: &mut App, kind: PromptKind, text: &str) {
        app.begin_prompt(kind);
        if let Mode::Prompt(prompt) = &mut app.mode {
            prompt.input = TextInput::new(text);
        }
        app.finish_prompt();
    }

    #[test]
    fn bounds_prompt_sets_view_and_rejects_bad_input() {
        let mut app = app_with(&["x"]);
        submit_prompt(&mut app, PromptKind::SetBounds, "-5, 5 0 100");
        assert_eq!(
            app.project.view,
            View::from_bounds(-5.0, 5.0, 0.0, 100.0).unwrap()
        );

        let before = app.project.view;
        submit_prompt(&mut app, PromptKind::SetBounds, "5 -5 0 1");
        assert_eq!(app.project.view, before);
        assert!(app.status.as_ref().unwrap().is_error);
        assert!(matches!(app.mode, Mode::Prompt(_)), "prompt stays open");

        submit_prompt(&mut app, PromptKind::SetBounds, "1 2 3");
        assert!(app.status.as_ref().unwrap().text.contains("four numbers"));
    }

    #[test]
    fn existing_files_need_a_second_enter_to_overwrite() {
        let path = env::temp_dir().join(format!("grapher-over-{}.svg", std::process::id()));
        std::fs::write(&path, "old").unwrap();
        let mut app = app_with(&["x"]);
        submit_prompt(&mut app, PromptKind::ExportSvg, &path.display().to_string());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
        assert!(app.status.as_ref().unwrap().text.contains("exists"));
        app.finish_prompt();
        let written = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(written.starts_with("<svg"));
        assert!(matches!(app.mode, Mode::Normal));
    }

    #[test]
    fn resize_keeps_unit_ratio() {
        let mut app = app_with(&["x"]);
        app.set_plot_size(200, 100);
        app.reset_view();
        let width = app.project.view.width();
        app.set_plot_size(200, 200);
        assert!((app.project.view.width() - width).abs() < 1e-9);
        assert!((app.project.view.height() / app.project.view.width() - 1.0).abs() < 1e-9);
    }
}

//! Grapher: a keyboard-driven terminal graphing calculator.

mod app;
mod csv_io;
mod expr;
mod fsutil;
mod input;
mod model;
mod plot;
mod project;
mod svg;
mod theme;
mod ui;

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind,
};
use ratatui::crossterm::execute;

use crate::app::App;
use crate::model::{Project, Series};

/// Terminal graphing calculator.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// A `.graph` project to open (created on save if it does not exist) or a
    /// `.csv` dataset to plot.
    file: Option<PathBuf>,
}

fn main() -> Result<()> {
    // Resolve the palette to what this terminal can show (256 or 16 colors, or none).
    forge_ui::theme::init_default();
    let cli = Cli::parse();
    let mut app = start_app(cli.file)?;

    let mut terminal = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableMouseCapture);
    let result = run(&mut terminal, &mut app);
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn start_app(file: Option<PathBuf>) -> Result<App> {
    let Some(path) = file else {
        return Ok(App::new(Project::default(), None, true));
    };
    let is_csv = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"));
    if is_csv {
        let dataset = csv_io::import(&path)?;
        let mut project = Project::default();
        let color = project.next_color();
        project.series.push(Series::dataset(dataset, color));
        let mut app = App::new(project, None, false);
        app.fit_view_to_selected_dataset();
        return Ok(app);
    }
    if path.exists() {
        let project = project::load(&path)?;
        Ok(App::new(project, Some(path), false))
    } else if path.extension().is_some_and(|ext| ext == "graph") {
        Ok(App::new(Project::default(), Some(path), true))
    } else {
        Err(anyhow::anyhow!("{} does not exist", path.display()))
            .context("expected a .graph or .csv file")
    }
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<()> {
    while !app.should_quit {
        terminal.draw(|frame| ui::draw(frame, app))?;
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => app.handle_key(key),
            Event::Mouse(mouse) => app.handle_mouse(mouse),
            _ => {}
        }
    }
    Ok(())
}

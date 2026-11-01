//! Key bindings.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{App, Focus, Mode, PromptKind};

impl App {
    pub fn handle_key(&mut self, key: KeyEvent) {
        // A confirmation only counts for the very next key press.
        self.confirm = self.armed.take();
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('c') {
            self.request_quit();
            return;
        }
        match &self.mode {
            Mode::Normal => self.handle_normal(key),
            Mode::Edit(_) => self.handle_edit(key),
            Mode::Prompt(_) => self.handle_prompt(key),
        }
    }

    fn handle_normal(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if self.confirm.is_some() {
            self.status = None;
        }

        let panel = self.focus == Focus::Panel;
        match key.code {
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Char('s') if ctrl => self.save(),
            KeyCode::Char('w') => self.save(),
            KeyCode::Char('W') => self.begin_prompt(PromptKind::SaveAs),
            KeyCode::Char('o') => self.request_open(),
            KeyCode::Char('i') => self.begin_prompt(PromptKind::ImportCsv),
            KeyCode::Char('x') => self.begin_prompt(PromptKind::ExportCsv),
            KeyCode::Char('v') => self.begin_prompt(PromptKind::ExportSvg),
            KeyCode::Char('b') => self.begin_prompt(PromptKind::SetBounds),
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down
                if key.modifiers.contains(KeyModifiers::SHIFT) =>
            {
                let (dx, dy) = match key.code {
                    KeyCode::Left => (-1.0, 0.0),
                    KeyCode::Right => (1.0, 0.0),
                    KeyCode::Up => (0.0, 1.0),
                    _ => (0.0, -1.0),
                };
                self.pan_page(dx, dy);
            }
            KeyCode::PageUp => self.pan_page(0.0, 1.0),
            KeyCode::PageDown => self.pan_page(0.0, -1.0),
            KeyCode::Tab | KeyCode::BackTab => {
                self.focus = match self.focus {
                    Focus::Panel => Focus::Plot,
                    Focus::Plot => Focus::Panel,
                };
            }
            KeyCode::Char('+' | '=') => self.zoom_in(),
            KeyCode::Char('-' | '_') => self.zoom_out(),
            KeyCode::Char('0' | 'r') => self.reset_view(),
            KeyCode::Char('g') => self.toggle_grid(),
            KeyCode::Char('a' | 'n') => self.add_expression(),
            KeyCode::Left | KeyCode::Char('h') => self.pan(-1.0, 0.0),
            KeyCode::Right | KeyCode::Char('l') => self.pan(1.0, 0.0),
            KeyCode::Up | KeyCode::Char('k') => {
                if panel {
                    self.select_previous();
                } else {
                    self.pan(0.0, 1.0);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if panel {
                    self.select_next();
                } else {
                    self.pan(0.0, -1.0);
                }
            }
            KeyCode::Enter | KeyCode::Char('e') if panel => self.begin_edit(),
            KeyCode::Char(' ' | 't') if panel => self.toggle_selected(),
            KeyCode::Char('d') | KeyCode::Delete if panel => self.remove_selected(),
            KeyCode::Char('c') if panel => self.cycle_selected_color(),
            KeyCode::Esc => self.status = None,
            _ => {}
        }
    }

    fn handle_edit(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter => return self.commit_edit(),
            KeyCode::Esc => return self.cancel_edit(),
            _ => {}
        }
        let Mode::Edit(edit) = &mut self.mode else {
            return;
        };
        edit_text(&mut edit.input, key.code, ctrl);
        self.apply_edit();
    }

    fn handle_prompt(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter => return self.finish_prompt(),
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.status = None;
                return;
            }
            _ => {}
        }
        if let Mode::Prompt(prompt) = &mut self.mode {
            prompt.reset_overwrite_warning();
            edit_text(&mut prompt.input, key.code, ctrl);
        }
    }
}

fn edit_text(input: &mut crate::input::TextInput, code: KeyCode, ctrl: bool) {
    match code {
        KeyCode::Char('u') if ctrl => input.clear(),
        KeyCode::Char('a') if ctrl => input.home(),
        KeyCode::Char('e') if ctrl => input.end(),
        KeyCode::Char(c) if !ctrl => input.insert(c),
        KeyCode::Backspace => input.backspace(),
        KeyCode::Delete => input.delete(),
        KeyCode::Left => input.left(),
        KeyCode::Right => input.right(),
        KeyCode::Home => input.home(),
        KeyCode::End => input.end(),
        _ => {}
    }
}

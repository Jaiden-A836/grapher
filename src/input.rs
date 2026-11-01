//! A minimal single-line text field with a cursor.

#[derive(Debug, Clone, Default)]
pub struct TextInput {
    text: String,
    /// Cursor position in characters.
    cursor: usize,
    /// A suggested value that the first typed character replaces.
    replace_on_type: bool,
}

impl TextInput {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let cursor = text.chars().count();
        Self {
            text,
            cursor,
            replace_on_type: false,
        }
    }

    /// A field holding a suggestion; typing replaces it, moving the cursor or
    /// deleting keeps it for editing.
    pub fn suggested(text: impl Into<String>) -> Self {
        Self {
            replace_on_type: true,
            ..Self::new(text)
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    fn byte_index(&self, chars: usize) -> usize {
        self.text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(i, _)| i)
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn insert(&mut self, c: char) {
        if std::mem::take(&mut self.replace_on_type) {
            self.clear();
        }
        let at = self.byte_index(self.cursor);
        self.text.insert(at, c);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) {
        self.replace_on_type = false;
        if self.cursor > 0 {
            self.cursor -= 1;
            let at = self.byte_index(self.cursor);
            self.text.remove(at);
        }
    }

    pub fn delete(&mut self) {
        self.replace_on_type = false;
        if self.cursor < self.len() {
            let at = self.byte_index(self.cursor);
            self.text.remove(at);
        }
    }

    pub fn left(&mut self) {
        self.replace_on_type = false;
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.replace_on_type = false;
        self.cursor = (self.cursor + 1).min(self.len());
    }

    pub fn home(&mut self) {
        self.replace_on_type = false;
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.replace_on_type = false;
        self.cursor = self.len();
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_at_cursor() {
        let mut input = TextInput::new("ac");
        input.left();
        input.insert('b');
        assert_eq!(input.text(), "abc");
        assert_eq!(input.cursor(), 2);
    }

    #[test]
    fn deletes_around_cursor() {
        let mut input = TextInput::new("abc");
        input.backspace();
        assert_eq!(input.text(), "ab");
        input.home();
        input.backspace();
        input.delete();
        assert_eq!(input.text(), "b");
        input.end();
        input.delete();
        assert_eq!(input.text(), "b");
    }

    #[test]
    fn typing_replaces_a_suggestion_but_editing_keeps_it() {
        let mut input = TextInput::suggested("graph.graph");
        input.insert('a');
        assert_eq!(input.text(), "a");

        let mut input = TextInput::suggested("graph.graph");
        input.backspace();
        input.insert('!');
        assert_eq!(input.text(), "graph.grap!");
    }

    #[test]
    fn handles_multibyte_characters() {
        let mut input = TextInput::new("π²");
        input.left();
        input.insert('x');
        assert_eq!(input.text(), "πx²");
        input.backspace();
        input.backspace();
        assert_eq!(input.text(), "²");
        input.clear();
        assert_eq!(input.cursor(), 0);
    }
}

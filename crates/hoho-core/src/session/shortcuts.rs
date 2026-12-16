//! Transient shortcuts only. Neither drafts nor expansions are learned.
use super::*;

impl Session {
    fn begin_snippet(&mut self, mark: char) {
        self.end_run();
        self.letters.push(mark);
        self.typed.push(mark);
        self.menu.clear();
        self.inline = false;
    }

    // A semicolon can confirm a Chinese word and begin a shortcut in one
    // keystroke. Keep just that mark editable, never delete the chosen text.
    pub(super) fn defer_snippet_mark(&mut self, effect: &mut Effect) {
        if !self.composing() && effect.commit.ends_with([';', '；']) {
            let mark = effect.commit.pop().unwrap();
            self.begin_snippet(mark);
            self.last = None;
        }
    }

    pub(super) fn snippet_key(
        &mut self,
        engine: &Engine,
        event: &KeyEvent,
        context: Option<&str>,
        effect: &mut Effect,
    ) -> bool {
        let previous = std::mem::take(&mut self.word_semicolon);
        if !self.letters.starts_with([';', '；']) {
            if self.composing() || !engine.settings().quick_phrases {
                return false;
            }
            // An English word's automatic space makes ';' immediate
            // punctuation. Only reclaim that exact mark when an actual
            // shortcut prefix follows, with the caret still in place.
            let reclaim = previous
                && event.before_caret.is_some()
                && self.shadow.as_deref() == context
                && context.is_some_and(|s| s.ends_with([';', '；']))
                && matches!(event.key, Key::Character(c) if c.is_ascii_alphabetic()
                    && engine.snippet_prefix(&c.to_ascii_lowercase().to_string()));
            let mark = match event.key {
                Key::Character(c @ (';' | '；')) => c,
                _ if reclaim => context.and_then(|s| s.chars().next_back()).unwrap_or(';'),
                _ => return false,
            };
            if alphanumeric::in_address(context) {
                return false;
            }
            if self.auto_space.is_some() {
                self.word_semicolon = true;
                return false;
            }
            self.begin_snippet(mark);
            if !reclaim {
                effect.handled = true;
                return true;
            }
            effect.delete_before = 1;
            self.pending_space = true;
        }
        effect.handled = true;
        // The delimiter is one Unicode character, not necessarily one byte.
        let mark = if self.letters.starts_with('；') {
            '；'
        } else {
            ';'
        };
        let start = mark.len_utf8();
        let key = &self.letters[start..];
        let number = key.starts_with(|c: char| c.is_ascii_digit());
        // A semicolon explicitly opts into address lookup. The entire
        // spelling stays marked, so even a client with no surrounding text
        // can insert the result without replacing an existing range.
        if number && !self.menu.is_empty() {
            match event.key {
                Key::Up | Key::Down | Key::Left | Key::Right => {
                    self.move_highlight(engine, matches!(event.key, Key::Down | Key::Right));
                    return true;
                }
                Key::PageDown | Key::PageUp => {
                    self.turn_page(engine, event.key == Key::PageDown);
                    return true;
                }
                _ => {}
            }
        }
        match event.key {
            Key::Character(c @ ('0'..='9' | '-'))
                if (number || key.is_empty())
                    && self.postal_enabled(engine)
                    && if c == '-' {
                        key.len() == 3
                    } else {
                        key.len() < 7 + usize::from(key.contains('-'))
                    } =>
            {
                self.letters.push(c);
                self.typed.push(c);
            }
            Key::Character(c)
                if c.is_ascii_alphabetic()
                    && key.len() < 32
                    && engine.snippet_prefix(&format!("{key}{}", c.to_ascii_lowercase())) =>
            {
                self.letters.push(c.to_ascii_lowercase());
                self.typed.push(c);
            }
            Key::Backspace => {
                self.typed.pop();
                self.letters.pop();
            }
            Key::Escape => {
                self.pending_space = false;
                self.clear_input();
                return true;
            }
            Key::Space | Key::Return if !self.menu.is_empty() => {
                let at = self.page * self.page_len + self.highlight;
                self.commit_snippet(engine, at, event.time_ms, effect);
                return true;
            }
            Key::Character(c @ '1'..='9')
                if !self.menu.is_empty() && (c as usize - '1' as usize) < self.page_len =>
            {
                let at = self.page * self.page_len + (c as usize - '1' as usize);
                if at < self.menu.len() {
                    self.commit_snippet(engine, at, event.time_ms, effect);
                    return true;
                }
                effect.commit.push_str(&self.typed);
                effect.commit.push(c);
                self.clear_input();
                self.pending_space = false;
                return true;
            }
            Key::Character(c) if c.is_ascii_alphabetic() && !number => {
                // A shortcut prefix can also start an ordinary word. Keep
                // the entire word editable, with only the mark committed.
                let mark = self.punctuation(engine, mark, context);
                let before = format!("{}{mark}", context.unwrap_or_default());
                effect.commit.push_str(&mark);
                let mut word = self.typed[start..].to_owned();
                word.push(c);
                self.clear_input();
                self.pending_space = false;
                self.flags = self.start_flags(engine, Some(&before), None, false);
                self.shifted = word.bytes().any(|b| b.is_ascii_uppercase());
                self.letters.clone_from(&word);
                self.typed = word;
                self.time_ms = event.time_ms;
                self.recompute(engine);
                return true;
            }
            _ => {
                // An ordinary semicolon followed by unrelated typing.
                effect
                    .commit
                    .push_str(&self.punctuation(engine, mark, context));
                effect.commit.push_str(&self.typed[start..]);
                self.pending_space = false;
                self.clear_input();
                // A marked prefix (e.g. ;da) owns the confirming Return
                // even before the shortcut has a matching candidate.
                effect.handled = event.key == Key::Return;
                return effect.handled;
            }
        }
        self.menu.clear();
        self.page = 0;
        self.highlight = 0;
        self.page_len = Self::page_size(engine);
        if self.letters.is_empty() {
            self.clear_input();
            return true;
        }
        let code = &self.letters[start..];
        if self.postal_enabled(engine) && code.starts_with(|c: char| c.is_ascii_digit()) {
            if let Some(addresses) = postal::Postal::addresses(engine, code) {
                for address in addresses {
                    self.offer_shortcut(address, "郵遞區號");
                }
            }
        } else if let Some(text) = engine.expand_snippet(code, event.time_ms) {
            let mut summary: String = text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(50)
                .collect();
            if text.chars().count() > 50 {
                summary.push('…');
            }
            self.offer_shortcut(summary, "短語");
        }
        true
    }

    fn offer_shortcut(&mut self, summary: String, note: &str) {
        self.menu.push(Item {
            text: summary.clone(),
            base: summary,
            key: self.letters.clone(),
            consumed: self.letters.len(),
            source: Source::Own,
            readings: 0,
            category: Category::Exact,
            segments: vec![],
            note: note.into(),
            other_sources: vec![],
        });
    }

    pub(super) fn commit_snippet(
        &mut self,
        engine: &Engine,
        at: usize,
        time: u64,
        effect: &mut Effect,
    ) {
        let Some(key) = self.letters.strip_prefix([';', '；']) else {
            return;
        };
        let text = if key.starts_with(|c: char| c.is_ascii_digit()) && self.postal_enabled(engine) {
            self.menu.get(at).map(|item| item.text.clone())
        } else {
            engine.expand_snippet(key, time)
        };
        if let Some(text) = text {
            if self.pending_space {
                effect.commit.push(' ');
            }
            self.pending_space = false;
            effect.commit.push_str(&text);
            effect.handled = true;
            self.clear_input();
            self.end_run();
            self.last = None;
        }
    }

    /// Hold the closing characters as marked text at the caret. No event
    /// injection, accessibility permission or editing beyond the caret.
    pub(super) fn pair_key(
        &mut self,
        engine: &mut Engine,
        event: &KeyEvent,
        context: Option<&str>,
        effect: &mut Effect,
    ) -> bool {
        if let Some(&(open, close)) = self.pairs.last() {
            let matching = matches!(event.key,Key::Character(c) if c==close || full_width(c).is_some_and(|s|s.chars().eq([close])));
            if matching && self.composing() && self.parts.is_none() {
                let index = self.page * Self::page_size(engine) + self.highlight;
                if self
                    .menu
                    .get(index)
                    .is_some_and(|i| i.consumed == self.letters.len())
                {
                    self.choose_item(engine, index, &close.to_string(), event.time_ms, effect);
                    self.pairs.pop();
                    effect.handled = true;
                    return true;
                }
            }
            if self.composing() {
                return false;
            }
            if event.key == Key::Return {
                self.end_pairs(effect);
                self.end_run();
                self.pending_space = false;
                self.auto_space = None;
                effect.handled = true;
                return true;
            }
            if matching || matches!(event.key, Key::Tab | Key::Right) {
                if self.auto_space.is_some() && context.is_some_and(|c| c.ends_with(' ')) {
                    effect.delete_before = 1;
                }
                effect.commit.push(close);
                self.pairs.pop();
                self.end_run();
                self.pending_space = false;
                self.auto_space = None;
                effect.handled = true;
                return true;
            }
            if event.key == Key::Escape {
                self.pairs.pop();
                effect.handled = true;
                return true;
            }
            if event.key == Key::Backspace
                && context.is_some_and(|s| s.ends_with(open))
                && self.shadow.as_deref() == context
            {
                self.pairs.pop();
                effect.handled = true;
                effect.delete_before = 1;
                return true;
            }
        }
        if self.composing()
            || !engine.settings().paired_punctuation
            || self.pairs.len() >= 16
            || alphanumeric::in_address(context)
        {
            return false;
        }
        let Key::Character(c @ ('[' | '{' | '(' | '<')) = event.key else {
            return false;
        };
        let mark = if matches!(c, '[' | '{' | '<')
            && engine.settings().auto_punctuation
            && context.is_none_or(str::is_empty)
        {
            full_width(c).unwrap().to_owned()
        } else {
            self.punctuation(engine, c, context)
        };
        let pair = match mark.as_str() {
            "（" => ('（', '）'),
            "「" => ('「', '」'),
            "『" => ('『', '』'),
            "《" => ('《', '》'),
            "(" => ('(', ')'),
            "[" => ('[', ']'),
            "{" => ('{', '}'),
            _ => return false,
        };
        self.pairs.push(pair);
        effect.commit.push(pair.0);
        effect.handled = true;
        self.pending_space = false;
        self.auto_space = None;
        self.end_run();
        true
    }

    pub(super) fn end_pairs(&mut self, effect: &mut Effect) {
        effect
            .commit
            .extend(self.pairs.drain(..).rev().map(|(_, close)| close));
    }

    pub(super) fn show_pairs(&self, answer: &mut Answer) {
        if self.pairs.is_empty() {
            return;
        }
        let edit = answer.preedit.get_or_insert_with(|| Preedit {
            text: String::new(),
            caret: 0,
            segments: vec![],
        });
        let start = edit.text.chars().count();
        edit.text
            .extend(self.pairs.iter().rev().map(|(_, close)| *close));
        edit.segments.push(PreeditSegment {
            start,
            length: self.pairs.len(),
            focused: false,
        });
    }
}

//! Japanese postal codes are ordinary text. Offer a conversion only
//! after the last digit. Space confirms the highlight. Digits keep typing.
use super::*;

#[derive(Debug)]
pub(super) struct Postal {
    code: String,
    addresses: Vec<String>,
    selected: usize,
}

impl Postal {
    fn lookup(engine: &Engine, before: &str, digit: char) -> Option<Self> {
        let prefix = before.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
        let tail = &before[prefix.len()..];
        if !(tail.len() == 6 || (tail.len() == 7 && tail.as_bytes()[3] == b'-'))
            || prefix.ends_with(|c: char| c.is_ascii_alphanumeric() || "_./@#+".contains(c))
            || alphanumeric::in_address(Some(before))
        {
            return None;
        }
        let code = format!("{tail}{digit}");
        let addresses = Self::addresses(engine, &code)?;
        Some(Self {
            code,
            addresses,
            selected: 0,
        })
    }

    pub(super) fn addresses(engine: &Engine, code: &str) -> Option<Vec<String>> {
        if !(code.len() == 7 || (code.len() == 8 && code.as_bytes()[3] == b'-')) {
            return None;
        }
        let dict = engine.lexicon().table(DictKind::Postal)?;
        let digits = code.replace('-', "");
        if digits.len() != 7 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let addresses: Vec<_> = dict
            .get(digits.as_bytes())?
            .iter()
            .map(|entry| entry.text.to_owned())
            .collect();
        (!addresses.is_empty()).then_some(addresses)
    }

    fn line(&self, index: usize) -> MenuLine {
        MenuLine {
            label: if self.selected == index { "␣" } else { "·" }.into(),
            text: self.addresses[index].clone(),
            note: "郵遞區號".into(),
            code_hint: None,
            sources: vec!["郵遞區號".into()],
            pinned: false,
            preference: None,
            pick_count: None,
            can_customize: false,
            base: None,
        }
    }

    pub(super) fn lines(&self) -> Vec<MenuLine> {
        (0..self.addresses.len()).map(|i| self.line(i)).collect()
    }

    pub(super) fn show(&self, answer: &mut Answer, size: usize) {
        let page = self.selected / size;
        let start = page * size;
        answer.input = Some(self.code.clone());
        answer.page = page;
        answer.page_count = self.addresses.len().div_ceil(size);
        answer.highlighted = Some(self.selected - start);
        answer.candidates = (start..self.addresses.len())
            .take(size)
            .map(|i| self.line(i))
            .collect();
    }

    fn apply(self, at: usize, effect: &mut Effect) {
        if let Some(address) = self.addresses.get(at) {
            effect.handled = true;
            effect.delete_before = self.code.len();
            effect.commit.push_str(address);
        }
    }
}

impl Session {
    pub(super) fn postal_enabled(&self, engine: &Engine) -> bool {
        !self.caps
            && !engine.typing().english
            && engine.typing().only.is_none()
            && engine.settings().reading_enabled(Reading::Japanese)
    }

    // The app must confirm the actual text. A shadow alone must never
    // authorise deletion, even when an app used to report its caret.
    fn take_postal(&mut self, engine: &Engine, before: Option<&str>) -> Option<Postal> {
        let item = self.postal.take()?;
        let text = self.context(Some(before?))?;
        (self.postal_enabled(engine)
            && self.shadow.as_ref() == Some(&text)
            && text.ends_with(&item.code))
        .then_some(item)
    }

    pub(super) fn click_postal(
        &mut self,
        engine: &Engine,
        before: Option<&str>,
        index: usize,
        effect: &mut Effect,
    ) {
        if let Some(postal) = self.take_postal(engine, before) {
            let size = Self::page_size(engine);
            if index < size {
                let start = postal.selected / size * size;
                postal.apply(start + index, effect);
            }
        }
    }

    pub(super) fn postal_key(
        &mut self,
        engine: &Engine,
        event: &KeyEvent,
        effect: &mut Effect,
    ) -> bool {
        if self.composing()
            || !self.pairs.is_empty()
            || self.pending_space
            || self.auto_space.is_some()
            || event.shift
            || event.release
        {
            self.postal = None;
            return false;
        }
        if let Some(mut postal) = self.take_postal(engine, event.before_caret) {
            let count = postal.addresses.len();
            let page = Self::page_size(engine);
            let horizontal = engine.settings().menu_arrangement == MenuArrangement::Horizontal;
            let current = postal.selected;
            let next = match event.key {
                Key::Escape => {
                    effect.handled = true;
                    return true;
                }
                Key::Space => {
                    postal.apply(current, effect);
                    return true;
                }
                Key::Down => (current + 1) % count,
                Key::Up => (current + count - 1) % count,
                Key::Right if horizontal => (current + 1) % count,
                Key::Left if horizontal => (current + count - 1) % count,
                Key::PageDown if count > page => (current + page).min(count - 1),
                Key::PageUp if count > page => current.saturating_sub(page),
                _ => return false,
            };
            postal.selected = next;
            self.postal = Some(postal);
            effect.handled = true;
            return true;
        }
        let Key::Character(digit) = event.key else {
            return false;
        };
        if !digit.is_ascii_digit() || !self.postal_enabled(engine) {
            return false;
        }
        let Some(before) = event.before_caret else {
            return false;
        };
        let Some(postal) = Postal::lookup(engine, before, digit) else {
            return false;
        };
        self.end_run();
        self.postal = Some(postal);
        effect.commit.push(digit);
        effect.handled = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dict, DictBuilder, Lexicon, Settings};

    fn offer() -> (Engine, Session) {
        let mut b = DictBuilder::new(DictKind::Postal);
        for i in 1..=12 {
            b.add(b"0123456", &format!("地名{i}"), 1.0 / i as f64)
                .unwrap();
        }
        let mut lexicon = Lexicon::new();
        lexicon
            .insert(
                DictKind::Postal,
                Dict::from_bytes(b.build().unwrap()).unwrap(),
            )
            .unwrap();
        let mut engine = Engine::new(
            lexicon,
            Learning::in_memory(),
            Settings {
                page_size: 4,
                ..Settings::default()
            },
        );
        let mut session = Session::new(&mut engine, Mode::Mixed);
        let answer = session.key(
            &mut engine,
            &KeyEvent::new(Key::Character('6'), 1, Some("012345")),
        );
        assert_eq!(answer.commit, "6");
        assert!(answer.preedit.is_none());
        assert_eq!(answer.highlighted, Some(0));
        assert_eq!(answer.candidates[0].label, "␣");
        assert_eq!(answer.page_count, 3);
        (engine, session)
    }

    #[test]
    fn space_confirms_the_highlight_including_after_page_changes() {
        for (key, address) in [
            (None, "地名1"),
            (Some(Key::Down), "地名2"),
            (Some(Key::Up), "地名12"),
            (Some(Key::PageDown), "地名5"),
        ] {
            let (mut engine, mut session) = offer();
            let text = Some("0123456");
            if let Some(key) = key {
                let menu = session.key(&mut engine, &KeyEvent::new(key, 2, text));
                let current = &menu.candidates[menu.highlighted.unwrap()];
                assert_eq!(current.text, address);
                assert_eq!(current.label, "␣");
            }
            let result = session.key(&mut engine, &KeyEvent::new(Key::Space, 3, text));
            assert!(result.handled && result.candidates.is_empty());
            assert_eq!((result.delete_before, result.commit.as_str()), (7, address));
        }
    }

    #[test]
    fn space_never_converts_unverified_text_or_a_different_key() {
        for (key, shift, context) in [
            (Key::Space, false, None),
            (Key::Space, false, Some("0123457")),
            (Key::Space, false, Some("別處0123456")),
            (Key::Space, true, Some("0123456")),
            (Key::Tab, false, Some("0123456")),
        ] {
            let (mut engine, mut session) = offer();
            let mut event = KeyEvent::new(key, 2, context);
            event.shift = shift;
            let result = session.key(&mut engine, &event);
            assert_eq!(result.delete_before, 0);
            assert!(!result.commit.contains("地名") && result.candidates.is_empty());
        }
    }

    #[test]
    fn click_on_another_page_never_learns_a_number_or_address() {
        let (mut engine, mut session) = offer();
        let text = Some("0123456");
        let next = session.key(&mut engine, &KeyEvent::new(Key::PageDown, 2, text));
        assert_eq!(next.page, 1);
        assert!(!next.candidates[0].can_customize);
        let pick = session.choose(&mut engine, 1, 3, text);
        assert_eq!((pick.delete_before, pick.commit.as_str()), (7, "地名6"));
        assert!(engine.learning().picks("0123456").is_empty());
        assert!(pick.candidates.is_empty());
    }

    #[test]
    fn stale_or_unreadable_context_never_triggers_replacement() {
        for context in [None, Some("0123457"), Some("別處0123456")] {
            let (mut engine, mut session) = offer();
            let answer = session.choose(&mut engine, 0, 2, context);
            assert_eq!(answer.delete_before, 0);
            assert!(answer.candidates.is_empty() && answer.commit.is_empty());
        }
    }

    #[test]
    fn leaving_the_field_or_disabling_japanese_closes_the_menu() {
        for finish in [false, true] {
            let (mut engine, mut session) = offer();
            if finish {
                session.finish(&mut engine, 2);
            } else {
                engine
                    .set_settings_json(r#"{"readings":{"japanese":false}}"#)
                    .unwrap();
            }
            let pick = session.choose(&mut engine, 0, 3, Some("0123456"));
            assert_eq!(pick.delete_before, 0);
            assert!(pick.commit.is_empty() && pick.candidates.is_empty());
        }
    }
}

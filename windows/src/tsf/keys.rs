//! Platform-independent parts of the TSF key and selection adapters.

use hoho_core::{Answer, Engine, Key, KeyEvent, Session};

// The scan code distinguishes the two physical Shift keys even when Windows
// reports VK_SHIFT. Other printable keys always use the active keyboard layout.
pub(super) fn decode(vk: u32, scan: u32, text: Option<char>) -> Key {
    match vk {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0d => Key::Return,
        0x10 => match scan {
            0x2a => Key::LeftShift,
            0x36 => Key::RightShift,
            _ => Key::UnspecifiedShift,
        },
        0xa0 => Key::LeftShift,
        0xa1 => Key::RightShift,
        0x11 | 0x12 | 0x5b | 0x5c | 0xa2..=0xa5 => Key::OtherModifier,
        0x14 => Key::CapsLock,
        0x1b => Key::Escape,
        0x20 => Key::Space,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x23 => Key::End,
        0x24 => Key::Home,
        0x25 => Key::Left,
        0x26 => Key::Up,
        0x27 => Key::Right,
        0x28 => Key::Down,
        0x2e => Key::Delete,
        _ => text
            .filter(char::is_ascii_graphic)
            .map_or(Key::Other, Key::Character),
    }
}

fn modifier(key: Key) -> bool {
    matches!(
        key,
        Key::LeftShift
            | Key::RightShift
            | Key::UnspecifiedShift
            | Key::OtherModifier
            | Key::CapsLock
    )
}

pub(super) fn consider(vk: u32, up: bool, repeat: bool) -> bool {
    let key = decode(vk, 0, None);
    if up {
        // CapsLock toggles on key-down. Its physical release does not toggle it off.
        modifier(key) && key != Key::CapsLock
    } else {
        !repeat || !modifier(key)
    }
}

pub(crate) fn conversion_shortcut(event: &KeyEvent<'_>) -> bool {
    matches!(event.key, Key::Character('F' | 'f'))
        && event.control
        && event.shift
        && !event.release
        && !event.command
        && !event.option
}

pub(crate) const CONVERSION_LIMIT: usize = 16_384;

/// Return how many UTF-16 units to skip and the exact span to convert.
/// An unselected prefix must start at a known line boundary.
pub(crate) fn conversion_span(units: &[u16], selected: bool) -> Option<(usize, String)> {
    let start = if selected {
        0
    } else {
        units
            .iter()
            .rposition(|c| matches!(c, 10..=13 | 0x85 | 0x2028 | 0x2029))
            .map_or(0, |i| i + 1)
    };
    let content = &units[start..];
    if content.is_empty()
        || content.len() > CONVERSION_LIMIT
        || content.iter().any(|c| matches!(c, 0 | 0xFFFC | 0xFFFD))
    {
        return None;
    }
    Some((start, String::from_utf16(content).ok()?))
}

pub(crate) fn should_dispatch(event: &KeyEvent<'_>, composing: bool, engine: &Engine) -> bool {
    // A pass-through key can interrupt a double tap. Use the current event's
    // Caps Lock flag because the user may have toggled it in another app.
    engine.awaiting_second_shift() || interested(event, composing, engine.direct_english())
}

fn interested(event: &KeyEvent<'_>, composing: bool, english: bool) -> bool {
    if modifier(event.key) {
        return true;
    }
    if conversion_shortcut(event) {
        return !composing;
    }
    // A Shift+letter in direct English is still a chord. The engine must
    // see it so the release is not mistaken for a tap back to mixed mode.
    if english {
        return event.shift && !event.command && !event.option && !event.control;
    }
    if event.caps_lock || event.option || event.command {
        return false;
    }
    if event.control {
        return !event.shift
            && match event.key {
                Key::Character('.') | Key::Backspace => true,
                Key::Character('t') => composing,
                _ => false,
            };
    }
    // Ordinary spaces, punctuation, Backspace and Return can all resolve
    // pending spacing even when the candidate window is no longer visible.
    !matches!(event.key, Key::Other) || event.shift
}

// Windows delivers key-up after the chord. Resolve single taps without
// posting a timer callback into a DLL that the host can unload at any time.
pub(crate) fn dispatch(session: &mut Session, engine: &mut Engine, event: &KeyEvent<'_>) -> Answer {
    let mut answer = session.key(engine, event);
    if answer.wake_ms.is_some() {
        answer = session.wake(engine, event.time_ms, event.before_caret);
    }
    if modifier(event.key) {
        answer.handled = false;
    }
    answer
}

// Windows InputScope IDs (inputscope.h): PASSWORD, PRIVATE, NUMERIC_PASSWORD,
// NUMERIC_PIN, ALPHANUMERIC_PIN and ALPHANUMERIC_PIN_SET. Use their ABI values
// so the field policy can be exercised by the same tests on all platforms.
pub(crate) fn sensitive_scope(id: i32) -> bool {
    matches!(id, 31 | 61 | 63..=66)
}

// Older Edit controls may expose only ES_PASSWORD or ES_READONLY. Those
// bits mean different things in unrelated window classes.
pub(crate) fn protected_control(class: &str, style: i32) -> bool {
    let name = class.to_ascii_lowercase();
    (name == "edit" || name.starts_with("richedit") || name.starts_with("windowsforms10.edit."))
        && style & (0x20 | 0x0800) != 0
}

// The engine counts Unicode scalars and ITfRange shifts count UTF-16 units.
pub(crate) fn delete_units(before: &str, count: usize) -> Option<i32> {
    let mut chars = before.chars().rev();
    let mut units = 0;
    for _ in 0..count {
        units += chars.next()?.len_utf16();
    }
    i32::try_from(units).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion_requires_a_completed_field_and_the_exact_chord() {
        let mut event = KeyEvent::new(Key::Character('F'), 1, None);
        event.shift = true;
        event.control = true;
        assert!(interested(&event, false, false) && interested(&event, false, true));
        assert!(!interested(&event, true, false));
        event.key = Key::Character('f');
        assert!(interested(&event, false, false));
        event.option = true;
        assert!(!interested(&event, false, false));
        event.option = false;
        event.shift = false;
        assert!(!interested(&event, false, false));
    }

    #[test]
    fn conversion_handles_selection_line_boundaries_and_emoji() {
        let text = "資料🙂\r\n頭髮";
        let units: Vec<_> = text.encode_utf16().collect();
        assert_eq!(conversion_span(&units, false), Some((6, "頭髮".into())));
        assert_eq!(conversion_span(&units, true), Some((0, text.into())));
        for invalid in [
            vec![0xd83d],
            vec![0xfffc],
            vec![0],
            vec![10],
            vec![1; CONVERSION_LIMIT + 1],
        ] {
            assert!(conversion_span(&invalid, false).is_none());
        }
        let mut suffix = vec![65; CONVERSION_LIMIT + 1];
        suffix[1] = 10;
        assert!(conversion_span(&suffix, true).is_none());
        assert_eq!(conversion_span(&suffix, false).unwrap().0, 2);
    }

    #[test]
    fn distinguish_physical_shift_edges_and_ignore_auto_repeat() {
        assert_eq!(decode(0x10, 0x2a, None), Key::LeftShift);
        assert_eq!(decode(0x10, 0x36, None), Key::RightShift);
        assert_eq!(decode(0x10, 0, None), Key::UnspecifiedShift);
        assert!(consider(0x10, false, false));
        assert!(!consider(0x10, false, true));
        assert!(consider(0x10, true, true));
        assert!(!consider(0x41, true, true));
        assert!(consider(0x41, false, true));
    }

    #[test]
    fn preserve_layout_output_and_handle_navigation_separately() {
        assert_eq!(decode(0xbe, 0, Some('.')), Key::Character('.'));
        assert_eq!(decode(0x51, 0, Some('A')), Key::Character('A'));
        assert_eq!(decode(0x31, 0, Some('!')), Key::Character('!'));
        assert_eq!(decode(0x20, 0, Some(' ')), Key::Space);
        assert_eq!(decode(0x0d, 0, Some('\r')), Key::Return);
        assert_eq!(decode(0x08, 0, None), Key::Backspace);
        assert_eq!(decode(0x22, 0, None), Key::PageDown);
        assert_eq!(decode(0x25, 0, None), Key::Left);
        assert_eq!(decode(0xde, 0, None), Key::Other);
        assert_eq!(decode(0x45, 0, Some('é')), Key::Other);
    }

    #[test]
    fn host_shortcuts_and_direct_english_remain_available() {
        let mut event = KeyEvent::new(Key::Character('t'), 1, None);
        event.control = true;
        assert!(!interested(&event, false, false));
        assert!(interested(&event, true, false));
        event.key = Key::Character('v');
        assert!(!interested(&event, false, false));
        event.control = false;
        assert!(!interested(&event, false, true));
        event.shift = true;
        event.key = Key::Space;
        assert!(interested(&event, true, false));
        event.key = Key::LeftShift;
        assert!(interested(&event, false, true));
    }

    #[test]
    fn shift_checks_the_entire_context_supplied_by_tsf() {
        use hoho_core::{Learning, Lexicon, Mode, ModeShown};
        let mut engine = Engine::new(Lexicon::new(), Learning::in_memory(), crate::profile(None));
        let mut session = Session::new(&mut engine, Mode::Mixed);
        let suffix = "字".repeat(126);
        let before = format!("𠀋{suffix}");
        let changed = format!("🌸{suffix}");
        assert_eq!(before.encode_utf16().count(), 128);
        for (start, after, mode) in [
            (10, &changed, ModeShown::Mixed),
            (200, &before, ModeShown::English),
        ] {
            let mut down = KeyEvent::new(Key::LeftShift, start, Some(&before));
            down.shift = true;
            assert!(!dispatch(&mut session, &mut engine, &down).handled);
            let mut up = KeyEvent::new(Key::LeftShift, start + 50, Some(after));
            up.release = true;
            assert!(!dispatch(&mut session, &mut engine, &up).handled);
            assert_eq!(session.mode(&engine), mode);
        }
    }

    #[test]
    fn capitals_do_not_switch_back_out_of_direct_english() {
        use hoho_core::{Learning, Lexicon, Mode, ModeShown, Settings};
        let mut engine = Engine::new(Lexicon::new(), Learning::in_memory(), Settings::default());
        engine
            .set_settings_json(r#"{"left_shift":"english","right_shift":"english"}"#)
            .unwrap();
        let mut session = Session::new(&mut engine, Mode::Mixed);
        let mut send = |key, shift, release, time_ms| {
            let event = KeyEvent {
                shift,
                release,
                ..KeyEvent::new(key, time_ms, Some(""))
            };
            if should_dispatch(&event, false, &engine) {
                let answer = dispatch(&mut session, &mut engine, &event);
                assert!(!answer.handled);
            }
            session.mode(&engine)
        };
        send(Key::LeftShift, true, false, 5);
        assert_eq!(send(Key::LeftShift, false, true, 50), ModeShown::English);
        send(Key::RightShift, true, false, 100);
        send(Key::Character('A'), true, false, 150);
        assert_eq!(send(Key::RightShift, false, true, 180), ModeShown::English);
        send(Key::RightShift, true, false, 220);
        assert_eq!(send(Key::RightShift, false, true, 260), ModeShown::Mixed);
    }

    #[test]
    fn plain_key_interrupts_double_shift_in_direct_english() {
        use hoho_core::{Learning, Lexicon, Mode, ModeShown, Settings};
        let mut engine = Engine::new(Lexicon::new(), Learning::in_memory(), Settings::default());
        engine
            .set_settings_json(r#"{"left_shift":"double_english"}"#)
            .unwrap();
        let mut session = Session::new(&mut engine, Mode::English);
        let mut send = |key, shift, release, time_ms| {
            let event = KeyEvent {
                shift,
                release,
                ..KeyEvent::new(key, time_ms, None)
            };
            if should_dispatch(&event, false, &engine) {
                let answer = dispatch(&mut session, &mut engine, &event);
                assert!(!answer.handled && answer.commit.is_empty());
            }
            session.mode(&engine)
        };
        send(Key::LeftShift, true, false, 10);
        send(Key::LeftShift, false, true, 50);
        send(Key::Character('a'), false, false, 90);
        send(Key::LeftShift, true, false, 130);
        assert_eq!(send(Key::LeftShift, false, true, 170), ModeShown::English);
        // Two consecutive taps still toggle the mode.
        send(Key::LeftShift, true, false, 210);
        assert_eq!(send(Key::LeftShift, false, true, 250), ModeShown::Mixed);
    }

    #[test]
    fn caps_lock_turned_off_elsewhere_does_not_block_mixed_input_on_return() {
        use hoho_core::{Learning, Lexicon, Mode, ModeShown, Settings};
        let mut engine = Engine::new(Lexicon::new(), Learning::in_memory(), Settings::default());
        let mut session = Session::new(&mut engine, Mode::Mixed);
        let caps = KeyEvent {
            caps_lock: true,
            ..KeyEvent::new(Key::CapsLock, 10, None)
        };
        assert_eq!(
            dispatch(&mut session, &mut engine, &caps).mode,
            ModeShown::English
        );
        session.finish(&mut engine, 0);
        let key = KeyEvent::new(Key::Character('a'), 1000, Some(""));
        assert!(should_dispatch(&key, false, &engine));
        assert_eq!(
            dispatch(&mut session, &mut engine, &key).mode,
            ModeShown::Mixed
        );
    }

    #[test]
    fn return_after_an_english_period_only_confirms_pending_text() {
        use hoho_core::{Dict, DictBuilder, DictKind, Learning, Lexicon, Mode};
        let mut quick = DictBuilder::new(DictKind::Quick);
        quick.add(b"c", "金", 1.0).unwrap();
        let mut lexicon = Lexicon::new();
        lexicon
            .insert(
                DictKind::Quick,
                Dict::from_bytes(quick.build().unwrap()).unwrap(),
            )
            .unwrap();
        let mut engine = Engine::new(lexicon, Learning::in_memory(), crate::profile(None));
        let mut session = Session::new(&mut engine, Mode::Mixed);
        let mut press = |vk, ch, before: &str, composing, time| {
            let event = KeyEvent::new(decode(vk, 0, Some(ch)), time, Some(before));
            assert!(consider(vk, false, false) && should_dispatch(&event, composing, &engine));
            dispatch(&mut session, &mut engine, &event)
        };

        let dot = press(0xbe, '.', "我meeting", false, 100);
        assert!(dot.preedit.is_none() && dot.candidates.is_empty());
        // The host inserts the period itself if TSF passes the key through.
        assert_eq!(dot.commit, if dot.handled { "." } else { "" });
        assert_eq!(dot.delete_before, 0);
        let send = press(0x0d, '\r', "我meeting.", false, 130);
        assert!(!send.handled && send.commit.is_empty() && send.delete_before == 0);

        let letter = press(0x43, 'c', "我meeting.", false, 200);
        assert!(letter.handled && letter.commit.is_empty() && letter.preedit.is_some());
        let confirm = press(0x0d, '\r', "我meeting.", true, 230);
        assert!(confirm.handled);
        assert_eq!(confirm.commit, "c");
        assert_eq!(confirm.delete_before, 0);
        assert!(confirm.preedit.is_none() && confirm.candidates.is_empty());
    }

    #[test]
    fn windows_key_sequence_keeps_a_single_letter_domain_literal() {
        use hoho_core::{Dict, DictBuilder, DictKind, Learning, Lexicon, Mode};
        let mut quick = DictBuilder::new(DictKind::Quick);
        quick.add(b"x", "難", 12.0).unwrap();
        quick.add(b"x", "重", 6.0).unwrap();
        let mut lexicon = Lexicon::new();
        lexicon
            .insert(
                DictKind::Quick,
                Dict::from_bytes(quick.build().unwrap()).unwrap(),
            )
            .unwrap();
        let mut engine = Engine::new(lexicon, Learning::in_memory(), crate::profile(None));
        let mut session = Session::new(&mut engine, Mode::Mixed);
        let mut tick = 0;
        let mut key = |vk, ch, before: &str| {
            tick += 30;
            let event = KeyEvent::new(decode(vk, 0, Some(ch)), tick, Some(before));
            assert!(consider(vk, false, false) && interested(&event, false, false));
            dispatch(&mut session, &mut engine, &event)
        };
        let first = key(0x58, 'x', "網站");
        assert_eq!(first.candidates[0].text, "難");
        assert!(first.handled && first.commit.is_empty() && first.preedit.is_some());
        let mut field = "網站".to_owned();
        for (vk, ch) in [(0xbe, '.'), (0x43, 'c'), (0x4f, 'o'), (0x4d, 'm')] {
            let reply = key(vk, ch, &field);
            assert!(reply.handled);
            if ch == 'm' {
                assert!(reply.preedit.is_none() && reply.candidates.is_empty());
            }
            field.push_str(&reply.commit);
        }
        assert_eq!(field, "網站x.com");
        let first = key(0x58, 'x', "");
        assert_eq!(key(0x32, '2', "").commit, first.candidates[1].text);
        let first = key(0x58, 'x', "");
        assert_eq!(key(0x20, ' ', "").commit, first.candidates[0].text);
    }

    #[test]
    fn protected_fields_are_excluded_even_without_a_keyboard_compartment() {
        for id in [31, 61, 63, 64, 65, 66] {
            assert!(sensitive_scope(id));
        }
        for id in [0, 1, 57, 58, 62, 67] {
            assert!(!sensitive_scope(id));
        }
        assert!(protected_control("Edit", 0x20));
        assert!(protected_control("RichEdit20W", 0x0800));
        assert!(protected_control("WindowsForms10.EDIT.app.0.42", 0x20));
        assert!(!protected_control("Edit", 0x0004));
        assert!(!protected_control("Button", 0x20));
        assert!(!protected_control("Chrome_WidgetWin_1", 0x0800));
    }

    #[test]
    fn count_scalars_without_splitting_supplementary_characters() {
        assert_eq!(delete_units("漢🙌🏻", 0), Some(0));
        assert_eq!(delete_units("漢🙌🏻", 2), Some(4));
        assert_eq!(delete_units("漢🙌🏻", 3), Some(5));
        assert_eq!(delete_units("漢🙌🏻", 4), None);
    }
}

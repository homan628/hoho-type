use super::*;
use hoho_core::{ModeShown, Preedit, Punctuation};

pub(super) fn answer() -> Answer {
    Answer {
        handled: true,
        delete_before: 0,
        commit: String::new(),
        preedit: Some(Preedit {
            text: "我".into(),
            caret: 1,
            segments: vec![],
        }),
        input: Some("hi".into()),
        candidates: vec![hoho_core::MenuLine {
            label: "1".into(),
            text: "我".into(),
            note: "速成".into(),
            code_hint: Some("倉 hqi".into()),
            pinned: false,
            sources: vec![],
            preference: None,
            pick_count: None,
            can_customize: false,
            base: None,
        }],
        highlighted: Some(0),
        page: 0,
        page_count: 3,
        mode: ModeShown::Mixed,
        punctuation: Punctuation::Half,
        auto_punctuation: true,
        wake_ms: None,
        only: None,
    }
}

#[test]
fn shows_code_converted_text_and_one_based_page() {
    let a = answer();
    let panel = Panel::from_answer(&a).unwrap();
    assert_eq!(panel.text, "我");
    assert_eq!(panel.input, "hi");
    assert_eq!(panel.page, "1 / 3");
    assert_eq!(panel.rows[0].label, "1");
    assert_eq!(panel.rows[0].text, "我");
    assert!(panel.rows[0].highlighted);
    assert!(panel.rows[0].hint.contains("速成"));
    assert!(panel.rows[0].hint.contains("倉 hqi"));
}

#[test]
fn preedit_without_candidates_is_visible_but_empty_and_pending_space_are_hidden() {
    let mut a = answer();
    a.candidates.clear();
    a.input = None;
    a.page_count = 0;
    a.highlighted = None;
    a.preedit.as_mut().unwrap().text = ";sig".into();
    let panel = Panel::from_answer(&a).unwrap();
    assert_eq!(panel.text, ";sig");
    assert!(panel.page.is_empty() && panel.rows.is_empty());
    a.preedit.as_mut().unwrap().text = " ".into();
    assert!(Panel::from_answer(&a).is_none());
    a.preedit = None;
    a.commit = "Hello".into();
    assert!(Panel::from_answer(&a).is_none());
}

#[test]
fn rows_do_not_duplicate_code_or_interpret_ampersands() {
    let mut a = answer();
    a.input = Some("我".into());
    a.candidates[0].text = "A. Lange & Söhne".into();
    a.page_count = 1;
    let panel = Panel::from_answer(&a).unwrap();
    assert!(panel.input.is_empty() && panel.page.is_empty());
    assert_eq!(panel.rows[0].text, "A. Lange & Söhne");
}

#[test]
fn opens_below_caret_and_scales_with_dpi() {
    let work = Bounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1000,
    };
    let caret = Bounds {
        left: 300,
        top: 64,
        right: 301,
        bottom: 90,
    };
    let a = Layout::place(caret, work, 96, 9, 180);
    let b = Layout::place(caret, work, 192, 9, 360);
    assert_eq!(a.x, caret.left);
    assert!(a.y > caret.bottom && b.y > a.y);
    assert_eq!(b.row, a.row * 2);
    assert_eq!((b.width, b.height), (a.width * 2, a.height * 2));
    assert_eq!(a.height, a.header + a.row * 9 + a.pad * 2);
}

#[test]
fn stays_above_taskbar_and_inside_negative_coordinate_monitor() {
    let work = Bounds {
        left: -1920,
        top: -140,
        right: 0,
        bottom: 897,
    };
    let caret = Bounds {
        left: -10,
        top: 801,
        right: -9,
        bottom: 832,
    };
    let menu = Layout::place(caret, work, 144, 9, 5000);
    assert_eq!(menu.x + menu.width, work.right);
    assert!(menu.y >= work.top && menu.y + menu.height < caret.top);
    assert!(menu.width <= 800);
}

#[test]
fn oversized_rows_are_fitted_without_negative_dimensions() {
    let work = Bounds {
        left: 40,
        top: 20,
        right: 341,
        bottom: 248,
    };
    for dpi in [0, 96, 120, 192, 288, 384] {
        for y in [-4096, 30, 119, 222, 5000] {
            let caret = Bounds {
                left: 512,
                top: y,
                right: 513,
                bottom: y + 9,
            };
            let menu = Layout::place(caret, work, dpi, 9, 10_000);
            assert!(menu.x >= work.left && menu.y >= work.top);
            assert!(menu.x + menu.width <= work.right);
            assert!(menu.y + menu.height <= work.bottom);
            assert!(menu.width > 0 && menu.height > 0 && menu.row > 0);
            assert!(menu.header + menu.row * 9 <= menu.height);
        }
    }
}

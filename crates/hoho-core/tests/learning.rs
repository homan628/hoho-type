use std::path::PathBuf;

use hoho_core::{
    reading_bit, Learning, Pinning, RankGroup, Reading, Record, CONTEXT_START, LEARNING_LOG_FILE,
    LEARNING_SNAPSHOT_FILE, RAW_WORD_AFTER,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("learning-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn pick(key: &str, text: &str) -> Record {
    Record::Pick {
        key: key.to_owned(),
        text: text.to_owned(),
        readings: reading_bit(Reading::Quick),
    }
}

fn word(key: &str, text: &str) -> Record {
    Record::Word {
        key: key.to_owned(),
        text: text.to_owned(),
    }
}

#[test]
fn learning_is_written_when_flushed_and_survives_a_restart() {
    let dir = temp_dir("flush");
    let mut learning = Learning::open(&dir);
    assert!(learning.is_empty());
    learning.commit(10, &[pick("hi", "我")], 5);
    learning.commit(20, &[pick("hi", "我"), word("hivd", "我好")], 5);
    // Nothing is on disk until it is flushed: a crash now loses it.
    assert!(!dir.join(LEARNING_SNAPSHOT_FILE).exists());
    assert!(Learning::open(&dir).is_empty());
    learning.flush();
    drop(learning);

    let learning = Learning::open(&dir);
    assert_eq!(learning.count("hi", "我"), 2);
    assert_eq!(learning.words("hivd")[0].text, "我好");
    assert_eq!(learning.usage().1, 2);
    assert!(!dir.join(LEARNING_LOG_FILE).exists());
}

#[test]
fn the_file_holds_totals_with_days_not_moments() {
    let dir = temp_dir("days");
    let mut learning = Learning::open(&dir);
    let day = 86_400_000u64;
    let morning = 20_000 * day + 3_600_123;
    // Typed in this order: 想, 去, 我; each follows the one before.
    let follow = |first: &str, then: &str| Record::Follow {
        first: first.to_owned(),
        then: then.to_owned(),
    };
    learning.commit(morning, &[pick("hi", "想")], 5);
    learning.commit(morning + 1_234, &[pick("of", "去"), follow("想", "去")], 5);
    learning.commit(morning + 5_678, &[pick("ab", "我"), follow("去", "我")], 5);
    learning.flush();
    let text = std::fs::read_to_string(dir.join(LEARNING_SNAPSHOT_FILE)).unwrap();
    let start = (20_000 * day).to_string();
    for line in text.lines().skip(2) {
        let fields: Vec<&str> = line.split('\t').collect();
        // Every time in the file is the start of the day.
        assert!(
            fields.iter().all(|f| f
                .parse::<u64>()
                .map_or(true, |n| n < 1_000_000 || f == &start)),
            "{line}"
        );
    }
    // Keys in a fixed order, not the order they were typed in.
    let keys: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("p\t"))
        .map(|l| l.split('\t').nth(1).unwrap())
        .collect();
    assert_eq!(keys, ["ab", "hi", "of"]);
    assert!(!dir.join(LEARNING_LOG_FILE).exists());
    // What the engine does with it is unchanged after a restart.
    drop(learning);
    let learning = Learning::open(&dir);
    assert_eq!(learning.follows("想")[0].text, "去");
    assert_eq!(learning.count("ab", "我"), 1);
}

#[test]
fn a_commit_that_was_taken_back_is_not_written() {
    let dir = temp_dir("undo");
    let mut learning = Learning::open(&dir);
    learning.commit(1, &[pick("hi", "的")], 5);
    let id = learning.commit(2, &[pick("hi", "我"), word("hivd", "我好")], 5);
    assert!(learning.undo(id));
    learning.commit(3, &[pick("hi", "得")], 5);
    learning.flush();
    drop(learning);
    let mut learning = Learning::open(&dir);
    assert_eq!(learning.count("hi", "的"), 1);
    assert_eq!(learning.count("hi", "我"), 0);
    assert_eq!(learning.count("hi", "得"), 1);
    assert!(learning.words("hivd").is_empty());
    // Ids go on from the highest one written, so nothing is taken back twice.
    let next = learning.commit(4, &[pick("hi", "我")], 5);
    assert_eq!(next, 4);
}

#[test]
fn an_older_versions_log_is_folded_in_once_and_removed() {
    let dir = temp_dir("old-log");
    std::fs::create_dir_all(&dir).unwrap();
    // A snapshot folded up to id 2, and a log whose first lines it already
    // holds (a crash between writing the snapshot and emptying the log).
    std::fs::write(
        dir.join(LEARNING_SNAPSHOT_FILE),
        "hoho-learning\t1\nfolded\t2\np\thi\t我\t2\t20\t0\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(LEARNING_LOG_FILE),
        "p\t1\t10\thi\t我\t1\t-\np\t2\t20\thi\t我\t1\t-\np\t3\t30\thi\t我\t1\t-\n\
         w\t3\t30\thivd\t我好\np\t4\t40\thi\t的\t1\t-\nu\t4\n",
    )
    .unwrap();
    let mut learning = Learning::open(&dir);
    assert_eq!(learning.count("hi", "我"), 3);
    assert_eq!(learning.count("hi", "的"), 0);
    assert_eq!(learning.words("hivd")[0].text, "我好");
    assert!(!dir.join(LEARNING_LOG_FILE).exists());
    assert_eq!(learning.commit(50, &[pick("hi", "的")], 5), 5);
    drop(learning);
    // The snapshot already holds the log.
    assert_eq!(Learning::open(&dir).count("hi", "我"), 3);
}

#[test]
fn damaged_files_never_stop_the_engine() {
    let dir = temp_dir("damaged");
    std::fs::create_dir_all(&dir).unwrap();
    // An older version's log with half a line, bytes that are not UTF-8,
    // fields that are not numbers, unknown kinds, an escape that is cut
    // off, a line of zero bytes.
    let log = dir.join(LEARNING_LOG_FILE);
    let mut bytes = b"p\t1\t1\thi\t\xe6\x88\x91\t1\t-\np\t2\t2\tof\t\xe4\xbd\xa0\t1\t-\n".to_vec();
    bytes.extend_from_slice(b"p\t3\t3\thi\t\xe6\x88\np\tx\ty\thi\t\xe5\xa5\xbd\t1\t-\n");
    bytes.extend_from_slice(b"q\t9\t9\thi\t\xe7\x9a\x84\n\0\0\0\0\np\t5\t5\tvd\t\xe5\xa5\xbd\\\n");
    bytes.extend_from_slice(b"\xff\xfe\xfd\n\n\r\np\t6\t6\tvd\t\xe5\xa5\xbd\t1\t-\np\t7\t7\tvd");
    std::fs::write(&log, &bytes).unwrap();
    let mut learning = Learning::open(&dir);
    assert_eq!(learning.count("hi", "我"), 1);
    assert_eq!(learning.count("of", "你"), 1);
    assert_eq!(learning.count("vd", "好"), 1);
    assert_eq!(learning.picks("hi").len(), 1);
    learning.commit(8, &[pick("vd", "好")], 5);
    learning.flush();
    drop(learning);
    let learning = Learning::open(&dir);
    assert_eq!(learning.count("vd", "好"), 2);

    // Garbage after the good lines of the snapshot, a snapshot of garbage,
    // a snapshot that is a directory, a user directory that cannot be made.
    let snapshot = dir.join(LEARNING_SNAPSHOT_FILE);
    let mut bytes = std::fs::read(&snapshot).unwrap();
    bytes.extend_from_slice(
        b"p\t99\tnot a number\thi\n\xff\xfe\x00garbage\np\t12\t34\thi\t\xe6\x88",
    );
    std::fs::write(&snapshot, bytes).unwrap();
    assert_eq!(Learning::open(&dir).count("vd", "好"), 2);
    std::fs::write(&snapshot, [0xffu8; 4096]).unwrap();
    let mut learning = Learning::open(&dir);
    assert!(learning.is_empty());
    std::fs::remove_file(&snapshot).unwrap();
    std::fs::create_dir(&snapshot).unwrap();
    learning.commit(1, &[pick("hi", "我")], 5);
    learning.flush();
    assert_eq!(learning.count("hi", "我"), 1);

    let file = temp_dir("a-file");
    std::fs::write(&file, "not a directory").unwrap();
    let mut learning = Learning::open(&file.join("user"));
    learning.commit(1, &[pick("hi", "我")], 5);
    assert_eq!(learning.count("hi", "我"), 1);
    learning.flush();
    assert!(learning.export(&file.join("nowhere/export.tsv")).is_err());
}

#[test]
fn two_devices_add_up() {
    let a = temp_dir("device-a");
    let b = temp_dir("device-b");
    let mut first = Learning::open(&a);
    let mut second = Learning::open(&b);
    for _ in 0..3 {
        first.commit(100, &[pick("hi", "我"), word("hivd", "我好")], 5);
    }
    for _ in 0..5 {
        second.commit(200, &[pick("hi", "的")], 5);
    }
    second.commit(300, &[pick("hi", "我"), word("hivd", "我好")], 5);
    assert_eq!(second.pinned("hi"), Some("的"));
    let export = a.join("export.tsv");
    first.export(&export).unwrap();
    second.merge(&export).unwrap();
    assert_eq!(second.count("hi", "我"), 4);
    assert_eq!(second.count("hi", "的"), 5);
    assert_eq!(second.words("hivd")[0].seen, 4);
    // The text fixed more recently stays.
    assert_eq!(second.pinned("hi"), Some("的"));
    assert_eq!(second.usage().1, 9);
    drop(second);
    let second = Learning::open(&b);
    assert_eq!(second.count("hi", "我"), 4);

    // A file that is not an export is refused and changes nothing.
    let other = a.join("other.txt");
    std::fs::write(&other, "p\thi\t我\t99\t1\t0\n").unwrap();
    assert!(first.merge(&other).is_err());
    assert_eq!(first.count("hi", "我"), 3);
    assert!(first.merge(&a.join("missing.tsv")).is_err());
}

#[test]
fn unreadable_learning_files_do_not_get_replaced_by_partial_data() {
    let dir = temp_dir("unreadable");
    let log = dir.join(LEARNING_LOG_FILE);
    std::fs::create_dir_all(&log).unwrap();
    let mut learning = Learning::open(&dir);
    learning.commit(1, &[pick("hi", "我")], 5);
    learning.flush();
    assert!(!dir.join(LEARNING_SNAPSHOT_FILE).exists());
    // Export of the in-memory data still works for recovery.
    let export = dir.join("export.tsv");
    learning.export(&export).unwrap();
    assert!(learning.merge(&export).is_err());
    assert_eq!(learning.count("hi", "我"), 1);
}

#[test]
fn unavailable_profile_must_not_report_a_saved_import() {
    let file = temp_dir("no-profile");
    std::fs::write(&file, "hoho-learning\t1\nfolded\t1\np\thi\t我\t1\t0\t0\n").unwrap();
    let mut learning = Learning::open(&file.join("user"));
    assert!(learning.merge(&file).is_err());
    assert!(learning.is_empty());
}

#[test]
fn failed_import_leaves_pending_learning_unchanged_for_retry() {
    let dir = temp_dir("import-retry");
    let mut learning = Learning::open(&dir);
    let export = dir.join("export.tsv");
    learning.commit(1, &[pick("hi", "我")], 5);
    learning.export(&export).unwrap();
    let pending = learning.commit(2, &[pick("hi", "的")], 5);
    let before = learning.snapshot_text();
    let temp = dir.join("learning.tsv.tmp");
    std::fs::create_dir(&temp).unwrap();
    assert!(learning.merge(&export).is_err());
    assert_eq!(learning.snapshot_text(), before);
    assert!(learning.undo(pending));
    std::fs::remove_dir(&temp).unwrap();
    learning.merge(&export).unwrap();
    let reopened = Learning::open(&dir);
    assert_eq!(reopened.count("hi", "我"), 2);
    assert_eq!(reopened.count("hi", "的"), 0);
}

#[test]
fn failed_clear_keeps_the_snapshot_and_pending_learning() {
    let dir = temp_dir("clear-retry");
    let mut learning = Learning::open(&dir);
    learning.commit(1, &[pick("hi", "我")], 5);
    learning.flush();
    let pending = learning.commit(2, &[pick("hi", "的")], 5);
    let log = dir.join(LEARNING_LOG_FILE);
    std::fs::create_dir(&log).unwrap();
    learning.clear();
    assert_eq!(learning.count("hi", "我"), 1);
    assert!(learning.undo(pending));
    std::fs::remove_dir(&log).unwrap();
    assert_eq!(Learning::open(&dir).count("hi", "我"), 1);
    learning.clear();
    assert!(learning.is_empty());
}

#[test]
fn failed_snapshot_replacement_removes_the_temporary_file() {
    let dir = temp_dir("replace-retry");
    let mut learning = Learning::open(&dir);
    learning.commit(1, &[pick("hi", "我")], 5);
    let snapshot = dir.join(LEARNING_SNAPSHOT_FILE);
    std::fs::create_dir(&snapshot).unwrap();
    learning.flush();
    assert!(!dir.join("learning.tsv.tmp").exists());
    std::fs::remove_dir(&snapshot).unwrap();
    learning.flush();
    assert_eq!(Learning::open(&dir).count("hi", "我"), 1);
}

#[test]
fn clearing_removes_the_files() {
    let dir = temp_dir("clear");
    let mut learning = Learning::open(&dir);
    learning.commit(1, &[pick("hi", "我")], 5);
    learning.flush();
    learning.commit(2, &[pick("hi", "我")], 5);
    assert!(dir.join(LEARNING_SNAPSHOT_FILE).is_file());
    let temp = dir.join("learning.tsv.tmp");
    std::fs::write(&temp, "partial snapshot").unwrap();
    learning.clear();
    assert!(!temp.exists());
    assert!(learning.is_empty());
    assert!(!dir.join(LEARNING_SNAPSHOT_FILE).exists());
    // Nothing is left to write.
    learning.flush();
    assert!(!dir.join(LEARNING_SNAPSHOT_FILE).exists());
    // It goes on learning in the same directory.
    learning.commit(800, &[pick("hi", "的")], 5);
    learning.flush();
    drop(learning);
    let learning = Learning::open(&dir);
    assert_eq!(learning.count("hi", "的"), 1);
    assert_eq!(learning.count("hi", "我"), 0);
}

#[test]
fn letters_committed_as_they_are_become_a_word_after_three_times() {
    let mut learning = Learning::in_memory();
    let raw = Record::Raw {
        key: "lol".to_owned(),
        text: "lol".to_owned(),
    };
    for n in 1..=RAW_WORD_AFTER {
        learning.commit(u64::from(n), std::slice::from_ref(&raw), 5);
        let pick = &learning.picks("lol")[0];
        assert!(pick.raw);
        assert_eq!(pick.count, n);
    }
    // They do not count as a commit of any reading.
    assert_eq!(learning.usage().1, 0);
    // Texts with tabs and line breaks are kept whole.
    let dir = temp_dir("escape");
    let mut learning = Learning::open(&dir);
    learning.commit(1, &[pick("a\tb", "x\ny\\z")], 5);
    learning.flush();
    drop(learning);
    assert_eq!(Learning::open(&dir).count("a\tb", "x\ny\\z"), 1);
}

#[test]
fn what_was_committed_after_a_character_is_kept_taken_back_and_merged() {
    let context = |before: &str, key: &str, text: &str| Record::Context {
        before: before.to_owned(),
        key: key.to_owned(),
        text: text.to_owned(),
    };
    let dir = temp_dir("contexts");
    let mut learning = Learning::open(&dir);
    learning.commit(1, &[context(CONTEXT_START, "hi", "我")], 5);
    learning.commit(2, &[context("你", "hi", "的")], 5);
    let id = learning.commit(3, &[context(CONTEXT_START, "hi", "得")], 5);
    assert!(learning.undo(id));
    // A key with more than one character before it is refused.
    learning.commit(4, &[context("你好", "hi", "的")], 5);
    assert_eq!(learning.after(CONTEXT_START, "hi")[0].text, "我");
    assert_eq!(learning.after(CONTEXT_START, "hi").len(), 1);
    assert_eq!(learning.after("你", "hi")[0].text, "的");
    assert!(learning.after("你好", "hi").is_empty());
    learning.flush();
    drop(learning);
    let mut again = Learning::open(&dir);
    assert_eq!(again.after("你", "hi")[0].count, 1);
    let export = dir.join("export.tsv");
    again.export(&export).unwrap();
    again.merge(&export).unwrap();
    assert_eq!(again.after(CONTEXT_START, "hi")[0].count, 2);
    again.clear();
    assert!(again.after("你", "hi").is_empty());
}

#[test]
fn what_was_committed_before_a_character_is_kept_taken_back_and_merged() {
    let next = |key: &str, next: &str, text: &str| Record::ContextNext {
        key: key.to_owned(),
        next: next.to_owned(),
        text: text.to_owned(),
    };
    let dir = temp_dir("contexts-next");
    let mut learning = Learning::open(&dir);
    learning.commit(1, &[next("yrod", "了", "過氣")], 5);
    learning.commit(2, &[next("yrod", "好", "語氣")], 5);
    let id = learning.commit(3, &[next("yrod", "了", "詞條")], 5);
    assert!(learning.undo(id));
    // A key with more than one character after it is refused.
    learning.commit(4, &[next("yrod", "了啦", "語氣")], 5);
    assert_eq!(learning.ahead_of("yrod", "了")[0].text, "過氣");
    assert_eq!(learning.ahead_of("yrod", "了").len(), 1);
    assert_eq!(learning.ahead_of("yrod", "好")[0].text, "語氣");
    assert!(learning.ahead_of("yrod", "了啦").is_empty());
    // Before a character is not after it.
    assert!(learning.after("了", "yrod").is_empty());
    learning.flush();
    drop(learning);
    let mut again = Learning::open(&dir);
    assert_eq!(again.ahead_of("yrod", "好")[0].count, 1);
    let export = dir.join("export.tsv");
    again.export(&export).unwrap();
    again.merge(&export).unwrap();
    assert_eq!(again.ahead_of("yrod", "了")[0].count, 2);
    again.clear();
    assert!(again.ahead_of("yrod", "好").is_empty());
}

#[test]
fn choice_signals_decay_by_day_and_merge_without_changing_pick_counts() {
    let day = 86_400_000u64;
    let dir = temp_dir("choice-signals");
    let mut learned = Learning::open(&dir);
    let imported = dir.join("signals.tsv");
    let snapshot = |value: i32, days: u64| {
        format!(
            "hoho-learning\t1\np\thi\t我\t1\t0\t0\nb\thi\t我\t{value}\t{}\n",
            days * day
        )
    };
    std::fs::write(&imported, snapshot(2000, 1)).unwrap();
    learned.merge(&imported).unwrap();
    assert_eq!(learned.choice_bonus("hi", "我", Some(2 * day - 1)), 2000);
    assert_eq!(learned.choice_bonus("hi", "我", Some(31 * day)), 1000);
    assert_eq!(learned.choice_bonus("hi", "我", Some(61 * day)), 500);
    assert_eq!(learned.choice_bonus("hi", "我", Some(0)), 2000);
    std::fs::write(&imported, snapshot(4000, 31)).unwrap();
    learned.merge(&imported).unwrap();
    assert_eq!(learned.choice_bonus("hi", "我", None), 5000);
    assert_eq!(learned.count("hi", "我"), 2);
    let export = dir.join("export.tsv");
    learned.export(&export).unwrap();
    assert_eq!(
        std::fs::read_to_string(export).unwrap(),
        learned.snapshot_text()
    );
    let mut reopened = Learning::open(&dir);
    assert_eq!(reopened.choice_bonus("hi", "我", None), 5000);
    for _ in 0..5 {
        reopened.merge(&imported).unwrap();
    }
    assert_eq!(reopened.choice_bonus("hi", "我", None), 16000);
    reopened.clear();
    assert_eq!(reopened.choice_bonus("hi", "我", None), 0);
}

#[test]
fn single_and_phrase_pins_survive_restart_undo_and_merge() {
    let dir = temp_dir("same-key-groups");
    let mut learning = Learning::open(&dir);
    let pin = Pinning {
        after: 2,
        lock_after: 1,
    };
    for _ in 0..3 {
        learning.commit(1, &[pick("hi", "我")], pin);
        learning.commit(2, &[pick("hi", "我們")], pin);
        learning.commit(2, &[pick("hi", "Hi")], pin);
    }
    learning.flush();
    let mut learning = Learning::open(&dir);
    assert_eq!(learning.pinned_for("hi", RankGroup::Character), Some("我"));
    assert_eq!(learning.pinned_for("hi", RankGroup::Phrase), Some("我們"));
    assert!(learning.locked_for("hi", RankGroup::Character));
    assert!(learning.locked_for("hi", RankGroup::Phrase));
    assert_eq!(learning.pinned_for("hi", RankGroup::Other), Some("Hi"));
    assert!(learning.locked_for("hi", RankGroup::Other));
    assert_eq!(learning.pinned("hi"), Some("我"));
    assert!(learning.locked("hi"));
    for _ in 0..2 {
        learning.commit(3, &[pick("hi", "的人")], pin);
    }
    let id = learning.commit(4, &[pick("hi", "的人")], pin);
    assert_eq!(learning.pinned_for("hi", RankGroup::Phrase), Some("的人"));
    assert_eq!(learning.pinned_for("hi", RankGroup::Character), Some("我"));
    assert!(learning.undo(id));
    assert_eq!(learning.count("hi", "的人"), 2);
    assert_eq!(learning.pinned_for("hi", RankGroup::Phrase), Some("我們"));
    assert_eq!(learning.pinned_for("hi", RankGroup::Character), Some("我"));

    let exported = dir.join("groups.tsv");
    learning.export(&exported).unwrap();
    let other = temp_dir("merge-groups");
    let mut merged = Learning::open(&other);
    // A newer character pin wins. It must not hide the incoming phrase pin.
    for _ in 0..2 {
        merged.commit(86_400_000, &[pick("hi", "的")], pin);
    }
    merged.merge(&exported).unwrap();
    let merged = Learning::open(&other);
    assert_eq!(merged.pinned_for("hi", RankGroup::Character), Some("的"));
    assert!(!merged.locked_for("hi", RankGroup::Character));
    assert_eq!(merged.pinned_for("hi", RankGroup::Phrase), Some("我們"));
    assert!(merged.locked_for("hi", RankGroup::Phrase));
    assert_eq!(merged.count("hi", "我"), 3);
    assert_eq!(merged.pinned_for("hi", RankGroup::Other), Some("Hi"));
    assert!(merged.locked_for("hi", RankGroup::Other));
    assert_eq!(merged.count("hi", "我們"), 3);
}

#[test]
fn homophone_picks_do_not_displace_ordinary_method_usage() {
    let dir = temp_dir("homophones");
    let mut learning = Learning::open(&dir);
    learning.commit(10, &[pick("hi", "我")], 5);
    let normal = learning.usage();
    for time in 11..=212 {
        let key = if time % 2 == 0 { "@J:can4" } else { "@P:chen2" };
        learning.commit(
            time,
            &[Record::Pick {
                key: key.to_owned(),
                text: "塵".to_owned(),
                readings: 0,
            }],
            5,
        );
    }
    assert_eq!(learning.usage(), normal);
    learning.flush();
    let restored = Learning::open(&dir);
    assert_eq!(restored.count("@J:can4", "塵"), 101);
    assert_eq!(restored.count("@P:chen2", "塵"), 101);
    assert_eq!(restored.count("nw", "塵"), 0);
    assert_eq!(restored.count("ig", "塵"), 0);
    assert_eq!(restored.usage(), normal);
}

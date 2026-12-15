mod common;

use common::{fixture_lexicon, Rng};
use hoho_core::{
    cost_from_weight, Candidate, Category, Config, Dict, DictBuilder, DictKind, Lexicon, Reading,
    COST_PER_NAT,
};

fn dict(kind: DictKind, entries: &[(&str, &str, f64)]) -> Dict {
    let mut builder = DictBuilder::new(kind);
    builder.weight_total(1000.0);
    for &(key, text, weight) in entries {
        builder.add(key.as_bytes(), text, weight).unwrap();
    }
    Dict::from_bytes(builder.build().unwrap()).unwrap()
}

fn sentence(lexicon: &Lexicon, input: &str, config: &Config) -> Option<Candidate> {
    lexicon
        .candidates(input, config)
        .into_iter()
        .find(|c| c.category == Category::Sentence)
}

fn cost(weight: f64) -> u64 {
    u64::from(cost_from_weight(weight, 1000.0))
}

#[test]
fn the_switch_cost_decides_between_mixed_and_uniform() {
    let mut lexicon = Lexicon::new();
    lexicon
        .insert(
            DictKind::Quick,
            dict(DictKind::Quick, &[("ab", "速", 100.0)]),
        )
        .unwrap();
    lexicon
        .insert(
            DictKind::Jyutping,
            dict(
                DictKind::Jyutping,
                &[("ab", "粵", 50.0), ("cd", "拼", 80.0)],
            ),
        )
        .unwrap();

    let free = Config {
        switch_cost: 0,
        ..Config::default()
    };
    let s = sentence(&lexicon, "abcd", &free).unwrap();
    assert_eq!(s.text, "速拼");
    assert_eq!(s.reading, None);
    assert_eq!(
        s.cost,
        cost(100.0) + cost(80.0) + u64::from(free.segment_cost)
    );

    // ln(100 / 50) is about 0.69 nats, so one nat per switch is enough.
    let dear = Config {
        switch_cost: COST_PER_NAT,
        ..Config::default()
    };
    let s = sentence(&lexicon, "abcd", &dear).unwrap();
    assert_eq!(s.text, "粵拼");
    assert_eq!(s.reading, Some(Reading::Jyutping));
    assert_eq!(
        s.cost,
        cost(50.0) + cost(80.0) + u64::from(dear.segment_cost)
    );
}

#[test]
fn the_segment_cost_decides_between_few_and_many_pieces() {
    let mut lexicon = Lexicon::new();
    lexicon
        .insert(
            DictKind::Pinyin,
            dict(
                DictKind::Pinyin,
                &[
                    ("a", "甲", 400.0),
                    ("b", "乙", 400.0),
                    ("c", "丙", 400.0),
                    ("ab", "甲乙", 20.0),
                    ("abc", "整串", 900.0),
                ],
            ),
        )
        .unwrap();

    // Three pieces cost 3 * 0.92 nats, two pieces 3.91 + 0.92 nats.
    let free = Config {
        segment_cost: 0,
        ..Config::default()
    };
    let s = sentence(&lexicon, "abc", &free).unwrap();
    assert_eq!(s.text, "甲乙丙");
    assert_eq!(s.cost, 3 * cost(400.0));

    let dear = Config {
        segment_cost: 4 * COST_PER_NAT,
        ..Config::default()
    };
    let s = sentence(&lexicon, "abc", &dear).unwrap();
    assert_eq!(s.text, "甲乙丙");
    assert_eq!(s.segments.len(), 2);
    assert_eq!(
        s.cost,
        cost(20.0) + cost(400.0) + u64::from(dear.segment_cost)
    );

    // The whole input as one key is an exact match, never a sentence.
    assert!(sentence(&lexicon, "ab", &dear).unwrap().segments.len() == 2);
    assert!(sentence(&lexicon, "a", &dear).is_none());
    assert!(sentence(&lexicon, "abx", &dear).is_none());
}

#[test]
fn equal_paths_resolve_the_same_way_every_time() {
    let mut lexicon = Lexicon::new();
    for kind in [DictKind::Quick, DictKind::Cangjie, DictKind::Jyutping] {
        lexicon
            .insert(kind, dict(kind, &[("a", "甲", 10.0), ("aa", "甲甲", 1.0)]))
            .unwrap();
    }
    let config = Config::default();
    let first = sentence(&lexicon, "aaaa", &config).unwrap();
    for _ in 0..20 {
        assert_eq!(sentence(&lexicon, "aaaa", &config).unwrap(), first);
    }
    // Ties go to the first reading in the fixed order.
    assert_eq!(first.reading, Some(Reading::Quick));
}

/// Tries every split of the input to find the cheapest sentence cost.
struct Exhaustive<'a> {
    lexicon: &'a Lexicon,
    input: &'a [u8],
    config: &'a Config,
    best: Option<u64>,
}

impl Exhaustive<'_> {
    fn walk(&mut self, pos: usize, last: Option<Reading>, pieces: usize, total: u64) {
        if pos == self.input.len() {
            if pieces >= 2 && self.best.is_none_or(|best| total < best) {
                self.best = Some(total);
            }
            return;
        }
        for reading in Reading::SEGMENTAL {
            let Some(dict) = self.lexicon.dict(reading) else {
                continue;
            };
            for (len, entries) in dict.prefixes(&self.input[pos..]) {
                if pos == 0 && len == self.input.len() {
                    continue;
                }
                let mut next = total + u64::from(entries.first().unwrap().cost);
                if let Some(last) = last {
                    next += u64::from(self.config.segment_cost);
                    if last != reading {
                        next += u64::from(self.config.switch_cost);
                    }
                }
                self.walk(pos + len, Some(reading), pieces + 1, next);
            }
        }
    }
}

fn exhaustive(lexicon: &Lexicon, input: &[u8], config: &Config) -> Option<u64> {
    let mut search = Exhaustive {
        lexicon,
        input,
        config,
        best: None,
    };
    search.walk(0, None, 0, 0);
    search.best
}

#[test]
fn the_best_sentence_matches_an_exhaustive_search() {
    let lexicon = fixture_lexicon();
    let mut keys: Vec<String> = Vec::new();
    for reading in Reading::SEGMENTAL {
        lexicon.dict(reading).unwrap().for_each_key(|key| {
            if key.len() <= 6 {
                keys.push(String::from_utf8(key.to_vec()).unwrap());
            }
        });
    }
    let configs = [
        Config::default(),
        Config {
            segment_cost: 0,
            switch_cost: 0,
            ..Config::default()
        },
        Config {
            segment_cost: COST_PER_NAT / 3,
            switch_cost: 9 * COST_PER_NAT,
            ..Config::default()
        },
    ];
    let mut rng = Rng(2026);
    let mut with_sentence = 0;
    for round in 0..1500 {
        let mut input = String::new();
        if round % 5 == 0 {
            for _ in 0..1 + rng.below(8) {
                input.push((b'a' + rng.below(26) as u8) as char);
            }
        } else {
            for _ in 0..1 + rng.below(4) {
                input.push_str(&keys[rng.below(keys.len())]);
            }
            input.truncate(14);
        }
        let config = &configs[round % configs.len()];
        let expected = exhaustive(&lexicon, input.as_bytes(), config);
        let found = sentence(&lexicon, &input, config);
        assert_eq!(found.as_ref().map(|c| c.cost), expected, "{input}");
        if let Some(found) = found {
            with_sentence += 1;
            let mut at = 0;
            let mut total = 0;
            for (i, piece) in found.segments.iter().enumerate() {
                assert_eq!(piece.start, at);
                at += piece.len;
                total += u64::from(piece.cost);
                if i > 0 {
                    total += u64::from(config.segment_cost);
                    if found.segments[i - 1].reading != piece.reading {
                        total += u64::from(config.switch_cost);
                    }
                }
            }
            assert_eq!(at, input.len());
            assert_eq!(total, found.cost);
        }
    }
    assert!(with_sentence > 500);
}

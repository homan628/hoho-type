use std::hint::black_box;
use std::path::Path;
use std::time::{Duration, Instant};

use hoho_core::{
    Config, DictError, DictKind, Engine, Key, KeyEvent, Learning, Lexicon, Mode, Primary, Reading,
    Session, Settings,
};

const FIXED: [&str; 9] = [
    "hi", "hqi", "ngo", "wo", "neihou", "nihao", "ext", "input", "hqionf",
];
/// Japanese typed in romaji, each sentence typed letter by letter.
const JAPANESE: [&str; 24] = [
    "watashihaimanihongowonyuuryokushiteru",
    "kyouhaiitenkidesune",
    "ashitahatomodachitoeigawomiteikimasu",
    "konoshigotohaashitamadeniowarasetai",
    "toukyoutooosakanoaidawoshinkansendeidousuru",
    "ohayougozaimasu",
    "arigatougozaimashita",
    "sumimasengaekihadokodesuka",
    "ko-hi-womouippaikudasai",
    "konnichiha",
    "nihongonobenkyouwotsuzuketeimasu",
    "kinounobangohanhakare-deshita",
    "shuumatsunikazokutoryokouniikuyoteidesu",
    "kaigihasanjikarahajimarimasu",
    "me-ruwookurimashitanodegokakuninkudasai",
    "honkonkaranihonmadehikoukideyojikanhankakarimasu",
    "atarashiipasokonwokaitai",
    "denshagaokuretekaishanichikokushita",
    "chottomattekudasai",
    "yoroshikuonegaishimasu",
    "otsukaresamadeshita",
    "raishuunokin'youbihayasumidesu",
    "konoresutorannoryourihatotemooishii",
    "tenkiyohouniyorutoashitahaamegafurusoudesu",
];
const KEYS_PER_READING: usize = 400;
const SENTENCES: usize = 2000;
const MAX_INPUT: usize = 40;
const OPEN_RUNS: usize = 20;
const PASSES: usize = 3;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn micros(d: Duration) -> f64 {
    d.as_secs_f64() * 1e6
}

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let rank = (p * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn time_open(
    dir: &Path,
    open: impl Fn(&Path) -> Result<Lexicon, DictError>,
) -> Result<Vec<Duration>, DictError> {
    let mut times = Vec::with_capacity(OPEN_RUNS);
    for _ in 0..OPEN_RUNS {
        let start = Instant::now();
        let lexicon = open(dir)?;
        times.push(start.elapsed());
        drop(black_box(lexicon));
    }
    Ok(times)
}

fn report_open(label: &str, times: &[Duration]) {
    let mut sorted = times.to_vec();
    sorted.sort();
    println!(
        "  {label}\t首次 {:.3} ms\t中位 {:.3} ms\t最慢 {:.3} ms",
        micros(times[0]) / 1e3,
        micros(percentile(&sorted, 0.5)) / 1e3,
        micros(sorted[sorted.len() - 1]) / 1e3,
    );
}

fn measure(lexicon: &Lexicon, config: &Config, label: &str, inputs: &[String]) -> Vec<Duration> {
    for input in inputs {
        black_box(lexicon.candidates(input, config));
    }
    let mut times = Vec::with_capacity(inputs.len() * PASSES);
    let mut slowest = (Duration::ZERO, "");
    for _ in 0..PASSES {
        for input in inputs {
            let start = Instant::now();
            let found = lexicon.candidates(black_box(input), config);
            let elapsed = start.elapsed();
            black_box(found);
            if elapsed > slowest.0 {
                slowest = (elapsed, input);
            }
            times.push(elapsed);
        }
    }
    times.sort();
    println!(
        "  {label}\t{} 個輸入\tp50 {:.1}\tp95 {:.1}\tp99 {:.1}\t最慢 {:.1}（{}）",
        inputs.len(),
        micros(percentile(&times, 0.50)),
        micros(percentile(&times, 0.95)),
        micros(percentile(&times, 0.99)),
        micros(slowest.0),
        slowest.1,
    );
    times
}

pub(crate) fn run(dir: &Path) -> Result<(), DictError> {
    println!("開啟 {}（{OPEN_RUNS} 次）", dir.display());
    let verified = time_open(dir, |d| Lexicon::open_dir(d))?;
    let trusted = time_open(dir, |d| Lexicon::open_dir_trusted(d))?;
    report_open("核對 checksum", &verified);
    report_open("不核對", &trusted);

    let lexicon = Lexicon::open_dir(dir)?;
    println!("字典");
    for kind in DictKind::ALL {
        if let Some(dict) = lexicon.table(kind) {
            println!(
                "  {}\t{} 個鍵\t{} 個條目\t{} bytes",
                kind.name(),
                dict.key_count(),
                dict.entry_count(),
                dict.byte_len()
            );
        }
    }
    if let Some(japanese) = lexicon.japanese() {
        println!(
            "  japanese\t{} 個讀音\t{} 個詞\t{} bytes",
            japanese.words().key_count(),
            japanese.words().entry_count(),
            japanese.words().byte_len()
        );
        println!(
            "  japanese 接續\t{} 個 id\t\t{} bytes",
            japanese.connection().pos_count(),
            japanese.connection().byte_len()
        );
    }

    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut sampled: Vec<String> = Vec::new();
    for reading in Reading::SEGMENTAL {
        let Some(dict) = lexicon.dict(reading) else {
            continue;
        };
        let mut keys: Vec<String> = Vec::new();
        dict.for_each_key(|key| {
            if key.len() <= MAX_INPUT {
                if let Ok(key) = std::str::from_utf8(key) {
                    keys.push(key.to_owned());
                }
            }
        });
        if keys.is_empty() {
            continue;
        }
        for _ in 0..KEYS_PER_READING.min(keys.len()) {
            sampled.push(keys[rng.below(keys.len())].clone());
        }
    }

    let mut typing: Vec<String> = FIXED.iter().map(|s| (*s).to_owned()).collect();
    for key in &sampled {
        for end in 1..=key.len() {
            if let Some(prefix) = key.get(..end) {
                typing.push(prefix.to_owned());
            }
        }
    }
    let mut sentences: Vec<String> = Vec::with_capacity(SENTENCES);
    if !sampled.is_empty() {
        for _ in 0..SENTENCES {
            let mut sentence = String::new();
            for _ in 0..2 + rng.below(4) {
                let key = &sampled[rng.below(sampled.len())];
                if sentence.len() + key.len() > MAX_INPUT {
                    break;
                }
                sentence.push_str(key);
            }
            if !sentence.is_empty() {
                sentences.push(sentence);
            }
        }
    }

    // Every input of one or two letters.
    let mut short: Vec<String> = Vec::new();
    for a in b'a'..=b'z' {
        short.push(char::from(a).to_string());
        for b in b'a'..=b'z' {
            short.push(format!("{}{}", char::from(a), char::from(b)));
        }
    }
    let mut japanese: Vec<String> = Vec::new();
    if lexicon.japanese().is_some() {
        for sentence in JAPANESE {
            for end in 1..=sentence.len() {
                japanese.push(sentence[..end].to_owned());
            }
        }
    }

    let config = Config::default();
    println!("每次查詢的時間（微秒，每個輸入量 {PASSES} 次）");
    let mut all = measure(&lexicon, &config, "逐個字母打出字典的鍵", &typing);
    all.extend(measure(&lexicon, &config, "幾個鍵連着打", &sentences));
    all.extend(measure(&lexicon, &config, "一至兩個字母", &short));
    if !japanese.is_empty() {
        all.extend(measure(
            &lexicon,
            &config,
            "日文：逐個字母打出句子",
            &japanese,
        ));
        // While a syllable is being typed the input is not all kana; it
        // should still get Japanese candidates.
        let without = japanese
            .iter()
            .filter(|input| {
                let found = lexicon.candidates(input, &config);
                found.iter().all(|c| c.reading != Some(Reading::Japanese))
            })
            .count();
        println!("  日文：逐個字母打出句子\t當中 {without} 個輸入沒有日文候選");
        let whole: Vec<String> = JAPANESE.iter().map(|s| (*s).to_owned()).collect();
        measure(&lexicon, &config, "日文：整句", &whole);
    }
    session_times(dir, &sampled, &sentences)?;
    all.sort();
    println!(
        "  全部\t{} 次查詢\tp50 {:.1}\tp95 {:.1}\tp99 {:.1}\t最慢 {:.1}",
        all.len(),
        micros(percentile(&all, 0.50)),
        micros(percentile(&all, 0.95)),
        micros(percentile(&all, 0.99)),
        micros(all.last().copied().unwrap_or_default()),
    );
    Ok(())
}

/// Types `inputs` through a session, key by key, and commits each with
/// Space. Returns the time of every key.
fn type_through(engine: &mut Engine, mode: Mode, inputs: &[String]) -> Vec<Duration> {
    let mut session = Session::new(engine, mode);
    let mut times = Vec::new();
    let mut time_ms = 1_794_577_080_000u64;
    let mut before = String::new();
    for input in inputs {
        let keys = input
            .chars()
            .map(Key::Character)
            .chain([Key::Space]);
        for key in keys {
            time_ms += 120;
            let event = KeyEvent::new(key, time_ms, Some(&before));
            let start = Instant::now();
            let answer = session.key(engine, black_box(&event));
            times.push(start.elapsed());
            if !answer.commit.is_empty() {
                before = answer.commit.chars().rev().take(8).collect::<String>();
                before = before.chars().rev().collect();
            }
            black_box(answer);
        }
    }
    times
}

fn report_keys(label: &str, mut times: Vec<Duration>) {
    times.sort();
    println!(
        "  {label}\t{} 下按鍵\tp50 {:.1}\tp95 {:.1}\tp99 {:.1}\t最慢 {:.1}",
        times.len(),
        micros(percentile(&times, 0.50)),
        micros(percentile(&times, 0.95)),
        micros(percentile(&times, 0.99)),
        micros(times.last().copied().unwrap_or_default()),
    );
}

/// The resident memory of this process in megabytes, as `ps` reports it.
fn resident_megabytes() -> Option<f64> {
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    let kilobytes: f64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    Some(kilobytes / 1024.0)
}

/// Times every key through a session: mixed typing with and without a
/// main way of typing, with learning, and Japanese sentences.
fn session_times(dir: &Path, keys: &[String], sentences: &[String]) -> Result<(), DictError> {
    let user = std::env::temp_dir().join(format!("hoho-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&user);
    println!("開啟引擎（字典、學習記錄、設定；{OPEN_RUNS} 次）");
    let mut opens = Vec::with_capacity(OPEN_RUNS);
    for _ in 0..OPEN_RUNS {
        let start = Instant::now();
        let engine = Engine::open(dir, &user)?;
        opens.push(start.elapsed());
        drop(black_box(engine));
    }
    report_open("核對 checksum", &opens);

    println!("經 session 每下按鍵的時間（微秒；逐個字母打，空格上屏）");
    let short: Vec<String> = keys.iter().filter(|k| k.len() <= 12).cloned().collect();
    let mut all: Vec<Duration> = Vec::new();
    for (label, primary) in [
        ("中文，主要輸入法未判斷", Primary::Auto),
        ("中文，主要輸入法是速成", Primary::Fixed(Reading::Quick)),
    ] {
        let settings = Settings {
            primary,
            ..Settings::default()
        };
        let mut engine = Engine::new(Lexicon::open_dir(dir)?, Learning::in_memory(), settings);
        type_through(&mut engine, Mode::Mixed, &short[..short.len().min(200)]);
        engine.clear_learning();
        let mut times = type_through(&mut engine, Mode::Mixed, &short);
        times.extend(type_through(&mut engine, Mode::Mixed, sentences));
        all.extend(times.iter().copied());
        report_keys(label, times);
    }
    // With learning written to disk on every commit.
    let mut engine = Engine::open(dir, &user)?;
    let times = type_through(&mut engine, Mode::Mixed, &short);
    all.extend(times.iter().copied());
    report_keys("中文，學習記錄寫入磁碟", times);
    engine.flush();
    if engine.lexicon().japanese().is_some() {
        let whole: Vec<String> = JAPANESE.iter().map(|s| (*s).to_owned()).collect();
        let mixed = type_through(&mut engine, Mode::Mixed, &whole);
        all.extend(mixed.iter().copied());
        report_keys("中文，日文句子", mixed);
    }
    report_keys("全部按鍵", all);
    if let Some(megabytes) = resident_megabytes() {
        println!("這個量度程式的常駐記憶體（開了幾份字典，比輸入法實際用的多）\t{megabytes:.1} MB");
    }
    drop(engine);
    let _ = std::fs::remove_dir_all(&user);
    Ok(())
}

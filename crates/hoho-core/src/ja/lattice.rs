// The lattice, the cost of a path, the nodes for text that is not in the
// dictionary and the penalties at the two ends of a sentence follow
// converter/immutable_converter.cc of Mozc (https://github.com/google/mozc),
// rewritten in Rust. The notice of that file:
//
// Copyright 2010-2021, Google Inc.
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
//     * Redistributions of source code must retain the above copyright
// notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above
// copyright notice, this list of conditions and the following disclaimer
// in the documentation and/or other materials provided with the
// distribution.
//     * Neither the name of Google Inc. nor the names of its
// contributors may be used to endorse or promote products derived from
// this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! The word lattice over a kana reading: every dictionary word that can be
//! read at each position, the cheapest path through them, and the next
//! cheapest paths with a different text.
//!
//! Costs inside this module are in the unit of the dictionary files,
//! `-500 × ln(probability)`.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::format::read_u16;
use crate::ja::number;
use crate::ja::Japanese;

/// The cost of one character that is not in the dictionary.
const UNKNOWN_COST: u32 = 32767;
/// The cost of a run of Latin letters or katakana that is not in the dictionary.
const UNKNOWN_RUN_COST: u32 = UNKNOWN_COST / 2;
/// The cost of an Arabic digit.
const DIGIT_COST: u32 = 3000;
/// Most dictionary words taken at one position.
const MAX_WORDS_AT: usize = 8192;
/// Most index steps taken while looking up the words at one position.
const MAX_LOOKUP_STEPS: usize = 4096;
/// Partial paths examined while listing paths: a fixed number, more for
/// every path that is wanted and for every position of the reading.
/// Sentences typed by people need about a tenth of this.
const PATH_STEPS: usize = 256;
const PATH_STEPS_PER_PATH: usize = 256;
const PATH_STEPS_PER_POSITION: usize = 8;

const NONE: u32 = u32::MAX;
const UNREACHED: u32 = u32::MAX;

/// One kana unit of the reading, from one position to a later one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Edge<'a> {
    pub(crate) from: u32,
    pub(crate) to: u32,
    pub(crate) kana: &'a str,
    /// Part of a second way to read the same letters.
    pub(crate) alternative: bool,
    /// The unit of a second way that pays for it: the first one, so that
    /// every path through that way pays once, in one word or in two.
    pub(crate) charged: bool,
}

/// The reading to convert: kana units between positions `0..=len`.
///
/// The units that are not alternatives form one chain from 0 to `len`.
pub(crate) struct Reading<'a> {
    len: u32,
    edges: Vec<Edge<'a>>,
    // edges[first[p]..first[p + 1]] start at position p
    first: Vec<u32>,
}

impl<'a> Reading<'a> {
    /// Builds a reading. Edges that do not move forward or reach past `len`
    /// are left out.
    pub(crate) fn new(len: usize, mut edges: Vec<Edge<'a>>) -> Reading<'a> {
        let len = u32::try_from(len).unwrap_or(u32::MAX - 1);
        edges.retain(|e| e.from < e.to && e.to <= len && !e.kana.is_empty());
        edges.sort_by_key(|e| (e.from, e.alternative, e.to));
        let mut first = vec![0u32; len as usize + 2];
        for edge in &edges {
            first[edge.from as usize + 1] += 1;
        }
        for p in 0..=len as usize {
            first[p + 1] += first[p];
        }
        Reading { len, edges, first }
    }

    /// One edge per character of `kana`, positions in bytes.
    pub(crate) fn from_kana(kana: &'a str) -> Reading<'a> {
        let edges = kana
            .char_indices()
            .map(|(at, c)| Edge {
                from: at as u32,
                to: (at + c.len_utf8()) as u32,
                kana: &kana[at..at + c.len_utf8()],
                alternative: false,
                charged: false,
            })
            .collect();
        Reading::new(kana.len(), edges)
    }

    pub(crate) fn len(&self) -> usize {
        self.len as usize
    }

    /// The units that start at `position`.
    pub(crate) fn from(&self, position: u32) -> &[Edge<'a>] {
        let p = position as usize;
        match (self.first.get(p), self.first.get(p + 1)) {
            (Some(&start), Some(&end)) => &self.edges[start as usize..end as usize],
            _ => &[],
        }
    }

    /// Up to `limit` ways to read the whole input as one kana string, the
    /// one without alternatives first.
    pub(crate) fn spellings(&self, limit: usize) -> Vec<(String, bool)> {
        let mut found = Vec::new();
        let mut stack: Vec<(u32, String, bool)> = vec![(0, String::new(), false)];
        let mut steps = 0;
        while let Some((at, text, alternative)) = stack.pop() {
            if found.len() >= limit || steps > MAX_LOOKUP_STEPS {
                break;
            }
            steps += 1;
            if at == self.len {
                found.push((text, alternative));
                continue;
            }
            // Pushed in reverse so that the plain reading is tried first.
            for edge in self.from(at).iter().rev() {
                let mut next = text.clone();
                next.push_str(edge.kana);
                stack.push((edge.to, next, alternative || edge.alternative));
            }
        }
        found
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Script {
    Digit,
    Latin { wide: bool },
    Katakana { narrow: bool },
    Other,
}

fn script_of(kana: &str) -> Script {
    let mut chars = kana.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return Script::Other;
    };
    match c {
        '0'..='9' | '０'..='９' => Script::Digit,
        'a'..='z' | 'A'..='Z' => Script::Latin { wide: false },
        'ａ'..='ｚ' | 'Ａ'..='Ｚ' => Script::Latin { wide: true },
        // The long vowel mark and the middle dot belong to no script.
        'ァ'..='ヺ' | 'ヽ'..='ヿ' => Script::Katakana { narrow: false },
        'ｦ'..='ｯ' | 'ｱ'..='ﾝ' => Script::Katakana { narrow: true },
        _ => Script::Other,
    }
}

/// How to build a lattice.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Options {
    /// Added to every word read through the charged unit of an alternative.
    pub(crate) alternative_cost: u32,
    /// Whether the first and the last word get the penalties of the
    /// connection file.
    pub(crate) end_penalties: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Text {
    /// A dictionary entry.
    Word(u32),
    /// The reading itself.
    Reading,
    /// A number read from its kana, in digits.
    Number(u32),
}

struct Span {
    reading: String,
}

#[derive(Clone, Copy)]
struct Node {
    start: u32,
    end: u32,
    left: u16,
    right: u16,
    /// The dictionary cost.
    word_cost: u32,
    /// The dictionary cost plus what the position and the reading add.
    cost: u32,
    span: u32,
    text: Text,
    /// The cheapest path from the start of the sentence through this node.
    best: u32,
}

/// One word of a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PathWord {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) text: String,
    pub(crate) word_cost: u32,
    pub(crate) phrase_start: bool,
    pub(crate) in_dictionary: bool,
    /// The same word with its number in kanji, when it is written with
    /// digits that were read from kana: 四十五 for 45, 五月 for 5月.
    pub(crate) kanji: Option<String>,
}

/// A word that covers the whole reading on its own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct WholeWord {
    /// The cost of the sentence made of this word alone.
    pub(crate) cost: u32,
    pub(crate) text: String,
    /// See [`PathWord::kanji`].
    pub(crate) kanji: Option<String>,
}

/// A way to write the whole reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Path {
    pub(crate) cost: u32,
    pub(crate) words: Vec<PathWord>,
}

impl Path {
    pub(crate) fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect()
    }
}

pub(crate) struct Lattice<'j, 'a> {
    japanese: &'j Japanese,
    reading: Reading<'a>,
    nodes: Vec<Node>,
    spans: Vec<Span>,
    // the kanji of the numbers that were read from kana
    numbers: Vec<String>,
    // node indexes by end position
    ends: Vec<Vec<u32>>,
}

impl<'j, 'a> Lattice<'j, 'a> {
    /// Looks up every word and runs the forward pass.
    pub(crate) fn build(
        japanese: &'j Japanese,
        reading: Reading<'a>,
        options: Options,
    ) -> Lattice<'j, 'a> {
        let len = reading.len();
        let mut lattice = Lattice {
            japanese,
            reading,
            nodes: Vec::new(),
            spans: Vec::new(),
            numbers: Vec::new(),
            ends: vec![Vec::new(); len + 1],
        };
        let pos_count = japanese.connection().pos_count();
        // Reused for every position: the cheapest path per right id among
        // the nodes that end here, and the cheapest arrival per left id.
        let mut by_right: Vec<Option<u32>> = vec![None; pos_count];
        let mut by_left: Vec<Option<u32>> = vec![None; pos_count];
        let mut rights: Vec<u16> = Vec::new();
        let mut lefts: Vec<u16> = Vec::new();

        for position in 0..len {
            rights.clear();
            if position == 0 {
                by_right[0] = Some(0);
                rights.push(0);
            } else {
                for &index in &lattice.ends[position] {
                    let node = &lattice.nodes[index as usize];
                    let Some(slot) = by_right.get_mut(usize::from(node.right)) else {
                        continue;
                    };
                    if node.best == UNREACHED {
                        continue;
                    }
                    match slot {
                        Some(cost) => *cost = node.best.min(*cost),
                        None => {
                            rights.push(node.right);
                            *slot = Some(node.best);
                        }
                    }
                }
            }
            if rights.is_empty() {
                continue;
            }

            let first_new = lattice.nodes.len();
            lattice.add_nodes(position as u32, options);
            lefts.clear();
            for index in first_new..lattice.nodes.len() {
                let left = lattice.nodes[index].left;
                let arrival = match by_left.get(usize::from(left)).copied().flatten() {
                    Some(arrival) => arrival,
                    None => {
                        let arrival = cheapest_arrival(japanese, left, &rights, &by_right);
                        if let Some(slot) = by_left.get_mut(usize::from(left)) {
                            *slot = Some(arrival);
                            lefts.push(left);
                        }
                        arrival
                    }
                };
                let node = &mut lattice.nodes[index];
                if arrival != UNREACHED {
                    node.best = arrival.saturating_add(node.cost).min(UNREACHED - 1);
                }
                let end = node.end as usize;
                lattice.ends[end].push(index as u32);
            }
            for &right in &rights {
                by_right[usize::from(right)] = None;
            }
            for &left in &lefts {
                by_left[usize::from(left)] = None;
            }
        }
        lattice
    }

    /// Adds the nodes that start at `position`, without their path costs.
    fn add_nodes(&mut self, position: u32, options: Options) {
        let japanese = self.japanese;
        let words = japanese.words();
        let connection = japanese.connection();
        let len = self.reading.len;
        let end_cost = |node: &mut Node| {
            if options.end_penalties {
                if node.start == 0 {
                    node.cost = node
                        .cost
                        .saturating_add(u32::from(connection.start_penalty(node.left)));
                }
                if node.end == len {
                    node.cost = node
                        .cost
                        .saturating_add(u32::from(connection.end_penalty(node.right)));
                }
            }
        };

        // Dictionary words: follow the kana units through the index.
        let first_node = self.nodes.len();
        let mut steps = 0;
        let mut stack = vec![(position, words.index().root(), String::new(), false)];
        'lookup: while let Some((at, cursor, key, alternative)) = stack.pop() {
            for edge in self.reading.from(at) {
                steps += 1;
                if steps > MAX_LOOKUP_STEPS {
                    break 'lookup;
                }
                let Some(next) = words.index().step(cursor, edge.kana.as_bytes()) else {
                    continue;
                };
                let mut reading = key.clone();
                reading.push_str(edge.kana);
                let alternative = alternative || edge.charged;
                if let Some(rank) = words.index().rank_at(next) {
                    let span = self.spans.len() as u32;
                    let mut used = false;
                    for entry in words.entries(rank) {
                        if self.nodes.len() - first_node >= MAX_WORDS_AT {
                            break;
                        }
                        let Some(raw) = words.raw(entry) else {
                            continue;
                        };
                        let word_cost = u32::from(raw.cost);
                        let mut node = Node {
                            start: position,
                            end: edge.to,
                            left: raw.left_id,
                            right: raw.right_id,
                            word_cost,
                            cost: if alternative {
                                word_cost.saturating_add(options.alternative_cost)
                            } else {
                                word_cost
                            },
                            span,
                            text: Text::Word(entry),
                            best: UNREACHED,
                        };
                        end_cost(&mut node);
                        self.nodes.push(node);
                        used = true;
                    }
                    if used {
                        self.spans.push(Span {
                            reading: reading.clone(),
                        });
                    }
                }
                stack.push((edge.to, next, reading, alternative));
            }
        }

        // Numbers spelled out in kana: one word for the whole number, with
        // the id of a number in digits.
        let starts_number = self
            .reading
            .from(position)
            .iter()
            .any(|edge| number::may_start(edge.kana));
        if starts_number {
            for found in number::decode(&self.reading, position) {
                let alternative_cost = if found.alternative {
                    options.alternative_cost
                } else {
                    0
                };
                let mut node = Node {
                    start: position,
                    end: found.end,
                    left: connection.number_id(),
                    right: connection.number_id(),
                    word_cost: found.cost,
                    cost: found.cost.saturating_add(alternative_cost),
                    span: self.spans.len() as u32,
                    text: Text::Number(self.numbers.len() as u32),
                    best: UNREACHED,
                };
                end_cost(&mut node);
                self.nodes.push(node);
                self.spans.push(Span {
                    reading: found.arabic,
                });
                self.numbers.push(found.kanji);
            }
        }

        // Text that is not in the dictionary: every unit on its own, so that
        // a path always exists, and a run of Latin letters or katakana as
        // one piece.
        for i in 0..self.reading.from(position).len() {
            let edge = self.reading.from(position)[i];
            let script = script_of(edge.kana);
            let (id, word_cost) = match script {
                Script::Digit => (connection.number_id(), DIGIT_COST),
                _ => (connection.unknown_id(), UNKNOWN_COST),
            };
            let alternative_cost = if edge.charged {
                options.alternative_cost
            } else {
                0
            };
            let mut node = Node {
                start: position,
                end: edge.to,
                left: id,
                right: id,
                word_cost,
                cost: word_cost.saturating_add(alternative_cost),
                span: self.spans.len() as u32,
                text: Text::Reading,
                best: UNREACHED,
            };
            end_cost(&mut node);
            self.nodes.push(node);
            self.spans.push(Span {
                reading: edge.kana.to_owned(),
            });

            if edge.alternative || !matches!(script, Script::Latin { .. } | Script::Katakana { .. })
            {
                continue;
            }
            let mut run = edge.kana.to_owned();
            let mut end = edge.to;
            let mut units = 1;
            while let Some(next) = self.reading.from(end).iter().find(|e| !e.alternative) {
                if script_of(next.kana) != script {
                    break;
                }
                run.push_str(next.kana);
                end = next.to;
                units += 1;
            }
            if units > 1 {
                let mut node = Node {
                    start: position,
                    end,
                    left: connection.unknown_id(),
                    right: connection.unknown_id(),
                    word_cost: UNKNOWN_RUN_COST,
                    cost: UNKNOWN_RUN_COST,
                    span: self.spans.len() as u32,
                    text: Text::Reading,
                    best: UNREACHED,
                };
                end_cost(&mut node);
                self.nodes.push(node);
                self.spans.push(Span { reading: run });
            }
        }
    }

    fn node_text(&self, node: &Node) -> Cow<'_, str> {
        let reading = self
            .spans
            .get(node.span as usize)
            .map_or("", |span| span.reading.as_str());
        match node.text {
            // The span of a number holds its digits.
            Text::Reading | Text::Number(_) => Cow::Borrowed(reading),
            Text::Word(entry) => self
                .japanese
                .words()
                .raw(entry)
                .and_then(|raw| self.japanese.words().text(&raw, reading))
                .unwrap_or(Cow::Borrowed(reading)),
        }
    }

    /// The number of `node` in kanji, when its text has digits that were
    /// read from kana.
    fn node_kanji(&self, node: &Node) -> Option<String> {
        match node.text {
            Text::Reading => None,
            Text::Number(index) => self.numbers.get(index as usize).cloned(),
            Text::Word(_) => {
                // A word whose reading has the digits already keeps them.
                let reading = &self.spans.get(node.span as usize)?.reading;
                if reading
                    .chars()
                    .any(|c| matches!(c, '0'..='9' | '０'..='９'))
                {
                    return None;
                }
                number::text_in_kanji(&self.node_text(node))
            }
        }
    }

    /// The words that cover the whole reading on their own.
    pub(crate) fn whole_words(&self) -> Vec<WholeWord> {
        let connection = self.japanese.connection();
        let mut found = Vec::new();
        for &index in self.ends.last().map_or(&[][..], Vec::as_slice) {
            let node = &self.nodes[index as usize];
            if node.start != 0 || node.best == UNREACHED || node.text == Text::Reading {
                continue;
            }
            let cost = node
                .best
                .saturating_add(u32::from(connection.cost(node.right, 0)));
            found.push(WholeWord {
                cost,
                text: self.node_text(node).into_owned(),
                kanji: self.node_kanji(node),
            });
        }
        found
    }

    /// Lists paths from the cheapest on, each with a text not seen before.
    ///
    /// `wanted` is how many paths the caller is looking for; the search
    /// gives up after an amount of work that grows with it.
    pub(crate) fn paths(&self, wanted: usize) -> Paths<'_, 'j, 'a> {
        let mut paths = Paths {
            lattice: self,
            partials: Vec::new(),
            arrivals: HashMap::new(),
            heap: BinaryHeap::new(),
            seen: HashSet::new(),
            texts: HashSet::new(),
            seq: 0,
            steps_left: PATH_STEPS
                .saturating_add(PATH_STEPS_PER_PATH.saturating_mul(wanted))
                .saturating_add(PATH_STEPS_PER_POSITION.saturating_mul(self.reading.len())),
        };
        if let Some((cost, _)) = paths.arrival(self.reading.len, 0, 0) {
            paths.heap.push(Reverse((cost, 0, NONE, 0)));
        }
        paths
    }
}

/// The cheapest path that arrives at a word with `left`: the cheapest path
/// through each right id that ends here, plus the cost of the connection.
fn cheapest_arrival(
    japanese: &Japanese,
    left: u16,
    rights: &[u16],
    by_right: &[Option<u32>],
) -> u32 {
    let mut best = UNREACHED;
    let Some(costs) = japanese.connection().costs_into(left) else {
        return best;
    };
    for &right in rights {
        if let (Some(link), Some(cost)) = (
            read_u16(costs, usize::from(right) * 2),
            by_right[usize::from(right)],
        ) {
            best = best.min(cost.saturating_add(u32::from(link)));
        }
    }
    best
}

/// A path that is complete from one node to the end of the sentence.
struct Partial {
    node: u32,
    /// The partial path after this node, or `NONE` at the end.
    next: u32,
    /// The cost from the start of this node to the end of the sentence,
    /// without the cost of arriving at the node.
    tail: u32,
    /// Stands for the text from this node to the end of the sentence.
    text: TextHash,
}

/// A 128-bit hash of a text, built from its end towards its start so that a
/// word can be put in front of a text that was hashed before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TextHash(u64, u64);

impl TextHash {
    const EMPTY: TextHash = TextHash(0xCBF2_9CE4_8422_2325, 0x9E37_79B9_7F4A_7C15);

    fn before(self, text: &str) -> TextHash {
        let TextHash(mut a, mut b) = self;
        for &byte in text.as_bytes().iter().rev() {
            a = (a ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3);
            b = (b.rotate_left(23) ^ u64::from(byte)).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        }
        TextHash(a, b)
    }
}

/// The nodes that can come before a position, for one left id, sorted lazily
/// by the cost of the cheapest path through each of them into that id.
#[derive(Default)]
struct Arrivals {
    waiting: BinaryHeap<Reverse<(u32, u32)>>,
    sorted: Vec<(u32, u32)>,
}

/// Iterator over the paths of a lattice, cheapest first.
pub(crate) struct Paths<'l, 'j, 'a> {
    lattice: &'l Lattice<'j, 'a>,
    partials: Vec<Partial>,
    arrivals: HashMap<(u32, u16), Arrivals>,
    // (cost of the whole path, order of insertion, partial after, rank among arrivals)
    heap: BinaryHeap<Reverse<(u32, u32, u32, u32)>>,
    seen: HashSet<(u32, u16, TextHash)>,
    texts: HashSet<String>,
    seq: u32,
    steps_left: usize,
}

impl Paths<'_, '_, '_> {
    /// The `rank`-th cheapest way to arrive at `position` with `left`: the
    /// cost of the path up to there and the node it ends with.
    fn arrival(&mut self, position: u32, left: u16, rank: u32) -> Option<(u32, u32)> {
        let lattice = self.lattice;
        let list = self.arrivals.entry((position, left)).or_insert_with(|| {
            let mut waiting = Vec::new();
            if let Some(costs) = lattice.japanese.connection().costs_into(left) {
                for &index in lattice
                    .ends
                    .get(position as usize)
                    .map_or(&[][..], Vec::as_slice)
                {
                    let node = &lattice.nodes[index as usize];
                    if node.best == UNREACHED {
                        continue;
                    }
                    if let Some(link) = read_u16(costs, usize::from(node.right) * 2) {
                        waiting.push(Reverse((node.best.saturating_add(u32::from(link)), index)));
                    }
                }
            }
            Arrivals {
                waiting: BinaryHeap::from(waiting),
                sorted: Vec::new(),
            }
        });
        while list.sorted.len() <= rank as usize {
            let Reverse(next) = list.waiting.pop()?;
            list.sorted.push(next);
        }
        list.sorted.get(rank as usize).copied()
    }

    fn place_of(&self, partial: u32) -> (u32, u16, u32) {
        match self.partials.get(partial as usize) {
            Some(p) => {
                let node = &self.lattice.nodes[p.node as usize];
                (node.start, node.left, p.tail)
            }
            None => (self.lattice.reading.len, 0, 0),
        }
    }

    fn path(&self, cost: u32, first: u32) -> Path {
        let lattice = self.lattice;
        let connection = lattice.japanese.connection();
        let mut words = Vec::new();
        let mut previous_right = 0u16;
        let mut at = first;
        while let Some(partial) = self.partials.get(at as usize) {
            let node = &lattice.nodes[partial.node as usize];
            words.push(PathWord {
                start: node.start as usize,
                end: node.end as usize,
                text: lattice.node_text(node).into_owned(),
                word_cost: node.word_cost,
                phrase_start: words.is_empty()
                    || connection.is_phrase_start(previous_right, node.left),
                in_dictionary: node.text != Text::Reading,
                kanji: lattice.node_kanji(node),
            });
            previous_right = node.right;
            at = partial.next;
        }
        Path { cost, words }
    }
}

impl Iterator for Paths<'_, '_, '_> {
    type Item = Path;

    fn next(&mut self) -> Option<Path> {
        while let Some(Reverse((total, _, after, rank))) = self.heap.pop() {
            if self.steps_left == 0 {
                self.heap.clear();
                return None;
            }
            self.steps_left -= 1;
            let (position, left, tail) = self.place_of(after);
            let Some((arrive, node_index)) = self.arrival(position, left, rank) else {
                continue;
            };
            // The next cheapest node in the same place.
            if let Some((cost, _)) = self.arrival(position, left, rank + 1) {
                self.seq += 1;
                self.heap.push(Reverse((
                    cost.saturating_add(tail),
                    self.seq,
                    after,
                    rank + 1,
                )));
            }

            let node = self.lattice.nodes[node_index as usize];
            // A cheaper partial path with the same text, start and left id
            // already stands for every way to complete this one.
            let text = self
                .partials
                .get(after as usize)
                .map_or(TextHash::EMPTY, |partial| partial.text)
                .before(&self.lattice.node_text(&node));
            if !self.seen.insert((node.start, node.left, text)) {
                continue;
            }
            // `arrive` is the path through the node plus the link to what
            // follows; what follows costs `tail`.
            let link = arrive.saturating_sub(node.best);
            let partial = self.partials.len() as u32;
            self.partials.push(Partial {
                node: node_index,
                next: after,
                tail: node.cost.saturating_add(link).saturating_add(tail),
                text,
            });
            if node.start == 0 {
                let path = self.path(total, partial);
                if self.texts.insert(path.text()) {
                    return Some(path);
                }
                continue;
            }
            let tail = self.partials[partial as usize].tail;
            if let Some((cost, _)) = self.arrival(node.start, node.left, 0) {
                self.seq += 1;
                self.heap
                    .push(Reverse((cost.saturating_add(tail), self.seq, partial, 0)));
            }
        }
        None
    }
}

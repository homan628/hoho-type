//! Candidate presentation belongs to the thread which owns the TSF service.
//! Keep the engine's order and labels, including when moving between pages.
use hoho_core::Answer;

#[cfg(windows)]
mod native;
#[cfg(windows)]
pub(crate) use native::CandidateWindow;
#[cfg(test)]
mod tests;

struct Row<'a> {
    label: &'a str,
    text: &'a str,
    hint: String,
    highlighted: bool,
}

struct Panel<'a> {
    text: &'a str,
    input: &'a str,
    page: String,
    rows: Vec<Row<'a>>,
}

impl<'a> Panel<'a> {
    fn from_answer(answer: &'a Answer) -> Option<Self> {
        let input = answer.input.as_deref().unwrap_or_default();
        let text = answer
            .preedit
            .as_ref()
            .map(|edit| edit.text.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(input);
        if text.is_empty() && answer.candidates.is_empty() {
            return None;
        }
        let page = if answer.page_count > 1 {
            format!("{} / {}", answer.page + 1, answer.page_count)
        } else {
            String::new()
        };
        let rows = answer
            .candidates
            .iter()
            .enumerate()
            .map(|(index, item)| Row {
                label: &item.label,
                text: &item.text,
                hint: [item.code_hint.as_deref().unwrap_or_default(), &item.note]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("  ·  "),
                highlighted: answer.highlighted == Some(index),
            })
            .collect();
        Some(Self {
            text,
            input: if text == input { "" } else { input },
            page,
            rows,
        })
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

fn px(dpi: u32, points: i32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi.clamp(72, 768) };
    (dpi as i32 * points + 48) / 96
}

struct Layout {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    header: i32,
    row: i32,
    pad: i32,
}

impl Layout {
    fn place(caret: Bounds, work: Bounds, dpi: u32, count: usize, measured: i32) -> Self {
        let available = work.bottom.saturating_sub(work.top).max(1);
        let width = measured
            .clamp(px(dpi, 228), px(dpi, 500))
            .min(work.right.saturating_sub(work.left).max(1));
        let pad = px(dpi, 5);
        let gap = px(dpi, 4);
        let count = count as i32;
        // Prefer opening below, then flip to the top of the line. If the
        // monitor is short, compact rows before letting them cover the caret.
        let below = caret.bottom.saturating_add(gap);
        let above = caret.top.saturating_sub(gap);
        let room = work
            .bottom
            .saturating_sub(below)
            .max(above.saturating_sub(work.top));
        let limit = room.max(px(dpi, 22) * (count + 1) + pad * 2).min(available);
        let space = (limit - pad * 2).max(1);
        let header = px(dpi, 40).min(space / (count + 1) + px(dpi, 5)).min(space);
        let row = px(dpi, 34).min((space - header) / count.max(1)).max(1);
        let height = (header + row * count + pad * 2).min(available);
        let top = if work.bottom.saturating_sub(below) >= height
            || work.bottom.saturating_sub(below) >= above.saturating_sub(work.top)
        {
            below
        } else {
            above.saturating_sub(height)
        };
        Self {
            x: caret.left.clamp(work.left, work.right - width),
            y: top.clamp(work.top, work.bottom - height),
            width,
            height,
            header,
            row,
            pad,
        }
    }
}

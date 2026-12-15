//! Reconsider a shape-code segment once an adjacent word disambiguates it.
//! Work on whole sentences before learning and preferences reorder them.
use crate::{compose::join_pieces, Category, Item, Lexicon, Reading, Source};

// A classifier can start a segment after a numeral, a demonstrative or a
// verb such as 買. It can also complete a word split across two commits.
// Do not turn 全 + 部資料 or 呢 + 部手機 into an adjective.
fn keeps_classifier(previous: Option<char>, next: &str) -> bool {
    previous.is_some_and(|c| {
        c.is_ascii_digit()
            || (product(next) && "有買揀用換借送整拍睇架".contains(c))
            || "一二三四五六七八九十百千萬億兩幾每多數半首第這那哪呢嗰邊全內外本總分局頭南北東西中上下前後底頂胸面腹頸腰腳手工財教警支幹"
                .contains(c)
    })
}

// Conservative classes of nouns used with 新. These apply to any spelling
// and any position, but never replace an exact word such as 部門 or 新年.
const PRODUCTS: &[&str] = &[
    "電腦",
    "手機",
    "電話",
    "相機",
    "電視",
    "機器",
    "裝置",
    "設備",
    "汽車",
    "平板",
    "打印機",
    "電單車",
    "冷氣機",
    "手提電腦",
];

const PUBLICATIONS: &[&str] = &[
    "資料",
    "資料庫",
    "資料夾",
    "數據",
    "資訊",
    "消息",
    "公告",
    "通知",
    "內容",
    "檔案",
    "文件",
    "版本",
    "功能",
    "更新",
    "報告",
    "報價",
    "照片",
    "相片",
    "圖片",
    "相簿",
    "影片",
    "紀錄",
    "記錄",
    "產品",
    "型號",
    "新聞",
    "文章",
    "價格",
    "價錢",
    "安排",
    "進度",
];

const OTHER_NOUNS: &[&str] = &[
    "軟件",
    "軟體",
    "程式",
    "系統",
    "設計",
    "介面",
    "界面",
    "格式",
    "網頁",
    "網站",
    "網址",
    "網域",
    "連結",
    "連接",
    "服務",
    "平台",
    "帳號",
    "賬號",
    "帳戶",
    "戶口",
    "密碼",
    "名稱",
    "名字",
    "欄位",
    "項目",
    "專案",
    "計劃",
    "方案",
    "方法",
    "方式",
    "選擇",
    "機會",
    "問題",
    "要求",
    "需求",
    "建議",
    "想法",
    "技巧",
    "規則",
    "規定",
    "活動",
    "工作",
    "公司",
    "辦公室",
    "地址",
    "地點",
    "時間",
    "日期",
    "朋友",
    "同事",
    "同學",
    "同伴",
    "老師",
    "學生",
    "學校",
    "成員",
    "客人",
    "客戶",
    "用戶",
    "用家",
    "會員",
    "團隊",
    "大家庭",
    "合約",
    "合同",
    "訂單",
    "訂閱",
    "電郵",
    "郵件",
    "發票",
    "報價單",
    "餐廳",
    "店舖",
    "商店",
    "地方",
    "環境",
    "生活",
    "習慣",
    "目標",
];

fn product(word: &str) -> bool {
    PRODUCTS.contains(&word)
}

fn noun(word: &str) -> bool {
    product(word) || PUBLICATIONS.contains(&word) || OTHER_NOUNS.contains(&word)
}

/// The text to try and whether to prefer it over the original dictionary path.
fn alternative(part: &str, next: &str, previous: Option<char>) -> Option<(&'static str, bool)> {
    match part {
        "部" if noun(next) && !keeps_classifier(previous, next) => Some(("新", true)),
        "過" if next.strip_prefix('部').is_some_and(product) => Some(("這", true)),
        "最近" if PUBLICATIONS.contains(&next) => Some(("最新", true)),
        // Both interpretations make sense. Keep the existing leader.
        "全部" if noun(next) => Some(("全新", false)),
        "高速" if product(next) => Some(("這部", false)),
        "低速" if product(next) => Some(("每部", false)),
        _ => None,
    }
}

fn variant(lexicon: &Lexicon, item: &Item, before: Option<&str>) -> Option<(Item, bool)> {
    if item.category != Category::Sentence {
        return None;
    }
    let mut previous = before.and_then(|s| s.chars().next_back());
    for (i, pair) in item.segments.windows(2).enumerate() {
        let (part, next) = (&pair[0], &pair[1]);
        let prior = previous;
        previous = part.text.chars().next_back();
        if part.reading != Reading::Quick || !next.reading.is_chinese() {
            continue;
        }
        let Some((modifier, prefer)) = alternative(&part.text, &next.text, prior) else {
            continue;
        };
        // A match must be an actual dictionary entry for exactly this span.
        // No prediction on incomplete keys, no hard-coded lookup codes.
        let code = item.key.as_bytes().get(part.start..part.start + part.len)?;
        let entries = lexicon.dict(part.reading)?.get(code)?;
        let Some(entry) = entries.iter().find(|e| e.text == modifier) else {
            continue;
        };
        let next_code = item.key.as_bytes().get(next.start..next.start + next.len)?;
        if !lexicon
            .dict(next.reading)?
            .get(next_code)?
            .iter()
            .any(|e| e.text == next.text)
        {
            continue;
        }
        let mut other = item.clone();
        other.segments[i].text = entry.text.to_owned();
        other.segments[i].cost = entry.cost;
        other.text = join_pieces(&other.segments);
        other.base.clone_from(&other.text);
        return Some((other, prefer));
    }
    None
}

pub(crate) fn add(
    lexicon: &Lexicon,
    before: Option<&str>,
    items: &mut Vec<Item>,
    tail: &mut Vec<Item>,
) {
    // Sometimes the classifier and noun are themselves a dictionary
    // entry. Only reorder matching full words already on the menu.
    if let Some(first) = items
        .first()
        .filter(|i| i.category == Category::Exact && i.source == Source::Reading(Reading::Quick))
    {
        if let Some(next) = first.base.strip_prefix('部').filter(|word| {
            product(word) && !keeps_classifier(before.and_then(|s| s.chars().next_back()), word)
        }) {
            if let Some(index) = items.iter().position(|i| {
                i.category == Category::Exact
                    && i.source == Source::Reading(Reading::Quick)
                    && i.base.strip_prefix('新') == Some(next)
            }) {
                let other = items.remove(index);
                items.insert(0, other);
            }
        }
    }
    let Some((index, (other, prefer))) = items
        .iter()
        .take(5)
        .enumerate()
        .find_map(|(i, item)| variant(lexicon, item, before).map(|v| (i, v)))
    else {
        return;
    };
    let insert = index + usize::from(!prefer);
    if items
        .iter()
        .take(insert)
        .any(|item| item.base == other.base)
    {
        return;
    }
    items.retain(|item| item.base != other.base);
    tail.retain(|item| item.base != other.base);
    items.insert(insert, other);
}

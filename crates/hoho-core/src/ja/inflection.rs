//! Conjugation types and forms attached to Mozc part-of-speech ids.

/// The conjugation type (活用型) of an id, as Mozc names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Conjugation {
    /// Does not conjugate: nouns, particles, 記号.
    #[default]
    None = 0,
    /// 五段動詞: a 五段 verb of any row (る, す, む, つ, ぐ, ぶ, ぬ).
    Godan = 1,
    /// 五段・カ行イ音便 (書く: 書い).
    GodanKa = 2,
    /// 五段・カ行促音便 and 五段・カ行促音便ユク (行く: 行っ).
    GodanKaSokuon = 3,
    /// 五段・サ行.
    GodanSa = 4,
    /// 五段・マ行.
    GodanMa = 5,
    /// 五段・ラ行 and 五段・ラ行アル.
    GodanRa = 6,
    /// 五段・ラ行特殊 (いらっしゃる, 下さる: 下さい).
    GodanRaSpecial = 7,
    /// 五段・ワ行促音便 (会う: 会っ).
    GodanWa = 8,
    /// 五段・ワ行ウ音便 (問う: 問う).
    GodanWaU = 9,
    /// 一段, 一段・クレル and 一段・得ル.
    Ichidan = 10,
    /// カ変・クル and カ変・来ル.
    KaHen = 11,
    /// サ変・スル and サ変.
    SaHen = 12,
    /// 形容詞・アウオ段, 形容詞・イ段 and 形容詞・イイ.
    Adjective = 13,
    /// A type these rules do not cover: 文語, 四段, ラ変, the auxiliaries'
    /// 特殊・マス and the like.
    Other = 14,
    /// A standalone noun that can take a copula.
    Noun = 15,
    /// A 形容動詞 stem such as 静か or きれい.
    NaAdjective = 16,
}

/// The conjugation form (活用形) of an id, as Mozc names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Form {
    /// Does not conjugate.
    #[default]
    None = 0,
    /// 基本形: the dictionary form itself.
    Base = 1,
    /// 未然形 (食べ-ない, 書か-ない).
    Irrealis = 2,
    /// 未然ウ接続 (書こ-う, 食べよ-う).
    IrrealisU = 3,
    /// 未然特殊 (書か-ん as 書かん).
    IrrealisSpecial = 4,
    /// 未然ヌ接続 (高から-ぬ).
    IrrealisNu = 5,
    /// 未然レル接続 (さ-れる of する).
    IrrealisReru = 6,
    /// 連用形 (食べ-ます, 書き-ます).
    Continuative = 7,
    /// 連用タ接続 (書い-た, 行っ-た, 高かっ-た).
    ContinuativeTa = 8,
    /// 連用テ接続 (高く-て).
    ContinuativeTe = 9,
    /// 連用ゴザイ接続 (高う-ございます).
    ContinuativeGozai = 10,
    /// 仮定形 (書け-ば, 食べれ-ば).
    Hypothetical = 11,
    /// 仮定縮約１ (書きゃ, 食べりゃ).
    HypotheticalShort1 = 12,
    /// 仮定縮約２ (高きゃ).
    HypotheticalShort2 = 13,
    /// 命令ｅ (書け).
    ImperativeE = 14,
    /// 命令ｒｏ (食べろ).
    ImperativeRo = 15,
    /// 命令ｙｏ (食べよ).
    ImperativeYo = 16,
    /// 命令ｉ (下さい, 来い).
    ImperativeI = 17,
    /// 体言接続 (高き).
    Attributive = 18,
    /// 体言接続特殊 (食べん, 書くん).
    AttributiveSpecial = 19,
    /// 体言接続特殊２.
    AttributiveSpecial2 = 20,
    /// ガル接続: the stem of an adjective (高-がる, 高-さ).
    GaruStem = 21,
    /// 文語基本形 (なし, 愛す).
    LiteraryBase = 22,
    /// 口語基本形 (あぶねえ).
    ColloquialBase = 23,
    /// 口語基本形-促音便 and 基本形-促音便 (高っ, いいっ).
    BaseSokuon = 24,
    /// A form these rules do not cover.
    Other = 25,
}

impl Conjugation {
    /// The type Mozc calls `name` in the fifth field of a feature.
    pub fn parse(name: &str) -> Conjugation {
        match name {
            "*" => Conjugation::None,
            "五段動詞" => Conjugation::Godan,
            "五段・カ行イ音便" => Conjugation::GodanKa,
            "五段・カ行促音便" | "五段・カ行促音便ユク" => {
                Conjugation::GodanKaSokuon
            }
            "五段・サ行" => Conjugation::GodanSa,
            "五段・マ行" => Conjugation::GodanMa,
            "五段・ラ行" | "五段・ラ行アル" => Conjugation::GodanRa,
            "五段・ラ行特殊" => Conjugation::GodanRaSpecial,
            "五段・ワ行促音便" => Conjugation::GodanWa,
            "五段・ワ行ウ音便" => Conjugation::GodanWaU,
            "一段" | "一段・クレル" | "一段・得ル" => Conjugation::Ichidan,
            "カ変・クル" | "カ変・来ル" => Conjugation::KaHen,
            "サ変・スル" | "サ変" => Conjugation::SaHen,
            "形容詞・アウオ段" | "形容詞・イ段" | "形容詞・イイ" => {
                Conjugation::Adjective
            }
            _ => Conjugation::Other,
        }
    }

    /// The type stored as `code`; unknown codes are [`Conjugation::Other`].
    pub fn from_code(code: u16) -> Conjugation {
        match code {
            0 => Conjugation::None,
            1 => Conjugation::Godan,
            2 => Conjugation::GodanKa,
            3 => Conjugation::GodanKaSokuon,
            4 => Conjugation::GodanSa,
            5 => Conjugation::GodanMa,
            6 => Conjugation::GodanRa,
            7 => Conjugation::GodanRaSpecial,
            8 => Conjugation::GodanWa,
            9 => Conjugation::GodanWaU,
            10 => Conjugation::Ichidan,
            11 => Conjugation::KaHen,
            12 => Conjugation::SaHen,
            13 => Conjugation::Adjective,
            15 => Conjugation::Noun,
            16 => Conjugation::NaAdjective,
            _ => Conjugation::Other,
        }
    }

    /// The code the type is stored as.
    pub fn code(self) -> u16 {
        self as u16
    }
}

impl Form {
    /// The form Mozc calls `name` in the sixth field of a feature.
    pub fn parse(name: &str) -> Form {
        match name {
            "*" => Form::None,
            "基本形" => Form::Base,
            "未然形" => Form::Irrealis,
            "未然ウ接続" => Form::IrrealisU,
            "未然特殊" => Form::IrrealisSpecial,
            "未然ヌ接続" => Form::IrrealisNu,
            "未然レル接続" => Form::IrrealisReru,
            "連用形" => Form::Continuative,
            "連用タ接続" => Form::ContinuativeTa,
            "連用テ接続" => Form::ContinuativeTe,
            "連用ゴザイ接続" => Form::ContinuativeGozai,
            "仮定形" => Form::Hypothetical,
            "仮定縮約１" => Form::HypotheticalShort1,
            "仮定縮約２" => Form::HypotheticalShort2,
            "命令ｅ" => Form::ImperativeE,
            "命令ｒｏ" => Form::ImperativeRo,
            "命令ｙｏ" => Form::ImperativeYo,
            "命令ｉ" => Form::ImperativeI,
            "体言接続" => Form::Attributive,
            "体言接続特殊" => Form::AttributiveSpecial,
            "体言接続特殊２" => Form::AttributiveSpecial2,
            "ガル接続" => Form::GaruStem,
            "文語基本形" => Form::LiteraryBase,
            "口語基本形" => Form::ColloquialBase,
            "口語基本形-促音便" | "基本形-促音便" => Form::BaseSokuon,
            _ => Form::Other,
        }
    }

    /// The form stored as `code`; unknown codes are [`Form::Other`].
    pub fn from_code(code: u16) -> Form {
        match code {
            0 => Form::None,
            1 => Form::Base,
            2 => Form::Irrealis,
            3 => Form::IrrealisU,
            4 => Form::IrrealisSpecial,
            5 => Form::IrrealisNu,
            6 => Form::IrrealisReru,
            7 => Form::Continuative,
            8 => Form::ContinuativeTa,
            9 => Form::ContinuativeTe,
            10 => Form::ContinuativeGozai,
            11 => Form::Hypothetical,
            12 => Form::HypotheticalShort1,
            13 => Form::HypotheticalShort2,
            14 => Form::ImperativeE,
            15 => Form::ImperativeRo,
            16 => Form::ImperativeYo,
            17 => Form::ImperativeI,
            18 => Form::Attributive,
            19 => Form::AttributiveSpecial,
            20 => Form::AttributiveSpecial2,
            21 => Form::GaruStem,
            22 => Form::LiteraryBase,
            23 => Form::ColloquialBase,
            24 => Form::BaseSokuon,
            _ => Form::Other,
        }
    }

    /// The code the form is stored as.
    pub fn code(self) -> u16 {
        self as u16
    }
}

/// What a Mozc feature (`動詞,自立,*,*,一段,連用形,*`) says about an id:
/// its conjugation type and form, and whether words with the id attach to
/// the word before them (auxiliaries, particles, 非自立 and 接尾 verbs and
/// adjectives), so that a sentence of one word and such words is still
/// about the one word.
pub fn parse_feature(feature: &str) -> (Conjugation, Form, bool) {
    let fields: Vec<&str> = feature.split(',').collect();
    let field = |i: usize| fields.get(i).copied().unwrap_or("*");
    let (kind, form) = if fields.len() >= 6 {
        (Conjugation::parse(field(4)), Form::parse(field(5)))
    } else {
        (Conjugation::None, Form::None)
    };
    let kind = match (field(0), field(1), field(2)) {
        ("名詞", "形容動詞語幹", _) => Conjugation::NaAdjective,
        ("名詞", "一般" | "サ変接続" | "固有名詞", _) => Conjugation::Noun,
        _ => kind,
    };
    let attaches = match field(0) {
        "助動詞" | "助詞" => true,
        "動詞" | "形容詞" => matches!(field(1), "非自立" | "接尾"),
        _ => false,
    };
    (kind, form, attaches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_tell_the_type_the_form_and_attachment() {
        assert_eq!(
            parse_feature("動詞,自立,*,*,一段,連用形,*"),
            (Conjugation::Ichidan, Form::Continuative, false)
        );
        assert_eq!(
            parse_feature("助動詞,*,*,*,特殊・タ,基本形,た"),
            (Conjugation::Other, Form::Base, true)
        );
        assert_eq!(
            parse_feature("動詞,非自立,*,*,一段,基本形,いる"),
            (Conjugation::Ichidan, Form::Base, true)
        );
        assert_eq!(
            parse_feature("助詞,接続助詞,*,*,*,*,て"),
            (Conjugation::None, Form::None, true)
        );
        assert_eq!(
            parse_feature("名詞,一般,*,*,*,*,*"),
            (Conjugation::Noun, Form::None, false)
        );
        assert_eq!(
            parse_feature("名詞,形容動詞語幹,*,*,*,*,*"),
            (Conjugation::NaAdjective, Form::None, false)
        );
        assert_eq!(
            parse_feature("動詞"),
            (Conjugation::None, Form::None, false)
        );
        assert_eq!(
            parse_feature("助動詞"),
            (Conjugation::None, Form::None, true)
        );
    }

    #[test]
    fn codes_round_trip() {
        for code in 0..=16 {
            assert_eq!(Conjugation::from_code(code).code(), code);
        }
        for code in 0..=25 {
            assert_eq!(Form::from_code(code).code(), code);
        }
        assert_eq!(Conjugation::from_code(200), Conjugation::Other);
        assert_eq!(Form::from_code(200), Form::Other);
    }
}

#pragma once

#include <fcitx-config/configuration.h>
#include <fcitx-config/enum.h>
#include <vector>
#include "hoho.h"

namespace hoho {
enum class Marks { Auto, Half, Full };
FCITX_CONFIG_ENUM_NAME(Marks, "auto", "half", "full")
enum class Primary { Auto, Quick, Cangjie, Jyutping, Pinyin };
FCITX_CONFIG_ENUM_NAME(Primary, "auto", "quick", "cangjie", "jyutping", "pinyin")
FCITX_CONFIG_ENUM(Script, traditional, taiwan, simplified)
FCITX_CONFIG_ENUM(Sound, jyutping, pinyin, off)
FCITX_CONFIG_ENUM(Hint, quick, cangjie, both, off)
FCITX_CONFIG_ENUM(ShiftTap, english, none, double_english, next)

// Keep stable machine values in settings.json and show readable choices
// in both the Qt and KDE Fcitx configuration frontends.
struct Labels : fcitx::NoAnnotation {
    Labels(std::initializer_list<std::string> names) : names(names) {}
    void dumpDescription(fcitx::RawConfig &config) const {
        for (size_t i = 0; i < names.size(); ++i) {
            config.setValueByPath("EnumI18n/" + std::to_string(i), names[i]);
        }
    }
    std::vector<std::string> names;
};

template <typename T>
using ChoiceOption = fcitx::OptionWithAnnotation<T, Labels>;
using fcitx::Option;
FCITX_CONFIGURATION_CLASS(Settings,
    ChoiceOption<Primary> primary{this, "primary", "主要輸入法", Primary::Auto, {}, {},
        {"自動", "速成", "倉頡", "粵拼", "拼音"}};
    ChoiceOption<Script> script{this, "script", "輸出字形", Script::traditional, {}, {},
        {"香港繁體", "台灣正體", "簡體"}};
    ChoiceOption<Marks> marks{this, "punctuation", "標點符號", Marks::Auto, {}, {},
        {"自動", "半形", "全形"}};
    ChoiceOption<Sound> sound{this, "homophones", "同音搜尋（Shift + Space）", Sound::jyutping, {}, {},
        {"粵語", "普通話", "關閉"}};
    ChoiceOption<Hint> hint{this, "code_hint", "字碼提示", Hint::quick, {}, {},
        {"速成", "倉頡", "速成及倉頡", "關閉"}};
    Option<int, fcitx::IntConstrain> pageSize{this, "page_size", "每頁候選數", 9, {1, 9}};
    Option<bool> preview{this, "inline_candidate", "在輸入框預覽候選", true};
    ChoiceOption<ShiftTap> left{this, "left_shift", "左 Shift", ShiftTap::english, {}, {},
        {"單按切換中英文", "關閉", "雙按切換中英文", "輪換輸入模式"}};
    ChoiceOption<ShiftTap> right{this, "right_shift", "右 Shift", ShiftTap::english, {}, {},
        {"單按切換中英文", "關閉", "雙按切換中英文", "輪換輸入模式"}};
    Option<bool> quick{this, "quick", "速成", true};
    Option<bool> cangjie{this, "cangjie", "倉頡", true};
    Option<bool> jyutping{this, "jyutping", "粵拼", true};
    Option<bool> pinyin{this, "pinyin", "拼音", true};
    Option<bool> english{this, "english", "英文", true};
    Option<bool> japanese{this, "japanese", "日文", true};
    Option<bool> emoji{this, "emoji", "Emoji", true};
    Option<bool> korean{this, "ko", "韓文", false};
    Option<bool> german{this, "de", "德文", false};
    Option<bool> french{this, "fr", "法文", false};
    Option<bool> spanish{this, "es", "西班牙文", false};
    Option<bool> italian{this, "it", "意大利文", false};
    Option<bool> brands{this, "brands", "品牌", true};
    Option<bool> people{this, "people", "人名", true};
    Option<bool> places{this, "places", "地名", true};
    Option<bool> learning{this, "learning", "學習選字習慣", true};
)

// settings.json is the single source of truth, including Ctrl + . changes.
void readSettings(Settings &settings, HohoEngine *engine);
bool writeSettings(const fcitx::RawConfig &changes, HohoEngine *engine);
void setLocalTime(HohoEngine *engine, bool newProfile);
} // namespace hoho

#include "settings.h"

#include <algorithm>
#include <ctime>
#include <memory>
#include <nlohmann/json.hpp>

namespace hoho {
using Json = nlohmann::json;

namespace {
constexpr const char *readings[] = {"quick", "cangjie", "jyutping", "pinyin",
                                    "english", "japanese", "emoji"};
constexpr const char *extras[] = {"ko", "de", "fr", "es", "it", "brands", "people", "places"};

Json current(HohoEngine *engine) {
    std::unique_ptr<char, decltype(&hoho_string_free)> text(
        hoho_engine_settings(engine), hoho_string_free);
    return text ? Json::parse(text.get()) : Json::object();
}
} // namespace

void setLocalTime(HohoEngine *engine, bool newProfile) {
    auto now = std::time(nullptr);
    std::tm local{};
    Json patch = Json::object();
    if (localtime_r(&now, &local) &&
        current(engine).value("utc_offset_minutes", 480L) != local.tm_gmtoff / 60) {
        patch["utc_offset_minutes"] = local.tm_gmtoff / 60;
    }
    if (newProfile) {
        patch["auto_punctuation"] = true;
        patch["left_shift"] = "english";
        patch["right_shift"] = "english";
    }
    if (!patch.empty()) {
        hoho_engine_set_settings(engine, patch.dump().c_str());
    }
}

void readSettings(Settings &settings, HohoEngine *engine) {
    auto data = current(engine);
    fcitx::RawConfig raw;
    for (auto name : {"primary", "script", "homophones", "code_hint", "left_shift", "right_shift"}) {
        raw[name] = data.at(name).get<std::string>();
    }
    raw["punctuation"] = data.at("auto_punctuation").get<bool>() ?
        "auto" : data.at("punctuation").get<std::string>();
    raw["page_size"] = data.at("page_size").dump();
    for (auto name : {"learning", "inline_candidate"}) {
        raw[name] = data.at(name).get<bool>() ? "True" : "False";
    }
    for (auto name : readings) {
        raw[name] = data.at("readings").at(name).get<bool>() ? "True" : "False";
    }
    const auto &enabled = data.at("extra_languages");
    for (auto name : extras) {
        raw[name] = std::find(enabled.begin(), enabled.end(), name) != enabled.end() ?
            "True" : "False";
    }
    settings.load(raw);
}

bool writeSettings(const fcitx::RawConfig &changes, HohoEngine *engine) {
    Settings cfg;
    readSettings(cfg, engine);
    cfg.load(changes, true);
    fcitx::RawConfig raw;
    cfg.save(raw);
    Json patch{
        {"primary", PrimaryToString(*cfg.primary)}, {"script", ScriptToString(*cfg.script)},
        {"auto_punctuation", *cfg.marks == Marks::Auto},
        {"homophones", SoundToString(*cfg.sound)}, {"code_hint", HintToString(*cfg.hint)},
        {"left_shift", ShiftTapToString(*cfg.left)}, {"right_shift", ShiftTapToString(*cfg.right)},
        {"page_size", *cfg.pageSize}, {"learning", *cfg.learning},
        {"inline_candidate", *cfg.preview}, {"extra_languages", Json::array()}
    };
    if (*cfg.marks != Marks::Auto) {
        patch["punctuation"] = MarksToString(*cfg.marks);
    }
    for (auto name : readings) {
        patch["readings"][name] = raw[name].value() == "True";
    }
    for (auto name : extras) {
        if (raw[name].value() == "True") {
            patch["extra_languages"].push_back(name);
        }
    }
    if (patch["primary"] != "auto" &&
        !patch["readings"].at(patch["primary"].get<std::string>()).get<bool>()) {
        patch["primary"] = "auto";
    }
    return hoho_engine_set_settings(engine, patch.dump().c_str()) != 0;
}
} // namespace hoho

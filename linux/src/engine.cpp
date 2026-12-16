#include "keys.h"
#include "settings.h"

#include <fcitx-utils/event.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/standardpath.h>
#include <fcitx-utils/utf8.h>
#include "engine.h"
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>
#include <fcitx/userinterface.h>
#include <nlohmann/json.hpp>
#include <filesystem>
#include <memory>
#include <sys/stat.h>

namespace hoho {
namespace {
using namespace fcitx;
using Json = nlohmann::json;
using Engine = std::unique_ptr<HohoEngine, decltype(&hoho_engine_close)>;
using Session = std::unique_ptr<HohoSession, decltype(&hoho_session_free)>;

uint64_t timeMs() { return now(CLOCK_REALTIME) / 1000; }

constexpr CapabilityFlags bypass{CapabilityFlag::PasswordOrSensitive, CapabilityFlag::Disable};

bool bypassInput(InputContext *ic) {
    return ic->capabilityFlags().testAny(bypass);
}

std::optional<std::string> beforeCaret(InputContext *ic) {
    const auto &s = ic->surroundingText();
    if (!ic->capabilityFlags().test(CapabilityFlag::SurroundingText) ||
        !s.isValid() || s.cursor() != s.anchor()) {
        return std::nullopt;
    }
    if (s.cursor() == 0) {
        return std::string{};
    }
    auto size = utf8::lengthValidated(s.text());
    if (size == utf8::INVALID_LENGTH || s.cursor() > size) {
        return std::nullopt;
    }
    auto start = s.cursor() > 64 ? s.cursor() - 64 : 0;
    return std::string(utf8::nextNChar(s.text().begin(), start),
                       utf8::nextNChar(s.text().begin(), s.cursor()));
}

// Fcitx uses byte offsets. HoHo uses Unicode scalar offsets.
Text markedText(const Json &preedit) {
    const auto &str = preedit.at("text").get_ref<const std::string &>();
    Text result;
    if (str.empty()) {
        return result;
    }
    auto offset = [&](size_t n) { return utf8::ncharByteLength(str.begin(), n); };
    if (preedit.contains("segments") && !preedit["segments"].empty()) {
        for (const auto &part : preedit["segments"]) {
            auto start = part.at("start").get<size_t>();
            auto end = start + part.at("length").get<size_t>();
            auto flags = TextFormatFlags(TextFormatFlag::Underline);
            if (part.value("focused", false) && preedit["segments"].size() > 1) {
                flags |= TextFormatFlag::HighLight;
            }
            result.append(str.substr(offset(start), offset(end) - offset(start)), flags);
        }
    } else {
        result.append(str, TextFormatFlag::Underline);
    }
    result.setCursor(offset(preedit.at("caret").get<size_t>()));
    return result;
}

// The engine owns pagination. Never select or learn by synthesising a number
// key for a mouse click (a digit can also be part of the word being typed).
class Choice final : public CandidateWord {
public:
    Choice(Text text, std::function<void(InputContext *)> select)
        : CandidateWord(std::move(text)), select_(std::move(select)) {}
    void select(InputContext *ic) const override {
        auto callback = select_;
        callback(ic);
    }
private:
    std::function<void(InputContext *)> select_;
};

class Page final : public CommonCandidateList {
public:
    Page(int number, int count, std::function<void(uint32_t)> turn)
        : number_(number), count_(count), turn_(std::move(turn)) {}
    bool hasPrev() const override { return number_ > 0; }
    bool hasNext() const override { return number_ + 1 < count_; }
    int currentPage() const override { return number_; }
    int totalPages() const override { return count_; }
    void prev() override { if (hasPrev()) { auto turn = turn_; turn(HOHO_KEY_PAGE_UP); } }
    void next() override { if (hasNext()) { auto turn = turn_; turn(HOHO_KEY_PAGE_DOWN); } }
private:
    int number_, count_;
    std::function<void(uint32_t)> turn_;
};

struct Field final : InputContextProperty {
    Session session{nullptr, hoho_session_free};
    std::unique_ptr<EventSourceTime> wake;
    std::string mode;
};

class Hoho final : public InputMethodEngineV2 {
public:
    Hoho(Instance *instance, const char *dictDir)
        : instance_(instance), fields_([](InputContext &) { return new Field; }) {
        namespace fs = std::filesystem;
        auto data = StandardPath::global().userDirectory(StandardPath::Type::Data);
        if (data.empty()) {
            throw std::runtime_error("HoHo Type requires a user data directory");
        }
        auto profile = fs::path(data) / "hoho-type";
        fs::create_directories(profile.parent_path());
        if (mkdir(profile.c_str(), 0700) != 0 && errno != EEXIST) {
            throw std::runtime_error("Cannot create HoHo Type profile");
        }
        const bool first = !fs::exists(profile / "settings.json");
        char *error = nullptr;
        engine_.reset(hoho_engine_open(dictDir, profile.c_str(), &error));
        if (!engine_) {
            hoho_string_free(error);
            throw std::runtime_error("Cannot open the HoHo Type dictionaries");
        }
        setLocalTime(engine_.get(), first);
        if (!instance_->inputContextManager().registerProperty("hohotype", &fields_)) {
            throw std::runtime_error("Cannot register HoHo Type input contexts");
        }
        privacy_ = instance_->watchEvent(EventType::InputContextCapabilityAboutToChange,
            EventWatcherPhase::PreInputMethod, [this](Event &event) {
                auto &change = static_cast<CapabilityAboutToChangeEvent &>(event);
                auto *ic = change.inputContext();
                if (change.newFlags().testAny(bypass) &&
                    ic->propertyFor(&fields_)->session) {
                    clear(ic);
                }
            });
    }

    void save() override { hoho_engine_flush(engine_.get()); }
    const Configuration *getConfig() const override {
        readSettings(settings_, engine_.get());
        return &settings_;
    }
    void setConfig(const RawConfig &config) override {
        if (!writeSettings(config, engine_.get())) {
            FCITX_ERROR() << "HoHo Type could not apply input settings";
        }
    }
    std::string subModeLabelImpl(const InputMethodEntry &, InputContext &ic) override {
        return ic.propertyFor(&fields_)->mode == "english" ? "EN" : "中";
    }
    void activate(const InputMethodEntry &, InputContextEvent &event) override {
        auto *ic = event.inputContext();
        if (!bypassInput(ic)) {
            auto &field = state(ic);
            if (field.session) {
                apply(ic, field, hoho_session_key(field.session.get(), nullptr));
            }
        }
    }

    // On focus loss Fcitx has already handled the client's preedit. Committing
    // it again here would duplicate text or transfer it to another field.
    void reset(const InputMethodEntry &, InputContextEvent &event) override {
        clear(event.inputContext());
    }

    void keyEvent(const InputMethodEntry &, KeyEvent &event) override {
        auto *ic = event.inputContext();
        if (bypassInput(ic)) {
            if (ic->propertyFor(&fields_)->session) {
                clear(ic);
            }
            return;
        }
        const auto timestamp = timeMs();
        // Refresh the local offset after a clock or DST change without
        // serializing settings for every key.
        if (timestamp / 60000 != timeChecked_) {
            setLocalTime(engine_.get(), false);
            timeChecked_ = timestamp / 60000;
        }
        auto key = translateKey(event.rawKey(), event.isRelease(), timestamp);
        if (key && dispatch(ic, *key) && key->key < HOHO_KEY_LEFT_SHIFT) {
            event.filterAndAccept();
        }
    }

private:
    Field &state(InputContext *ic) {
        auto &field = *ic->propertyFor(&fields_);
        if (!field.session) {
            field.session.reset(hoho_session_new(engine_.get(), HOHO_MODE_MIXED));
            hoho_session_set_app(field.session.get(), ic->program().c_str());
            // DBus frontends may forward Return before a requested deletion.
            hoho_session_set_late_edits(field.session.get(), 1);
        }
        return field;
    }

    void clear(InputContext *ic) {
        auto &field = *ic->propertyFor(&fields_);
        if (field.session) {
            // Shift state belongs to the engine and must not outlive this field.
            // Fcitx is responsible for any commit, so ignore the returned text.
            hoho_session_finish(field.session.get(), timeMs());
        }
        field.wake.reset();
        field.session.reset();
        field.mode.clear();
        ic->inputPanel().reset();
        ic->updatePreedit();
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
    }

    bool dispatch(InputContext *ic, HohoKeyEvent key) {
        auto &field = state(ic);
        auto before = beforeCaret(ic);
        key.before_caret = before ? before->c_str() : nullptr;
        return apply(ic, field, hoho_session_key(field.session.get(), &key));
    }

    void schedule(InputContext *ic, Field &field, int delay) {
        if (field.wake) {
            field.wake->setEnabled(false);
        }
        if (delay <= 0) {
            return;
        }
        if (!field.wake) {
            field.wake = instance_->eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, 0, 1000, [this, ic](EventSourceTime *, uint64_t) {
                    auto &state = *ic->propertyFor(&fields_);
                    if (state.session && ic->hasFocus() && !bypassInput(ic)) {
                        auto before = beforeCaret(ic);
                        apply(ic, state, hoho_session_wake(state.session.get(), timeMs(),
                                                           before ? before->c_str() : nullptr));
                    } else if (state.session) {
                        hoho_session_finish(state.session.get(), timeMs());
                        state.session.reset();
                    }
                    return true;
                });
        }
        field.wake->setTime(now(CLOCK_MONOTONIC) + uint64_t(delay) * 1000);
        field.wake->setOneShot();
    }

    void menu(InputContext *ic, const Json &answer) {
        const auto &items = answer.at("candidates");
        auto owner = ic->watch();
        auto page = std::make_unique<Page>(answer.at("page").get<int>(),
            answer.at("page_count").get<int>(), [this, owner](uint32_t key) {
                auto *ic = owner.get();
                if (ic && ic->hasFocus() && !bypassInput(ic)) {
                    dispatch(ic, {key, 0, 0, timeMs(), nullptr});
                }
            });
        page->setPageSize(items.size());
        page->setLayoutHint(CandidateLayoutHint::Vertical);
        std::vector<std::string> labels;
        for (const auto &item : items) {
            size_t index = labels.size();
            labels.push_back(item.at("label").get<std::string>() + " ");
            Text text(item.at("text").get<std::string>());
            for (auto key : {"code_hint", "note"}) {
                auto hint = item.value(key, "");
                if (!hint.empty()) {
                    text.append("  " + hint);
                }
            }
            page->append<Choice>(std::move(text), [this, index, owner, list = page.get()](InputContext *context) {
                if (!context || context != owner.get() ||
                    context->inputPanel().candidateList().get() != list ||
                    !context->hasFocus() || bypassInput(context)) {
                    return;
                }
                auto &field = *context->propertyFor(&fields_);
                auto before = beforeCaret(context);
                apply(context, field, hoho_session_choose(field.session.get(), index, timeMs(),
                                                          before ? before->c_str() : nullptr));
            });
        }
        page->setLabels(labels);
        page->setGlobalCursorIndex(answer.at("highlighted").get<int>());
        ic->inputPanel().setCandidateList(std::move(page));
    }

    bool apply(InputContext *ic, Field &field, const char *text) {
        if (!text) {
            clear(ic);
            return false;
        }
        auto answer = Json::parse(text, nullptr, false);
        if (!answer.is_object()) {
            clear(ic);
            return false;
        }
        schedule(ic, field, answer.value("wake_ms", 0));
        auto &panel = ic->inputPanel();
        panel.reset();
        unsigned count = answer.value("delete_before", 0u);
        if (count) {
            ic->deleteSurroundingText(-static_cast<int>(count), count);
        }
        auto commit = answer.value("commit", "");
        if (!commit.empty()) {
            ic->commitString(commit);
        }
        if (answer.contains("preedit")) {
            auto preedit = markedText(answer["preedit"]);
            if (ic->capabilityFlags().test(CapabilityFlag::Preedit)) {
                panel.setClientPreedit(preedit);
            } else {
                panel.setPreedit(preedit);
            }
        }
        if (answer.contains("candidates") && !answer["candidates"].empty()) {
            menu(ic, answer);
            auto input = answer.value("input", "");
            if (answer.value("page_count", 0) > 1) {
                input += "  " + std::to_string(answer.value("page", 0) + 1) +
                         "/" + std::to_string(answer.value("page_count", 0));
            }
            panel.setAuxUp(Text(input));
        }
        auto mode = answer.value("mode", "mixed");
        if (field.mode != mode) {
            field.mode = mode;
            ic->updateUserInterface(UserInterfaceComponent::StatusArea);
        }
        ic->updatePreedit();
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
        if (!commit.empty()) {
            // Batch learning writes instead of writing on every keystroke.
            if (!flush_) {
                flush_ = instance_->eventLoop().addTimeEvent(CLOCK_MONOTONIC, 0, 10000,
                    [this](EventSourceTime *, uint64_t) { save(); return true; });
            }
            flush_->setTime(now(CLOCK_MONOTONIC) + 3000000);
            flush_->setOneShot();
        }
        return answer.value("handled", false);
    }

    uint64_t timeChecked_ = timeMs() / 60000;
    Instance *instance_;
    Engine engine_{nullptr, hoho_engine_close};
    mutable Settings settings_;
    // Destroy the timers and all sessions before releasing their shared engine.
    FactoryFor<Field> fields_;
    std::unique_ptr<EventSourceTime> flush_;
    std::unique_ptr<HandlerTableEntry<EventHandler>> privacy_;
};

} // namespace

std::unique_ptr<fcitx::InputMethodEngine> create(fcitx::Instance *instance, const char *dictDir) {
    return std::make_unique<Hoho>(instance, dictDir);
}
} // namespace hoho

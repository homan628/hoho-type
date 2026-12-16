// Drive the same adapter as the plugin without needing an installed input
// method, a real user profile, or a display server.
#include "engine.h"
#include <fcitx/instance.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputpanel.h>
#include <fcitx-config/configuration.h>
#include <filesystem>
#include <iostream>
#include <stdexcept>

using namespace fcitx;

namespace {
void check(bool ok, const char *message) {
    if (!ok) {
        throw std::runtime_error(message);
    }
}

struct Entry final : InputContext {
    explicit Entry(InputContextManager &manager) : InputContext(manager, "test") {
        created();
        setCapabilityFlags({CapabilityFlag::Preedit, CapabilityFlag::SurroundingText});
        focusIn();
    }
    ~Entry() override { destroy(); }
    const char *frontend() const override { return "test"; }
    void commitStringImpl(const std::string &text) override { output += text; }
    void deleteSurroundingTextImpl(int offset, unsigned count) override {
        deleted = count;
        check(offset == -int(count), "unexpected deletion position");
    }
    void forwardKeyImpl(const ForwardKeyEvent &) override {}
    void updatePreeditImpl() override {}
    std::string output;
    unsigned deleted = 0;
};

void run(const char *dict) {
    char app[] = "hoho-test";
    char disable[] = "--disable=all";
    char *args[] = {app, disable, nullptr};
    Instance instance(2, args);
    instance.initialize();
    auto engine = hoho::create(&instance, dict);
    InputMethodEntry im("hohotype", "HoHo Type", "zh_HK", "hohotype");
    Entry a(instance.inputContextManager());
    auto key = [&](Entry &field, KeySym sym, bool release = false) {
        KeyEvent event(&field, Key(sym), release);
        engine->keyEvent(im, event);
        return event.accepted();
    };
    auto config = [&] {
        RawConfig cfg;
        engine->getConfig()->save(cfg);
        return cfg;
    };
    auto defaults = config();
    check(defaults["punctuation"].value() == "auto" &&
          defaults["left_shift"].value() == "english", "new profile");
    RawConfig change;
    change["code_hint"] = "both";
    change["page_size"] = "4";
    change["ko"] = "True";
    change["fr"] = "True";
    engine->setConfig(change);
    auto saved = config();
    check(saved["code_hint"].value() == "both" && saved["ko"].value() == "True" &&
          saved["fr"].value() == "True" && saved["english"].value() == "True" &&
          saved["page_size"].value() == "4", "settings round trip");

    check(key(a, FcitxKey_h) && key(a, FcitxKey_i), "compose");
    auto &panel = a.inputPanel();
    check(panel.clientPreedit().toString() == "我" && panel.clientPreedit().cursor() == 3,
          "UTF-8 cursor");
    auto list = panel.candidateList();
    check(list && list->size() == 4 && list->toPageable()->hasNext(), "first page");
    list->toPageable()->next();
    auto second = panel.candidateList();
    check(second && second->toPageable()->currentPage() == 1, "page down");
    list->candidate(0).select(&a);
    check(a.output.empty(), "ignore a stale click from page one");
    second->toPageable()->prev();
    panel.candidateList()->candidate(0).select(&a);
    check(a.output == "我" && !panel.candidateList(), "mouse selection");

    key(a, FcitxKey_Shift_L);
    key(a, FcitxKey_Shift_L, true);
    FocusOutEvent out(&a);
    engine->deactivate(im, out);
    Entry b(instance.inputContextManager());
    check(key(b, FcitxKey_h) && key(b, FcitxKey_i), "no Shift carryover");
    check(b.inputPanel().clientPreedit().toString() == "我", "new input context");
    b.setCapabilityFlags(CapabilityFlag::Sensitive);
    check(!key(b, FcitxKey_i) && b.output.empty() && b.inputPanel().empty(),
          "sensitive input");
    b.setCapabilityFlags(CapabilityFlag::Password);
    check(!key(b, FcitxKey_h) && !key(b, FcitxKey_space), "password passthrough");
    b.setCapabilityFlags(CapabilityFlag::Disable);
    check(!key(b, FcitxKey_h), "raw keyboard passthrough");
    b.setCapabilityFlags(CapabilityFlag::NoFlag);
    check(key(b, FcitxKey_h) && key(b, FcitxKey_i), "input after password");
    check(b.inputPanel().preedit().toString() == "我" &&
          b.inputPanel().clientPreedit().toString().empty(), "panel preedit fallback");
    ResetEvent reset(&b);
    engine->reset(im, reset);
    check(a.output == "我" && b.output.empty(), "no repeated commit on reset");
    b.setCapabilityFlags({CapabilityFlag::Preedit, CapabilityFlag::SurroundingText});
    b.surroundingText().setText("🌸 211000", 8, 8);
    check(key(b, FcitxKey_6) && b.output == "6", "Japanese postal offer");
    b.surroundingText().setText("🌸 2110006", 9, 9);
    check(key(b, FcitxKey_space) && b.deleted == 7 &&
          b.output == "6神奈川県川崎市中原区丸子通", "postal conversion after emoji");
    b.deleted = 0;
    b.surroundingText().setText("211000", 6, 6);
    check(key(b, FcitxKey_6), "second postal offer");
    b.surroundingText().setText("2110006", 7, 0);
    key(b, FcitxKey_space);
    check(b.deleted == 0, "do not delete a selection");
}
} // namespace

int main(int argc, char **argv) {
    char folder[] = "/tmp/hoho-fcitx-test-XXXXXX";
    if (argc != 2 || !mkdtemp(folder)) {
        return 1;
    }
    for (auto key : {"HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR"}) {
        setenv(key, folder, 1);
    }
    int result = 0;
    try {
        run(argv[1]);
    } catch (const std::exception &error) {
        std::cerr << error.what() << '\n';
        result = 1;
    }
    std::filesystem::remove_all(folder);
    return result;
}

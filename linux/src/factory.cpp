#include "engine.h"
#include <fcitx-utils/log.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addonmanager.h>

namespace {
class Factory final : public fcitx::AddonFactory {
    fcitx::AddonInstance *create(fcitx::AddonManager *manager) override {
        try {
            return hoho::create(manager->instance(), HOHO_DICT_DIR).release();
        } catch (const std::exception &error) {
            FCITX_ERROR() << error.what();
            return nullptr;
        }
    }
};
} // namespace

FCITX_ADDON_FACTORY(Factory)

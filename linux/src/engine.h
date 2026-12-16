#pragma once
#include <fcitx/inputmethodengine.h>
#include <fcitx/instance.h>
#include <memory>

namespace hoho {
std::unique_ptr<fcitx::InputMethodEngine> create(fcitx::Instance *instance, const char *dictDir);
}

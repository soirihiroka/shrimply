// SPDX-License-Identifier: MIT
#pragma once

#include <cstdlib>
#include <filesystem>

#ifdef _WIN32
inline std::filesystem::path runtime_path(const wchar_t* key) {
    const auto* value = _wgetenv(key);
#else
inline std::filesystem::path runtime_path(const char* key) {
    const auto* value = std::getenv(key);
#endif
    if (!value) return {};
    const std::filesystem::path path(value);
    return path.is_absolute() ? path : std::filesystem::path{};
}

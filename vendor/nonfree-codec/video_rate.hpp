// SPDX-License-Identifier: MIT
#pragma once

#include "video_v1.h"
#include <cmath>
#include <numeric>

inline bool set_video_rate(shrimply_video_info_v1& info, float rate) {
    if (!std::isfinite(rate) || rate <= 0 || rate > 1000) return false;
    // Recover standard 1000/1001 camera rates from vendor float fps.
    const long ntsc = std::lround(rate * 1001.0 / 1000) * 1000;
    const bool fractional = ntsc > 0 && std::abs(rate - ntsc / 1001.0) < 0.0001;
    const uint32_t numerator = fractional ? ntsc : std::lround(rate * 1000.0);
    const uint32_t denominator = fractional ? 1001 : 1000;
    const uint32_t divisor = std::gcd(numerator, denominator);
    info.rate_num = numerator / divisor;
    info.rate_den = denominator / divisor;
    return info.rate_num != 0;
}

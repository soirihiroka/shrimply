#include <stddef.h>
#include <assert.h>

/* Older C++ and Bash scanners require these in a freestanding build. */
#ifndef static_assert
#define static_assert _Static_assert
#endif

static inline int isdigit(int ch) {
    return ch >= '0' && ch <= '9';
}

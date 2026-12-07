#define NTLOG_PREFIX "hello_world"
#include "natartos_common.h"

__attribute__((visibility("default")))
int natartos_mod_init(void *(*resolve)(void *, const char *)) {
    (void)resolve;
    NTLOG("hello from natartos");
    return 0;
}

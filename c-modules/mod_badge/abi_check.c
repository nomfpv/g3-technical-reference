/* abi_check.c — compile-only proof that include/nt_menu_abi.h and the vendored
 * include/natartos_common.h describe the same natartos_menu_entry layout.
 *
 * This file defines nothing and is linked into nothing. It exists so the agreement between
 * the two declarations is checked mechanically instead of by review: the only statements in
 * it are _Static_asserts, so it fails to compile the moment either side drifts.
 *
 * common.h reaches for `register long x0 __asm__("x0")` in its syscall wrappers, so it only
 * compiles for aarch64 — hence the guard. On the host this translation unit is empty, which
 * keeps `run-tests.ps1` (it links every non-test .c in a directory into that directory's
 * test binary) working without a special case.
 *
 * The check itself:
 *
 *   "/c/Program Files/LLVM/bin/clang.exe" --target=aarch64-linux-gnu -std=c11 \
 *       -fsyntax-only -Iinclude mod_badge/abi_check.c
 *
 * prints nothing on success. Members are compared by size and offset, not by type identity:
 * each header declares its own anonymous struct, so `const char *` members are the same
 * type but the struct types are distinct by construction.
 */
#if defined(__aarch64__) && defined(__linux__)

#include <stddef.h>                 /* offsetof, and no libc dependency beyond it */
#include "natartos_common.h"
#include "nt_menu_abi.h"

_Static_assert(sizeof(nt_menu_entry) == sizeof(natartos_menu_entry),
               "nt_menu_entry must match natartos_menu_entry byte for byte");
_Static_assert(NT_MENU_ENTRY_SIZE == sizeof(natartos_menu_entry),
               "NT_MENU_ENTRY_SIZE must be the vendored struct's size");
_Static_assert(_Alignof(nt_menu_entry) == _Alignof(natartos_menu_entry),
               "alignment must match");
_Static_assert(NT_MENU_MAX_ITEMS == NATARTOS_MAX_MENU_ITEMS,
               "menu capacity must match");

_Static_assert(offsetof(nt_menu_entry, id) == NT_MENU_OFF_ID, "id offset");
_Static_assert(offsetof(nt_menu_entry, name) == NT_MENU_OFF_NAME, "name offset");
_Static_assert(offsetof(nt_menu_entry, subtitle) == NT_MENU_OFF_SUBTITLE, "subtitle offset");
_Static_assert(offsetof(nt_menu_entry, icon_path) == NT_MENU_OFF_ICON, "icon_path offset");
_Static_assert(offsetof(nt_menu_entry, command) == NT_MENU_OFF_COMMAND, "command offset");
_Static_assert(offsetof(nt_menu_entry, on_action) == NT_MENU_OFF_ON_ACTION, "on_action offset");
_Static_assert(offsetof(nt_menu_entry, priority) == NT_MENU_OFF_PRIORITY, "priority offset");

_Static_assert(offsetof(nt_menu_entry, id) == offsetof(natartos_menu_entry, id), "id");
_Static_assert(offsetof(nt_menu_entry, name) == offsetof(natartos_menu_entry, name), "name");
_Static_assert(offsetof(nt_menu_entry, subtitle) == offsetof(natartos_menu_entry, subtitle),
               "subtitle");
_Static_assert(offsetof(nt_menu_entry, icon_path) == offsetof(natartos_menu_entry, icon_path),
               "icon_path");
_Static_assert(offsetof(nt_menu_entry, command) == offsetof(natartos_menu_entry, command),
               "command");
_Static_assert(offsetof(nt_menu_entry, on_action) == offsetof(natartos_menu_entry, on_action),
               "on_action");
_Static_assert(offsetof(nt_menu_entry, priority) == offsetof(natartos_menu_entry, priority),
               "priority");

/* The register callback takes the vendored type; the entry the loader resolves is declared
 * with its own typedef, so both must stay call-compatible with the same struct layout. */
_Static_assert(sizeof(nt_menu_register_fn) == sizeof(natartos_menu_register_fn),
               "the two register typedefs must have the same size");

#endif /* aarch64 && linux */

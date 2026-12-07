/* nt_menu_abi.h — the natartos menu ABI as a pure C11 declaration.
 *
 * Why this file exists next to include/natartos_common.h: common.h reaches for
 * `register long x0 __asm__("x0")` in its syscall wrappers, so it only compiles for
 * aarch64. The menu struct itself is plain C and must be assertable from a host test,
 * so the layout is declared here once, in the same member order and with the same types
 * as `natartos_menu_entry` in the vendored common.h.
 *
 * The two declarations are kept in agreement mechanically, not by review:
 *   mod_badge/abi_check.c compiles for aarch64, includes *both* headers and
 *   _Static_asserts equal size, equal member offsets and an identical field type at
 *   every offset. `build.ps1 -Name abi_check ... --syntax-only` is the check.
 *
 * Layout on every ILP32/LLP64/LP64 target where pointers and function pointers are
 * 8 bytes: five object pointers (0..39), one function pointer (40..47), one int (48..51),
 * four bytes of tail padding -> sizeof == 56, alignof == 8.
 */
#ifndef NT_MENU_ABI_H
#define NT_MENU_ABI_H

#define NT_MENU_ENTRY_SIZE 56u   /* sizeof(natartos_menu_entry), aarch64 and x86-64 */
#define NT_MENU_MAX_ITEMS   8u   /* NATARTOS_MAX_MENU_ITEMS in natartos_common.h    */

typedef struct {
    const char *id;          /* 0  unique key, e.g. "badge"                        */
    const char *name;        /* 8  display name                                    */
    const char *subtitle;    /* 16 second line, or NULL                            */
    const char *icon_path;   /* 24 NC01 .rgba file, or NULL for the engine default */
    const char *command;     /* 32 shell command on tap, or NULL                   */
    void (*on_action)(void); /* 40 callback on tap, used only when command == NULL */
    int priority;            /* 48 sort order, lower = higher in the menu          */
                             /* 52..55 is tail padding: sizeof is 56, not 52       */
} nt_menu_entry;

#define NT_MENU_OFF_ID        0u
#define NT_MENU_OFF_NAME      8u
#define NT_MENU_OFF_SUBTITLE  16u
#define NT_MENU_OFF_ICON      24u
#define NT_MENU_OFF_COMMAND   32u
#define NT_MENU_OFF_ON_ACTION 40u
#define NT_MENU_OFF_PRIORITY  48u

/* The one symbol a third module (hook_menu.so) exports to receive entries. Resolved at
 * run time through the loader-supplied dlsym, never linked against. */
typedef int (*nt_menu_register_fn)(const nt_menu_entry *);
#define NT_MENU_REGISTER_SYMBOL "natartos_menu_register"

_Static_assert(sizeof(nt_menu_entry) == NT_MENU_ENTRY_SIZE,
               "nt_menu_entry must stay 56 bytes: 5 pointers + 1 fn ptr + int + padding");

#endif /* NT_MENU_ABI_H */

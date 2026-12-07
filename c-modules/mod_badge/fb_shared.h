/* fb_shared.h — the /data/local/tmp/fb_shared display sidecar, writer side.
 *
 * Link-only, like the rest of mod_badge: no `natartos_mod_init` here, and
 * out/mod_badge.so is never loaded as its own .so (see the note in menu_art.h for
 * the ABI entry signature and why). The plugin that links this object owns the entry.
 *
 * Every number below is read off the two shipped binaries that already speak this format,
 * not invented:
 *
 *   fb_receiver (the producer)   ftruncate64(fd, 0xFD2040)
 *                                0x4005f0  mov x1,#0x2040
 *                                0x4005f8  movk x1,#0xfd,lsl#16
 *                                pixel base = mapping + 0x40
 *                                0x400638  add x4, x0, #0x40
 *                                slot = pixel_base + ((counter + 1) & 1) * 0x7E9000
 *                                0x400b14  ldr  w9,[x1]        (counter)
 *                                0x400b20  add  w9, w9, #0x1
 *                                0x400b28  and  w9, w9, #0x1
 *                                0x400b38  umaddl x9, w9, w1, x0   with w1 = 0x7E9000
 *                                then __aarch64_ldadd4_rel on the counter
 *
 *   hook_overlay (the consumer)  counter read at file offset 0
 *                                0x1cac  ldrsw x0,[x21]   (fd)
 *                                0x1cb4  mov   x2,#0x4    (pread64 length)
 *                                0x1cb8  mov   x3,#0x0    (offset 0)
 *                                slot = 0x40 + (counter & 1) * 0x7E9000
 *                                0x1ce0  and   w6, w0, #0x1
 *                                0x1ce4  mov   x1, #0x40
 *                                0x1cf4  umaddl x6, w6, w19, x1   with w19 = 0x7E9000
 *
 * So one u32 counter at offset 0, then two 1920x1080x4 slots, and the consumer addresses
 * the slot selected by the parity of the value it just read. A producer therefore writes
 * the slot for the counter value it is about to publish, then bumps the counter.
 *
 * The layout functions below are pure and are covered by menu_art_test.c on the host; the
 * syscall half of fb_shared.c only exists for aarch64.
 */
#ifndef NT_FB_SHARED_H
#define NT_FB_SHARED_H

#define NT_FB_PATH          "/data/local/tmp/fb_shared"
#define NT_FB_COUNTER_OFF   0ull
#define NT_FB_SLOT_OFF      0x40ull
#define NT_FB_SLOT_BYTES    0x7E9000ull          /* 1920 * 1080 * 4 */
#define NT_FB_SLOTS         2u
#define NT_FB_BYTES         (NT_FB_SLOT_OFF + NT_FB_SLOT_BYTES * NT_FB_SLOTS)   /* 0xFD2040 */

#define NT_FB_W             1920u
#define NT_FB_H             1080u

/* Status codes. 0 means the frame is in the buffer and the counter was published. */
#define NT_FB_OK             0
#define NT_FB_E_PATH        -1   /* openat refused (mode, SELinux, permissions)      */
#define NT_FB_E_TRUNCATE    -2   /* ftruncate refused                                */
#define NT_FB_E_MAP         -3   /* mmap refused                                     */
#define NT_FB_E_LAYOUT      -4   /* the file is not at least NT_FB_BYTES long        */
#define NT_FB_E_SIZE        -5   /* payload length is not one full slot              */
#define NT_FB_E_NULL        -6   /* NULL payload or output pointer                   */

_Static_assert(NT_FB_SLOT_BYTES == 0x7E9000ull, "/data/local/tmp slot must stay 1920x1080x4");
_Static_assert(NT_FB_BYTES == 0xFD2040ull, "fb_shared must stay 64 + 2 slots");
_Static_assert(NT_FB_SLOT_OFF == 64ull, "the 64-byte header is what fb_receiver skips");

/* Byte offset of the slot selected by `counter` (the value the consumer will read). */
static inline unsigned long long nt_fb_slot_offset(unsigned int counter)
{
    return NT_FB_SLOT_OFF + (unsigned long long)(counter & 1u) * NT_FB_SLOT_BYTES;
}

/* The value a producer publishes after writing a frame. Wrapping is fine: the consumer
 * only ever looks at the low bit, and 2^32 frames is not a reachable budget. */
static inline unsigned int nt_fb_next_counter(unsigned int counter)
{
    return counter + 1u;
}

/* True when a payload is exactly one display slot. */
static inline int nt_fb_size_ok(unsigned long long bytes)
{
    return bytes == NT_FB_SLOT_BYTES;
}

/* Publish one BGRA8888 1920x1080 frame and bump the counter.
 *
 * payload must be NT_FB_SLOT_BYTES long (menu_art.c produces exactly that from
 * nt_art_store.bgra). out_counter, when non-NULL, receives the value written, so the
 * caller can log which slot it landed in. Returns NT_FB_OK or a negative NT_FB_E_* code;
 * on a negative return the buffer and the counter are untouched. */
int nt_fb_publish(const unsigned char *payload, unsigned long long bytes,
                  unsigned int *out_counter);

#endif /* NT_FB_SHARED_H */

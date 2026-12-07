/* fb_shared.c — publishing half of mod_badge. See fb_shared.h for the format evidence.
 *
 * aarch64 only: the syscalls are raw inline asm. On any other target this translation
 * unit still exists (so the workspace test sweep can link the siblings of a *_test.c
 * without special cases) but nt_fb_publish refuses everything.
 */
#include "fb_shared.h"

#if defined(__aarch64__) && defined(__linux__)

#define NT_FB_AT_FDCWD    (-100)
#define NT_FB_O_RDWR      2
#define NT_FB_O_CREAT     0100
#define NT_FB_SEEK_SET    0
#define NT_FB_SEEK_END    2
#define NT_FB_PROT_RW     3          /* PROT_READ | PROT_WRITE */
#define NT_FB_MAP_SHARED  1

#define NT_FB_NR_OPENAT    56
#define NT_FB_NR_CLOSE     57
#define NT_FB_NR_LSEEK     62
#define NT_FB_NR_FTRUNCATE 46
#define NT_FB_NR_MMAP      222
#define NT_FB_NR_MUNMAP    215

/* One syscall with up to six arguments. Unused argument registers are passed as 0 by the
 * wrappers below; the kernel only reads the ones a given number takes. */
static long fb_syscall(long nr, long a0, long a1, long a2, long a3, long a4, long a5)
{
    register long x0 __asm__("x0") = a0;
    register long x1 __asm__("x1") = a1;
    register long x2 __asm__("x2") = a2;
    register long x3 __asm__("x3") = a3;
    register long x4 __asm__("x4") = a4;
    register long x5 __asm__("x5") = a5;
    register long x8 __asm__("x8") = nr;
    __asm__ volatile("svc #0" : "+r"(x0)
                     : "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5), "r"(x8)
                     : "memory", "cc");
    return x0;
}

static int fb_open_rw_create(const char *path)
{
    return (int)fb_syscall(NT_FB_NR_OPENAT, NT_FB_AT_FDCWD, (long)path,
                           NT_FB_O_RDWR | NT_FB_O_CREAT, 0644, 0, 0);
}

static long fb_close(int fd)              { return fb_syscall(NT_FB_NR_CLOSE, fd, 0, 0, 0, 0, 0); }
static long fb_lseek(int fd, long off, int whence)
{
    return fb_syscall(NT_FB_NR_LSEEK, fd, off, whence, 0, 0, 0);
}
static long fb_ftruncate(int fd, long len) { return fb_syscall(NT_FB_NR_FTRUNCATE, fd, len, 0, 0, 0, 0); }
static void *fb_mmap(int fd, unsigned long long len)
{
    long r = fb_syscall(NT_FB_NR_MMAP, 0, (long)len, NT_FB_PROT_RW, NT_FB_MAP_SHARED, fd, 0);
    return (r < 0 && r > -4096) ? (void *)0 : (void *)r;
}
static long fb_munmap(void *addr, unsigned long long len)
{
    return fb_syscall(NT_FB_NR_MUNMAP, (long)addr, (long)len, 0, 0, 0, 0);
}

int nt_fb_publish(const unsigned char *payload, unsigned long long bytes,
                  unsigned int *out_counter)
{
    int fd;
    long size, r;
    unsigned char *base;
    unsigned int *counter_ptr;
    unsigned int next;
    unsigned long long i, slot;

    if (!payload) return NT_FB_E_NULL;
    if (!nt_fb_size_ok(bytes)) return NT_FB_E_SIZE;

    fd = fb_open_rw_create(NT_FB_PATH);
    if (fd < 0) return NT_FB_E_PATH;

    size = fb_lseek(fd, 0, NT_FB_SEEK_END);
    if (size < 0) { fb_close(fd); return NT_FB_E_LAYOUT; }
    if ((unsigned long long)size != NT_FB_BYTES) {
        r = fb_ftruncate(fd, (long)NT_FB_BYTES);
        if (r < 0) { fb_close(fd); return NT_FB_E_TRUNCATE; }
        r = fb_lseek(fd, 0, NT_FB_SEEK_SET);
        if (r < 0) { fb_close(fd); return NT_FB_E_LAYOUT; }
    }

    base = (unsigned char *)fb_mmap(fd, NT_FB_BYTES);
    if (!base) { fb_close(fd); return NT_FB_E_MAP; }

    counter_ptr = (unsigned int *)(base + NT_FB_COUNTER_OFF);
    next = nt_fb_next_counter(__atomic_load_n(counter_ptr, __ATOMIC_ACQUIRE));
    slot = nt_fb_slot_offset(next);

    /* Byte loop, not memcpy: this file is built -ffreestanding -nostdlib and the link is
     * -Wl,--no-undefined, so a libc call here would fail the build rather than be noticed.
     * Writing the payload before the counter is what makes a torn frame impossible for a
     * consumer that reads the counter first. */
    for (i = 0; i < bytes; i++) base[slot + i] = payload[i];
    __atomic_store_n(counter_ptr, next, __ATOMIC_RELEASE);

    if (out_counter) *out_counter = next;
    fb_munmap(base, NT_FB_BYTES);
    fb_close(fd);
    return NT_FB_OK;
}

#else  /* host, or any non-aarch64 target: the sidecar cannot be reached and is refused. */

int nt_fb_publish(const unsigned char *payload, unsigned long long bytes,
                  unsigned int *out_counter);

int nt_fb_publish(const unsigned char *payload, unsigned long long bytes,
                  unsigned int *out_counter)
{
    (void)payload;
    (void)bytes;
    (void)out_counter;
    return NT_FB_E_MAP;
}

#endif

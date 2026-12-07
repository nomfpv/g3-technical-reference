/* stats.h — interval history over a fixed 256-entry ring. No allocation, no libc.
 *
 * Zero-initialise an nt_stats before the first push. When full, the oldest entry is
 * overwritten. Empty history returns 0 from every query.
 *   median  mean of the two middle values when count is even (rounded down)
 *   p95     nearest rank: sorted[ceil(95 * count / 100) - 1]
 *   mean    floor(sum / count), computed without overflow
 */
#ifndef NT_STATS_H
#define NT_STATS_H

#define NT_STATS_CAP 256u

typedef struct { unsigned long long ring[256]; unsigned int head, count; } nt_stats;

void nt_stats_push(nt_stats *s, unsigned long long us);
unsigned long long nt_stats_median(nt_stats *s);
unsigned long long nt_stats_p95(nt_stats *s);
unsigned long long nt_stats_mean(nt_stats *s);

#endif

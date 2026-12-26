/* Finds who writes to small blocks (16 to 64 bytes) of the game after they were freed. arm64, testbed only.
 *
 *   clang -dynamiclib -O2 -fno-omit-frame-pointer -arch arm64 -o /tmp/freewatch.dylib testbed/tools/freewatch.c -lc++
 *   codesign -f -s - /tmp/freewatch.dylib
 *   CIV_NOTE=watchpoint CIV_INSERT=/tmp/freewatch.dylib CIV_BENCH=d python3 testbed/civ.py bench multi_t107 5
 *
 * Read the lines "TR" of the run's stdout.log. Freed blocks are filled with a pattern and kept back; a thread looks for
 * changes ("USED AFTER FREE", with the stack of the free), then sets a hardware watchpoint on the address: "TR HIT" is
 * the stack and registers of the next write. GameCore's frames are offsets in GameCore_XP2.dll, for the disassembly.
 * PAD > 0 also puts a guard behind each block, but the exe uses malloc_size and writes there: it crashes at start. */
#include <dlfcn.h>
#include <errno.h>
#include <mach/mach.h>
#include <mach-o/dyld.h>
#include <malloc/malloc.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/ucontext.h>
#include <time.h>
#include <unistd.h>
extern void *_Znwm(size_t);
extern kern_return_t mach_vm_read_overwrite(vm_map_t, mach_vm_address_t, mach_vm_size_t, mach_vm_address_t, mach_vm_size_t *);
#define N (1u << 23)
#define F 9
#define MAXS 64
#define PAD 0
typedef struct { _Atomic uintptr_t p; uint32_t seq, tid, size, t; uintptr_t bt[F]; } Rec;
static Rec *news, *dels; static atomic_uint seq; static atomic_int bad;
static uintptr_t gc0, gc1, ex0, ex1;
#define NOINL __attribute__((noinline))
static uint32_t slot(uintptr_t p) { return (uint32_t)(((p >> 4) * 0x9E3779B97F4A7C15ull) >> 41); }
static int ours(uintptr_t a) { return (a >= gc0 && a < gc1) || (a >= ex0 && a < ex1); }
NOINL static void rec(Rec *r, void *p, size_t size) {
    r->p = 0; r->seq = atomic_fetch_add(&seq, 1); r->tid = pthread_mach_thread_np(pthread_self()); r->size = size; r->t = time(0);
    uintptr_t *fp = __builtin_frame_address(0); uintptr_t lo = (uintptr_t)fp; fp = (uintptr_t *)fp[0];
    for (int i = 0; i < F; i++) {
        if ((uintptr_t)fp <= lo || (uintptr_t)fp - lo > 0x20000 || ((uintptr_t)fp & 7)) { r->bt[i] = 0; continue; }
        lo = (uintptr_t)fp; r->bt[i] = fp[1]; fp = (uintptr_t *)fp[0];
    }
    r->p = (uintptr_t)p;
}
static uint64_t rd(uintptr_t a) { uint64_t v = 0; mach_vm_size_t n = 0; if (mach_vm_read_overwrite(mach_task_self(), a, 8, (mach_vm_address_t)&v, &n)) return 0xdeadbeefdeadbeef; return v; }
static void sym(uintptr_t a) { Dl_info i; if (a && dladdr((void *)a, &i)) { const char *n = strrchr(i.dli_fname, '/'); n = n ? n + 1 : "?"; fprintf(stderr, " %s+%lx", !strncmp(n, "GameCore", 8) ? "GC" : !strncmp(n, "Civ6", 4) ? "EX" : n, a - (uintptr_t)i.dli_fbase); } else fprintf(stderr, " %lx", a); }
static void prec(const char *w, Rec *r, uintptr_t p) {
    if (r->p != p || !p) return;
    fprintf(stderr, "TR    %s: seq %u t %u tid %u size %u", w, r->seq, r->t, r->tid, r->size); for (int i = 0; i < F; i++) if (r->bt[i]) sym(r->bt[i]); fprintf(stderr, "\n");
}
static void show(const char *w, uint64_t *p, size_t n) {
    if (atomic_fetch_add(&bad, 1) > 60) return;
    fprintf(stderr, "TR %s %p now seq %u t %ld:", w, p, seq, time(0)); for (size_t i = 0; i < (n + 7) / 8; i++) fprintf(stderr, " %llx", p[i]);
    fprintf(stderr, "\n"); uint32_t k = slot((uintptr_t)p); prec("new", &news[k], (uintptr_t)p); prec("del", &dels[k], (uintptr_t)p); fflush(stderr);
}
static int tail_ok(uint8_t *p, size_t n) { for (int i = 0; i < PAD; i++) if (p[n + i] != 0xA5) return 0; return 1; }
static void *track(void *p, size_t n) { if (p) { memset((uint8_t *)p + n, 0xA5, PAD); rec(&news[slot((uintptr_t)p)], p, n); } return p; }
#define YES(n) (news && (n) >= 16 && (n) <= MAXS && ours((uintptr_t)__builtin_return_address(0)))
NOINL static void *g_new(size_t n) { return YES(n) ? track(_Znwm(n + PAD), n) : _Znwm(n); }
NOINL static void *g_malloc(size_t n) { return YES(n) ? track(malloc(n + PAD), n) : malloc(n); }
NOINL static void *g_calloc(size_t a, size_t b) { return a < 4096 && b < 4096 && YES(a * b) ? track(calloc(1, a * b + PAD), a * b) : calloc(a, b); }
NOINL static int g_pma(void **o, size_t a, size_t n) {
    if (!YES(n)) return posix_memalign(o, a, n);
    int r = posix_memalign(o, a, n + PAD); if (!r) track(*o, n); return r;
}
#define Q (1u << 20)
#define MAGIC 0x5555dead5555beefull
static uint64_t *_Atomic quar[Q]; static atomic_uint qi;
static uintptr_t watch[4]; static atomic_int nwatch, hits;
static int watched(uintptr_t a) { for (int i = 0; i < nwatch; i++) if ((watch[i] & ~31ull) == (a & ~31ull)) return 1; return 0; }
static void arm(thread_t t, int on) {
    arm_debug_state64_t d; memset(&d, 0, sizeof d);
    if (on) for (int i = 0; i < nwatch; i++) { d.__wvr[i] = watch[i] & ~7ull; d.__wcr[i] = (((watch[i] & 4) ? 0xF0ull : 0x0Full) << 5) | (2 << 3) | (2 << 1) | 1; }
    kern_return_t k = thread_set_state(t, ARM_DEBUG_STATE64, (thread_state_t)&d, ARM_DEBUG_STATE64_COUNT); static int said; if (k && !said++) fprintf(stderr, "TR watch failed %d\n", k);
}
static void arm_all(void) { thread_act_array_t l; mach_msg_type_number_t n; if (!nwatch || hits > 40 || task_threads(mach_task_self(), &l, &n)) return;
    for (mach_msg_type_number_t i = 0; i < n; i++) { if (l[i] != mach_thread_self()) arm(l[i], 1); mach_port_deallocate(mach_task_self(), l[i]); }
    vm_deallocate(mach_task_self(), (vm_address_t)l, n * sizeof *l); }
static void watch_it(uint64_t *o, size_t words) { for (size_t j = 0; j < words && nwatch < 4; j++) if (o[j] != MAGIC && !watched((uintptr_t)o)) {
    watch[nwatch] = (uintptr_t)&o[j] + ((uint32_t)o[j] == (uint32_t)MAGIC ? 4 : 0); nwatch++; fprintf(stderr, "TR watching %lx\n", watch[nwatch - 1]); arm_all(); } }
NOINL static void g_free(void *p) {
    if (!p || !news) { free(p); return; }
    Rec *r = &news[slot((uintptr_t)p)]; uint64_t *w = p;
    Rec *d = &dels[slot((uintptr_t)p)];
    if (d->p == (uintptr_t)p && w[0] == MAGIC && w[1] == MAGIC) { show("DOUBLE FREE", w, 32); return; }
    if (r->p != (uintptr_t)p) { free(p); return; }
    size_t n = r->size; if (!tail_ok(p, n)) show("OVERFLOW (at free)", p, n + PAD);
    rec(d, p, n); r->p = 0; size_t s = (n + PAD) / 8;
    for (size_t i = 0; i < s; i++) w[i] = MAGIC;
    uint64_t *o = atomic_exchange(&quar[atomic_fetch_add(&qi, 1) & (Q - 1)], w);
    if (o && !watched((uintptr_t)o)) { Rec *e = &dels[slot((uintptr_t)o)]; if (e->p == (uintptr_t)o) { size_t m = (e->size + PAD) / 8; for (size_t j = 0; j < m; j++) if (o[j] != MAGIC) { show("USED AFTER FREE", o, m * 8); break; } e->p = 0; } free(o); }
}
NOINL static void *g_realloc(void *p, size_t n) {
    if (!p) return g_malloc(n);
    Rec *r = news ? &news[slot((uintptr_t)p)] : 0; if (!r || r->p != (uintptr_t)p) return realloc(p, n);
    size_t m = r->size; void *q = malloc(n + PAD); memcpy(q, p, m < n ? m : n); if (n <= MAXS) track(q, n); g_free(p); return q;
}
__attribute__((used, section("__DATA,__interpose"))) static struct { const void *r, *o; } ip[] = {
    {g_new, _Znwm}, {g_malloc, malloc}, {g_calloc, calloc}, {g_pma, posix_memalign}, {g_free, free}, {g_realloc, realloc}};
static void scan(void) {
    for (uint32_t i = 0; i < Q; i++) { uint64_t *o = quar[i]; if (!o) continue; Rec *e = &dels[slot((uintptr_t)o)]; if (e->p != (uintptr_t)o) continue;
        size_t m = (e->size + PAD) / 8;
        for (size_t j = 0; j < m; j++) if (o[j] != MAGIC) { if (quar[i] == o && e->p == (uintptr_t)o) { show("USED AFTER FREE", o, m * 8); watch_it(o, m); for (size_t z = 0; z < m; z++) o[z] = MAGIC; } break; } }
    for (uint32_t i = 0; i < N; i++) { Rec *r = &news[i]; uintptr_t p = r->p; if (!p) continue; size_t n = r->size;
        if (!tail_ok((uint8_t *)p, n) && r->p == p && r->size == n) { show("OVERFLOW", (uint64_t *)p, n + PAD); memset((uint8_t *)p + n, 0xA5, PAD); } }
}
static void *scanner(void *x) { for (int i = 0;; i++) { usleep(50000); if (i % 6 == 0) scan(); arm_all(); } return x; }
static struct sigaction old[32]; static atomic_int once;
static void on(int s, siginfo_t *si, void *u) {
    if (s == 5 && nwatch) {
        ucontext_t *uc = u; uintptr_t fp = uc->uc_mcontext->__ss.__fp, pc = uc->uc_mcontext->__ss.__pc;
        uint32_t insn = (uint32_t)rd(pc);
        if ((insn & 0xffe0001f) != 0xd4200000 /* not a brk: ours, whatever class the kernel reports */) {
            if (atomic_fetch_add(&hits, 1) < 40) { fprintf(stderr, "TR HIT far %llx t %ld", uc->uc_mcontext->__es.__far, time(0)); sym(pc); sym(uc->uc_mcontext->__ss.__lr);
                for (int i = 0; i < 24; i++) { uintptr_t a = rd(fp + 8); if (a == 0xdeadbeefdeadbeef) break; sym(a); fp = rd(fp); }
                fprintf(stderr, " |"); for (int i = 0; i < 29; i++) fprintf(stderr, " x%d=%llx", i, uc->uc_mcontext->__ss.__x[i]); fprintf(stderr, "\n"); }
            arm(mach_thread_self(), 0); return;
        }
    }
    if (!atomic_exchange(&once, 1)) {
        ucontext_t *uc = u; __uint64_t *x = uc->uc_mcontext->__ss.__x; uintptr_t fp = uc->uc_mcontext->__ss.__fp, pc = uc->uc_mcontext->__ss.__pc;
        fprintf(stderr, "TR signal %d pc %lx", s, pc); sym(pc); sym(uc->uc_mcontext->__ss.__lr);
        for (int i = 0; i < 16; i++) { uintptr_t a = rd(fp + 8); if (a == 0xdeadbeefdeadbeef) break; sym(a); fp = rd(fp); }
        fprintf(stderr, " now seq %u\nTR x0 around:", seq); for (int i = -12; i < 8; i++) fprintf(stderr, " %llx", rd(x[0] + 8 * i));
        fprintf(stderr, "\n"); for (int i = -4; i < 2; i++) { uintptr_t p = x[0] + 16 * i; prec("near", &news[slot(p)], p); }
        fflush(stderr); scan(); fflush(stderr);
    }
    sigaction(s, &old[s], NULL);
}
static void image(const struct mach_header *h, intptr_t slide) {
    Dl_info i; if (!dladdr(h, &i)) return; const char *n = strrchr(i.dli_fname, '/'); if (!n) return;
    if (!strcmp(n, "/GameCore_XP2.dll")) { gc1 = (uintptr_t)h + 0x1298000; gc0 = (uintptr_t)h; }
    if (!strcmp(n, "/Civ6_Exe_Child")) { ex1 = (uintptr_t)h + 0x2000000; ex0 = (uintptr_t)h; }
}
__attribute__((constructor)) static void start(void) {
    if (strcmp(getprogname(), "Civ6_Exe_Child")) return;
    size_t z = N * sizeof(Rec);
    dels = mmap(0, z, 3, MAP_PRIVATE | MAP_ANON, -1, 0); news = mmap(0, z, 3, MAP_PRIVATE | MAP_ANON, -1, 0);
    _dyld_register_func_for_add_image(image);
    struct sigaction a = {.sa_flags = SA_SIGINFO | SA_ONSTACK}; a.sa_sigaction = on;
    int sg[] = {4, 5, 6, 10, 11}; for (int i = 0; i < 5; i++) sigaction(sg[i], &a, &old[sg[i]]);
    pthread_t t; pthread_create(&t, 0, scanner, 0);
    fprintf(stderr, "TR ready\n");
}

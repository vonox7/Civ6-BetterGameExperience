/* Loaded into a test game with CIV_INSERT=<dylib>: writes to $HOME/razed.log each test of the requirement
 * REQUIREMENT_CITY_RAZED with the counter it reads and who asked (offsets in GameCore_XP2, arm64, for tools/dis.sh),
 * the load of the modifier RAZED_ID (its number in congress.py's modifiers files), and when a counter that was read as zero gets its value. Changes nothing the game computes. TESTBED ONLY.
 * clang -arch arm64 -dynamiclib -o razed_hook.dylib razed_hook.c */
#include <dlfcn.h>
#include <execinfo.h>
#include <mach-o/dyld.h>
#include <mach/mach.h>
#include <mach/mach_vm.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <mach/mach_time.h>

#define SLOT 0x13339c8 /* in the vtable of the requirement */
#define TEST 0xd4c610
#define COUNTERS 0x7c8 /* in Player::Diplomacy, one int for each player */
typedef int (*test_t)(void *);
typedef void *(*cast_t)(void *, const uint64_t *, int);
static uintptr_t base;
static test_t original;
static FILE *out;
static uintptr_t watched[64];
static int owners[64], done[64];
static int lines;
static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }
static void *slot(void *object, int offset) { return *(void **)(*(char **)object + offset); }

static int test(void *self) {
    static const uint64_t player_guid[2] = {0x44aef4223bca4c49, 0x3afdce3e7b85108a};
    void *of = *(void **)((char *)self + 0x30), *by = *(void **)((char *)self + 0x40);
    void *a = of ? ((cast_t)slot(of, 0x18))(of, player_guid, 1) : NULL, *b = by ? ((cast_t)slot(by, 0x18))(by, player_guid, 1) : NULL;
    int result = original(self), razed = -1, owner = -1, count = -1;
    uintptr_t diplomacy = 0;
    if (a && b) {
        char *player = ((char *(*)(void *))slot(b, 0))(b);
        diplomacy = *(uintptr_t *)(player + 0x6e8);
        owner = ((int (*)(void *))slot(a, 0x10))(a); razed = ((int (*)(void *))slot(b, 0x10))(b);
        if (diplomacy && owner >= 0 && owner < 64) count = ((int *)(diplomacy + COUNTERS))[owner];
    }
    if (lines++ < 4000) {
        void *frames[16]; int n = backtrace(frames, 16);
        flockfile(out);
        fprintf(out, "%.1f test: cities of %d razed by %d: %d, state %d, objects %p %p, from", now(), owner, razed, count, result, of, by);
        for (int i = 1; i < n; i++) if ((uintptr_t)frames[i] - base < 0x1400000) fprintf(out, " %lx", (uintptr_t)frames[i] - base);
        fprintf(out, "\n"); fflush(out); funlockfile(out);
        if (!count && owner == razed && owner >= 0 && owner < 64) { owners[owner] = owner; done[owner] = 0; watched[owner] = diplomacy; }
    }
    return result;
}

/* DynamicModifier::LoadState(subjects, others, ones the effect ran for, active, ?): `id` as GameEffects.GetModifiers() has it. */
#define LOAD_SLOT 0x130b2b8
#define LOAD 0xc6f164
typedef struct { char *from, *to, *end; } list_t;
typedef int (*load_t)(char *, list_t *, list_t *, list_t *, int, int);
static load_t load_original;
static int load(char *self, list_t *x, list_t *y, list_t *z, int active, int last) {
    static int id = -1; if (id < 0) id = getenv("RAZED_ID") ? atoi(getenv("RAZED_ID")) : 0;
    long n[3] = {(x->to - x->from) / 16, (y->to - y->from) / 16, (z->to - z->from) / 16};
    int own = *(int *)(self + 0xf0), result = load_original(self, x, y, z, active, last);
    if (own == id) {
        void *frames[16]; int count = backtrace(frames, 16);
        flockfile(out);
        fprintf(out, "%.1f LoadState of %d: saved %ld %ld %ld, flags %d %d, result %d, subjects now %ld, from", now(), own, n[0], n[1], n[2], active, last, result, (long)(*(char **)(self + 0x198) - *(char **)(self + 0x190)) / 16);
        for (int i = 1; i < count; i++) if ((uintptr_t)frames[i] - base < 0x1400000) fprintf(out, " %lx", (uintptr_t)frames[i] - base);
        fprintf(out, "\n"); fflush(out); funlockfile(out);
    }
    return result;
}

static void *watch(void *unused) {
    for (;; usleep(200))
        for (int i = 0; i < 64; i++) {
            int value = 0; mach_vm_size_t got = 0;
            if (!watched[i] || done[i]) continue;
            if (mach_vm_read_overwrite(mach_task_self(), watched[i] + COUNTERS + 4 * i, 4, (mach_vm_address_t)&value, &got) || got != 4 || !value) continue;
            done[i] = 1; fprintf(out, "%.1f counter: cities of %d razed: now %d\n", now(), i, value); fflush(out);
        }
    return NULL;
}

static void added(const struct mach_header *header, intptr_t slide) {
    Dl_info info;
    if (!dladdr(header, &info) || !strstr(info.dli_fname, "GameCore_XP2")) return;
    base = slide;
    test_t *at = (test_t *)(base + SLOT);
    if ((uintptr_t)*at != base + TEST) { fprintf(out, "another GameCore: %p\n", (void *)((uintptr_t)*at - base)); fflush(out); return; }
    kern_return_t kr = vm_protect(mach_task_self(), (vm_address_t)at & ~(vm_page_size - 1), vm_page_size, FALSE, VM_PROT_READ | VM_PROT_WRITE | VM_PROT_COPY);
    if (!kr) { original = *at; *at = test; }
    load_t *other = (load_t *)(base + LOAD_SLOT);
    if (!kr && (uintptr_t)*other == base + LOAD && !vm_protect(mach_task_self(), (vm_address_t)other & ~(vm_page_size - 1), vm_page_size, FALSE, VM_PROT_READ | VM_PROT_WRITE | VM_PROT_COPY)) { load_original = *other; *other = load; }
    fprintf(out, "%.1f hook: %d %d %s\n", now(), kr, !!load_original, strrchr(info.dli_fname, '/')); fflush(out);
}

__attribute__((constructor)) static void start(void) {
    if (strcmp(getprogname(), "Civ6_Exe_Child")) return;
    char path[1024]; snprintf(path, sizeof path, "%s/razed.log", getenv("HOME"));
    if (!(out = fopen(path, "w"))) return;
    pthread_t thread; pthread_create(&thread, NULL, watch, NULL);
    _dyld_register_func_for_add_image(added);
}

/* Loaded into a test game with CIV_INSERT=<dylib>: writes to $HOME/razed.log each test of the requirement
 * REQUIREMENT_CITY_RAZED with the counter it reads and who asked (offsets in GameCore_XP2, arm64, for tools/dis.sh),
 * each modifier whose subjects are not the saved ones after its load (and those of LOAD_IDS=,1,2,: numbers as in congress.py's
 * modifiers files), and when a counter that was read as zero gets its value. LOAD_TRACE=1: also who creates them. Changes nothing the game computes, but for LOAD_FIX=1. TESTBED ONLY.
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

/* Test and ForceState of other triggered requirements, only while a modifier of LOAD_IDS loads. */
static __thread int loading;
static const uintptr_t OTHERS[] = {0x13240b0 /* deal enacted */, 0x13227b0 /* denounced */, 0x1333910 /* city razed */};
static uintptr_t real_test[3], real_force[3], real_init[3];
static void trace(const char *what, void *self, int value) {
    void *frames[20]; int n = backtrace(frames, 20);
    fprintf(out, "   %s %p state %d value %d from", what, self, *(int *)((char *)self + 0x68), value);
    for (int i = 2; i < n; i++) if ((uintptr_t)frames[i] - base < 0x1400000) fprintf(out, " %lx", (uintptr_t)frames[i] - base);
    fprintf(out, "\n"); fflush(out);
}
static int kind(void *self) { for (int i = 0; i < 3; i++) if (*(uintptr_t *)self == base + OTHERS[i]) return i; return 0; }
static int other_test(void *self) { int r = ((test_t)real_test[kind(self)])(self); if (loading) trace("test", self, r); return r; }
static void other_force(void *self, int state) { if (loading) trace("force", self, state); ((void (*)(void *, int))real_force[kind(self)])(self, state); }
static int other_init(void *self, void *with) { int r = ((int (*)(void *, void *))real_init[kind(self)])(self, with); if (loading) trace("init", self, r); return r; }

/* The whole load, not only LoadState: every initialization of these requirements, and every question whether their definition
 * is a triggered one, which Initialize and SetState ask: the callers tell who sets the state. */
static uintptr_t real_on_init[3], real_triggered;
static void *definitions[3];
static int asked;
static __thread void *fresh; /* The requirement being initialized. */
/* The trial of a fix (LOAD_FIX=1): a triggered requirement that is created new while a modifier loads was not in the save,
 * as the game drops one that is always met. Initialize then asks its test instead of taking it for not met. */
static int definition_triggered(void *self) {
    int r = ((test_t)real_triggered)(self);
    if (r && fresh && loading && *(void **)((char *)fresh + 0x20) == self) {
        void *requirement = fresh; fresh = NULL;
        int state = ((test_t)real_test[kind(requirement)])(requirement);
        fprintf(out, "%.1f new while loading: its test says %d\n", now(), state); fflush(out);
        if (state == 2 && getenv("LOAD_FIX")) return 0;
    }
    for (int i = 0; i < 3; i++) if (getenv("LOAD_TRACE") && self == definitions[i] && asked < 3000) {
        void *frames[14]; int n = backtrace(frames, 14);
        asked++; fprintf(out, "%.1f asked %d%s from", now(), i, loading ? " (LoadState)" : "");
        for (int j = 1; j < n; j++) if ((uintptr_t)frames[j] - base < 0x1400000) fprintf(out, " %lx", (uintptr_t)frames[j] - base);
        fprintf(out, "\n"); fflush(out);
    }
    return r;
}
static int on_init(void *self, void *with) {
    int i = kind(self);
    void *definition = *(void **)((char *)self + 0x20);
    definitions[i] = definition;
    uintptr_t *at = (uintptr_t *)(*(char **)definition + 0x60);
    if (!real_triggered && !vm_protect(mach_task_self(), (vm_address_t)at & ~(vm_page_size - 1), vm_page_size, FALSE, VM_PROT_READ | VM_PROT_WRITE | VM_PROT_COPY)) { real_triggered = *at; *at = (uintptr_t)definition_triggered; }
    int r = ((int (*)(void *, void *))real_on_init[i])(self, with);
    fresh = self;
    return r;
}

/* DynamicModifier::LoadState(subjects, others, ones the effect ran for, active, ?): `id` as GameEffects.GetModifiers() has it. */
#define LOAD_SLOT 0x130b2b8
#define LOAD 0xc6f164
typedef struct { char *from, *to, *end; } list_t;
typedef int (*load_t)(char *, list_t *, list_t *, list_t *, int, int);
static load_t load_original;
/* State, active or not, triggered or not, of each requirement of a set. */
static void requirements(char *set) {
    for (char **r = *(char ***)(set + 0x70); r < *(char ***)(set + 0x78); r += 2) {
        void *definition = *(void **)(*r + 0x20);
        fprintf(out, " %d/%d/%d", *(int *)(*r + 0x68), (*r)[0x1c], definition ? ((int (*)(void *))slot(definition, 0x60))(definition) & 1 : -1);
    }
}
static const uintptr_t SETS[] = {0x130dea0, 0x130df78};
#define SETS_COUNT (sizeof SETS / sizeof *SETS)
static uintptr_t real_compute[SETS_COUNT];
static int compute(void *self) {
    int i = 0; while (i < (int)SETS_COUNT - 1 && *(uintptr_t *)self != base + SETS[i]) i++;
    int before = *(int *)((char *)self + 0x50), r = ((test_t)real_compute[i])(self);
    if (loading && getenv("LOAD_TRACE")) {
        void *frames[20]; int n = backtrace(frames, 20);
        fprintf(out, "   set %p was %d now %d, requirements", self, before, r); requirements(self); fprintf(out, " from");
        for (int j = 1; j < n && j < 9; j++) if ((uintptr_t)frames[j] - base < 0x1400000) fprintf(out, " %lx", (uintptr_t)frames[j] - base);
        fprintf(out, "\n"); fflush(out);
    }
    return r;
}

/* The subjects it keeps track of: requirement set's state, active, complete. */
static void tracked(char *node) {
    if (!node) return;
    tracked(*(char **)node);
    char *set = *(char **)(node + 0x50);
    fprintf(out, " [%d %d %d:", set ? *(int *)(set + 0x50) : -1, node[0x70], node[0x71]);
    if (set) requirements(set);
    fprintf(out, "]");
    tracked(*(char **)(node + 8));
}
static int load(char *self, list_t *x, list_t *y, list_t *z, int active, int last) {
    static int loads, kept; loads++;
    long n[3] = {(x->to - x->from) / 16, (y->to - y->from) / 16, (z->to - z->from) / 16};
    char mine[16]; snprintf(mine, sizeof mine, ",%d,", *(int *)(self + 0xf0));
    int show = getenv("LOAD_IDS") && strstr(getenv("LOAD_IDS"), mine);
    if (show) { fprintf(out, " load of %d\n", *(int *)(self + 0xf0)); loading = 1; }
    int own = *(int *)(self + 0xf0), result = load_original(self, x, y, z, active, last);
    long left = (*(char **)(self + 0x198) - *(char **)(self + 0x190)) / 16;
    loading = 0;
    if (left == n[0]) kept += n[0] > 0;
    if (left != n[0] || show) {
        flockfile(out);
        fprintf(out, "%.1f LoadState %d of %d (%d kept theirs): saved %ld %ld %ld, flags %d %d, subjects now %ld, tracked", now(), loads, own, kept, n[0], n[1], n[2], active, last, left);
        tracked(*(char **)(self + 0x208)); fprintf(out, "\n"); fflush(out); funlockfile(out);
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
    for (int i = 0; !kr && getenv("LOAD_IDS") && i < 3; i++) {
        uintptr_t *v = (uintptr_t *)(base + OTHERS[i]);
        for (int page = 0; page < 2; page++) vm_protect(mach_task_self(), ((vm_address_t)v & ~(vm_page_size - 1)) + page * vm_page_size, vm_page_size, FALSE, VM_PROT_READ | VM_PROT_WRITE | VM_PROT_COPY);
        real_init[i] = v[2]; real_force[i] = v[9]; real_test[i] = v[23]; real_on_init[i] = v[22]; v[22] = (uintptr_t)on_init;
        v[2] = (uintptr_t)other_init; v[9] = (uintptr_t)other_force; v[23] = (uintptr_t)other_test;
    }
    for (size_t i = 0; !kr && getenv("LOAD_IDS") && i < SETS_COUNT; i++) {
        uintptr_t *at = (uintptr_t *)(base + SETS[i] + 0xa8);
        if (!vm_protect(mach_task_self(), (vm_address_t)at & ~(vm_page_size - 1), vm_page_size, FALSE, VM_PROT_READ | VM_PROT_WRITE | VM_PROT_COPY)) { real_compute[i] = *at; *at = (uintptr_t)compute; }
    }
    fprintf(out, "%.1f hook: %d %d %s\n", now(), kr, !!load_original, strrchr(info.dli_fname, '/')); fflush(out);
}

__attribute__((constructor)) static void start(void) {
    if (strcmp(getprogname(), "Civ6_Exe_Child")) return;
    char path[1024]; snprintf(path, sizeof path, "%s/razed.log", getenv("HOME"));
    if (!(out = fopen(path, "w"))) return;
    pthread_t thread; pthread_create(&thread, NULL, watch, NULL);
    _dyld_register_func_for_add_image(added);
}

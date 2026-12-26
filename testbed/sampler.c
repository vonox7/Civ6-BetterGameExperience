/* Profiler injected in a test game (civ.py bench with CIV_PROFILE=1). `sample` merges all moments into one tree;
 * this keeps every sample with its time, so turnprofile.py can cut them by turn and say what the threads that
 * play the turn were waiting for.
 *
 * SIGUSR2 starts and stops it. On stop, writes $HOME/profile.bin (format: see turnprofile.py). Each round suspends
 * the threads one at a time and walks their frame pointers. While one is suspended, nothing here may allocate or
 * lock: the thread could hold the lock. */
#include <dlfcn.h>
#include <mach/mach.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

#if defined(__arm64__)
#define FRAMES 120
#define ROOM (1ull << 30)

static atomic_int running;
static uint64_t *buffer, *at;

struct known { thread_t thread; uintptr_t top; };

static void round_of_samples(thread_t self, struct known *known, int *count) {
    thread_act_array_t threads;
    mach_msg_type_number_t n;
    if (task_threads(mach_task_self(), &threads, &n)) return;
    for (unsigned i = 0; i < n; i++) {
        thread_t t = threads[i];
        int k = 0;
        while (k < *count && known[k].thread != t) k++;
        if (k == *count && k < 512) {
            pthread_t p = pthread_from_mach_thread_np(t);
            known[k] = (struct known){t, p ? (uintptr_t)pthread_get_stackaddr_np(p) : 0};
            (*count)++;
        }
        struct thread_basic_info info;
        mach_msg_type_number_t size = THREAD_BASIC_INFO_COUNT;
        if (t != self && k < 512 && known[k].top && (at - buffer) * 8 < (long)ROOM - 8192 &&
            !thread_info(t, THREAD_BASIC_INFO, (thread_info_t)&info, &size) && !thread_suspend(t)) {
            arm_thread_state64_t s;
            size = ARM_THREAD_STATE64_COUNT;
            if (!thread_get_state(t, ARM_THREAD_STATE64, (thread_state_t)&s, &size)) {
                uint64_t *head = at, *frame = at + 2;
                *frame++ = arm_thread_state64_get_pc(s);
                *frame++ = arm_thread_state64_get_lr(s);
                uintptr_t fp = arm_thread_state64_get_fp(s), low = arm_thread_state64_get_sp(s);
                while (frame < head + FRAMES && fp >= low && fp + 16 <= known[k].top && !(fp & 7)) {
                    uint64_t *f = (uint64_t *)fp;
                    if (!f[1]) break;
                    *frame++ = f[1] & 0x7fffffffffffull;
                    low = fp + 16;
                    fp = f[0];
                }
                head[0] = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
                head[1] = (uint64_t)t << 32 | (uint64_t)(info.run_state == TH_STATE_RUNNING) << 16 | (uint64_t)(frame - head - 2);
                at = frame;
            }
            thread_resume(t);
        }
        mach_port_deallocate(mach_task_self(), t);
    }
    vm_deallocate(mach_task_self(), (vm_address_t)threads, n * sizeof *threads);
}

static int by_value(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return x < y ? -1 : x > y;
}

static void write_out(const struct known *known, int count) {
    char path[1024], part[1040];
    snprintf(path, sizeof path, "%s/profile.bin", getenv("HOME"));
    snprintf(part, sizeof part, "%s.part", path);
    FILE *f = fopen(part, "w");
    if (!f) return;
    for (int i = 0; i < count; i++) {
        char name[64] = "";
        pthread_t p = pthread_from_mach_thread_np(known[i].thread);
        if (p) pthread_getname_np(p, name, sizeof name);
        fprintf(f, "thread %x %s\n", known[i].thread, name);
    }
    /* Every address once, with the exported name before it. */
    uint64_t *all = mmap(NULL, ROOM, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0), n = 0;
    for (uint64_t *r = buffer; r < at; r += 2 + (r[1] & 0xffff))
        for (uint64_t i = 0; i < (r[1] & 0xffff); i++) all[n++] = r[2 + i];
    qsort(all, n, 8, by_value);
    for (uint64_t i = 0; i < n; i++) {
        Dl_info info;
        if ((i && all[i] == all[i - 1]) || !dladdr((void *)all[i], &info)) continue;
        const char *file = strrchr(info.dli_fname, '/');
        fprintf(f, "symbol %llx %s %lx %s\n", all[i], file ? file + 1 : info.dli_fname,
                (long)all[i] - (long)info.dli_fbase, info.dli_sname ? info.dli_sname : "?");
    }
    munmap(all, ROOM);
    fprintf(f, "samples\n");
    fwrite(buffer, 8, at - buffer, f);
    fclose(f);
    rename(part, path);
}

static void *work(void *unused) {
    pthread_setname_np("testbed sampler");
    pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    static struct known known[512];
    const char *every = getenv("CIV_PROFILE_US");
    uint64_t period = (every ? atoi(every) : 2000) * 1000ull;
    int count = 0;
    for (;; usleep(20000)) {
        if (!running) continue;
        at = buffer;
        while (running) {
            uint64_t began = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
            round_of_samples(mach_thread_self(), known, &count);
            uint64_t took = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - began;
            if (took < period) usleep((period - took) / 1000);
        }
        write_out(known, count);
    }
}

static void toggle(int signal) { running = !running; }

__attribute__((constructor)) static void start(void) {
    if (strcmp(getprogname(), "Civ6_Exe_Child")) return;
    buffer = mmap(NULL, ROOM, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
    if (buffer == MAP_FAILED) return;
    signal(SIGUSR2, toggle);
    pthread_t t;
    pthread_create(&t, NULL, work, NULL);
}
#endif

/* Injected next to BGE's loader, for what the game offers no setting for.
 *
 * FireTuner's TCP ports (4318, 4319) are fixed, so a second instance cannot listen: this
 * moves them by CIV_TUNER_OFFSET. So is the UDP port of network games, 62056: joining a game hosted on
 * the same Mac fails at once without this.
 *
 * CIV_WINDOW=left|right|middle puts the window in the top left or bottom right corner, or between, once: the
 * games open centered, one hiding the other.
 *
 * The game closes FireTuner for good once it hosts or joins a network game. The test games only play
 * each other, on this Mac: that handler is turned off. TESTBED ONLY, never in a BGE release: it keeps
 * players from running Lua in games with others.
 *
 * CIV_IDLE_QUIT=<seconds> ends the game after that long without a FireTuner client: nobody drives it any more.
 *
 * The game is silent: every audio output gets volume 0 as it starts. The logo at the start plays its sound
 * even with EnableAudio 0. The outputs still run, as the game may wait for them. CIV_SOUND=1 leaves the sound.
 *
 * CIV_MOVED=<file> plays a change of network address without touching the network, see `moved_read`.
 *
 * CIV_WINDOWS=<address>: that game is on another machine, behind windows.py. What goes to it, and every broadcast, goes to
 * 127.0.0.1:62800 as <u16 port><payload>; what comes from there looks like it came from that address.
 *
 * SIGUSR1 writes the game's window to $HOME/shot.png. A process may capture its own window without
 * the screen recording permission. */
#include <string.h>
#include <stdio.h>
#include <stdarg.h>
#include <limits.h>
#include <fcntl.h>
#import <Cocoa/Cocoa.h>
#import <ImageIO/ImageIO.h>
#include <AudioToolbox/AudioToolbox.h>
#include <dlfcn.h>
#include <errno.h>
#include <execinfo.h>
#include <libkern/OSCacheControl.h>
#include <mach-o/dyld.h>
#include <mach/mach.h>
#include <pthread.h>
#include <signal.h>
#include <sys/mman.h>
#include <arpa/inet.h>
#include <netinet/in.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

static int tuner_fd = -1;
static volatile long idle; /* Seconds without a client. The game closes its listening socket when one connects. */

/* On stderr: time, what, and who asked (offsets in the game, for the disassembly). */
static void tuner_event(const char *what, int fd, int error) {
    void *frames[12];
    int count = backtrace(frames, 12);
    fprintf(stderr, "shim: [%ld] tuner %s fd %d error %d", time(NULL), what, fd, error);
    for (int i = 2; i < count; i++) {
        Dl_info info;
        if (dladdr(frames[i], &info) && strstr(info.dli_fname, "Civ6_Exe_Child"))
            fprintf(stderr, " %lx", (long)((char *)frames[i] - (char *)info.dli_fbase));
    }
    fprintf(stderr, "\n");
}

static int shim_close(int fd) {
    if (fd >= 0 && fd == tuner_fd) {
        tuner_fd = -1;
        idle = 0;
        tuner_event("close", fd, 0);
    }
    return close(fd);
}

static int shim_bind(int fd, const struct sockaddr *addr, socklen_t len) {
    const char *offset = getenv("CIV_TUNER_OFFSET");
    if (offset && addr && addr->sa_family == AF_INET && len >= sizeof(struct sockaddr_in)) {
        struct sockaddr_in in = *(const struct sockaddr_in *)addr;
        int port = ntohs(in.sin_port), type = 0;
        socklen_t size = sizeof type;
        getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &size);
        if (type == SOCK_STREAM && (port == 4318 || port == 4319)) {
            in.sin_port = htons(port + atoi(offset));
            /* The game listens again after each client. Without this, that fails for good while the
             * previous connection is still closing. */
            int yes = 1;
            setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
            int result = bind(fd, (const struct sockaddr *)&in, sizeof in);
            tuner_event("open", fd, result ? errno : 0);
            if (port == 4318 && !result) tuner_fd = fd;
            return result;
        }
        /* A game beside a match must not answer those who look for the match. */
        const char *beside = getenv("CIV_BESIDE");
        if (type == SOCK_DGRAM && port == 62900 && beside && *beside == '1') {
            in.sin_port = htons(port + 7);
            return bind(fd, (const struct sockaddr *)&in, sizeof in);
        }
        if (type == SOCK_DGRAM && port == 62056) {
            in.sin_port = htons(port + atoi(offset));
            int result = bind(fd, (const struct sockaddr *)&in, sizeof in);
            fprintf(stderr, "shim: game port %d (%d)\n", port + atoi(offset), result);
            return result;
        }
    }
    return bind(fd, addr, len);
}

/* Files of BBG in the folder CIV_BBG are read instead of those of the Steam workshop, which belong to the player. They must
 * have the size of the originals, as the game may ask for that by the other path. */
static const char *own_file(const char *path, char *buffer) {
    const char *folder = getenv("CIV_BBG"), *mod = "/289070/2865001760/";
    const char *found = folder && path ? strcasestr(path, mod) : NULL;
    if (!found || snprintf(buffer, PATH_MAX, "%s/%s", folder, found + strlen(mod)) >= PATH_MAX || access(buffer, R_OK)) return path;
    fprintf(stderr, "shim: BBG file from %s\n", buffer);
    return buffer;
}

static int shim_open(const char *path, int flags, ...) {
    char buffer[PATH_MAX];
    va_list more;
    va_start(more, flags);
    int mode = flags & O_CREAT ? va_arg(more, int) : 0;
    va_end(more);
    return open((flags & O_ACCMODE) == O_RDONLY ? own_file(path, buffer) : path, flags, mode);
}

static FILE *shim_fopen(const char *path, const char *mode) {
    char buffer[PATH_MAX];
    return fopen(mode && mode[0] == 'r' && !strchr(mode, '+') ? own_file(path, buffer) : path, mode);
}

__asm__(".linker_option \"-framework\", \"AudioToolbox\""); /* So that an older civ.py builds this too. */

static void muted(const char *what, OSStatus error) {
    if (error) fprintf(stderr, "shim: %s not silent, error %d\n", what, (int)error);
    else fprintf(stderr, "shim: %s silent\n", what);
}

static void mute_unit(AudioUnit unit, const char *what) {
    muted(what, AudioUnitSetParameter(unit, kHALOutputParam_Volume, kAudioUnitScope_Global, 0, 0, 0));
}

static OSStatus shim_queue_start(AudioQueueRef queue, const AudioTimeStamp *when) {
    if (!getenv("CIV_SOUND")) muted("audio queue", AudioQueueSetParameter(queue, kAudioQueueParam_Volume, 0));
    return AudioQueueStart(queue, when);
}

static OSStatus shim_unit_start(AudioUnit unit) {
    if (!getenv("CIV_SOUND")) mute_unit(unit, "audio unit");
    return AudioOutputUnitStart(unit);
}

#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
static OSStatus shim_graph_start(AUGraph graph) {
    UInt32 count = 0;
    if (!getenv("CIV_SOUND") && !AUGraphGetNodeCount(graph, &count))
        for (UInt32 i = 0; i < count; i++) {
            AUNode node;
            AudioComponentDescription kind;
            AudioUnit unit;
            if (!AUGraphGetIndNode(graph, i, &node) && !AUGraphNodeInfo(graph, node, &kind, &unit) && unit &&
                kind.componentType == kAudioUnitType_Output)
                mute_unit(unit, "audio graph");
        }
    return AUGraphStart(graph);
}

/* A changed address, for the games of a match on this Mac (tools/net_move.py). The file named by CIV_MOVED, empty or missing at first, lists what the others
 * see from now on, one line each:
 *   real 192.168.1.10       the address the games really use, taken from the log of the match
 *   62066 10.99.99.66       the game with this port now has that address
 *   62066 10.99.99.66 keep  the same, but its old address works too: a second network adapter took over, both are plugged in
 *   one                     all games are on one machine: they also reach each other over 127.0.0.1
 * Packets to a listed port arrive only at the new address, those to the old one are lost without an error, as on a real network. Packets from a listed port
 * come from the new address. Nothing is ever sent to an invented address. */
static struct { in_port_t port; in_addr_t address; int keep; } moved[8];
static int moved_count, moved_one;
static in_addr_t moved_real;
static unsigned moved_lost, moved_sent, moved_received;
static pthread_mutex_t moved_lock = PTHREAD_MUTEX_INITIALIZER;

static void moved_read(void) { /* With the lock. Looks at the file five times a second. */
    static struct timespec last;
    static long said;
    struct timespec now;
    const char *name = getenv("CIV_MOVED");
    clock_gettime(CLOCK_MONOTONIC, &now);
    if (!name || (now.tv_sec - last.tv_sec) * 1000 + (now.tv_nsec - last.tv_nsec) / 1000000 < 200) return;
    last = now;
    if (moved_count && now.tv_sec >= said + 5) {
        said = now.tv_sec;
        fprintf(stderr, "shim: [%ld] moved: %u sent, %u lost, %u received\n", time(NULL), moved_sent, moved_lost, moved_received);
    }
    int fd = open(name, O_RDONLY); /* Written elsewhere and renamed, so never half a file. */
    char text[512] = "", *line, *rest = text;
    ssize_t length = fd < 0 ? 0 : read(fd, text, sizeof text - 1);
    static char before[512];
    if (fd >= 0) close(fd);
    if (length < 0 || !strcmp(before, text)) return;
    strcpy(before, text);
    moved_count = moved_one = 0;
    while ((line = strsep(&rest, "\n"))) {
        char address[32], keep[8] = "";
        unsigned port;
        if (!strcmp(line, "one")) moved_one = 1;
        else if (sscanf(line, "real %31s", address) == 1) moved_real = inet_addr(address);
        else if (sscanf(line, "%u %31s %7s", &port, address, keep) >= 2 && moved_count < 8) {
            moved[moved_count].port = htons(port);
            moved[moved_count].address = inet_addr(address);
            moved[moved_count++].keep = !strcmp(keep, "keep");
        }
    }
    moved_sent = moved_lost = moved_received = 0;
    fprintf(stderr, "shim: [%ld] moved: %d games have another address\n", time(NULL), moved_count);
}

static int moved_index(const struct sockaddr *address, socklen_t length) { /* -1: not a game that moved */
    const struct sockaddr_in *in = (const void *)address;
    if (address && length >= sizeof *in && in->sin_family == AF_INET)
        for (int i = 0; i < moved_count; i++)
            if (moved[i].port == in->sin_port) return i;
    return -1;
}

static in_addr_t windows(void) {
    static in_addr_t address;
    static int asked;
    if (!asked) {
        const char *name = getenv("CIV_WINDOWS");
        address = name ? inet_addr(name) : 0;
        asked = 1;
    }
    return address;
}

static void to_windows(int fd, const void *data, size_t size, const struct sockaddr_in *to) {
    struct sockaddr_in bridge = {.sin_len = sizeof bridge, .sin_family = AF_INET, .sin_port = htons(62800), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    uint8_t packet[65536];
    uint16_t port = ntohs(to->sin_port);
    if (size > sizeof packet - 2) return;
    memcpy(packet, &port, 2);
    memcpy(packet + 2, data, size);
    sendto(fd, packet, size + 2, 0, (const struct sockaddr *)&bridge, sizeof bridge);
}

static ssize_t shim_sendto(int fd, const void *data, size_t size, int flags, const struct sockaddr *to, socklen_t length) {
    struct sockaddr_in in;
    int lost = 0;
    const struct sockaddr_in *there = (const void *)to;
    if (windows() && to && length >= sizeof *there && there->sin_family == AF_INET) {
        static int said;
        uint32_t host = ntohl(there->sin_addr.s_addr);
        int all = host == INADDR_BROADCAST || (host & 255) == 255;
        if (there->sin_addr.s_addr == windows() || all) {
            if (said++ < 5) fprintf(stderr, "shim: to Windows, port %d, %zu bytes%s\n", ntohs(there->sin_port), size, all ? ", broadcast" : "");
            to_windows(fd, data, size, there);
            if (!all) return size;
        }
    }
    pthread_mutex_lock(&moved_lock);
    moved_read();
    int i = moved_index(to, length);
    if (i >= 0) {
        in = *(const struct sockaddr_in *)to;
        int loopback = in.sin_addr.s_addr == htonl(INADDR_LOOPBACK);
        lost = loopback ? !moved_one : in.sin_addr.s_addr != moved[i].address && !(moved[i].keep && in.sin_addr.s_addr == moved_real);
        if (!loopback) in.sin_addr.s_addr = moved_real;
        lost ? moved_lost++ : moved_sent++;
    }
    pthread_mutex_unlock(&moved_lock);
    if (lost) return size;
    return i >= 0 ? sendto(fd, data, size, flags, (const struct sockaddr *)&in, sizeof in) : sendto(fd, data, size, flags, to, length);
}

static ssize_t shim_recvfrom(int fd, void *data, size_t size, int flags, struct sockaddr *from, socklen_t *length) {
    ssize_t result = recvfrom(fd, data, size, flags, from, length);
    if (result < 0 || !from || !length) return result;
    struct sockaddr_in *here = (struct sockaddr_in *)from;
    if (windows() && result >= 2 && here->sin_family == AF_INET && here->sin_port == htons(62800) && here->sin_addr.s_addr == htonl(INADDR_LOOPBACK)) {
        uint16_t port;
        memcpy(&port, data, 2);
        memmove(data, (char *)data + 2, result - 2);
        here->sin_port = htons(port);
        here->sin_addr.s_addr = windows();
        return result - 2;
    }
    int error = errno;
    pthread_mutex_lock(&moved_lock);
    moved_read();
    int i = moved_index(from, *length);
    struct sockaddr_in *in = (struct sockaddr_in *)from;
    if (i >= 0 && in->sin_addr.s_addr == moved_real) {
        in->sin_addr.s_addr = moved[i].address;
        moved_received++;
    }
    pthread_mutex_unlock(&moved_lock);
    errno = error;
    return result;
}

__attribute__((used, section("__DATA,__interpose"))) static struct {
    const void *replacement, *original;
} interpose[] = {{(const void *)shim_bind, (const void *)bind}, {(const void *)shim_close, (const void *)close},
               {(const void *)shim_sendto, (const void *)sendto}, {(const void *)shim_recvfrom, (const void *)recvfrom},
               {(const void *)shim_open, (const void *)open}, {(const void *)shim_fopen, (const void *)fopen},
               {(const void *)shim_queue_start, (const void *)AudioQueueStart},
               {(const void *)shim_unit_start, (const void *)AudioOutputUnitStart},
               {(const void *)shim_graph_start, (const void *)AUGraphStart}};
#pragma clang diagnostic pop

static void place_window(int tries) {
    for (NSWindow *w in NSApp.windows) {
        if (!w.visible || !(w.styleMask & NSWindowStyleMaskTitled) || w.frame.size.width < 800) continue;
        NSRect screen = w.screen.visibleFrame, frame = w.frame;
        const char *where = getenv("CIV_WINDOW");
        CGFloat at = strcmp(where, "left") == 0 ? 0 : strcmp(where, "right") == 0 ? 1 : 0.5;
        [w setFrameOrigin:NSMakePoint(NSMinX(screen) + at * (NSWidth(screen) - frame.size.width),
                                      NSMinY(screen) + (1 - at) * (NSHeight(screen) - frame.size.height))];
        return;
    }
    if (tries > 0)
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 250 * NSEC_PER_MSEC), dispatch_get_main_queue(),
                       ^{ place_window(tries - 1); });
}

static void capture(void) {
    /* Removed from recent SDKs, still in the system. */
    CGImageRef (*image_of)(CGRect, uint32_t, uint32_t, uint32_t) = dlsym(RTLD_DEFAULT, "CGWindowListCreateImage");
    NSWindow *window = nil;
    for (NSWindow *w in NSApp.windows)
        if (w.visible && w.frame.size.width >= 800) window = w;
    if (!window || !image_of) return;
    CGImageRef image = image_of(CGRectNull, kCGWindowListOptionIncludingWindow, (uint32_t)window.windowNumber,
                                kCGWindowImageBoundsIgnoreFraming | kCGWindowImageNominalResolution);
    if (!image) return;
    NSString *path = [@(getenv("HOME")) stringByAppendingPathComponent:@"shot.png"];
    NSString *part = [path stringByAppendingString:@".part"];
    CGImageDestinationRef out = CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:part],
                                                                CFSTR("public.png"), 1, NULL);
    if (out) {
        CGImageDestinationAddImage(out, image, NULL);
        if (CGImageDestinationFinalize(out)) rename(part.UTF8String, path.UTF8String);
        CFRelease(out);
    }
    CGImageRelease(image);
}

#ifdef __arm64__
extern kern_return_t mach_vm_remap(vm_map_t, mach_vm_address_t *, mach_vm_size_t, mach_vm_offset_t, int, vm_map_t,
                                   mach_vm_address_t, boolean_t, vm_prot_t *, vm_prot_t *, vm_inherit_t);

/* Civ6 1.4.6 arm64 (game 1.0.12.54). Each patch replaces the instruction at `at + 4 * index`, only if
 * all of `code` is there: with another game version, nothing is touched. */
static const struct {
    const char *what;
    uintptr_t at;
    uint32_t code[4];
    int index;
    uint32_t with;
} PATCHES[] = {
    /* The tuner's handler of "network session": `if (network game) close();` never closes. Only there:
     * other events close it and open it again, without the close its new socket is never read. */
    {"kept open", 0x1014a7a40, {0x97f8030d, 0x340000a0, 0xaa1303e0, 0xa9417bfd}, 1, 0x14000005 /* b: over the close */},
    /* Its update of each frame, skipped while a game runs: ldr, ldr, cmp, b.eq (skip). */
    {"updated in game", 0x1014a0dc4, {0xf9732909, 0xf9539108, 0xeb08013f, 0x54001660}, 3, 0xd503201f /* nop */},
};

/* Same method as proxy/src/patch_mac.rs: signed pages cannot be made writable, a MAP_JIT copy of
 * them is mapped in their place. */
static int write_instruction(uint8_t *at, uint32_t with) {
    size_t size = getpagesize();
    uint8_t *page = (uint8_t *)((uintptr_t)at & ~(size - 1));
    uint8_t *copy = mmap(NULL, size, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_PRIVATE | MAP_ANON | MAP_JIT, -1, 0);
    if (copy == MAP_FAILED) return -1;
    pthread_jit_write_protect_np(0);
    memcpy(copy, page, size);
    *(uint32_t *)(copy + (at - page)) = with;
    pthread_jit_write_protect_np(1);
    mach_vm_address_t target = (mach_vm_address_t)page;
    vm_prot_t current, maximum;
    kern_return_t kr = mach_vm_remap(mach_task_self(), &target, size, 0, VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE,
                                     mach_task_self(), (mach_vm_address_t)copy, TRUE, &current, &maximum,
                                     VM_INHERIT_COPY);
    munmap(copy, size);
    sys_icache_invalidate(at, 4);
    return kr;
}

static void keep_tuner(void) {
    uint32_t game = 0; /* Not always image 0: injected libraries can come first. */
    while (game < _dyld_image_count() && _dyld_get_image_header(game)->filetype != MH_EXECUTE) game++;
    for (size_t i = 0; i < sizeof PATCHES / sizeof *PATCHES; i++) {
        uint8_t *at = (uint8_t *)(PATCHES[i].at + _dyld_get_image_vmaddr_slide(game));
        int same = !memcmp(at, PATCHES[i].code, sizeof PATCHES[i].code);
        int result = same ? write_instruction(at + 4 * PATCHES[i].index, PATCHES[i].with) : -2;
        fprintf(stderr, "shim: tuner %s: %s (%d)\n", PATCHES[i].what, result ? "FAILED" : "done", result);
    }
}
#endif

static void *watch_idle(void *seconds) {
    /* Not by the clock: a game that `grow` froze meanwhile was not idle. */
    for (; idle < (long)seconds; idle += 5) sleep(5);
    fprintf(stderr, "shim: idle for %ld s, quitting\n", (long)seconds);
    _exit(0);
}

__attribute__((constructor)) static void start(void) {
    if (strcmp(getprogname(), "Civ6_Exe_Child")) return;
#ifdef __arm64__
    keep_tuner();
#endif
    static dispatch_source_t usr1;
    signal(SIGUSR1, SIG_IGN);
    usr1 = dispatch_source_create(DISPATCH_SOURCE_TYPE_SIGNAL, SIGUSR1, 0, dispatch_get_main_queue());
    dispatch_source_set_event_handler(usr1, ^{ capture(); });
    dispatch_resume(usr1);
    const char *limit = getenv("CIV_IDLE_QUIT");
    pthread_t watch;
    if (limit) pthread_create(&watch, NULL, watch_idle, (void *)atol(limit));
    if (getenv("CIV_WINDOW")) dispatch_async(dispatch_get_main_queue(), ^{ place_window(240); });
}

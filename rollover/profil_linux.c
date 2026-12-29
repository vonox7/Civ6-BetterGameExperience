/* Échantillonneur du thread principal de Civ6 sous Proton, vu de l'extérieur.
 *
 * Mille fois par seconde de temps processeur, relève où en est le thread principal du jeu :
 * registres et adresses de code présentes sur sa pile. Suit en même temps l'état de tous les threads
 * et la taille des journaux du jeu, pour dater leurs lignes sur la même horloge. Ne modifie pas le
 * jeu, ne demande ni root ni paquet. La capture se lit avec profil_linux.py.
 *
 * Compilation :
 *     gcc -O2 -Wall -o <sortie> rollover/profil_linux.c
 *
 * Usage :
 *     profil_linux [--pid N] [--pile OCTETS] <fichier de sortie> <dossier Logs du jeu> [nom]
 *
 * À lancer avant le jeu : attend un processus dont le nom (/proc/PID/comm) commence par `nom`
 * (CivilizationVI par défaut), le suit jusqu'à sa fin ou jusqu'à Ctrl+C. --pid vise un processus
 * donné. --pile change la part de pile lue à chaque échantillon (32768 par défaut, 65000 au plus).
 *
 * La pile est lue depuis rsp vers le haut ; le noyau s'arrête à la première page absente de la
 * mémoire (jamais touchée ou évincée), d'où le nombre d'octets lus dans chaque échantillon.
 *
 * Le temps passé dans le noyau n'est pas échantillonné (perf_event_paranoid=2 l'interdit) : il se
 * lit dans les relevés de threads (stime).
 *
 * Format du fichier (petit-boutiste, sans bourrage) :
 *   en-tête : "PROFLNX1", u32 pid, u32 période en ns, u32 octets de pile demandés, u32 réservé,
 *             u64 masque des registres (bits PERF_REG_X86_*)
 *   puis des enregistrements : u8 type, u32 longueur du contenu, contenu.
 *   Les temps sont en ns sur CLOCK_MONOTONIC.
 *   'H' repère       u64 monotone, u64 boottime, u64 heure murale, u32 tics par seconde
 *   'E' échantillon  u64 temps, u32 tid, u32 octets de pile lus, u64 × 17 registres
 *                    (ax bx cx dx si di bp sp ip r8…r15, l'ordre des bits du masque), u32 n,
 *                    n × (u32 décalage depuis sp, u64 valeur) : les mots de la pile qui tombent
 *                    dans une projection exécutable du dernier 'M' écrit
 *   'M' projections  u64 temps, texte de /proc/PID/maps
 *   'T' threads      u64 temps, u32 n, n × (u32 tid, u8 état, u64 utime, u64 stime (en tics),
 *                    u8 longueur du nom, nom)
 *   'J' journal      u64 temps, i64 taille (-1 : absent), nom du fichier
 *   'P' pertes       u64 temps du constat, u64 nombre d'échantillons perdus
 *   'F' fin          u64 temps, u64 échantillons, u64 pertes
 */
#define _GNU_SOURCE
#include <asm/perf_regs.h>
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/perf_event.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>

#define PERIODE_NS 1000000u
#define MS 1000000ull
#define NREGS 17
/* ax bx cx dx si di bp sp ip (bits 0 à 8), r8 à r15 (bits 16 à 23) */
#define MASQUE_REGS (0x1ffull | (0xffull << PERF_REG_X86_R8))
#define RANG_IP 8
#define PILE_MAX 65000u

static const char *const JOURNAUX[] = {
    "Modding.log", "Lua.log", "Profile.csv", "Startup.log",
    "Localization.log", "UserInterface.log", "Database.log",
};
#define NJOURNAUX (sizeof JOURNAUX / sizeof *JOURNAUX)

struct plage { uint64_t debut, fin; };
struct tampon { char *p; size_t n, cap; };

static volatile sig_atomic_t arret;
static FILE *sortie;
static uint64_t octets_ecrits, nb_echantillons, nb_pertes, nb_sans_registres;

static pid_t cible;
static struct plage *plages;
static size_t nb_plages, cap_plages;
static struct tampon maps, maps_neuf, threads;
static uint64_t derniere_maps;

static struct perf_event_mmap_page *anneau;
static uint8_t *anneau_donnees;
static uint64_t anneau_taille;

static void sur_signal(int s) { (void)s; arret = 1; }

static void mourir(const char *quoi)
{
    fprintf(stderr, "Erreur : %s : %s\n", quoi, strerror(errno));
    exit(1);
}

static uint64_t horloge(clockid_t c)
{
    struct timespec t;
    clock_gettime(c, &t);
    return (uint64_t)t.tv_sec * 1000000000ull + (uint64_t)t.tv_nsec;
}

/* --- écriture ------------------------------------------------------------------------------ */

static void ecrire(const void *p, size_t n)
{
    if (n && fwrite(p, 1, n, sortie) != n)
        mourir("écriture de la capture");
    octets_ecrits += n;
}

static void entete(char type, size_t n)
{
    uint8_t h[5];
    uint32_t l = (uint32_t)n;
    h[0] = (uint8_t)type;
    memcpy(h + 1, &l, 4);
    ecrire(h, 5);
}

static void ajouter(struct tampon *t, const void *p, size_t n)
{
    if (t->n + n > t->cap) {
        size_t cap = t->cap ? t->cap : 65536;
        while (cap < t->n + n)
            cap *= 2;
        char *q = realloc(t->p, cap);
        if (!q)
            mourir("mémoire");
        t->p = q;
        t->cap = cap;
    }
    memcpy(t->p + t->n, p, n);
    t->n += n;
}

/* --- projections de la cible --------------------------------------------------------------- */

/* Relit /proc/PID/maps ; l'écrit et refait la table des plages exécutables s'il a changé. */
static void relire_maps(void)
{
    char chemin[64], bloc[65536];
    ssize_t n;
    uint64_t t = horloge(CLOCK_MONOTONIC);

    derniere_maps = t;
    snprintf(chemin, sizeof chemin, "/proc/%d/maps", (int)cible);
    int fd = open(chemin, O_RDONLY | O_CLOEXEC);
    if (fd < 0)
        return;
    maps_neuf.n = 0;
    while ((n = read(fd, bloc, sizeof bloc)) > 0)
        ajouter(&maps_neuf, bloc, (size_t)n);
    close(fd);
    /* vide ou coupé : le processus se termine, on garde la dernière bonne liste */
    if (n < 0 || maps_neuf.n == 0)
        return;
    if (maps_neuf.n == maps.n && !memcmp(maps_neuf.p, maps.p, maps.n))
        return;
    struct tampon ech = maps;
    maps = maps_neuf;
    maps_neuf = ech;

    entete('M', 8 + maps.n);
    ecrire(&t, 8);
    ecrire(maps.p, maps.n);

    ajouter(&maps, "", 1); /* zéro final pour strtoull */
    maps.n--;
    nb_plages = 0;
    for (char *l = maps.p, *fin = maps.p + maps.n; l < fin;) {
        char *nl = memchr(l, '\n', (size_t)(fin - l)), *q;
        uint64_t a = strtoull(l, &q, 16), b = 0;
        if (*q == '-')
            b = strtoull(q + 1, &q, 16);
        if (b > a && fin - q > 4 && q[0] == ' ' && q[3] == 'x') {
            if (nb_plages && plages[nb_plages - 1].fin == a) {
                plages[nb_plages - 1].fin = b;
            } else {
                if (nb_plages == cap_plages) {
                    cap_plages = cap_plages ? cap_plages * 2 : 256;
                    plages = realloc(plages, cap_plages * sizeof *plages);
                    if (!plages)
                        mourir("mémoire");
                }
                plages[nb_plages++] = (struct plage){a, b};
            }
        }
        if (!nl)
            break;
        l = nl + 1;
    }
}

static inline int est_code(uint64_t v)
{
    if (!nb_plages || v < plages[0].debut || v >= plages[nb_plages - 1].fin)
        return 0;
    size_t bas = 0, haut = nb_plages; /* plages[bas].debut <= v */
    while (haut - bas > 1) {
        size_t m = (bas + haut) / 2;
        if (plages[m].debut <= v)
            bas = m;
        else
            haut = m;
    }
    return v < plages[bas].fin;
}

/* --- échantillons -------------------------------------------------------------------------- */

/* Contenu d'un PERF_RECORD_SAMPLE : ip, pid/tid, temps, abi, registres, taille de pile, pile,
 * octets de pile valides. Toute taille incohérente fait ignorer l'enregistrement. */
static void echantillon(const uint8_t *p, size_t n)
{
    static uint8_t paires[(PILE_MAX / 8 + 1) * 12];
    uint64_t ip, temps, abi, taille, valides = 0, regs[NREGS] = {0};
    uint32_t tid, nb = 0;

    if (n < 40)
        return;
    memcpy(&ip, p, 8);
    memcpy(&tid, p + 12, 4);
    memcpy(&temps, p + 16, 8);
    memcpy(&abi, p + 24, 8);
    p += 32, n -= 32;
    if (abi != PERF_SAMPLE_REGS_ABI_NONE) {
        if (n < sizeof regs + 8)
            return;
        memcpy(regs, p, sizeof regs);
        p += sizeof regs, n -= sizeof regs;
    } else {
        regs[RANG_IP] = ip;
        nb_sans_registres++;
    }
    memcpy(&taille, p, 8);
    p += 8, n -= 8;
    if (taille) {
        if (taille > n || n - taille < 8)
            return;
        memcpy(&valides, p + taille, 8);
        if (valides > taille)
            valides = taille;
        if (valides > PILE_MAX)
            valides = PILE_MAX;
    }

    /* code chargé depuis la dernière lecture des projections */
    if (!est_code(ip) && horloge(CLOCK_MONOTONIC) - derniere_maps > 50 * MS)
        relire_maps();

    for (uint32_t d = 0; d + 8 <= valides; d += 8) {
        uint64_t v;
        memcpy(&v, p + d, 8);
        if (est_code(v)) {
            memcpy(paires + nb * 12u, &d, 4);
            memcpy(paires + nb * 12u + 4, &v, 8);
            nb++;
        }
    }
    uint32_t lus = (uint32_t)valides;
    entete('E', 8 + 4 + 4 + sizeof regs + 4 + nb * 12u);
    ecrire(&temps, 8);
    ecrire(&tid, 4);
    ecrire(&lus, 4);
    ecrire(regs, sizeof regs);
    ecrire(&nb, 4);
    ecrire(paires, nb * 12u);
    nb_echantillons++;
}

static void vider_anneau(void)
{
    static uint8_t lineaire[65536];
    uint64_t tete = __atomic_load_n(&anneau->data_head, __ATOMIC_ACQUIRE);
    uint64_t queue = anneau->data_tail;

    while (tete - queue >= sizeof(struct perf_event_header)) {
        struct perf_event_header h;
        uint64_t pos = queue & (anneau_taille - 1);
        /* les enregistrements sont alignés sur 8 octets : l'en-tête n'est jamais coupé */
        memcpy(&h, anneau_donnees + pos, sizeof h);
        if (h.size < sizeof h || h.size > tete - queue) {
            fprintf(stderr, "Anneau incohérent (taille %u), contenu abandonné.\n", h.size);
            queue = tete;
            break;
        }
        const uint8_t *r = anneau_donnees + pos;
        if (pos + h.size > anneau_taille) {
            size_t avant = (size_t)(anneau_taille - pos);
            memcpy(lineaire, r, avant);
            memcpy(lineaire + avant, anneau_donnees, h.size - avant);
            r = lineaire;
        }
        const uint8_t *corps = r + sizeof h;
        size_t n = h.size - sizeof h;
        if (h.type == PERF_RECORD_SAMPLE) {
            echantillon(corps, n);
        } else if (h.type == PERF_RECORD_LOST && n >= 16) {
            uint64_t l[2] = {horloge(CLOCK_MONOTONIC), 0};
            memcpy(&l[1], corps + 8, 8);
            nb_pertes += l[1];
            entete('P', sizeof l);
            ecrire(l, sizeof l);
        }
        queue += h.size;
        /* rendre la place au fur et à mesure : le noyau écrit pendant qu'on lit */
        __atomic_store_n(&anneau->data_tail, queue, __ATOMIC_RELEASE);
    }
    __atomic_store_n(&anneau->data_tail, queue, __ATOMIC_RELEASE);
}

/* --- threads et journaux ------------------------------------------------------------------- */

/* Relève tous les threads ; renvoie 0 si le thread principal n'est plus là (ou est un zombie). */
static int relever_threads(void)
{
    char chemin[64], ligne[1024];
    uint64_t t = horloge(CLOCK_MONOTONIC);
    uint32_t nb = 0;
    int vivant = 0;

    snprintf(chemin, sizeof chemin, "/proc/%d/task", (int)cible);
    DIR *d = opendir(chemin);
    if (!d)
        return 0;
    int dfd = dirfd(d);
    threads.n = 0;
    ajouter(&threads, &t, 8);
    ajouter(&threads, &nb, 4);
    for (struct dirent *e; (e = readdir(d));) {
        if (!isdigit((unsigned char)e->d_name[0]))
            continue;
        snprintf(chemin, sizeof chemin, "%.20s/stat", e->d_name);
        int fd = openat(dfd, chemin, O_RDONLY | O_CLOEXEC);
        if (fd < 0)
            continue;
        ssize_t n = read(fd, ligne, sizeof ligne - 1);
        close(fd);
        if (n <= 0)
            continue;
        ligne[n] = 0;
        /* le nom peut contenir espaces et parenthèses : il va de la première à la dernière */
        char *a = strchr(ligne, '('), *b = strrchr(ligne, ')'), etat;
        unsigned long long ut, st;
        if (!a || !b || b < a ||
            sscanf(b + 1, " %c %*d %*d %*d %*d %*d %*u %*u %*u %*u %*u %llu %llu",
                   &etat, &ut, &st) != 3)
            continue;
        uint32_t tid = (uint32_t)strtoul(e->d_name, NULL, 10);
        size_t l = (size_t)(b - a - 1);
        uint8_t nom = l > 255 ? 255 : (uint8_t)l;
        uint64_t u = ut, s = st;
        ajouter(&threads, &tid, 4);
        ajouter(&threads, &etat, 1);
        ajouter(&threads, &u, 8);
        ajouter(&threads, &s, 8);
        ajouter(&threads, &nom, 1);
        ajouter(&threads, a + 1, nom);
        nb++;
        if (tid == (uint32_t)cible && etat != 'Z' && etat != 'X')
            vivant = 1;
    }
    closedir(d);
    memcpy(threads.p + 8, &nb, 4);
    entete('T', threads.n);
    ecrire(threads.p, threads.n);
    return vivant;
}

static void relever_journaux(int dossier)
{
    static int64_t tailles[NJOURNAUX];
    static int deja;

    for (size_t i = 0; i < NJOURNAUX; i++) {
        struct stat s;
        int64_t taille = fstatat(dossier, JOURNAUX[i], &s, 0) ? -1 : (int64_t)s.st_size;
        if (deja && taille == tailles[i])
            continue;
        tailles[i] = taille;
        uint64_t t = horloge(CLOCK_MONOTONIC);
        size_t l = strlen(JOURNAUX[i]);
        entete('J', 16 + l);
        ecrire(&t, 8);
        ecrire(&taille, 8);
        ecrire(JOURNAUX[i], l);
    }
    deja = 1;
}

/* --- mise en route ------------------------------------------------------------------------- */

static pid_t chercher(const char *nom)
{
    DIR *d = opendir("/proc");
    pid_t trouve = 0;
    if (!d)
        mourir("/proc");
    for (struct dirent *e; !trouve && (e = readdir(d));) {
        char chemin[64], comm[64];
        if (!isdigit((unsigned char)e->d_name[0]))
            continue;
        snprintf(chemin, sizeof chemin, "/proc/%.20s/comm", e->d_name);
        int fd = open(chemin, O_RDONLY | O_CLOEXEC);
        if (fd < 0)
            continue;
        ssize_t n = read(fd, comm, sizeof comm - 1);
        close(fd);
        if (n <= 0)
            continue;
        comm[n] = 0;
        pid_t p = (pid_t)strtol(e->d_name, NULL, 10);
        if (p != getpid() && !strncmp(comm, nom, strlen(nom)))
            trouve = p;
    }
    closedir(d);
    return trouve;
}

static int ouvrir_perf(uint32_t *pile)
{
    struct perf_event_attr a;
    int fd;

    memset(&a, 0, sizeof a);
    a.size = sizeof a;
    a.type = PERF_TYPE_SOFTWARE;
    a.config = PERF_COUNT_SW_CPU_CLOCK;
    a.sample_period = PERIODE_NS;
    a.sample_type = PERF_SAMPLE_IP | PERF_SAMPLE_TID | PERF_SAMPLE_TIME |
                    PERF_SAMPLE_REGS_USER | PERF_SAMPLE_STACK_USER;
    a.sample_regs_user = MASQUE_REGS;
    a.disabled = 1;
    a.exclude_kernel = 1;
    a.exclude_hv = 1;
    a.use_clockid = 1;
    a.clockid = CLOCK_MONOTONIC;
    for (;;) {
        a.sample_stack_user = *pile;
        fd = (int)syscall(SYS_perf_event_open, &a, cible, -1, -1, PERF_FLAG_FD_CLOEXEC);
        if (fd >= 0 || errno != EINVAL || *pile <= 4096)
            break;
        *pile = (*pile / 2) & ~7u;
    }
    if (fd >= 0)
        return fd;
    int err = errno;
    fprintf(stderr, "Erreur : perf_event_open sur %d : %s\n", (int)cible, strerror(err));
    if (err == EACCES || err == EPERM)
        fprintf(stderr, "Le processus doit être au même utilisateur, et "
                        "/proc/sys/kernel/perf_event_paranoid valoir 2 au plus.\n");
    else if (err == ESRCH)
        fprintf(stderr, "Ce processus n'existe pas, ou plus.\n");
    exit(1);
}

static void projeter_anneau(int fd)
{
    size_t page = (size_t)sysconf(_SC_PAGESIZE);
    for (anneau_taille = 8u << 20; anneau_taille >= 128u << 10; anneau_taille /= 2) {
        void *p = mmap(NULL, page + anneau_taille, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (p != MAP_FAILED) {
            anneau = p;
            anneau_donnees = (uint8_t *)p + page;
            return;
        }
        if (errno != EPERM && errno != ENOMEM && errno != EINVAL)
            break;
    }
    mourir("projection de l'anneau perf (voir ulimit -l)");
}

static void usage(void)
{
    fprintf(stderr, "Usage : profil_linux [--pid N] [--pile OCTETS] <fichier de sortie> "
                    "<dossier Logs du jeu> [nom, défaut CivilizationVI]\n");
    exit(2);
}

static long nombre(const char *s)
{
    char *q;
    long v = s ? strtol(s, &q, 10) : 0;
    if (!s || *q || v <= 0 || v > INT32_MAX)
        usage();
    return v;
}

int main(int argc, char **argv)
{
    const char *libres[3] = {NULL, NULL, "CivilizationVI"};
    int nb_libres = 0;
    uint32_t pile = 32768;

    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--pid"))
            cible = (pid_t)nombre(argv[++i]);
        else if (!strcmp(argv[i], "--pile")) {
            long v = nombre(argv[++i]);
            pile = v > PILE_MAX ? PILE_MAX : (uint32_t)v & ~7u;
        } else if (argv[i][0] == '-' || nb_libres == 3)
            usage();
        else
            libres[nb_libres++] = argv[i];
    }
    if (nb_libres < 2 || !*libres[2] || pile < 8)
        usage();

    int dossier = open(libres[1], O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (dossier < 0)
        mourir(libres[1]);

    struct sigaction sa = {.sa_handler = sur_signal};
    sigaction(SIGINT, &sa, NULL);
    sigaction(SIGTERM, &sa, NULL);
    sigaction(SIGHUP, &sa, NULL);

    if (!cible) {
        printf("En attente d'un processus « %s… » (Ctrl+C pour abandonner).\n", libres[2]);
        fflush(stdout);
        while (!arret && !(cible = chercher(libres[2])))
            nanosleep(&(struct timespec){0, 100 * MS}, NULL);
        if (arret)
            return 1;
    }

    int fd = ouvrir_perf(&pile);
    projeter_anneau(fd);

    sortie = fopen(libres[0], "wbe");
    if (!sortie)
        mourir(libres[0]);
    setvbuf(sortie, NULL, _IOFBF, 1u << 20);

    uint32_t e32[4] = {(uint32_t)cible, PERIODE_NS, pile, 0};
    uint64_t masque = MASQUE_REGS;
    ecrire("PROFLNX1", 8);
    ecrire(e32, sizeof e32);
    ecrire(&masque, 8);

    uint64_t debut = horloge(CLOCK_MONOTONIC);
    uint64_t repere[3] = {debut, horloge(CLOCK_BOOTTIME), horloge(CLOCK_REALTIME)};
    uint32_t tics = (uint32_t)sysconf(_SC_CLK_TCK);
    entete('H', sizeof repere + 4);
    ecrire(repere, sizeof repere);
    ecrire(&tics, 4);

    relever_journaux(dossier);
    relire_maps();
    if (!nb_plages) {
        fprintf(stderr, "Erreur : /proc/%d/maps illisible ou vide.\n", (int)cible);
        return 1;
    }
    if (ioctl(fd, PERF_EVENT_IOC_ENABLE, 0))
        mourir("démarrage de l'échantillonnage");
    printf("Processus %d suivi (pile %u octets, anneau %llu Kio). Ctrl+C pour arrêter.\n",
           (int)cible, pile, (unsigned long long)anneau_taille >> 10);
    fflush(stdout);

    uint64_t prochains_threads = 0, prochains_journaux = 0;
    int vivant = 1;
    while (!arret && vivant) {
        struct pollfd pfd = {.fd = fd, .events = POLLIN};
        int r = poll(&pfd, 1, 4);
        if (r > 0 && (pfd.revents & (POLLHUP | POLLERR)))
            vivant = 0;
        vider_anneau();
        uint64_t t = horloge(CLOCK_MONOTONIC);
        if (t >= prochains_journaux) {
            relever_journaux(dossier);
            prochains_journaux = t + 20 * MS;
        }
        if (t >= prochains_threads) {
            if (!relever_threads())
                vivant = 0;
            prochains_threads = t + 100 * MS;
            vider_anneau();
        }
        if (t - derniere_maps >= 1000 * MS)
            relire_maps();
        if (r > 0 && vivant) /* anneau à moitié plein : ne pas tourner à vide pour autant */
            nanosleep(&(struct timespec){0, MS}, NULL);
    }
    ioctl(fd, PERF_EVENT_IOC_DISABLE, 0);
    vider_anneau();
    relever_journaux(dossier);

    uint64_t fin[3] = {horloge(CLOCK_MONOTONIC), nb_echantillons, nb_pertes};
    entete('F', sizeof fin);
    ecrire(fin, sizeof fin);
    if (fclose(sortie))
        mourir("écriture de la capture");

    printf("%s\n", arret ? "Arrêt demandé." : "Le processus suivi s'est terminé.");
    printf("%llu échantillons, %llu perdus, %.1f s, %.1f Mo : %s\n",
           (unsigned long long)nb_echantillons, (unsigned long long)nb_pertes,
           (double)(fin[0] - debut) / 1e9, (double)octets_ecrits / 1e6, libres[0]);
    if (nb_sans_registres)
        printf("%llu échantillons sans registres.\n", (unsigned long long)nb_sans_registres);
    return 0;
}

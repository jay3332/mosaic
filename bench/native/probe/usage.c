// Prints what the kernel knows of programs whose numbers are given, with all processes that belong to them, added up, as
// JSON: memory in bytes, processor time in milliseconds, how often they woke up, and the processes. It needs no permission.
//
// On macOS, memory is what Activity Monitor shows, and `highest` is its highest value so far. `wakeups` is how often the
// processor was woken up for them.
//
// On Linux, memory is what the processes use, where memory that several share is divided among them, and `own` leaves out
// files that are mapped into memory, such as code. `wakeups` has how often each thread waited for something, by its number:
// the system forgets it when a thread ends, so a sum could go down.
#ifdef __APPLE__

#include <dlfcn.h>
#include <libproc.h>
#include <mach/mach_time.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>

/// What a program started, and what the system started for it: the processes of WebKit belong to the page's program, but
/// their parent is launchd. The function that knows it is in no header.
static int processes_of(pid_t program, pid_t *found, int most) {
    pid_t (*responsible)(pid_t) = (pid_t (*)(pid_t))dlsym(RTLD_DEFAULT, "responsibility_get_pid_responsible_for_pid");
    static pid_t all[32768];
    int count = proc_listallpids(all, sizeof all), ours = 0;
    found[ours++] = program;
    for (bool more = true; more;) {
        more = false;
        for (int i = 0; i < count; i++) {
            struct proc_bsdshortinfo info;
            bool known = false, belongs = false;
            for (int j = 0; j < ours; j++) known = known || found[j] == all[i];
            if (known || ours == most || proc_pidinfo(all[i], PROC_PIDT_SHORTBSDINFO, 0, &info, sizeof info) != sizeof info) continue;
            for (int j = 0; j < ours; j++) belongs = belongs || (pid_t)info.pbsi_ppid == found[j];
            if (!belongs && !(responsible && responsible(all[i]) == program)) continue;
            found[ours++] = all[i];
            more = true;
        }
    }
    return ours;
}

int main(int count, char **programs) {
    mach_timebase_info_data_t base;
    mach_timebase_info(&base);
    uint64_t memory = 0, highest = 0, time = 0, wakeups = 0;
    const char *between = "{\"processes\":[";
    for (int i = 1; i < count; i++) {
        pid_t ids[256];
        int those = processes_of(atoi(programs[i]), ids, 256);
        for (int j = 0; j < those; j++) {
            struct rusage_info_v4 info;
            if (proc_pid_rusage(ids[j], RUSAGE_INFO_V4, (rusage_info_t *)&info)) {
                if (!j) return perror(programs[i]), 1;
                continue;
            }
            memory += info.ri_phys_footprint;
            highest += info.ri_lifetime_max_phys_footprint;
            time += info.ri_user_time + info.ri_system_time;
            wakeups += info.ri_pkg_idle_wkups + info.ri_interrupt_wkups;
            printf("%s%d", between, ids[j]);
            between = ",";
        }
    }
    printf("],\"memory\":%llu,\"highest\":%llu,\"cpu\":%.3f,\"wakeups\":%llu}\n", memory, highest, (double)time * base.numer / base.denom / 1e6, wakeups);
}

#else

#define _GNU_SOURCE
#include "processes.h"

/// Adds up the numbers behind a name in a file of /proc, such as "Pss:   1234 kB".
static long number(const char *path, const char *name) {
    char line[256];
    long sum = 0;
    size_t length = strlen(name);
    FILE *file = fopen(path, "r");
    while (file && fgets(line, sizeof line, file))
        if (!strncmp(line, name, length)) sum += atol(line + length);
    if (file) fclose(file);
    return sum;
}

int main(int count, char **programs) {
    long memory = 0, own = 0;
    double time = 0;
    const char *between = "{\"wakeups\":{";
    pid_t found[MOST_PROCESSES];
    int processes = 0;
    for (int i = 1; i < count; i++) {
        pid_t ids[MOST_PROCESSES];
        int those = processes_of(atoi(programs[i]), ids);
        if (!those) return fprintf(stderr, "There is no process %s\n", programs[i]), 1;
        time += processor_time_of(ids, those);
        for (int j = 0; j < those; j++) {
            if (processes < MOST_PROCESSES) found[processes++] = ids[j];
            char path[600];
            snprintf(path, sizeof path, "/proc/%d/smaps_rollup", ids[j]);
            memory += number(path, "Pss:");
            own += number(path, "Pss_Anon:") + number(path, "Pss_Shmem:");
            snprintf(path, sizeof path, "/proc/%d/task", ids[j]);
            DIR *threads = opendir(path);
            for (struct dirent *thread; threads && (thread = readdir(threads));) {
                if (thread->d_name[0] == '.') continue;
                snprintf(path, sizeof path, "/proc/%d/task/%s/status", ids[j], thread->d_name);
                printf("%s\"%s\":%ld", between, thread->d_name, number(path, "voluntary_ctxt_switches:"));
                between = ",";
            }
            if (threads) closedir(threads);
        }
    }
    printf("},\"processes\":[");
    for (int i = 0; i < processes; i++) printf("%s%d", i ? "," : "", found[i]);
    printf("],\"memory\":%ld,\"own\":%ld,\"cpu\":%.3f}\n", memory * 1024, own * 1024, time);
}

#endif

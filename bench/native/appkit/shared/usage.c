// Prints what the kernel knows of the processes whose numbers are given, added up, as JSON: memory in bytes the way
// Activity Monitor shows it, its highest value so far, and processor time in milliseconds.
#include <libproc.h>
#include <mach/mach_time.h>
#include <stdio.h>
#include <stdlib.h>

int main(int count, char **pids) {
    mach_timebase_info_data_t base;
    mach_timebase_info(&base);
    uint64_t memory = 0, highest = 0, time = 0, wakeups = 0;
    for (int i = 1; i < count; i++) {
        struct rusage_info_v4 info;
        if (proc_pid_rusage(atoi(pids[i]), RUSAGE_INFO_V4, (rusage_info_t *)&info)) return perror(pids[i]), 1;
        memory += info.ri_phys_footprint;
        highest += info.ri_lifetime_max_phys_footprint;
        time += info.ri_user_time + info.ri_system_time;
        wakeups += info.ri_pkg_idle_wkups + info.ri_interrupt_wkups;
    }
    printf("{\"memory\":%llu,\"highest\":%llu,\"cpu\":%.3f,\"wakeups\":%llu}\n", memory, highest, (double)time * base.numer / base.denom / 1e6, wakeups);
}

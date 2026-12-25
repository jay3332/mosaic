#!/usr/bin/env python3
"""Runs a command with only a part of a computer that belongs to others, too.

    python3 ci/share.py [--cpu 40] [--gpu 33] [--memory 12] [--report <file>] -- cargo test -p mosaic_gpu

- Processor: the command and everything that it starts may only run on that many percent of the logical processors,
  with a low priority. The system enforces this. Several commands of this kind share the same processors, so together
  they don't use more either.
- NVIDIA card: once a second, `nvidia-smi pmon` says how busy each process keeps the card. When all commands of this
  kind together kept it busier than allowed, on average over the last 30 seconds, they are stopped until they are below
  it again. A graphics card can't be divided from outside, so a single piece of work may take the whole card for the
  time that it lasts: keep pieces short.
- Memory: when all commands of this kind together have more than so many GB, the largest one is ended.

At the end it says what was used. Needs Linux and Python 3.8, and nothing else.
"""

import argparse
import collections
import glob
import json
import os
import signal
import subprocess
import sys
import time

WINDOW = 30  # seconds
MARK = "MOSAIC_SHARE"  # in the environment of everything that runs with this program


def processors(percent):
    """Those that may be used: always the same, both threads of a core together, as many as fit."""
    allowed = sorted(os.sched_getaffinity(0))
    cores = collections.OrderedDict()
    for cpu in allowed:
        try:
            with open(f"/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list") as file:
                core = file.read().strip()
        except OSError:
            core = str(cpu)
        cores.setdefault(core, []).append(cpu)
    most = max(1, int(os.cpu_count() * percent / 100))
    chosen = []
    # From the end, since others are more often put on the first ones.
    for threads in reversed(cores.values()):
        if len(chosen) + len(threads) <= most:
            chosen += threads
    return sorted(chosen or allowed[-1:])


def marked():
    """All processes of this kind, of every command that runs now."""
    every, found = {}, set()
    for path in glob.glob("/proc/[0-9]*"):
        pid = int(path.split("/")[2])
        try:
            with open(path + "/stat") as stat:
                fields = stat.read().rsplit(")", 1)[1].split()
            every[pid] = {"parent": int(fields[1]), "session": int(fields[3]), "pages": int(fields[21])}
            with open(path + "/environ", "rb") as file:
                if MARK.encode() + b"=" in file.read():
                    found.add(pid)
        except (OSError, ValueError, IndexError):
            pass
    # Browsers write the names of their processes over the environment, so the mark is gone there. But every command has a
    # session of its own, and what leaves it still has a parent.
    sessions = {every[pid]["session"] for pid in found}
    found |= {pid for pid, one in every.items() if one["session"] in sessions}
    more = found
    while more:
        more = {pid for pid, one in every.items() if one["parent"] in more} - found
        found |= more
    return {pid: every[pid] for pid in found}


def opens_card(pid):
    """Whether a program, or one that it has started, has an NVIDIA card open."""
    every = [pid]
    for one in every:
        try:
            with open(f"/proc/{one}/maps") as file:
                if "/dev/nvidia" in file.read():
                    return True
            for path in glob.glob(f"/proc/{one}/task/*/children"):
                with open(path) as file:
                    every += [int(child) for child in file.read().split()]
        except OSError:
            pass
    return False


def busy(pids):
    """Percent of the card that these processes keep busy now, all cards added up. None without an NVIDIA card."""
    try:
        said = subprocess.run(
            ["nvidia-smi", "pmon", "-c", "1", "-s", "u"], capture_output=True, text=True, timeout=10
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if said.returncode != 0:
        return None
    total = 0
    for line in said.stdout.splitlines():
        parts = line.split()
        if len(parts) > 3 and parts[1].isdigit() and int(parts[1]) in pids and parts[3].isdigit():
            total += int(parts[3])
    return total


def main():
    cut = sys.argv.index("--") if "--" in sys.argv else len(sys.argv)
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cpu", type=float, default=40, help="percent of all logical processors")
    parser.add_argument("--gpu", type=float, default=33, help="percent of the card, on average over 30 seconds")
    parser.add_argument("--memory", type=float, default=12, help="GB for all commands of this kind together")
    parser.add_argument("--report", help="add a line of JSON about the use to this file")
    options = parser.parse_args(sys.argv[1:cut])
    command = sys.argv[cut + 1:]
    if not command:
        parser.error("no command after `--`")

    cpus = processors(options.cpu)
    os.sched_setaffinity(0, cpus)
    os.nice(max(0, 10 - os.nice(0)))
    environment = dict(os.environ, **{MARK: "1"})
    environment.setdefault("CARGO_BUILD_JOBS", str(len(cpus)))
    began = time.time()
    child = subprocess.Popen(command, env=environment, start_new_session=True)

    def tell(signal_number):
        """A signal for the command and all that it started, also in groups of their own."""
        own = {pid: one for pid, one in marked().items() if one["session"] == child.pid or descends(pid, child.pid)}
        for pid in own:
            try:
                os.kill(pid, signal_number)
            except OSError:
                pass

    def end(*_):
        tell(signal.SIGCONT)
        tell(signal.SIGTERM)
        sys.exit(130)

    signal.signal(signal.SIGINT, end)
    signal.signal(signal.SIGTERM, end)

    # Most commands are over in a moment and never open the card, so there is nothing to look at.
    while time.time() - began < 1 and child.poll() is None and not opens_card(child.pid):
        time.sleep(0.02)

    seen = collections.deque()
    is_stopped, stopped_for, highest, total, looks, most_memory = False, 0.0, 0.0, 0.0, 0, 0.0
    page = os.sysconf("SC_PAGE_SIZE")
    failure, last_look = None, time.time()
    while child.poll() is None:
        turn = time.time()
        all_marked = marked()
        sizes = collections.Counter()
        for pid, one in all_marked.items():
            is_own = one["session"] == child.pid or descends(pid, child.pid)
            sizes[child.pid if is_own else one["session"]] += one["pages"] * page / 1e9
        memory, together = sizes[child.pid], sum(sizes.values())
        most_memory = max(most_memory, memory)
        if together > options.memory and memory >= max(sizes.values()):
            failure = f"ended: it took {memory:.1f} GB of memory, all together {together:.1f}, and {options.memory:g} are allowed"
            tell(signal.SIGCONT)
            tell(signal.SIGTERM)
            time.sleep(3)
            tell(signal.SIGKILL)
            break
        used = busy(all_marked)
        if used is not None:
            # What was seen holds since the last look. What lies before the first one counts as idle.
            now = time.time()
            seen.append((now, used * min(now - last_look, WINDOW)))
            last_look = now
            while seen[0][0] < now - WINDOW:
                seen.popleft()
            average = sum(part for _, part in seen) / WINDOW
            highest, total, looks = max(highest, average), total + used, looks + 1
            # Stops a little early: what is on its way still runs.
            if not is_stopped and average > options.gpu * 0.7:
                is_stopped = True
                tell(signal.SIGSTOP)
            elif is_stopped and average < options.gpu * 0.5:
                is_stopped = False
                tell(signal.SIGCONT)
        try:
            child.wait(max(0.0, 1 - (time.time() - turn)))
        except subprocess.TimeoutExpired:
            pass
        if is_stopped:
            stopped_for += time.time() - turn
    status = child.wait()
    said = {
        "command": " ".join(command)[:200],
        "seconds": round(time.time() - began, 1),
        "processors": len(cpus),
        "card_percent": round(total / looks, 1) if looks else None,
        "card_percent_highest_30s": round(highest, 1) if looks else None,
        "paused_seconds": round(stopped_for),
        "memory_gb": round(most_memory, 1),
        "status": status,
    }
    card = f"{said['card_percent']}% of the card, at most {said['card_percent_highest_30s']}% in 30 s" if looks else "the card wasn't used"
    print(
        f"share: {said['seconds']} s on {len(cpus)} of {os.cpu_count()} processors; {card}; "
        f"paused for {said['paused_seconds']} s; {said['memory_gb']} GB",
        file=sys.stderr,
    )
    if failure:
        print(f"share: {failure}", file=sys.stderr)
    if options.report:
        with open(options.report, "a") as file:
            file.write(json.dumps(said) + "\n")
    sys.exit(1 if failure else status if status >= 0 else 128 - status)


def descends(pid, ancestor):
    """Whether a process was started by another one, directly or not."""
    for _ in range(64):
        if pid == ancestor:
            return True
        if pid <= 1:
            return False
        try:
            with open(f"/proc/{pid}/stat") as file:
                pid = int(file.read().rsplit(")", 1)[1].split()[1])
        except (OSError, ValueError, IndexError):
            return False
    return False


if __name__ == "__main__":
    main()

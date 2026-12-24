// Starts a program on an X display, gives it real input, and watches from outside when its window has a new picture.
//
//   x11 <program> [arguments]
//
// It writes one line of JSON when the window has settled after the start, and one for each command that it reads from
// its input, until `close`. README.md lists the commands. mac.swift does the same on macOS.
//
// When the window has a new picture comes from the Damage extension: that is how a compositor hears of it, so it works
// for every toolkit, and none of them has to do anything for it. Input comes from the XTEST extension, so for the
// program it is the same as that of a mouse and a keyboard.
#define _GNU_SOURCE
#include <X11/Xatom.h>
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/extensions/XRes.h>
#include <X11/extensions/XShm.h>
#include <X11/extensions/XTest.h>
#include <X11/extensions/Xdamage.h>
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <poll.h>
#include <png.h>
#include <signal.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ipc.h>
#include <sys/shm.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

// What every program shows in its window, without borders, shadows and a title bar that some draw themselves.
enum { WIDTH = 800, HEIGHT = 600 };
// Two pictures are the same if fewer pixels than this differ: a blinking caret doesn't count.
enum { CARET = 100, MOST_PROCESSES = 256, MOST_PICTURES = 400, MOST_FRAMES = 100000 };
// Everything that is drawn within this time after the last drawing belongs to the same frame.
static const double SAME_FRAME = 0.002;

typedef struct { int x, y, w, h; } Box;
typedef unsigned Pixels[HEIGHT][WIDTH];
typedef struct { double time; Pixels *pixels; } Picture;

static Display *display;
static Window root, window;
static Damage damage;
static int damage_event;
static XImage *image;
static XShmSegmentInfo segment;
static int width, height, left, top; // the window, and where in it the 800 × 600 points are
static Box look;                     // the part of those that counts
static Pixels last;                  // the last picture that was different there
static pid_t program;
static double frames[MOST_FRAMES];
static int frame_count;
static bool drawn; // since the last picture was taken

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}

static void stop_program(void);

static void fail(const char *format, ...) {
    va_list list;
    va_start(list, format);
    printf("{\"error\": \"");
    vprintf(format, list);
    printf("\"}\n");
    fflush(stdout);
    va_end(list);
    stop_program();
    exit(1);
}

// Windows can go away at any time. What was asked about them then fails, and that is all right.
static int ignore(Display *d, XErrorEvent *e) {
    (void)d;
    (void)e;
    return 0;
}

// ---- The processes of the program

/// All processes that belong to the program: what it started, and what is in its session.
static int processes(pid_t *found) {
    static struct { pid_t id, parent, session; bool ours; } all[32768];
    int count = 0, ours = 0;
    DIR *dir = opendir("/proc");
    for (struct dirent *entry; (entry = readdir(dir));) {
        if (!isdigit((unsigned char)entry->d_name[0]) || count == 32768) continue;
        char path[300], line[1024];
        snprintf(path, sizeof path, "/proc/%s/stat", entry->d_name);
        FILE *file = fopen(path, "r");
        if (!file) continue;
        size_t length = fread(line, 1, sizeof line - 1, file);
        fclose(file);
        line[length] = 0;
        // The name is in parentheses and may contain anything, so read on after the last one.
        char *rest = strrchr(line, ')'), state;
        int parent, group, session;
        if (!rest || sscanf(rest + 1, " %c %d %d %d", &state, &parent, &group, &session) != 4 || state == 'Z') continue;
        all[count].id = atoi(entry->d_name);
        all[count].parent = parent;
        all[count].session = session;
        all[count].ours = all[count].id == program || session == program;
        count++;
    }
    closedir(dir);
    for (bool more = true; more;) {
        more = false;
        for (int i = 0; i < count; i++)
            for (int j = 0; !all[i].ours && j < count; j++)
                if (all[j].ours && all[i].parent == all[j].id) more = all[i].ours = true;
    }
    for (int i = 0; i < count && ours < MOST_PROCESSES; i++)
        if (all[i].ours) found[ours++] = all[i].id;
    return ours;
}

static void stop_program(void) {
    if (program <= 0) return;
    pid_t ids[MOST_PROCESSES];
    int count = processes(ids);
    for (int i = 0; i < count; i++) kill(ids[i], SIGKILL);
    waitpid(program, NULL, 0);
    program = 0;
}

/// The program has a session of its own, so it would go on if somebody stops this one.
static void interrupted(int signal) {
    (void)signal;
    if (program > 0) kill(-program, SIGKILL);
    _exit(1);
}

/// Milliseconds of processor time that all threads of all its processes have used until now.
static double processor_time(void) {
    pid_t ids[MOST_PROCESSES];
    int count = processes(ids);
    double sum = 0;
    for (int i = 0; i < count; i++) {
        clockid_t clock;
        struct timespec t;
        if (!clock_getcpuclockid(ids[i], &clock) && !clock_gettime(clock, &t)) sum += t.tv_sec * 1e3 + t.tv_nsec / 1e6;
    }
    return sum;
}

/// Kilobytes of memory. Pages that several processes share count once.
static void memory(double *all, double *without_files) {
    pid_t ids[MOST_PROCESSES];
    int count = processes(ids);
    *all = *without_files = 0;
    for (int i = 0; i < count; i++) {
        char path[64], line[256];
        snprintf(path, sizeof path, "/proc/%d/smaps_rollup", ids[i]);
        FILE *file = fopen(path, "r");
        if (!file) continue;
        while (fgets(line, sizeof line, file)) {
            long value;
            if (sscanf(line, "Pss: %ld", &value) == 1) *all += value;
            if (sscanf(line, "Pss_Anon: %ld", &value) == 1 || sscanf(line, "Pss_Shmem: %ld", &value) == 1) *without_files += value;
        }
        fclose(file);
    }
}

// ---- The window

static void *property(Window of, const char *name, Atom type, unsigned long *count) {
    Atom actual;
    int format;
    unsigned long left;
    unsigned char *data = NULL;
    *count = 0;
    if (XGetWindowProperty(display, of, XInternAtom(display, name, False), 0, 4096, False, type, &actual, &format, count, &left, &data) != Success)
        return NULL;
    return data;
}

static pid_t owner(Window of) {
    XResClientIdSpec wanted = { of, XRES_CLIENT_ID_PID_MASK };
    XResClientIdValue *values = NULL;
    long count = 0;
    pid_t id = -1;
    if (XResQueryClientIds(display, 1, &wanted, &count, &values) == Success)
        for (long i = 0; i < count; i++)
            if (XResGetClientIdType(&values[i]) == XRES_CLIENT_ID_PID) id = XResGetClientPid(&values[i]);
    if (values) XResClientIdsDestroy(count, values);
    return id;
}

static bool is_ours(Window w) {
    XWindowAttributes a;
    if (!XGetWindowAttributes(display, w, &a) || a.map_state != IsViewable || a.override_redirect || a.width < 200 || a.height < 200) return false;
    pid_t ids[MOST_PROCESSES], id = owner(w);
    int count = processes(ids);
    for (int i = 0; i < count; i++)
        if (ids[i] == id) return true;
    return false;
}

/// The window of the program, if it is on the screen. A window manager puts windows into others and lists them.
static Window find_window(void) {
    unsigned long count;
    Window *list = property(root, "_NET_CLIENT_LIST", XA_WINDOW, &count), found = 0;
    for (unsigned long i = 0; list && i < count && !found; i++)
        if (is_ours(list[i])) found = list[i];
    if (list) XFree(list);
    if (found) return found;
    Window a, b, *children = NULL;
    unsigned many = 0;
    if (!XQueryTree(display, root, &a, &b, &children, &many)) return 0;
    for (unsigned i = 0; i < many && !found; i++)
        if (is_ours(children[i])) found = children[i];
    if (children) XFree(children);
    return found;
}

/// Makes room for pictures of the size that the window has now.
static void measure_window(void) {
    XWindowAttributes a;
    if (!XGetWindowAttributes(display, window, &a)) fail("the window is gone");
    // GTK draws shadows around its windows, and says how wide they are. A title bar is above.
    unsigned long count;
    long *shadow = property(window, "_GTK_FRAME_EXTENTS", XA_CARDINAL, &count);
    left = count == 4 ? shadow[0] : 0;
    top = a.height - HEIGHT - (count == 4 ? shadow[3] : 0);
    if (top < 0) top = 0;
    if (shadow) XFree(shadow);
    if (image && a.width == width && a.height == height) return;
    if (image) {
        XShmDetach(display, &segment);
        XSync(display, False);
        image->data = NULL;
        XDestroyImage(image);
        shmdt(segment.shmaddr);
        shmctl(segment.shmid, IPC_RMID, NULL);
    }
    width = a.width, height = a.height;
    image = XShmCreateImage(display, a.visual, a.depth, ZPixmap, NULL, &segment, width, height);
    if (!image || image->bits_per_pixel != 32) fail("the display has %d bits for a pixel instead of 32", image ? image->bits_per_pixel : 0);
    segment.shmid = shmget(IPC_PRIVATE, (size_t)image->bytes_per_line * height, IPC_CREAT | 0600);
    segment.shmaddr = image->data = shmat(segment.shmid, NULL, 0);
    segment.readOnly = False;
    XShmAttach(display, &segment);
    XSync(display, False);
}

static bool take_picture(void) {
    measure_window();
    drawn = false;
    return XShmGetImage(display, window, image, 0, 0, AllPlanes);
}

static unsigned pixel(int x, int y) {
    x += left, y += top;
    return x < width && y < height ? ((unsigned *)(image->data + (size_t)y * image->bytes_per_line))[x] & 0xffffff : 0;
}

/// How many pixels in the part that counts are different in another picture, at most `most`.
static int difference(Pixels other, int most) {
    int count = 0;
    for (int y = look.y; y < look.y + look.h; y++)
        for (int x = look.x; x < look.x + look.w && count < most; x++) count += pixel(x, y) != other[y][x];
    return count;
}

static void keep(Pixels to) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++) to[y][x] = pixel(x, y);
}

static bool is_blank(Pixels pixels) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++)
            if (pixels[y][x] != pixels[0][0]) return false;
    return true;
}

/// Reads what the display sent until the time `until`, or until something was drawn.
static void listen(double until, bool until_drawn) {
    for (;;) {
        while (XPending(display)) {
            XEvent e;
            XNextEvent(display, &e);
            if (e.type != damage_event + XDamageNotify) continue;
            double time = now();
            XRectangle a = ((XDamageNotifyEvent *)&e)->area;
            a.x -= left, a.y -= top;
            if (a.x >= look.x + look.w || a.y >= look.y + look.h || a.x + a.width <= look.x || a.y + a.height <= look.y) continue;
            drawn = true;
            if (frame_count && time - frames[frame_count - 1] < SAME_FRAME) frames[frame_count - 1] = time;
            else if (frame_count < MOST_FRAMES) frames[frame_count++] = time;
        }
        double left = until - now();
        if (left <= 0 || (until_drawn && drawn)) return;
        struct pollfd wait = { ConnectionNumber(display), POLLIN, 0 };
        struct timespec t = { (time_t)left, (long)((left - (time_t)left) * 1e9) };
        XFlush(display);
        ppoll(&wait, 1, &t, NULL);
    }
}

typedef struct { double first, last; int changes; } Changes;

/// Waits until the part of the window that counts has not changed for `quiet` seconds.
static Changes settle(double begin, double quiet) {
    Changes c = { 0, 0, 0 };
    double since = begin;
    while (now() - since < quiet) {
        listen(since + quiet, true);
        if (!drawn) continue;
        double time = frames[frame_count - 1];
        if (!take_picture() || !difference(last, 1)) continue;
        keep(last);
        if (!c.changes++) c.first = time;
        c.last = since = time;
        if (time - begin > 20) fail("the window has not come to rest for 20 seconds");
    }
    return c;
}

/// How far the picture has moved up from `before` to now: the distance at which both are most alike.
static int shift(Pixels before) {
    // The scroll bar at the right moves in another way.
    int right = look.x + look.w - 40, best = 0;
    double least = 1e300;
    for (int by = -look.h + 64; by <= look.h - 64; by++) {
        double sum = 0;
        long count = 0;
        for (int y = look.y + (by < 0 ? -by : 0); y < look.y + look.h - (by > 0 ? by : 0); y++)
            for (int x = look.x; x < right; x += 3, count++) sum += abs((int)(pixel(x, y) >> 8 & 255) - (int)(before[y + by][x] >> 8 & 255));
        if (count && sum / count < least) least = sum / count, best = by;
    }
    return best;
}

// ---- Input

static void key(KeySym symbol) {
    KeyCode code = XKeysymToKeycode(display, symbol);
    if (!code) fail("the keyboard has no key %s", XKeysymToString(symbol));
    XTestFakeKeyEvent(display, code, True, CurrentTime);
    XTestFakeKeyEvent(display, code, False, CurrentTime);
    XFlush(display);
}

static void button(unsigned which) {
    XTestFakeButtonEvent(display, which, True, CurrentTime);
    XTestFakeButtonEvent(display, which, False, CurrentTime);
    XFlush(display);
}

/// Gives the window the keyboard: through the window manager if there is one.
static void activate(void) {
    unsigned long count;
    void *manager = property(root, "_NET_SUPPORTING_WM_CHECK", XA_WINDOW, &count);
    if (manager) {
        XFree(manager);
        XEvent e = { .xclient = { .type = ClientMessage, .window = window, .message_type = XInternAtom(display, "_NET_ACTIVE_WINDOW", False), .format = 32, .data.l = { 2, CurrentTime } } };
        XSendEvent(display, root, False, SubstructureRedirectMask | SubstructureNotifyMask, &e);
    } else XSetInputFocus(display, window, RevertToParent, CurrentTime);
    XFlush(display);
}

static void move(int x, int y) {
    Window child;
    int window_x, window_y;
    XTranslateCoordinates(display, window, root, 0, 0, &window_x, &window_y, &child);
    XTestFakeMotionEvent(display, -1, window_x + left + x, window_y + top + y, CurrentTime);
    XFlush(display);
}

// ---- What the commands do

static void start(char **command) {
    double begin = now();
    program = fork();
    if (!program) {
        // Its own session, so that all of its processes can be found again. What it says goes to the errors of this program.
        setsid();
        for (int i = 0; i < 3; i++) signal((int[]){ SIGHUP, SIGINT, SIGTERM }[i], SIG_DFL);
        close(ConnectionNumber(display));
        dup2(2, 1);
        execvp(command[0], command);
        fprintf(stderr, "%s: %s\n", command[0], strerror(errno));
        _exit(127);
    }
    while (!(window = find_window())) {
        int status;
        if (waitpid(program, &status, WNOHANG) == program) {
            program = 0;
            fail("the program ended before it had a window");
        }
        if (now() - begin > 60) fail("the program has no window after 60 seconds");
        struct pollfd wait = { ConnectionNumber(display), POLLIN, 0 };
        if (!XPending(display)) poll(&wait, 1, 5);
        while (XPending(display)) {
            XEvent e;
            XNextEvent(display, &e);
        }
    }
    damage = XDamageCreate(display, window, XDamageReportRawRectangles);
    activate();
    look = (Box){ 0, 0, WIDTH, HEIGHT };
    static Picture pictures[MOST_PICTURES];
    int count = 0;
    double since = now(), found = since;
    // The first picture may have been there before the window was found, so look at it at once.
    drawn = true;
    frames[frame_count++] = since;
    while (now() - since < 1 || (count && is_blank(*pictures[count - 1].pixels) && now() - begin < 60)) {
        if (!drawn) listen(now() + 0.1, true);
        if (!drawn) continue;
        double time = frames[frame_count - 1];
        if (!take_picture() || (count && !difference(last, 1)) || count == MOST_PICTURES) continue;
        keep(last);
        // A caret that blinks must not keep this waiting.
        if (!count || difference(*pictures[count - 1].pixels, CARET) == CARET) since = time;
        pictures[count] = (Picture){ time, malloc(sizeof(Pixels)) };
        memcpy(pictures[count++].pixels, last, sizeof last);
    }
    if (!count) fail("no picture of the window could be taken");
    int first = 0, complete = count - 1;
    while (first < count - 1 && is_blank(*pictures[first].pixels)) first++;
    while (complete > 0 && difference(*pictures[complete - 1].pixels, CARET) < CARET) complete--;
    printf("{\"window\": %.3f, \"first\": %.3f, \"complete\": %.3f, \"pictures\": %d, \"width\": %d, \"height\": %d}\n", (found - begin) * 1e3,
           (pictures[first].time - begin) * 1e3, (pictures[complete].time - begin) * 1e3, count, width, height);
    for (int i = 0; i < count; i++) free(pictures[i].pixels);
}

static void print_changes(double begin, Changes c, double used) {
    if (c.changes) printf("{\"first\": %.3f, \"last\": %.3f, ", (c.first - begin) * 1e3, (c.last - begin) * 1e3);
    else printf("{\"first\": null, \"last\": null, ");
    printf("\"changes\": %d, \"processor\": %.3f", c.changes, used);
}

/// Sends notches of a wheel at an even rate, and waits until the window has come to rest.
static void scroll(double seconds, double rate) {
    double used = processor_time(), begin = now();
    frame_count = 0;
    int count = (int)(seconds * rate);
    for (int i = 0; i < count; i++) {
        listen(begin + i / rate, false);
        button(5);
    }
    double end = now();
    while (now() - (frame_count ? frames[frame_count - 1] : end) < 0.3 && now() - end < 20) listen(now() + 0.3, false);
    printf("{\"notches\": %d, \"processor\": %.3f, \"duration\": %.3f, \"frames\": [", count, processor_time() - used, (end - begin) * 1e3);
    for (int i = 0; i < frame_count; i++) printf(i ? ", %.3f" : "%.3f", (frames[i] - begin) * 1e3);
    printf("]}\n");
    if (take_picture()) keep(last);
}

static void idle(double seconds) {
    double used = processor_time(), begin = now();
    frame_count = 0;
    listen(begin + seconds, false);
    printf("{\"processor\": %.3f, \"duration\": %.3f, \"frames\": %d}\n", processor_time() - used, (now() - begin) * 1e3, frame_count);
}

static void usage(void) {
    double all, without_files;
    memory(&all, &without_files);
    pid_t ids[MOST_PROCESSES];
    int count = processes(ids);
    printf("{\"memory\": %.0f, \"withoutFiles\": %.0f, \"processor\": %.3f, \"processes\": [", all * 1024, without_files * 1024, processor_time());
    for (int i = 0; i < count; i++) printf(i ? ", %d" : "%d", ids[i]);
    printf("]}\n");
}

static void save(const char *path) {
    if (!take_picture()) fail("no picture of the window could be taken");
    static unsigned char bytes[WIDTH * HEIGHT * 3];
    unsigned char *to = bytes;
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++) {
            unsigned p = pixel(x, y);
            *to++ = p >> 16, *to++ = p >> 8, *to++ = p;
        }
    png_image file = { .version = PNG_IMAGE_VERSION, .width = WIDTH, .height = HEIGHT, .format = PNG_FORMAT_RGB };
    if (!png_image_write_to_file(&file, path, 0, bytes, 0, NULL)) fail("%s can't be written", path);
    printf("{\"picture\": true}\n");
}

/// Closes the window as a person would, and stops what is still there after two seconds.
static void finish(void) {
    XEvent e = { .xclient = { .type = ClientMessage, .window = window, .message_type = XInternAtom(display, "WM_PROTOCOLS", False), .format = 32, .data.l = { XInternAtom(display, "WM_DELETE_WINDOW", False), CurrentTime } } };
    XSendEvent(display, window, False, NoEventMask, &e);
    XFlush(display);
    pid_t ids[MOST_PROCESSES];
    int count = processes(ids);
    bool alive = true;
    for (int i = 0; i < 40 && alive; i++) {
        usleep(50000);
        waitpid(program, NULL, WNOHANG);
        alive = false;
        for (int j = 0; j < count; j++) alive = alive || !kill(ids[j], 0);
    }
    for (int j = 0; j < count; j++) kill(ids[j], SIGKILL);
    program = 0;
    printf("{\"closed\": %s}\n", alive ? "false" : "true");
}

int main(int count, char **arguments) {
    if (count < 2) return fprintf(stderr, "x11 <program> [arguments]\n"), 2;
    if (!(display = XOpenDisplay(NULL))) fail("there is no X display");
    XSetErrorHandler(ignore);
    for (int i = 0; i < 3; i++) signal((int[]){ SIGHUP, SIGINT, SIGTERM }[i], interrupted);
    root = DefaultRootWindow(display);
    int ignored, major = 1, minor = 1;
    if (!XDamageQueryExtension(display, &damage_event, &ignored) || !XDamageQueryVersion(display, &major, &minor)) fail("the display has no Damage extension");
    if (!XTestQueryExtension(display, &ignored, &ignored, &ignored, &ignored)) fail("the display has no XTEST extension");
    if (!XShmQueryExtension(display)) fail("the display has no MIT-SHM extension");
    major = 1, minor = 2;
    if (!XResQueryVersion(display, &major, &minor)) fail("the display has no X-Resource extension");
    XSelectInput(display, root, SubstructureNotifyMask | PropertyChangeMask);
    XSync(display, False);
    start(arguments + 1);
    fflush(stdout);

    char line[4096], text[4096];
    while (program && fgets(line, sizeof line, stdin)) {
        line[strcspn(line, "\n")] = 0;
        int x, y, w, h, notches;
        double seconds, rate, used = processor_time(), begin = now();
        frame_count = 0;
        // What was drawn since the last command doesn't belong to this one.
        listen(begin, false);
        frame_count = 0;
        drawn = false;
        if (sscanf(line, "look %d %d %d %d", &x, &y, &w, &h) == 4) {
            look = (Box){ x, y, w, h };
            if (take_picture()) keep(last);
            printf("{\"look\": true}\n");
        } else if (sscanf(line, "move %d %d", &x, &y) == 2) {
            move(x, y);
            print_changes(begin, settle(begin, 0.3), processor_time() - used);
            printf("}\n");
        } else if (!strcmp(line, "click")) {
            begin = now();
            button(1);
            Changes c = settle(begin, 0.3);
            print_changes(begin, c, processor_time() - used);
            printf("}\n");
        } else if (sscanf(line, "key %s", text) == 1) {
            KeySym symbol = XStringToKeysym(text);
            begin = now();
            key(symbol);
            Changes c = settle(begin, 0.3);
            print_changes(begin, c, processor_time() - used);
            printf("}\n");
        } else if (!strncmp(line, "type ", 5)) {
            for (char *c = line + 5; *c; c++) {
                key((KeySym)(unsigned char)*c);
                listen(now() + 0.02, false);
            }
            Changes c = settle(begin, 0.3);
            print_changes(begin, c, processor_time() - used);
            printf("}\n");
        } else if (sscanf(line, "wheel %d", &notches) == 1) {
            static Pixels before;
            memcpy(before, last, sizeof last);
            begin = now();
            for (int i = 0; i < abs(notches); i++) button(notches > 0 ? 5 : 4);
            Changes c = settle(begin, 0.3);
            print_changes(begin, c, processor_time() - used);
            printf(", \"distance\": %d}\n", take_picture() ? shift(before) : 0);
        } else if (sscanf(line, "scroll %lf %lf", &seconds, &rate) == 2) scroll(seconds, rate);
        else if (sscanf(line, "idle %lf", &seconds) == 1) idle(seconds);
        else if (!strcmp(line, "usage")) usage();
        else if (sscanf(line, "picture %4095[^\n]", text) == 1) save(text);
        else if (!strcmp(line, "close")) finish();
        else fail("%s isn't a command", line);
        fflush(stdout);
    }
    stop_program();
    return 0;
}

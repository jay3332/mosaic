// Starts a program on an X display, gives it real input, and watches from outside when its window has a new picture.
// The program doesn't know of it. BENCH in the environment says what is done:
//
// BENCH=start   prints when the first complete picture was there, and ends
// BENCH=idle    the same, and goes on with steps
// BENCH=scroll  scrolls the list for 600 frames, 100 points each, prints their times, and goes on with steps
// BENCH=type    types into the filter, prints the times per key, and ends
// BENCH=steps   does what comes in as JSON, one line each, and answers in the same way. Ends with its input
//
// Every line that it prints is `bench ` and an object in JSON. Times are in milliseconds. mac.swift does the same on
// macOS, and what apps/appkit/shared/probe.m links into programs with AppKit and SwiftUI has the same form.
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
#include <errno.h>
#include <poll.h>
#include <png.h>
#include <signal.h>
#include <stdarg.h>
#include <sys/ipc.h>
#include <sys/shm.h>
#include <sys/wait.h>
#include <unistd.h>

#include "processes.h"

// What every program shows in its window, without borders, shadows and a title bar that some draw themselves.
enum { WIDTH = 800, HEIGHT = 600 };
// Two pictures are the same if fewer pixels than this differ: a blinking caret doesn't count.
enum { CARET = 100, MOST_PICTURES = 400, MOST_FRAMES = 100000 };
// Everything that is drawn within this time after the last drawing belongs to the same frame.
static const double SAME_FRAME = 0.002;
// The input that is the same for every program.
enum { SCROLL_FRAMES = 600, POINTS = 100, REFRESH = 60, KEYS = 10, NOTCHES = 6 };
static const char *const TEXT = "red chair";

typedef struct { int x, y, w, h; } Box;
typedef unsigned Pixels[HEIGHT][WIDTH];
// Where the filter is in the program with the rows, and the list, without its right side, where scroll bars fade in and out.
static const Box FIELD = { 300, 33, 0, 0 }, LIST = { 0, 96, 700, 504 };
typedef struct { double time, processor; Pixels *pixels; } Picture;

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
    printf("bench {\"event\": \"error\", \"text\": \"");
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

static int processes(pid_t *found) {
    return processes_of(program, found);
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
    return processor_time_of(ids, processes(ids));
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
    KeyCode shift = symbol >= XK_A && symbol <= XK_Z ? XKeysymToKeycode(display, XK_Shift_L) : 0;
    if (shift) XTestFakeKeyEvent(display, shift, True, CurrentTime);
    XTestFakeKeyEvent(display, code, True, CurrentTime);
    XTestFakeKeyEvent(display, code, False, CurrentTime);
    if (shift) XTestFakeKeyEvent(display, shift, False, CurrentTime);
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

// ---- What is done

static double begin; // when the program was started

/// Writes the start of a line. The caller goes on with more names and values, and `end` closes it.
static void say(const char *event) {
    printf("bench {\"event\": \"%s\"", event);
}

static void end(void) {
    printf("}\n");
    fflush(stdout);
}

static void say_times(const char *name, const double *times, int count) {
    printf(", \"%s\": [", name);
    for (int i = 0; i < count; i++) times[i] < 0 ? printf("%snull", i ? ", " : "") : printf("%s%.3f", i ? ", " : "", times[i]);
    printf("]");
}

static void start(char **command) {
    begin = now();
    program = fork();
    if (!program) {
        // Its own session, so that all of its processes can be found again. What it says goes to the errors of this program.
        setsid();
        for (int i = 0; i < 3; i++) signal((int[]){ SIGHUP, SIGINT, SIGTERM }[i], SIG_DFL);
        unsetenv("BENCH");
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
    double since = now();
    // The first picture may have been there before the window was found, so look at it at once.
    drawn = true;
    frames[frame_count++] = since;
    while (now() - since < 1 || (count && is_blank(*pictures[count - 1].pixels) && now() - begin < 60)) {
        if (!drawn) listen(now() + 0.1, true);
        if (!drawn) continue;
        double time = frames[frame_count - 1], processor = processor_time();
        if (!take_picture() || (count && !difference(last, 1)) || count == MOST_PICTURES) continue;
        keep(last);
        // A caret that blinks must not keep this waiting.
        if (!count || difference(*pictures[count - 1].pixels, CARET) == CARET) since = time;
        pictures[count] = (Picture){ time, processor, malloc(sizeof(Pixels)) };
        memcpy(pictures[count++].pixels, last, sizeof last);
    }
    if (!count) fail("no picture of the window could be taken");
    int first = 0, complete = count - 1;
    while (first < count - 1 && is_blank(*pictures[first].pixels)) first++;
    while (complete > 0 && difference(*pictures[complete - 1].pixels, CARET) < CARET) complete--;
    say("start");
    printf(", \"pid\": %d, \"first\": %.3f, \"ms\": %.3f, \"cpu\": %.3f, \"frames\": %d, \"width\": %d, \"height\": %d, \"scale\": 1", program,
           (pictures[first].time - begin) * 1e3, (pictures[complete].time - begin) * 1e3, pictures[complete].processor, complete + 1, width, height);
    end();
    for (int i = 0; i < count; i++) free(pictures[i].pixels);
}

/// Some moment within a refresh of the display, the same ones for every toolkit. Input at even distances would come at the same moment of
/// each refresh, and the time to a picture would only say which moment that was by chance.
static double some_moment(void) {
    return drand48() / REFRESH;
}

/// Turns the wheel by single notches, down and up again, and returns how many points one is. `first` gets the times from each of them until
/// the picture begins to move, in milliseconds.
static double measure_notch(double first[NOTCHES]) {
    int distances[NOTCHES];
    for (int i = 0; i < NOTCHES; i++) {
        static Pixels before;
        memcpy(before, last, sizeof last);
        listen(now() + some_moment(), false);
        drawn = false;
        double sent = now();
        button(i % 2 ? 4 : 5);
        Changes c = settle(sent, 0.3);
        if (!c.changes || !take_picture()) fail("the list doesn't move");
        first[i] = (c.first - sent) * 1e3;
        distances[i] = abs(shift(before));
    }
    for (int i = 1; i < NOTCHES; i++)
        for (int j = i; j && distances[j] < distances[j - 1]; j--) {
            int other = distances[j];
            distances[j] = distances[j - 1], distances[j - 1] = other;
        }
    return (distances[NOTCHES / 2 - 1] + distances[NOTCHES / 2]) / 2.0;
}

/// Turns the wheel as if there was one event per refresh of a display with 60 Hz, each for 100 points. A notch isn't 100
/// points, but another distance in every toolkit, so there are more or fewer of them, spread over the same time.
static void scroll(void) {
    look = LIST;
    move(LIST.x + 300, LIST.y + LIST.h / 2);
    settle(now(), 0.3);
    if (take_picture()) keep(last);
    double first[NOTCHES], notch = measure_notch(first);
    if (notch < 1) fail("the list doesn't move");
    static double processor[SCROLL_FRAMES], turned[SCROLL_FRAMES * POINTS];
    pid_t ids[MOST_PROCESSES];
    int processes_there = processes(ids), notches = (int)(SCROLL_FRAMES * POINTS / notch), sent = 0;
    listen(now(), false);
    frame_count = 0;
    double from = now(), used = processor_time_of(ids, processes_there), share = notch / POINTS / REFRESH, next = from + drand48() * share;
    for (int i = 0; i < SCROLL_FRAMES; i++) {
        double until = from + (double)(i + 1) / REFRESH;
        while (sent < notches && next < until) {
            listen(next, false);
            turned[sent++] = now();
            button(5);
            next = from + (sent + drand48()) * share;
        }
        listen(until, false);
        double time = processor_time_of(ids, processes_there);
        processor[i] = time - used, used = time;
    }
    double to = now();
    while (now() - (frame_count ? frames[frame_count - 1] : to) < 0.3 && now() - to < 20) listen(now() + 0.3, false);
    // Nobody can see from outside which notches a picture has in it. But without a picture for a while after one, something came late.
    int late = 0;
    for (int i = 0, f = 0; i < notches; i++) {
        while (f < frame_count && frames[f] < turned[i]) f++;
        late += f == frame_count || frames[f] - turned[i] > 1.5 / REFRESH;
    }
    for (int i = 0; i < frame_count; i++) frames[i] = (frames[i] - from) * 1e3;
    say("scroll");
    printf(", \"ms\": %.3f, \"interval\": %.3f, \"notch\": %.1f, \"late\": %d, \"of\": %d", (to - from) * 1e3, 1e3 / REFRESH, notch, late, notches);
    say_times("process", processor, SCROLL_FRAMES);
    say_times("first", first, NOTCHES);
    say_times("pictures", frames, frame_count);
    end();
}

/// Types a word and deletes it again, three times, ten keys a second.
static void type(void) {
    int length = strlen(TEXT), all = 3 * 2 * length;
    double processor[256], shown[256];
    move(FIELD.x, FIELD.y);
    settle(now(), 0.3);
    button(1);
    settle(now(), 0.3);
    look = LIST;
    if (take_picture()) keep(last);
    listen(now() + 0.7, false);
    double from = now(), used = processor_time();
    for (int i = 0; i < all; i++) {
        double until = from + (double)(i + 1) / KEYS;
        listen(now() + some_moment(), false);
        double sent = now();
        int at = i % (2 * length);
        key(at < length ? (KeySym)(unsigned char)TEXT[at] : XK_BackSpace);
        shown[i] = -1;
        while (now() < until) {
            listen(until, true);
            if (!drawn) continue;
            double time = frames[frame_count - 1];
            if (!take_picture() || !difference(last, 1)) continue;
            keep(last);
            shown[i] = (time - sent) * 1e3;
        }
        frame_count = 0;
        double time = processor_time();
        processor[i] = time - used, used = time;
    }
    say("type");
    say_times("process", processor, all);
    say_times("shown", shown, all);
    end();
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
    png_image png = { .version = PNG_IMAGE_VERSION, .width = WIDTH, .height = HEIGHT, .format = PNG_FORMAT_RGB };
    if (!png_image_write_to_file(&png, path, 0, bytes, 0, NULL)) fail("%s can't be written", path);
}

/// What follows a name in a line of JSON, as JSON.stringify writes it.
static const char *value(const char *line, const char *name) {
    char start[64];
    snprintf(start, sizeof start, "\"%s\":", name);
    const char *at = strstr(line, start);
    return at ? at + strlen(start) : "";
}

static const char *text(const char *line, const char *name) {
    static char found[4096];
    if (sscanf(value(line, name), "\"%4095[^\"]", found) != 1) found[0] = 0;
    return found;
}

static int number(const char *line, const char *name) {
    return atoi(value(line, name));
}

/// Steps for tests: `click` and `move` with x and y, `type` with a text, `key` with a name as in X11, `wheel` with notches,
/// down or up, `look` with x, y, width and height of the part in which changes count from now on, `picture` with a path,
/// and `wait` with milliseconds. Points are counted from the corner of the content. Each is answered when the window has
/// come to rest: with the time until the first and the last new picture, and for the wheel how far the picture moved up.
static void steps(void) {
    char line[8192];
    while (fgets(line, sizeof line, stdin)) {
        char what[32];
        snprintf(what, sizeof what, "%s", text(line, "do"));
        static Pixels before;
        // What was drawn since the last step doesn't belong to this one.
        listen(now(), false);
        frame_count = 0;
        drawn = false;
        double from = now(), used = processor_time();
        int moved = 0;
        Changes c = { 0, 0, 0 };
        if (!strcmp(what, "look")) {
            look = (Box){ number(line, "x"), number(line, "y"), number(line, "width"), number(line, "height") };
            if (take_picture()) keep(last);
        } else if (!strcmp(what, "picture")) save(text(line, "path"));
        else if (!strcmp(what, "wait")) listen(now() + number(line, "wait") / 1e3, false);
        else if (!strcmp(what, "wheel")) {
            int notches = number(line, "notches");
            memcpy(before, last, sizeof last);
            for (int i = 0; i < abs(notches); i++) button(notches > 0 ? 5 : 4);
            c = settle(from, 0.3);
            if (take_picture()) moved = shift(before);
        } else {
            if (!strcmp(what, "move")) move(number(line, "x"), number(line, "y"));
            else if (!strcmp(what, "click")) {
                move(number(line, "x"), number(line, "y"));
                listen(now() + 0.05, false);
                button(1);
            } else if (!strcmp(what, "key")) key(XStringToKeysym(text(line, "name")));
            else if (!strcmp(what, "type")) {
                for (const char *letter = text(line, "text"); *letter; letter++) {
                    key((KeySym)(unsigned char)*letter);
                    listen(now() + 0.02, false);
                }
            } else fail("%s isn't a step", what);
            c = settle(from, 0.3);
        }
        say("step");
        printf(", \"cpu\": %.3f, \"changes\": %d, \"moved\": %d", processor_time() - used, c.changes, moved);
        if (c.changes) printf(", \"first\": %.3f, \"last\": %.3f", (c.first - from) * 1e3, (c.last - from) * 1e3);
        end();
    }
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
}

int main(int count, char **arguments) {
    const char *mode = getenv("BENCH");
    if (count < 2 || !mode) return fprintf(stderr, "BENCH=start|idle|scroll|type|steps x11 <program> [arguments]\n"), 2;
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
    if (!strcmp(mode, "type")) type();
    if (!strcmp(mode, "scroll")) scroll();
    if (strcmp(mode, "start") && strcmp(mode, "type")) steps();
    finish();
    return 0;
}

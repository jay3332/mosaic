// What stands between Java and the functions of `view.h`, in a library for Android. The compiler writes one C file that includes this, behind the
// header of the library and the names of two classes, MOS_JAVA_CLASS and MOS_JAVA_SERVICES: `mosaic/books/Native` and `mosaic/books/Services`. The source of the first is in
// crates/mosaic_bundle/android/java/mosaic/library, and says what each function does.
//
// Values cross as objects: numbers and bools in their boxes, an enum as the Integer of its position, a struct and a list as an Object[], and null for
// none. The classes that programs see are made of these in Java, so nothing here knows their names, and they can be renamed when a program is made small.
#ifndef MOSAIC_JAVA_H_
#define MOSAIC_JAVA_H_

#include <jni.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

#include "view.h"

static struct {
  JavaVM *vm;
  jclass native, object, string, integer, whole, single, number, truth;
  jmethodID heard, woken, asked, stopped;                                            // of the class with the native functions
  jmethodID of_integer, of_whole, of_single, of_number, of_truth;                    // valueOf
  jmethodID as_whole, as_number, as_truth;                                           // longValue, doubleValue, booleanValue
} mos_java_known;

// Values --------------------------------------------------------------------------------------------------------------------------------------------

// One call. What is made of its arguments is there until it is over.
typedef struct {
  JNIEnv *env;
  bool is_wrong; // null where that can't be, or a number that is too large
  struct mos_java_block *blocks;
} mos_java;

typedef struct mos_java_block {
  struct mos_java_block *next;
  max_align_t data[];
} mos_java_block;

static inline void *mos_java_room(mos_java *j, size_t size) {
  mos_java_block *block = calloc(1, sizeof *block + (size ? size : 1));
  if (!block) (*j->env)->FatalError(j->env, "there is no memory");
  block->next = j->blocks, j->blocks = block;
  return block->data;
}

static inline void mos_java_end(mos_java *j) {
  while (j->blocks) {
    mos_java_block *next = j->blocks->next;
    free(j->blocks);
    j->blocks = next;
  }
}

// After each call of something in Java. What is called here throws nothing, except when there is no memory left.
static inline void mos_java_called(JNIEnv *env) {
  if ((*env)->ExceptionCheck(env)) (*env)->FatalError(env, "a value couldn't be made");
}

// Each of these takes a reference, and it is gone afterwards: there is only room for some hundred.

static inline int64_t mos_java_whole(mos_java *j, jobject of, int64_t min, int64_t max) {
  int64_t value = of ? (*j->env)->CallLongMethod(j->env, of, mos_java_known.as_whole) : 0;
  mos_java_called(j->env);
  if (!of || value < min || value > max) j->is_wrong = true, value = min;
  (*j->env)->DeleteLocalRef(j->env, of);
  return value;
}

static inline double mos_java_number(mos_java *j, jobject of) {
  double value = of ? (*j->env)->CallDoubleMethod(j->env, of, mos_java_known.as_number) : 0;
  mos_java_called(j->env);
  if (!of) j->is_wrong = true;
  (*j->env)->DeleteLocalRef(j->env, of);
  return value;
}

static inline bool mos_java_truth(mos_java *j, jobject of) {
  bool value = of && (*j->env)->CallBooleanMethod(j->env, of, mos_java_known.as_truth);
  mos_java_called(j->env);
  if (!of) j->is_wrong = true;
  (*j->env)->DeleteLocalRef(j->env, of);
  return value;
}

// UTF-8 of a text, or null. The functions of Java for this have another form for zeros and for everything above U+FFFF. A zero, which would end the
// text, and half of a pair become U+FFFD.
static inline const char *mos_java_text(mos_java *j, jobject of) {
  if (!of) return NULL;
  JNIEnv *env = j->env;
  jsize count = (*env)->GetStringLength(env, of);
  char *text = mos_java_room(j, (size_t)count * 3 + 1), *to = text;
  const jchar *from = (*env)->GetStringChars(env, of, NULL);
  if (!from) (*env)->FatalError(env, "there is no memory");
  for (jsize i = 0; i < count; i++) {
    uint32_t c = from[i];
    if (c >= 0xD800 && c < 0xDC00 && i + 1 < count && from[i + 1] >= 0xDC00 && from[i + 1] < 0xE000) {
      c = 0x10000 + ((c - 0xD800) << 10) + (from[++i] - 0xDC00u);
    } else if (!c || (c >= 0xD800 && c < 0xE000)) {
      c = 0xFFFD;
    }
    if (c < 0x80) {
      *to++ = (char)c;
      continue;
    }
    int more = c < 0x800 ? 1 : c < 0x10000 ? 2 : 3;
    *to++ = (char)((0xFF00u >> (more + 1) & 0xFF) | c >> 6 * more);
    while (more--) *to++ = (char)(0x80 | (c >> 6 * more & 0x3F));
  }
  (*env)->ReleaseStringChars(env, of, from);
  (*env)->DeleteLocalRef(env, of);
  return text;
}

// The same where null can't be.
static inline const char *mos_java_words(mos_java *j, jobject of) {
  if (!of) j->is_wrong = true;
  return mos_java_text(j, of);
}

static inline jsize mos_java_count(mos_java *j, jobject of) {
  if (!of) j->is_wrong = true;
  return of ? (*j->env)->GetArrayLength(j->env, of) : 0;
}
// These two leave the array.
static inline jobject mos_java_item(mos_java *j, jobject of, jsize at) { return (*j->env)->GetObjectArrayElement(j->env, of, at); }
static inline void mos_java_put(mos_java *j, jobjectArray to, jsize at, jobject value) {
  (*j->env)->SetObjectArrayElement(j->env, to, at, value);
  (*j->env)->DeleteLocalRef(j->env, value);
}
static inline jobjectArray mos_java_array(mos_java *j, size_t count) {
  jobjectArray all = (*j->env)->NewObjectArray(j->env, (jsize)count, mos_java_known.object, NULL);
  if (!all) (*j->env)->FatalError(j->env, "there is no memory");
  return all;
}

static inline jobject mos_java_of_integer(mos_java *j, int32_t value) {
  jobject made = (*j->env)->CallStaticObjectMethod(j->env, mos_java_known.integer, mos_java_known.of_integer, (jint)value);
  mos_java_called(j->env);
  return made;
}
static inline jobject mos_java_of_whole(mos_java *j, int64_t value) {
  jobject made = (*j->env)->CallStaticObjectMethod(j->env, mos_java_known.whole, mos_java_known.of_whole, (jlong)value);
  mos_java_called(j->env);
  return made;
}
static inline jobject mos_java_of_single(mos_java *j, float value) {
  jobject made = (*j->env)->CallStaticObjectMethod(j->env, mos_java_known.single, mos_java_known.of_single, (jdouble)value);
  mos_java_called(j->env);
  return made;
}
static inline jobject mos_java_of_number(mos_java *j, double value) {
  jobject made = (*j->env)->CallStaticObjectMethod(j->env, mos_java_known.number, mos_java_known.of_number, (jdouble)value);
  mos_java_called(j->env);
  return made;
}
static inline jobject mos_java_of_truth(mos_java *j, bool value) {
  jobject made = (*j->env)->CallStaticObjectMethod(j->env, mos_java_known.truth, mos_java_known.of_truth, (jboolean)value);
  mos_java_called(j->env);
  return made;
}

// The text comes from the library, so it is UTF-8.
static inline jstring mos_java_of_text(mos_java *j, const char *text) {
  if (!text) return NULL;
  size_t size = strlen(text), count = 0;
  jchar few[128], *units = size <= 128 ? few : malloc(size * sizeof *units);
  if (!units) (*j->env)->FatalError(j->env, "there is no memory");
  const unsigned char *at = (const unsigned char *)text;
  while (*at) {
    uint32_t c = *at++;
    for (int more = c < 0xC0 ? 0 : c < 0xE0 ? 1 : c < 0xF0 ? 2 : 3, first = 1; more; more--, first = 0) {
      if (first) c &= 0x3Fu >> more;
      c = c << 6 | (*at++ & 0x3F);
    }
    if (c >= 0x10000) units[count++] = (jchar)(0xD7C0 + (c >> 10)), c = 0xDC00 + (c & 0x3FF);
    units[count++] = (jchar)c;
  }
  jstring made = (*j->env)->NewString(j->env, units, (jsize)count);
  if (units != few) free(units);
  if (!made) (*j->env)->FatalError(j->env, "there is no memory");
  return made;
}

// Whether something was wrong with the arguments of a function, which Java hears then.
static inline bool mos_java_refuses(mos_java *j) {
  if (!j->is_wrong) return false;
  jclass of = (*j->env)->FindClass(j->env, "java/lang/IllegalArgumentException");
  if (of) (*j->env)->ThrowNew(j->env, of, "null can't be given here, or the number is too large");
  return true;
}

// What the library calls -----------------------------------------------------------------------------------------------------------------------------

// An event. The library calls it on the thread that is in one of the functions below, and Java lets nothing that is thrown get out.
static inline mos_java mos_java_here(void) {
  mos_java j = {0};
  (*mos_java_known.vm)->GetEnv(mos_java_known.vm, (void **)&j.env, JNI_VERSION_1_6);
  return j;
}
static inline void mos_java_heard(mos_java *j, void *view, int event, jobjectArray values) {
  JNIEnv *env = j->env;
  (*env)->CallStaticVoidMethod(env, mos_java_known.native, mos_java_known.heard, (jlong)(intptr_t)view, (jint)event, values);
  mos_java_called(env);
  (*env)->DeleteLocalRef(env, values);
}

// From any thread, also one that Java has never seen.
static void mos_java_wakes(void *context) {
  JavaVM *vm = context;
  JNIEnv *env = NULL;
  bool is_known = (*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6) == JNI_OK;
  if (!is_known && (*vm)->AttachCurrentThreadAsDaemon(vm, (void *)&env, NULL) != JNI_OK) return;
  (*env)->CallStaticVoidMethod(env, mos_java_known.native, mos_java_known.woken);
  mos_java_called(env);
  if (!is_known) (*vm)->DetachCurrentThread(vm);
}

static void mos_java_two(jmethodID to, const char *first, const char *second) {
  mos_java j = mos_java_here();
  if (!j.env) return;
  jstring one = mos_java_of_text(&j, first), two = mos_java_of_text(&j, second);
  (*j.env)->CallStaticVoidMethod(j.env, mos_java_known.native, to, one, two);
  mos_java_called(j.env);
  (*j.env)->DeleteLocalRef(j.env, one);
  (*j.env)->DeleteLocalRef(j.env, two);
}
static void mos_java_asks(void *context, const char *what, const char *text) { (void)context, mos_java_two(mos_java_known.asked, what, text); }
static void mos_java_stops(void *context, const char *code, const char *message) { (void)context, mos_java_two(mos_java_known.stopped, code, message); }

// What Java calls ------------------------------------------------------------------------------------------------------------------------------------

// The compiler writes these four. A property has the same number in all components of the library.
static jlong JNICALL mos_java_make(JNIEnv *env, jclass of, jint component);
static void JNICALL mos_java_free(JNIEnv *env, jclass of, jint component, jlong view);
static jboolean JNICALL mos_java_set(JNIEnv *env, jclass of, jlong view, jint property, jobject value);
static jobject JNICALL mos_java_call(JNIEnv *env, jclass of, jint function, jobjectArray values);

#define MOS_JAVA_VIEW ((void)env, (void)of, (mosaic_view *)(intptr_t)view)

static jdouble JNICALL mos_java_update(JNIEnv *env, jclass of) { return (void)env, (void)of, mosaic_update(); }
static void JNICALL mos_java_appearance(JNIEnv *env, jclass of, jboolean dark, jboolean still, jboolean right_to_left) {
  (void)env, (void)of, mosaic_set_appearance(dark, still, right_to_left);
}
static void JNICALL mos_java_language(JNIEnv *env, jclass of, jstring language) {
  mos_java j = {.env = env};
  (void)of, mosaic_set_language(mos_java_text(&j, language));
  mos_java_end(&j);
}
static void JNICALL mos_java_clipboard(JNIEnv *env, jclass of, jstring text) {
  mos_java j = {.env = env};
  (void)of, mosaic_set_clipboard(mos_java_text(&j, text));
  mos_java_end(&j);
}
static void JNICALL mos_java_resize(JNIEnv *env, jclass of, jlong view, jfloat width, jfloat height, jfloat scale) {
  mosaic_resize(MOS_JAVA_VIEW, width, height, scale);
}
static void JNICALL mos_java_pointer(JNIEnv *env, jclass of, jlong view, jint action, jfloat x, jfloat y, jint kind, jint id, jint button, jint held) {
  mosaic_pointer(MOS_JAVA_VIEW, action, x, y, kind, id, button, held);
}
static jboolean JNICALL mos_java_scroll(JNIEnv *env, jclass of, jlong view, jfloat x, jfloat y, jfloat right, jfloat down, jint held) {
  return mosaic_scroll(MOS_JAVA_VIEW, x, y, right, down, held);
}
static jboolean JNICALL mos_java_key(JNIEnv *env, jclass of, jlong view, jstring key) {
  mos_java j = {.env = env};
  bool is_used = mosaic_key(MOS_JAVA_VIEW, mos_java_text(&j, key));
  mos_java_end(&j);
  return is_used;
}
static jboolean JNICALL mos_java_type(JNIEnv *env, jclass of, jlong view, jstring text) {
  mos_java j = {.env = env};
  bool is_used = mosaic_type(MOS_JAVA_VIEW, mos_java_text(&j, text));
  mos_java_end(&j);
  return is_used;
}
static jboolean JNICALL mos_java_replace(JNIEnv *env, jclass of, jlong view, jint from, jint to, jstring text) {
  mos_java j = {.env = env};
  bool is_used = mosaic_replace(MOS_JAVA_VIEW, (uint32_t)from, (uint32_t)to, mos_java_text(&j, text));
  mos_java_end(&j);
  return is_used;
}
static jboolean JNICALL mos_java_select(JNIEnv *env, jclass of, jlong view, jint from, jint to) {
  return mosaic_select(MOS_JAVA_VIEW, (uint32_t)from, (uint32_t)to);
}
static void JNICALL mos_java_focus(JNIEnv *env, jclass of, jlong view, jboolean has_focus) { mosaic_focus(MOS_JAVA_VIEW, has_focus); }
static void JNICALL mos_java_blur(JNIEnv *env, jclass of, jlong view) { mosaic_blur(MOS_JAVA_VIEW); }
static void JNICALL mos_java_visible(JNIEnv *env, jclass of, jlong view, jboolean is_visible) { mosaic_visible(MOS_JAVA_VIEW, is_visible); }
static jstring JNICALL mos_java_cursor(JNIEnv *env, jclass of, jlong view) {
  mos_java j = {.env = env};
  return mos_java_of_text(&j, mosaic_cursor(MOS_JAVA_VIEW));
}

// The text, what is typed, and an int[] with the selection and whether there can be lines, and a float[] with the caret.
static jobjectArray JNICALL mos_java_field(JNIEnv *env, jclass of, jlong view) {
  mos_java j = {.env = env};
  mosaic_field field;
  if (!mosaic_text_field(MOS_JAVA_VIEW, &field)) return NULL;
  const jint numbers[] = {(jint)field.from, (jint)field.to, field.multiline};
  const jfloat caret[] = {field.x, field.y, field.width, field.height};
  jintArray some = (*env)->NewIntArray(env, 3);
  jfloatArray place = (*env)->NewFloatArray(env, 4);
  if (!some || !place) (*env)->FatalError(env, "there is no memory");
  (*env)->SetIntArrayRegion(env, some, 0, 3, numbers);
  (*env)->SetFloatArrayRegion(env, place, 0, 4, caret);
  jobjectArray all = mos_java_array(&j, 4);
  mos_java_put(&j, all, 0, mos_java_of_text(&j, field.text));
  mos_java_put(&j, all, 1, mos_java_of_text(&j, field.kind));
  mos_java_put(&j, all, 2, some);
  mos_java_put(&j, all, 3, place);
  return all;
}

static void JNICALL mos_java_natural(JNIEnv *env, jclass of, jlong view, jfloatArray to) {
  jfloat size[2];
  mosaic_natural(MOS_JAVA_VIEW, &size[0], &size[1]);
  (*env)->SetFloatArrayRegion(env, to, 0, 2, size);
}

// The pixels, if the picture is another one than before. They are there until the next picture.
static jobject JNICALL mos_java_frame(JNIEnv *env, jclass of, jlong view, jintArray size) {
  if (!mosaic_frame(MOS_JAVA_VIEW)) return NULL;
  uint32_t width, height;
  const uint8_t *pixels = mosaic_pixels(MOS_JAVA_VIEW, &width, &height);
  if (!pixels) return NULL;
  const jint both[] = {(jint)width, (jint)height};
  (*env)->SetIntArrayRegion(env, size, 0, 2, both);
  return (*env)->NewDirectByteBuffer(env, (void *)pixels, (jlong)width * height * 4);
}
static jdouble JNICALL mos_java_next(JNIEnv *env, jclass of, jlong view) { return mosaic_next_frame(MOS_JAVA_VIEW); }

// The tree, if it is another one than the last time: 16 numbers, 7 texts and 7 places for each item, the item with the focus, and what is to be read out.
static jobjectArray JNICALL mos_java_access(JNIEnv *env, jclass of, jlong view) {
  mos_java j = {.env = env};
  mosaic_tree tree;
  if (!mosaic_access(MOS_JAVA_VIEW, &tree)) return NULL;
  jsize count = (jsize)tree.count;
  jlongArray numbers = (*env)->NewLongArray(env, count * 16);
  jobjectArray texts = (*env)->NewObjectArray(env, count * 7, mos_java_known.string, NULL);
  jfloatArray places = (*env)->NewFloatArray(env, count * 7);
  if (!numbers || !texts || !places) (*env)->FatalError(env, "there is no memory");
  for (jsize i = 0; i < count; i++) {
    const mosaic_item *it = &tree.items[i];
    int flags = it->has_range | it->several << 1 | it->selected << 2 | it->disabled << 3 | it->modal << 4 | it->multiline << 5 | it->secure << 6 |
                it->read_only << 7;
    const jlong some[] = {(jlong)it->id, (jlong)it->parent, (jlong)it->labelled_by, (jlong)it->described_by, (jlong)it->controls, (jlong)it->active,
                          it->from, it->to, it->level, it->position, it->count, it->checked, it->expanded, it->live, it->actions, flags};
    const jfloat place[] = {it->x, it->y, it->width, it->height, it->now, it->min, it->max};
    const char *said[] = {it->role, it->label, it->value, it->hint, it->placeholder, it->tag, it->kind};
    (*env)->SetLongArrayRegion(env, numbers, i * 16, 16, some);
    (*env)->SetFloatArrayRegion(env, places, i * 7, 7, place);
    for (jsize t = 0; t < 7; t++) mos_java_put(&j, texts, i * 7 + t, mos_java_of_text(&j, said[t]));
  }
  jobjectArray all = mos_java_array(&j, 5);
  mos_java_put(&j, all, 0, numbers);
  mos_java_put(&j, all, 1, texts);
  mos_java_put(&j, all, 2, places);
  mos_java_put(&j, all, 3, mos_java_of_whole(&j, (int64_t)tree.focus));
  mos_java_put(&j, all, 4, mos_java_of_text(&j, tree.said));
  return all;
}
static jboolean JNICALL mos_java_assist(JNIEnv *env, jclass of, jlong view, jlong item, jint action, jstring text) {
  mos_java j = {.env = env};
  bool is_done = mosaic_assist(MOS_JAVA_VIEW, (uint64_t)item, action, mos_java_text(&j, text));
  mos_java_end(&j);
  return is_done;
}

#ifdef __ANDROID__
// Gives the services of the system their class, `Services` beside the other one: requests, files, and what comes with the program.
void mos_library_java(JNIEnv *env, jclass services);
#endif

static jclass mos_java_class(JNIEnv *env, const char *name) {
  jclass found = (*env)->FindClass(env, name);
  return found ? (*env)->NewGlobalRef(env, found) : NULL;
}

JNIEXPORT jint JNICALL JNI_OnLoad(JavaVM *vm, void *reserved) {
  (void)reserved;
  JNIEnv *env = NULL;
  if ((*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6) != JNI_OK) return JNI_ERR;
  mos_java_known.vm = vm;
  const struct {
    jclass *to;
    const char *name;
  } classes[] = {
      {&mos_java_known.native, MOS_JAVA_CLASS},          {&mos_java_known.object, "java/lang/Object"}, {&mos_java_known.string, "java/lang/String"},
      {&mos_java_known.integer, "java/lang/Integer"},    {&mos_java_known.whole, "java/lang/Long"},    {&mos_java_known.single, "java/lang/Float"},
      {&mos_java_known.number, "java/lang/Double"},      {&mos_java_known.truth, "java/lang/Boolean"},
  };
  for (size_t i = 0; i < sizeof classes / sizeof *classes; i++) {
    if (!(*classes[i].to = mos_java_class(env, classes[i].name))) return JNI_ERR;
  }
  const struct {
    jmethodID *to;
    jclass of;
    const char *name, *type;
  } methods[] = {
      {&mos_java_known.heard, mos_java_known.native, "heard", "(JI[Ljava/lang/Object;)V"},
      {&mos_java_known.woken, mos_java_known.native, "woken", "()V"},
      {&mos_java_known.asked, mos_java_known.native, "asked", "(Ljava/lang/String;Ljava/lang/String;)V"},
      {&mos_java_known.stopped, mos_java_known.native, "stopped", "(Ljava/lang/String;Ljava/lang/String;)V"},
      {&mos_java_known.of_integer, mos_java_known.integer, "valueOf", "(I)Ljava/lang/Integer;"},
      {&mos_java_known.of_whole, mos_java_known.whole, "valueOf", "(J)Ljava/lang/Long;"},
      {&mos_java_known.of_single, mos_java_known.single, "valueOf", "(F)Ljava/lang/Float;"},
      {&mos_java_known.of_number, mos_java_known.number, "valueOf", "(D)Ljava/lang/Double;"},
      {&mos_java_known.of_truth, mos_java_known.truth, "valueOf", "(Z)Ljava/lang/Boolean;"},
  };
  for (size_t i = 0; i < sizeof methods / sizeof *methods; i++) {
    if (!(*methods[i].to = (*env)->GetStaticMethodID(env, methods[i].of, methods[i].name, methods[i].type))) return JNI_ERR;
  }
  jclass any = (*env)->FindClass(env, "java/lang/Number");
  if (!any) return JNI_ERR;
  mos_java_known.as_whole = (*env)->GetMethodID(env, any, "longValue", "()J");
  mos_java_known.as_number = (*env)->GetMethodID(env, any, "doubleValue", "()D");
  mos_java_known.as_truth = (*env)->GetMethodID(env, mos_java_known.truth, "booleanValue", "()Z");

#define MOS_JAVA_TEXT "Ljava/lang/String;"
  const JNINativeMethod natives[] = {
      {"make", "(I)J", (void *)mos_java_make},
      {"free", "(IJ)V", (void *)mos_java_free},
      {"set", "(JILjava/lang/Object;)Z", (void *)mos_java_set},
      {"call", "(I[Ljava/lang/Object;)Ljava/lang/Object;", (void *)mos_java_call},
      {"update", "()D", (void *)mos_java_update},
      {"appearance", "(ZZZ)V", (void *)mos_java_appearance},
      {"language", "(" MOS_JAVA_TEXT ")V", (void *)mos_java_language},
      {"clipboard", "(" MOS_JAVA_TEXT ")V", (void *)mos_java_clipboard},
      {"resize", "(JFFF)V", (void *)mos_java_resize},
      {"pointer", "(JIFFIIII)V", (void *)mos_java_pointer},
      {"scroll", "(JFFFFI)Z", (void *)mos_java_scroll},
      {"key", "(J" MOS_JAVA_TEXT ")Z", (void *)mos_java_key},
      {"type", "(J" MOS_JAVA_TEXT ")Z", (void *)mos_java_type},
      {"replace", "(JII" MOS_JAVA_TEXT ")Z", (void *)mos_java_replace},
      {"select", "(JII)Z", (void *)mos_java_select},
      {"focus", "(JZ)V", (void *)mos_java_focus},
      {"blur", "(J)V", (void *)mos_java_blur},
      {"visible", "(JZ)V", (void *)mos_java_visible},
      {"cursor", "(J)" MOS_JAVA_TEXT, (void *)mos_java_cursor},
      {"field", "(J)[Ljava/lang/Object;", (void *)mos_java_field},
      {"natural", "(J[F)V", (void *)mos_java_natural},
      {"frame", "(J[I)Ljava/nio/ByteBuffer;", (void *)mos_java_frame},
      {"nextFrame", "(J)D", (void *)mos_java_next},
      {"access", "(J)[Ljava/lang/Object;", (void *)mos_java_access},
      {"assist", "(JJI" MOS_JAVA_TEXT ")Z", (void *)mos_java_assist},
  };
  if ((*env)->RegisterNatives(env, mos_java_known.native, natives, sizeof natives / sizeof *natives)) return JNI_ERR;
#ifdef __ANDROID__
  jclass services = (*env)->FindClass(env, MOS_JAVA_SERVICES);
  if (!services) return JNI_ERR;
  mos_library_java(env, services);
#endif
  mosaic_on_wake(mos_java_wakes, vm);
  mosaic_on_ask(mos_java_asks, NULL);
  mosaic_on_stop(mos_java_stops, NULL);
  return JNI_VERSION_1_6;
}

#endif

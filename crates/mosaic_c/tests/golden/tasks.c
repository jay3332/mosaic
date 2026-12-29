// ===== program.c
// Made by the Mosaic compiler. Changes are lost.
#include "mosaic/program.h"

typedef struct Page {
  mos_str title;
  int32_t size;
} Page;
MOS_INLINE void Page_keep(const Page *x) { mos_keep(x->title); }
MOS_INLINE void Page_drop(Page *x) { mos_str_drop(x->title); }
MOS_COPIES(Page)
typedef struct Result_Page_string {
  uint8_t tag;
  union {
    Page ok;
    mos_str error;
  } as;
} Result_Page_string;
enum { RESULT_PAGE_STRING_OK, RESULT_PAGE_STRING_ERROR };
MOS_INLINE void Result_Page_string_keep(const Result_Page_string *x) {
  switch (x->tag) {
    case RESULT_PAGE_STRING_OK: Page_keep(&x->as.ok); break;
    case RESULT_PAGE_STRING_ERROR: mos_keep(x->as.error); break;
    default: break;
  }
}
MOS_INLINE void Result_Page_string_drop(Result_Page_string *x) {
  switch (x->tag) {
    case RESULT_PAGE_STRING_OK: Page_drop(&x->as.ok); break;
    case RESULT_PAGE_STRING_ERROR: mos_str_drop(x->as.error); break;
    default: break;
  }
}
MOS_COPIES(Result_Page_string)
typedef struct FileError {
  uint8_t tag;
  union {
    mos_str failed;
  } as;
} FileError;
enum { FILEERROR_NOT_FOUND, FILEERROR_DENIED, FILEERROR_FAILED, FILEERROR_ALREADY_EXISTS };
MOS_INLINE void FileError_keep(const FileError *x) {
  switch (x->tag) {
    case FILEERROR_FAILED: mos_keep(x->as.failed); break;
    default: break;
  }
}
MOS_INLINE void FileError_drop(FileError *x) {
  switch (x->tag) {
    case FILEERROR_FAILED: mos_str_drop(x->as.failed); break;
    default: break;
  }
}
MOS_COPIES(FileError)
typedef struct Result_string_FileError {
  uint8_t tag;
  union {
    mos_str ok;
    FileError error;
  } as;
} Result_string_FileError;
enum { RESULT_STRING_FILEERROR_OK, RESULT_STRING_FILEERROR_ERROR };
MOS_INLINE void Result_string_FileError_keep(const Result_string_FileError *x) {
  switch (x->tag) {
    case RESULT_STRING_FILEERROR_OK: mos_keep(x->as.ok); break;
    case RESULT_STRING_FILEERROR_ERROR: FileError_keep(&x->as.error); break;
    default: break;
  }
}
MOS_INLINE void Result_string_FileError_drop(Result_string_FileError *x) {
  switch (x->tag) {
    case RESULT_STRING_FILEERROR_OK: mos_str_drop(x->as.ok); break;
    case RESULT_STRING_FILEERROR_ERROR: FileError_drop(&x->as.error); break;
    default: break;
  }
}
MOS_COPIES(Result_string_FileError)
static void Result_string_FileError_drop_result(void *result) {
  Result_string_FileError *x = (Result_string_FileError *)result;
  Result_string_FileError_drop(x);
}
static const mos_task_kind Result_string_FileError_op_kind = MOS_OP_KIND(Result_string_FileError, Result_string_FileError_drop_result);
static MOS_LITERAL(s_no_258f206e, 3, 3, "no ");
static void Result_Page_string_drop_result(void *result) {
  Result_Page_string *x = (Result_Page_string *)result;
  Result_Page_string_drop(x);
}

typedef struct f_load_frame {
  mos_task task;
  Result_Page_string result;
  mos_str path;
  Result_string_FileError t1;
} f_load_frame;
static bool f_load_run(mos_task *task) {
  f_load_frame *f = (f_load_frame *)task;
  switch (task->state) {
    case 0:;
      MOS_SAME_LAYOUT(Result_string_FileError, mos_file_text);
      mos_task *t2 = mos_op_new(&Result_string_FileError_op_kind);
      mos_files_read(t2, f->path);
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(f_load_frame, t1), t2);
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      if (f->t1.tag == RESULT_STRING_FILEERROR_OK) {
        mos_str text = f->t1.as.ok;
        f->result = (Result_Page_string){.tag = RESULT_PAGE_STRING_OK, .as.ok = (Page){.title = f->path, .size = mos_str_count(text)}};
        mos_str_drop(text);
        return true;
      }
      f->result = (Result_Page_string){.tag = RESULT_PAGE_STRING_ERROR, .as.error = MOS_FORMAT(MOS_S(MOS_STR(s_no_258f206e)), MOS_S(f->path))};
      Result_string_FileError_drop(&f->t1);
      mos_str_drop(f->path);
      return true;
  }
  return true;
}
static void f_load_cancel(mos_task *task) {
  f_load_frame *f = (f_load_frame *)task;
  switch (task->state) {
    case 1:
      if (task->got & 1) Result_string_FileError_drop(&f->t1);
      mos_str_drop(f->path);
      break;
  }
}
static const mos_task_kind f_load_kind = {sizeof(f_load_frame), offsetof(f_load_frame, result), sizeof(Result_Page_string), f_load_run, f_load_cancel, Result_Page_string_drop_result};
mos_task *f_load(mos_str path, Result_Page_string *out) {
  f_load_frame f = {.task = {.kind = &f_load_kind}, .path = path};
  mos_task *call = mos_task_go(&f.task);
  if (!call) *out = f.result;
  return call;
}

static MOS_LITERAL(s_done, 4, 4, "done");
typedef struct Tuple_Result_Page_string_Result_Page_string {
  Result_Page_string _0;
  Result_Page_string _1;
} Tuple_Result_Page_string_Result_Page_string;
MOS_INLINE void Tuple_Result_Page_string_Result_Page_string_keep(const Tuple_Result_Page_string_Result_Page_string *x) { Result_Page_string_keep(&x->_0), Result_Page_string_keep(&x->_1); }
MOS_INLINE void Tuple_Result_Page_string_Result_Page_string_drop(Tuple_Result_Page_string_Result_Page_string *x) { Result_Page_string_drop(&x->_1), Result_Page_string_drop(&x->_0); }
MOS_COPIES(Tuple_Result_Page_string_Result_Page_string)

typedef struct f_both_frame {
  mos_task task;
  int32_t result;
  mos_str a;
  mos_str b;
  Result_Page_string t1;
  Result_Page_string t2;
  Tuple_Result_Page_string_Result_Page_string t3;
  Result_Page_string x;
  Result_Page_string y;
} f_both_frame;
static bool f_both_run(mos_task *task) {
  f_both_frame *f = (f_both_frame *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(f_both_frame, t1), f_load(f->a, &f->t1));
      mos_wait_for(task, 1, offsetof(f_both_frame, t2), f_load(f->b, &f->t2));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      f->t3 = (Tuple_Result_Page_string_Result_Page_string){._0 = f->t1, ._1 = f->t2};
      f->x = f->t3._0;
      f->y = f->t3._1;
      mos_wait_start(task, 2);
      mos_wait_for(task, 0, 0, mos_sleep(10.0));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 2:;
      int32_t t5;
      if (f->x.tag == RESULT_PAGE_STRING_OK) t5 = f->x.as.ok.size;
      else t5 = 0;
      int32_t t6;
      if (f->y.tag == RESULT_PAGE_STRING_OK) t6 = f->y.as.ok.size;
      else t6 = 0;
      f->result = mos_add_i32(t5, t6, MOS_AT(0, 16));
      Result_Page_string_drop(&f->y);
      Result_Page_string_drop(&f->x);
      mos_print(MOS_STR(s_done));
      return true;
  }
  return true;
}
static void f_both_cancel(mos_task *task) {
  f_both_frame *f = (f_both_frame *)task;
  switch (task->state) {
    case 1:
      if (task->got & 2) Result_Page_string_drop(&f->t2);
      if (task->got & 1) Result_Page_string_drop(&f->t1);
      mos_print(MOS_STR(s_done));
      break;
    case 2:
      Result_Page_string_drop(&f->y);
      Result_Page_string_drop(&f->x);
      mos_print(MOS_STR(s_done));
      break;
  }
}
static const mos_task_kind f_both_kind = {sizeof(f_both_frame), offsetof(f_both_frame, result), sizeof(int32_t), f_both_run, f_both_cancel, NULL};
mos_task *f_both(mos_str a, mos_str b, int32_t *out) {
  f_both_frame f = {.task = {.kind = &f_both_kind}, .a = a, .b = b};
  mos_task *call = mos_task_go(&f.task);
  if (!call) *out = f.result;
  return call;
}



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
typedef struct Response {
  int32_t status;
  mos_dict headers;
  mos_str body;
} Response;
MOS_INLINE void Response_keep(const Response *x) { mos_keep(x->headers), mos_keep(x->body); }
MOS_INLINE void Response_drop(Response *x) { mos_str_drop(x->body), mos_dict_drop(x->headers); }
MOS_COPIES(Response)
typedef struct HttpError {
  uint8_t tag;
  union {
    struct {
      int32_t code;
      mos_str body;
    } status;
    mos_str failed;
  } as;
} HttpError;
enum { HTTPERROR_OFFLINE, HTTPERROR_TIMEOUT, HTTPERROR_STATUS, HTTPERROR_FAILED };
MOS_INLINE void HttpError_keep(const HttpError *x) {
  switch (x->tag) {
    case HTTPERROR_STATUS: mos_keep(x->as.status.body); break;
    case HTTPERROR_FAILED: mos_keep(x->as.failed); break;
    default: break;
  }
}
MOS_INLINE void HttpError_drop(HttpError *x) {
  switch (x->tag) {
    case HTTPERROR_STATUS: mos_str_drop(x->as.status.body); break;
    case HTTPERROR_FAILED: mos_str_drop(x->as.failed); break;
    default: break;
  }
}
MOS_COPIES(HttpError)
typedef struct Result_Response_HttpError {
  uint8_t tag;
  union {
    Response ok;
    HttpError error;
  } as;
} Result_Response_HttpError;
enum { RESULT_RESPONSE_HTTPERROR_OK, RESULT_RESPONSE_HTTPERROR_ERROR };
MOS_INLINE void Result_Response_HttpError_keep(const Result_Response_HttpError *x) {
  switch (x->tag) {
    case RESULT_RESPONSE_HTTPERROR_OK: Response_keep(&x->as.ok); break;
    case RESULT_RESPONSE_HTTPERROR_ERROR: HttpError_keep(&x->as.error); break;
    default: break;
  }
}
MOS_INLINE void Result_Response_HttpError_drop(Result_Response_HttpError *x) {
  switch (x->tag) {
    case RESULT_RESPONSE_HTTPERROR_OK: Response_drop(&x->as.ok); break;
    case RESULT_RESPONSE_HTTPERROR_ERROR: HttpError_drop(&x->as.error); break;
    default: break;
  }
}
MOS_COPIES(Result_Response_HttpError)
enum { METHOD_GET, METHOD_POST, METHOD_PUT, METHOD_PATCH, METHOD_DELETE, METHOD_HEAD };
typedef struct Request {
  mos_str url;
  uint8_t method;
  mos_dict headers;
  mos_str body;
  double timeout;
} Request;
MOS_INLINE void Request_keep(const Request *x) { mos_keep(x->url), mos_keep(x->headers), mos_keep(x->body); }
MOS_INLINE void Request_drop(Request *x) { mos_str_drop(x->body), mos_dict_drop(x->headers), mos_str_drop(x->url); }
MOS_COPIES(Request)
static void Result_Response_HttpError_drop_result(void *result) {
  Result_Response_HttpError *x = (Result_Response_HttpError *)result;
  Result_Response_HttpError_drop(x);
}
static const mos_task_kind Result_Response_HttpError_op_kind = MOS_OP_KIND(Result_Response_HttpError, Result_Response_HttpError_drop_result);

typedef struct http_get__2_frame {
  mos_task task;
  Result_Response_HttpError result;
  mos_str url;
  mos_dict headers;
  Result_Response_HttpError t1;
} http_get__2_frame;
static bool http_get__2_run(mos_task *task) {
  http_get__2_frame *f = (http_get__2_frame *)task;
  switch (task->state) {
    case 0:;
      Request t2 = (Request){.url = f->url, .method = METHOD_GET, .headers = f->headers, .body = MOS_EMPTY, .timeout = 30000.0};
      MOS_SAME_LAYOUT(Result_Response_HttpError, mos_http_result);
      mos_task *t3 = mos_op_new(&Result_Response_HttpError_op_kind);
      mos_http_send(t3, (const mos_request *)&t2);
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(http_get__2_frame, t1), t3);
      Request_drop(&t2);
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      f->result = f->t1;
      return true;
  }
  return true;
}
static void http_get__2_cancel(mos_task *task) {
  http_get__2_frame *f = (http_get__2_frame *)task;
  switch (task->state) {
    case 1:
      if (task->got & 1) Result_Response_HttpError_drop(&f->t1);
      break;
  }
}
static const mos_task_kind http_get__2_kind = {sizeof(http_get__2_frame), offsetof(http_get__2_frame, result), sizeof(Result_Response_HttpError), http_get__2_run, http_get__2_cancel, Result_Response_HttpError_drop_result};
static mos_task *http_get__2(mos_str url, mos_dict headers, Result_Response_HttpError *out) {
  http_get__2_frame f = {.task = {.kind = &http_get__2_kind}, .url = url, .headers = headers};
  mos_task *call = mos_task_go(&f.task);
  if (!call) *out = f.result;
  return call;
}

static MOS_LITERAL(s_no_258f206e, 3, 3, "no ");
static void Result_Page_string_drop_result(void *result) {
  Result_Page_string *x = (Result_Page_string *)result;
  Result_Page_string_drop(x);
}

typedef struct f_load_frame {
  mos_task task;
  Result_Page_string result;
  mos_str url;
  Result_Response_HttpError t1;
} f_load_frame;
static bool f_load_run(mos_task *task) {
  f_load_frame *f = (f_load_frame *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(f_load_frame, t1), http_get__2(mos_str_keep(f->url), (mos_dict)&mos_no_entries, &f->t1));
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      if (f->t1.tag == RESULT_RESPONSE_HTTPERROR_OK) {
        Response r = f->t1.as.ok;
        f->result = (Result_Page_string){.tag = RESULT_PAGE_STRING_OK, .as.ok = (Page){.title = f->url, .size = mos_str_count(r.body)}};
        Response_drop(&r);
        return true;
      }
      f->result = (Result_Page_string){.tag = RESULT_PAGE_STRING_ERROR, .as.error = MOS_FORMAT(MOS_S(MOS_STR(s_no_258f206e)), MOS_S(f->url))};
      Result_Response_HttpError_drop(&f->t1);
      mos_str_drop(f->url);
      return true;
  }
  return true;
}
static void f_load_cancel(mos_task *task) {
  f_load_frame *f = (f_load_frame *)task;
  switch (task->state) {
    case 1:
      if (task->got & 1) Result_Response_HttpError_drop(&f->t1);
      mos_str_drop(f->url);
      break;
  }
}
static const mos_task_kind f_load_kind = {sizeof(f_load_frame), offsetof(f_load_frame, result), sizeof(Result_Page_string), f_load_run, f_load_cancel, Result_Page_string_drop_result};
mos_task *f_load(mos_str url, Result_Page_string *out) {
  f_load_frame f = {.task = {.kind = &f_load_kind}, .url = url};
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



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
  mos_str url;
} Response;
MOS_INLINE void Response_keep(const Response *x) { mos_keep(x->headers), mos_keep(x->body), mos_keep(x->url); }
MOS_INLINE void Response_drop(Response *x) { mos_str_drop(x->url), mos_str_drop(x->body), mos_dict_drop(x->headers); }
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
static MOS_LITERAL(s___86018332, 1, 1, "#");
static MOS_LITERAL(s__opt_8601a52e, 1, 1, "?");

static bool f_string_ends_with(mos_str self, mos_str part) {
  bool t3 = mos_str_count(self) >= mos_str_count(part);
  if (t3) {
    mos_str t1 = mos_str_slice(self, mos_str_count(self) - mos_str_count(part), 2147483647);
    bool t2 = mos_str_eq(t1, part);
    mos_str_drop(t1);
    t3 = t2;
  }
  return t3;
}

static MOS_LITERAL(s___86017e19, 1, 1, "&");
typedef struct Tuple_string_string {
  mos_str _0;
  mos_str _1;
} Tuple_string_string;
MOS_INLINE void Tuple_string_string_keep(const Tuple_string_string *x) { mos_keep(x->_0), mos_keep(x->_1); }
MOS_INLINE void Tuple_string_string_drop(Tuple_string_string *x) { mos_str_drop(x->_1), mos_str_drop(x->_0); }
MOS_COPIES(Tuple_string_string)
MOS_TYPE(Tuple_string_string)
MOS_LIST(List_Tuple_string_string, Tuple_string_string, Tuple_string_string_type)
MOS_MAP_LIST(mos_dict, mos_strs, keys, key, MOS_KEEP)
MOS_MAP_LIST(mos_dict, mos_strs, values, value, MOS_KEEP)

static List_Tuple_string_string Map_entries_string_string(mos_dict self) {
  mos_strs self_2 = mos_dict_keys(self);
  mos_strs other = mos_dict_values(self);
  List_Tuple_string_string out = (List_Tuple_string_string)&mos_no_items;
  int32_t a = (int32_t)self_2->head.count;
  int32_t b = (int32_t)other->head.count;
  for (int32_t i = 0, t1 = b < a ? b : a; i < t1; i++) {
    List_Tuple_string_string_push(&out, (Tuple_string_string){._0 = mos_str_keep(self_2->at[i]), ._1 = mos_str_keep(other->at[i])});
  }
  List_Tuple_string_string t2 = out;
  mos_strs_drop(other);
  mos_strs_drop(self_2);
  return t2;
}

MOS_FN(Fn_uint8_bool, bool, uint8_t)

static bool f_is_letter(int32_t code) {
  return (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
}

static bool f_is_plain(int32_t code) {
  return f_is_letter(code) || (code >= 48 && code <= 57) || code == 45 || code == 46 || code == 95 || code == 126;
}

static bool f_encode_lambda_2(const struct Fn_uint8_bool_data *fn, uint8_t byte) {
  MOS_UNUSED(fn);
  return f_is_plain((int32_t)byte);
}

static const struct Fn_uint8_bool_data f_encode_lambda_2_value = {MOS_FN_STATIC, f_encode_lambda_2};
typedef struct List_all_lambda_uint8_data {
  struct Fn_uint8_bool_data fn;
  Fn_uint8_bool test;
} List_all_lambda_uint8_data;

static bool List_all_lambda_uint8(const struct Fn_uint8_bool_data *fn, uint8_t x) {
  MOS_CHECK_DEPTH(MOS_AT(3, 148));
  const List_all_lambda_uint8_data *c = (const List_all_lambda_uint8_data *)fn;
  return !c->test->call(c->test, x);
}

static mos_opt_i32 List_find_index_uint8(mos_bytes self, Fn_uint8_bool test) {
  MOS_CHECK_DEPTH(MOS_AT(3, 128));
  for (int32_t i = 0, t1 = (int32_t)self->head.count; i < t1; i++) {
    if (test->call(test, self->at[i])) return (mos_opt_i32){.value = i, .has = true};
  }
  return (mos_opt_i32){0};
}

static mos_str f_encode_2(mos_str text) {
  mos_bytes bytes = mos_str_to_bytes(text);
  List_all_lambda_uint8_data t1 = {{MOS_FN_BORROWED, List_all_lambda_uint8}, ((Fn_uint8_bool)&f_encode_lambda_2_value)};
  mos_opt_i32 t2 = List_find_index_uint8(bytes, &t1.fn);
  if (!t2.has) {
    mos_str t3 = text;
    mos_bytes_drop(bytes);
    return t3;
  }
  static MOS_LIST_LITERAL(t4, mos_char, 16) = MOS_ITEMS(16, '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E',
   'F');
  mos_chars digits = MOS_LIST_OF(mos_chars, t4);
  mos_chars out = (mos_chars)&mos_no_items;
  mos_bytes t5 = bytes;
  MOS_EACH(uint8_t, byte, t5) {
    int32_t code = (int32_t)*byte;
    if (f_is_plain(code)) {
      mos_char t6;
      mos_opt_u32 t7 = mos_char_from_code(code);
      if (t7.has) {
        mos_char it = t7.value;
        t6 = it;
      }
      else t6 = ' ';
      mos_chars_push(&out, t6);
    }
    else {
      mos_chars_push(&out, '%');
      mos_chars_push(&out, digits->at[code >> 4]);
      mos_chars_push(&out, digits->at[code & 15]);
    }
  }
  mos_bytes_drop(t5);
  mos_str t8 = mos_str_from_chars(out);
  mos_chars_drop(out);
  mos_str_drop(text);
  return t8;
}

static mos_str f_with_query(mos_str url, mos_dict query) {
  if ((int32_t)query->head.count == 0) return url;
  int32_t t1;
  mos_opt_i32 t2 = mos_str_index_of(url, MOS_STR(s___86018332), 0);
  if (t2.has) {
    int32_t it = t2.value;
    t1 = it;
  }
  else t1 = mos_str_count(url);
  int32_t hash = t1;
  mos_str address = mos_str_slice(url, 0, hash);
  mos_str t3;
  mos_opt_i32 t4 = mos_str_index_of(address, MOS_STR(s__opt_8601a52e), 0);
  if (!t4.has) t3 = MOS_STR(s__opt_8601a52e);
  else {
    t3 = f_string_ends_with(address, MOS_STR(s__opt_8601a52e)) || f_string_ends_with(address, MOS_STR(s___86017e19)) ? MOS_EMPTY : MOS_STR(s___86017e19);
  }
  mos_str between = t3;
  List_Tuple_string_string pairs = Map_entries_string_string(query);
  mos_strs out = (mos_strs)&mos_no_items;
  List_Tuple_string_string t5 = pairs;
  MOS_EACH(Tuple_string_string, x, t5) {
    mos_str t6 = f_encode_2(mos_str_keep(x->_0));
    mos_str t7 = f_encode_2(mos_str_keep(x->_1));
    mos_strs_push(&out, MOS_FORMAT(MOS_S(t6), MOS_C('='), MOS_S(t7)));
    mos_str_drop(t7);
    mos_str_drop(t6);
  }
  List_Tuple_string_string_drop(t5);
  mos_str t8 = mos_strs_join(out, MOS_STR(s___86017e19));
  mos_str t9 = mos_str_slice(url, hash, 2147483647);
  mos_str t10 = MOS_FORMAT(MOS_S(address), MOS_S(between), MOS_S(t8), MOS_S(t9));
  mos_str_drop(t9);
  mos_str_drop(t8);
  mos_strs_drop(out);
  mos_str_drop(between);
  mos_str_drop(address);
  mos_str_drop(url);
  return t10;
}

enum { METHOD_GET, METHOD_POST, METHOD_PUT, METHOD_PATCH, METHOD_DELETE, METHOD_HEAD, METHOD_OPTIONS };
typedef struct Request {
  mos_str url;
  uint8_t method;
  mos_dict headers;
  mos_str body;
  double timeout;
  bool redirects;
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
  mos_dict query;
  Result_Response_HttpError t1;
} http_get__2_frame;
static bool http_get__2_run(mos_task *task) {
  http_get__2_frame *f = (http_get__2_frame *)task;
  switch (task->state) {
    case 0:;
      Request t2 = (Request){.url = f_with_query(f->url, f->query), .method = METHOD_GET, .headers = f->headers, .body = MOS_EMPTY, .timeout = 30000.0, .redirects = true};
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
      mos_dict_drop(f->query);
      return true;
  }
  return true;
}
static void http_get__2_cancel(mos_task *task) {
  http_get__2_frame *f = (http_get__2_frame *)task;
  switch (task->state) {
    case 1:
      if (task->got & 1) Result_Response_HttpError_drop(&f->t1);
      mos_dict_drop(f->query);
      break;
  }
}
static const mos_task_kind http_get__2_kind = {sizeof(http_get__2_frame), offsetof(http_get__2_frame, result), sizeof(Result_Response_HttpError), http_get__2_run, http_get__2_cancel, Result_Response_HttpError_drop_result};
static mos_task *http_get__2(mos_str url, mos_dict headers, mos_dict query, Result_Response_HttpError *out) {
  http_get__2_frame f = {.task = {.kind = &http_get__2_kind}, .url = url, .headers = headers, .query = query};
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
      mos_wait_for(task, 0, offsetof(f_load_frame, t1), http_get__2(mos_str_keep(f->url), (mos_dict)&mos_no_entries, (mos_dict)&mos_no_entries, &f->t1));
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



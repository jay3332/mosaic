// A plugin for QEMU that counts what runs between the functions `count_from` and `count_to` of the board, for each function of the program:
// instructions, words that are loaded and stored, jumps that are taken, divisions. `count_step` ends a step: then the lines for all functions are
// written, and the word `step`.
//
// Built by run.py for this computer: cc -shared -fPIC -I <qemu>/include. QEMU's header wants glib.h, of which it only uses a name.
#include <inttypes.h>
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;

enum { INSTRUCTIONS, LOADS, STORES, JUMPS, DIVISIONS, FLOATS, KINDS };
typedef struct function { char name[64]; uint64_t n[KINDS]; struct function *next; } function;
typedef struct block { uint64_t start, end; function *in; uint32_t n[KINDS]; int mark; } block;

static function *functions;
static bool counts;
static const block *before;
static FILE *out;

static function *function_named(const char *name) {
  if (!name) name = "?";
  for (function *f = functions; f; f = f->next) {
    if (!strncmp(f->name, name, sizeof f->name - 1)) return f;
  }
  function *f = calloc(1, sizeof *f);
  strncpy(f->name, name, sizeof f->name - 1);
  f->next = functions;
  return functions = f;
}

static void write_out(void) {
  for (function *f = functions; f; f = f->next) {
    if (!f->n[INSTRUCTIONS]) continue;
    fprintf(out, "%s", f->name);
    for (int k = 0; k < KINDS; k++) fprintf(out, " %" PRIu64, f->n[k]), f->n[k] = 0;
    fprintf(out, "\n");
  }
  fprintf(out, "step\n"), fflush(out);
}

static void runs(unsigned int cpu, void *data) {
  const block *b = data;
  (void)cpu;
  if (b->mark == 1) counts = true, before = NULL;
  else if (b->mark == 2) counts = false;
  else if (b->mark == 3) write_out();
  if (!counts) return;
  for (int k = 0; k < KINDS; k++) b->in->n[k] += b->n[k];
  if (before && before->end != b->start) before->in->n[JUMPS]++;
  before = b;
}

static int bits(uint32_t x) { return __builtin_popcount(x); }

// By the numbers of ARM's manual for Thumb. Only what costs more than one cycle needs a name.
static void look_at(uint32_t *n, const uint8_t *code, size_t size) {
  uint32_t a = code[0] | (uint32_t)code[1] << 8;
  n[INSTRUCTIONS]++;
  if (size == 2) {
    if ((a & 0xF800) == 0x4800 || (a & 0xF800) == 0x9800) n[LOADS]++;                            // from the code, from the stack
    else if ((a & 0xF000) == 0x5000) n[(a & 0x0E00) < 0x0600 ? STORES : LOADS]++;                // with a register
    else if ((a & 0xF000) == 0x6000 || (a & 0xE000) == 0x8000 && (a & 0xF000) != 0x9000) n[a & 0x0800 ? LOADS : STORES]++;
    else if ((a & 0xF000) == 0x7000) n[a & 0x0800 ? LOADS : STORES]++;
    else if ((a & 0xF800) == 0x9000) n[STORES]++;
    else if ((a & 0xFE00) == 0xB400) n[STORES] += bits(a & 0x1FF);
    else if ((a & 0xFE00) == 0xBC00) n[LOADS] += bits(a & 0x1FF);
    else if ((a & 0xF800) == 0xC000) n[STORES] += bits(a & 0xFF);
    else if ((a & 0xF800) == 0xC800) n[LOADS] += bits(a & 0xFF);
    return;
  }
  uint32_t b = code[2] | (uint32_t)code[3] << 8;
  if ((a & 0xFE40) == 0xE800) n[a & 0x10 ? LOADS : STORES] += bits(b);                           // several registers
  else if ((a & 0xFE40) == 0xE840) n[a & 0x10 ? LOADS : STORES] += 2;                            // two, or a table of jumps
  else if ((a & 0xFE00) == 0xF800) n[a & 0x10 ? LOADS : STORES]++;                               // one
  else if ((a & 0xFFD0) == 0xFB90) n[DIVISIONS]++;                                               // sdiv, udiv
  else if ((a & 0xEE00) == 0xEC00) n[FLOATS]++, n[a & 0x10 ? LOADS : STORES] += (a & 0xEF00) == 0xED00 ? 1 : (b & 0xFF); // vldr, vldm
  else if ((a & 0xEF00) == 0xEE00) {
    n[FLOATS]++;
    if ((a & 0xFFB0) == 0xEE80 || ((a & 0xFFBF) == 0xEEB1 && (b & 0xC0) == 0xC0)) n[DIVISIONS]++; // vdiv, vsqrt
  }
}

static void translated(qemu_plugin_id_t id, struct qemu_plugin_tb *tb) {
  (void)id;
  block *b = calloc(1, sizeof *b);
  size_t count = qemu_plugin_tb_n_insns(tb);
  b->start = b->end = qemu_plugin_tb_vaddr(tb);
  for (size_t i = 0; i < count; i++) {
    struct qemu_plugin_insn *one = qemu_plugin_tb_get_insn(tb, i);
    uint8_t code[4] = {0};
    size_t size = qemu_plugin_insn_size(one);
    qemu_plugin_insn_data(one, code, sizeof code);
    look_at(b->n, code, size), b->end += size;
    if (!i) {
      const char *name = qemu_plugin_insn_symbol(one);
      b->in = function_named(name);
      bool is_start = name && b->start == qemu_plugin_insn_vaddr(one);
      if (is_start && !strcmp(name, "count_from")) b->mark = 1;
      if (is_start && !strcmp(name, "count_to")) b->mark = 2;
      if (is_start && !strcmp(name, "count_step")) b->mark = 3;
    }
  }
  qemu_plugin_register_vcpu_tb_exec_cb(tb, runs, QEMU_PLUGIN_CB_NO_REGS, b);
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info, int argc, char **argv) {
  (void)info;
  out = argc ? fopen(strchr(argv[0], '=') + 1, "w") : stderr;
  if (!out) return 1;
  qemu_plugin_register_vcpu_tb_trans_cb(id, translated);
  return 0;
}

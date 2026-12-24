// The generated program, part by part.
#define main program_main
#include "../examples/compute.c"
#undef main
#line 6 "bench/compute.c"
#include "phases.h"

static double words(void) {
  mos_str t = f_text(200000);
  mos_strs all = mos_str_split(t, MOS_STR(s_space));
  List_Word best = f_counted(all);
  double r = best->at[0].count + best->head.count;
  List_Word_drop(best), mos_strs_drop(all), mos_str_drop(t);
  return r;
}
static double text(void) {
  mos_str t = f_text(200000);
  double r = t->chars;
  mos_str_drop(t);
  return r;
}
static double distance(void) {
  mos_str a = f_text(500), b = f_text(507);
  double r = f_distance(a, b);
  mos_str_drop(b), mos_str_drop(a);
  return r;
}
static double tree(void) {
  Expr t = f_tree(16, 5);
  double r = Expr_value(&t);
  Expr_drop(&t);
  return r;
}
static double functions(void) {
  List_Fn_int_int fs = f_steps(1000);
  int32_t x = 1;
  for (int i = 0; i < 10000; i++) x = f_through(fs, x);
  List_Fn_int_int_drop(fs);
  return x;
}
int main(int argc, char **argv) {
  double result;
  if (argc > 1) only = argv[1];
  mos_start(&app);
  PHASE("text", "%.0f", text())
  PHASE("words", "%.0f", words())
  PHASE("primes", "%.0f", f_primes(5000000))
  PHASE("distance", "%.0f", distance())
  PHASE("energy", "%.9f", f_energy(100, 200))
  PHASE("tree", "%.0f", tree())
  PHASE("functions", "%.0f", functions())
  return 0;
}

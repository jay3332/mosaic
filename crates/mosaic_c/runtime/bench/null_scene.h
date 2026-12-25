// A scene that only hands out numbers for nodes, to measure what the program itself costs.
static uint64_t operations;
static mos_node last_node;
mos_node mos_node_new(mos_node parent, mos_node before, uint32_t kind, mos_style *style) { return MOS_UNUSED(parent), MOS_UNUSED(before), MOS_UNUSED(kind), MOS_UNUSED(style), operations++, ++last_node; }
uint32_t mos_node_layer(mos_node node, mos_style *style) { return MOS_UNUSED(node), MOS_UNUSED(style), operations++, 1; }
void mos_node_move(mos_node node, mos_node before) { MOS_UNUSED(node), MOS_UNUSED(before), operations++; }
void mos_node_remove(mos_node node) { MOS_UNUSED(node), operations++; }
void mos_node_splice(mos_node node, uint32_t at, uint32_t taken, uint32_t put) { MOS_UNUSED(node), MOS_UNUSED(at), MOS_UNUSED(taken), MOS_UNUSED(put), operations++; }
void mos_node_exist(mos_node node, const uint32_t *items, uint32_t count) { MOS_UNUSED(node), MOS_UNUSED(items), MOS_UNUSED(count), operations++; }
void mos_node_on(mos_node node, const mos_handler *handlers, uint32_t count, void *cx) { MOS_UNUSED(node), MOS_UNUSED(handlers), MOS_UNUSED(count), MOS_UNUSED(cx), operations++; }
void mos_node_gesture(mos_node node, const mos_handler *handlers, uint32_t count, void *cx) { MOS_UNUSED(node), MOS_UNUSED(handlers), MOS_UNUSED(count), MOS_UNUSED(cx), operations++; }
void mos_set_str(mos_node node, uint32_t slot, mos_str given) { MOS_UNUSED(node), MOS_UNUSED(slot), operations++, mos_str_drop(given); }
void mos_set_bool(mos_node node, uint32_t slot, bool value) { MOS_UNUSED(node), MOS_UNUSED(slot), MOS_UNUSED(value), operations++; }
void mos_warned(const char *code, const char *message, const char *file, uint32_t line) { MOS_UNUSED(code), MOS_UNUSED(message), MOS_UNUSED(file), MOS_UNUSED(line); }
void mos_stopped(const char *code, const char *message, size_t bytes, const char *file, uint32_t line, uint32_t turn) {
  fprintf(stderr, "%s: %.*s at %s:%u in turn %u\n", code, (int)bytes, message, file ? file : "?", line, turn);
  exit(1);
}
int mos_main(const mos_app *app, int argc, char **argv) { return MOS_UNUSED(app), MOS_UNUSED(argc), MOS_UNUSED(argv), 0; }
double mos_time(void) { return 0; }
mos_str mos_unicode_upper(mos_str s) { return mos_str_keep(s); }
mos_str mos_unicode_lower(mos_str s) { return mos_str_keep(s); }
mos_strs mos_unicode_graphemes(mos_str s) { return MOS_UNUSED(s), mos_strs_new(0); }
int32_t mos_unicode_cells(mos_str s) { return MOS_UNUSED(s), 0; }
bool mos_unicode_is_letter(mos_char c) { return MOS_UNUSED(c), false; }

// Paths of the program: which `route` of an app fits.

#include "mosaic/inst.h"

typedef struct part {
  const char *at;
  uint32_t bytes;
} part;

// The next part between two `/`. Empty ones don't count.
static bool next_part(const char **at, const char *end, part *out) {
  while (*at < end && **at == '/') ++*at;
  out->at = *at;
  while (*at < end && **at != '/') ++*at;
  out->bytes = (uint32_t)(*at - out->at);
  return out->bytes > 0;
}

static int digit(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  c = (char)(c | 32);
  return c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1;
}

// `%C3%A9` as text. What isn't text that way stays as it is.
static mos_str decoded(part p) {
  char *text = mos_alloc(p.bytes + 1);
  uint32_t used = 0;
  for (uint32_t i = 0; i < p.bytes; i++) {
    if (p.at[i] == '%' && i + 2 < p.bytes && digit(p.at[i + 1]) >= 0 && digit(p.at[i + 2]) >= 0) {
      text[used++] = (char)(digit(p.at[i + 1]) * 16 + digit(p.at[i + 2]));
      i += 2;
    } else {
      text[used++] = p.at[i];
    }
  }
  mos_str made = mos_utf8_valid(text, used) ? mos_str_utf8(text, used) : mos_str_utf8(p.at, p.bytes);
  mos_free(text, p.bytes + 1);
  return made;
}

// The rest of a path, without empty parts.
static mos_str rest_of(const char *at, const char *end) {
  mos_str all = mos_str_keep(MOS_EMPTY);
  part p;
  while (next_part(&at, end, &p)) {
    mos_str one = decoded(p);
    mos_str_set(&all, all->bytes ? MOS_FORMAT(MOS_S(all), MOS_C('/'), MOS_S(one)) : mos_str_keep(one));
    mos_str_drop(one);
  }
  return all;
}

bool mos_route_fits(mos_str route, mos_str path, mos_str *found) {
  const char *at = route->text, *end = at + route->bytes, *in = path->text, *stop = in;
  uint32_t count = 0;
  while (stop < path->text + path->bytes && *stop != '?' && *stop != '#') stop++;
  part wanted, given;
  bool fits = true;
  while (fits && next_part(&at, end, &wanted)) {
    if (*wanted.at == '*') {
      found[count] = rest_of(in, stop);
      return true;
    }
    if (!next_part(&in, stop, &given)) {
      fits = false;
      break;
    }
    mos_str text = decoded(given);
    if (*wanted.at == ':') {
      found[count++] = text;
      continue;
    }
    mos_str fixed = decoded(wanted);
    fits = text->bytes == fixed->bytes && !memcmp(text->text, fixed->text, fixed->bytes);
    mos_str_drop(fixed);
    mos_str_drop(text);
  }
  if (fits && !next_part(&in, stop, &given)) return true;
  while (count) mos_str_drop(found[--count]);
  return false;
}

mos_view mos_route_none(mos_str path) {
#if defined(MOS_DEVELOP)
  static const char start[] = "no `route` matches ";
  mos_str first = mos_str_ascii(start, sizeof start - 1), text = MOS_FORMAT(MOS_S(first), MOS_S(path));
  mos_warned("router.none", text->text, NULL, 0);
  mos_str_drop(text);
  mos_str_drop(first);
#else
  MOS_UNUSED(path);
#endif
  return MOS_NO_VIEW;
}

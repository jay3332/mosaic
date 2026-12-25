// bind: zlib.h --link z
// Writes a compressed file and reads it again.

#include <stdio.h>
#include <stdlib.h>

#define CHECK(it) \
  if (!(it)) printf("%d: %s\n", __LINE__, #it), exit(1)

static int is(const char *a, const char *b) { return a && !strcmp(a, b); }

int main(int count, char **args) {
  (void)count;
  // The check that everybody has for these sums.
  const uint8_t *digits = (const uint8_t *)"123456789";
  CHECK(m_crc32(0, digits, 9) == 0xCBF43926);
  CHECK(m_adler32(1, digits, 9) == 0x091E01DE);
  CHECK(m_crc32_z(m_crc32_z(0, digits, 4), digits + 4, 5) == 0xCBF43926);
  CHECK(is(m_zlibVersion(), c_ZLIB_VERSION()));
  CHECK(m_compressBound(1000) > 1000);

  void *file = m_gzopen(args[1], "wb9");
  CHECK(file);
  CHECK(m_gzwrite(file, digits, 9) == 9);
  CHECK(m_gzputs(file, "text") == 4);
  CHECK(m_gzputc(file, '!') == '!');
  CHECK(m_gztell(file) == 14);
  close_GzFile(file);

  file = m_gzopen(args[1], "rb");
  CHECK(file);
  int sum = 0, c = 0, bytes = 0;
  while ((c = m_gzgetc(file)) >= 0) sum += c, bytes++;
  CHECK(bytes == 14);
  CHECK(sum == 477 + 't' + 'e' + 'x' + 't' + '!');
  CHECK(m_gzeof(file) == 1);
  int32_t code = 1;
  CHECK(is(m_gzerror(file, &code), "") && code == c_Z_OK());
  CHECK(m_gzrewind(file) == 0 && m_gzgetc(file) == '1');
  close_GzFile(file);

  CHECK(!m_gzopen("/not/there", "rb"));
  return 0;
}

// bind: curl/curl.h --link curl
// Asks for a file that is there and for one that isn't, and takes addresses apart. Nothing goes over the network.

#include <stdio.h>
#include <stdlib.h>

#define CHECK(it) \
  if (!(it)) printf("%d: %s\n", __LINE__, #it), exit(1)

static int is(const char *a, const char *b) { return a && !strcmp(a, b); }

int main(int count, char **args) {
  (void)count;
  FILE *file = fopen(args[1], "w");
  fputs("twelve bytes", file);
  fclose(file);

  CHECK(m_curl_global_init(c_CURL_GLOBAL_DEFAULT()) == c_CURLE_OK());
  void *curl = m_curl_easy_init();
  CHECK(curl);
  // Mosaic frees a text after the call, so the library has to copy it.
  char *url = malloc(strlen(args[1]) + 8);
  strcat(strcpy(url, "file://"), args[1]);
  CHECK(m_curl_easy_setopt_string(curl, c_CURLOPT_URL(), url) == c_CURLE_OK());
  CHECK(m_curl_easy_setopt_int64(curl, c_CURLOPT_NOBODY(), 1) == c_CURLE_OK());
  CHECK(m_curl_easy_perform(curl) == c_CURLE_OK());
  int64_t length = 0;
  CHECK(m_curl_easy_getinfo_int64(curl, e_Curlinfo_content_length_download_t(), &length) == c_CURLE_OK());
  CHECK(length == 12);
  double time = -1;
  CHECK(m_curl_easy_getinfo_float(curl, e_Curlinfo_total_time(), &time) == c_CURLE_OK());
  CHECK(time >= 0 && time < 100);

  void *copy = m_curl_easy_duphandle(curl);
  CHECK(copy);
  CHECK(m_curl_easy_setopt_string(copy, c_CURLOPT_URL(), "file:///not/there") == c_CURLE_OK());
  uint32_t code = m_curl_easy_perform(copy);
  CHECK(code == c_CURLE_FILE_COULDNT_READ_FILE());
  CHECK(m_curl_easy_strerror(code));
  close_Curl(copy);

  void *text = m_curl_easy_escape(curl, "a b&c", 0);
  CHECK(is(m_curl_text(text, ""), "a%20b%26c"));
  close_CurlText(text);
  int outlength = 0;
  text = m_curl_easy_unescape(curl, "a%20b", 0, &outlength);
  CHECK(is(m_curl_text(text, ""), "a b") && outlength == 3);
  close_CurlText(text);

  void *address = m_curl_url();
  CHECK(address);
  CHECK(m_curl_url_set(address, e_CURLUPart_url(), "https://example.com:81/a?b", 0) == e_CURLUcode_ok());
  CHECK(m_curl_url_get(address, e_CURLUPart_host(), &text, 0) == e_CURLUcode_ok());
  CHECK(is(m_curl_text(text, ""), "example.com"));
  close_CurlText(text);
  text = NULL;
  CHECK(m_curl_url_get(address, e_CURLUPart_user(), &text, 0) == e_CURLUcode_no_user());
  CHECK(!text);

  // Two texts in a list, which the first call begins with nothing.
  void *list = m_curl_slist_append(NULL, "a: b");
  list = m_curl_slist_append(list, "c: d");
  CHECK(list);
  CHECK(m_curl_easy_setopt_slist(curl, c_CURLOPT_HTTPHEADER(), list) == c_CURLE_OK());
  close_Curl(curl);
  m_curl_slist_free_all(list);
  close_Curlu(address);
  free(url);
  m_curl_global_cleanup();
}

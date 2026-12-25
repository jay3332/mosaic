// bind: SDL2/SDL.h --include /usr/include/SDL2 --link SDL2
// Opens a window that nobody sees, draws, and saves and loads a picture.

#include <stdio.h>
#include <stdlib.h>

#define CHECK(it) \
  if (!(it)) printf("%d: %s\n", __LINE__, #it), exit(1)

static int is(const char *a, const char *b) { return a && !strcmp(a, b); }

int main(int count, char **args) {
  (void)count;
  CHECK(m_SDL_Init(c_SDL_INIT_VIDEO()) == 0);
  CHECK(is(m_SDL_GetCurrentVideoDriver(), "dummy"));

  void *window = m_SDL_CreateWindow("A window", 0, 0, 64, 48, c_SDL_WINDOW_HIDDEN());
  CHECK(window);
  CHECK(is(m_SDL_GetWindowTitle(window), "A window"));
  int32_t w = 0, h = 0;
  m_SDL_GetWindowSize(window, &w, &h);
  CHECK(w == 64 && h == 48);
  struct SDL_Rect bounds = {0};
  CHECK(m_SDL_GetDisplayBounds(0, &bounds) == 0);
  CHECK(bounds.w > 0 && bounds.h > 0);

  void *surface = m_SDL_CreateRGBSurfaceWithFormat(0, 8, 4, 32, c_SDL_PIXELFORMAT_ARGB8888());
  CHECK(surface);
  CHECK(m_SDL_FillRect(surface, NULL, 0xff102030) == 0);
  CHECK(m_SDL_SetColorKey(surface, (int)c_SDL_TRUE(), 0xff102030) == 0);
  uint32_t key = 0;
  CHECK(m_SDL_GetColorKey(surface, &key) == 0 && key == 0xff102030);
  void *file = m_SDL_RWFromFile(args[1], "wb");
  CHECK(file);
  CHECK(m_SDL_SaveBMP_RW(surface, file, 0) == 0);
  close_SdlRWops(file);
  file = m_SDL_RWFromFile(args[1], "rb");
  CHECK(file);
  CHECK(m_SDL_RWsize(file) > 8 * 4 * 3);
  void *again = m_SDL_LoadBMP_RW(file, 0);
  CHECK(again);
  close_SdlRWops(file);
  close_SdlSurface(again);

  void *renderer = m_SDL_CreateSoftwareRenderer(surface);
  CHECK(renderer);
  void *texture = m_SDL_CreateTexture(renderer, c_SDL_PIXELFORMAT_ARGB8888(), (int)c_SDL_TEXTUREACCESS_TARGET(), 16, 16);
  CHECK(texture);
  uint8_t r = 0, g = 0, b = 0, a = 0;
  CHECK(m_SDL_SetRenderDrawColor(renderer, 1, 2, 3, 4) == 0);
  CHECK(m_SDL_GetRenderDrawColor(renderer, &r, &g, &b, &a) == 0);
  CHECK(r == 1 && g == 2 && b == 3 && a == 4);
  CHECK(m_SDL_RenderClear(renderer) == 0);
  m_SDL_RenderPresent(renderer);
  close_SdlTexture(texture);
  close_SdlRenderer(renderer);
  close_SdlSurface(surface);

  void *path = m_SDL_GetBasePath();
  CHECK(path);
  close_SdlText(path);
  CHECK(m_SDL_LoadBMP_RW(m_SDL_RWFromFile("nothere", "rb"), 0) == NULL);
  CHECK(m_SDL_GetError()[0]);
  close_SdlWindow(window);
  m_SDL_Quit();
}

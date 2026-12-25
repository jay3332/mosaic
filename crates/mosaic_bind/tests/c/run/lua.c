// bind: ./run/lua.h --link lua5.4
// Runs a script, gives it values, reads others back, and has one that fails.

#include <stdio.h>
#include <stdlib.h>

#define CHECK(it) \
  if (!(it)) printf("%d: %s\n", __LINE__, #it), exit(1)

static int is(const char *a, const char *b) { return a && !strcmp(a, b); }

static int call(void *state, int nargs, int nresults) {
  return m_lua_pcallk(state, nargs, nresults, 0, 0, NULL);
}

int main(void) {
  void *state = m_luaL_newstate();
  CHECK(state);
  m_luaL_openlibs(state);
  CHECK(m_lua_version(state) == c_LUA_VERSION_NUM());

  const char script[] = "local name, count = ... return name:rep(count, '-'), count / 2, #name == 2";
  CHECK(m_luaL_loadbufferx(state, (const uint8_t *)script, sizeof script - 1, "script", NULL) == c_LUA_OK());
  CHECK(is(m_lua_pushlstring(state, (const uint8_t *)"a\0b", 2), "a"));
  m_lua_pushinteger(state, 3);
  CHECK(call(state, 2, c_LUA_MULTRET()) == c_LUA_OK());
  CHECK(m_lua_gettop(state) == 3);
  uint64_t len = 0;
  m_lua_tolstring(state, 1, &len);
  CHECK(len == 8);
  int isnum = 0;
  CHECK(m_lua_tonumberx(state, 2, &isnum) == 1.5 && isnum);
  m_lua_tointegerx(state, 2, &isnum);
  CHECK(!isnum);
  CHECK(m_lua_type(state, 3) == c_LUA_TBOOLEAN() && m_lua_toboolean(state, 3));
  CHECK(is(m_lua_typename(state, c_LUA_TTABLE()), "table"));
  m_lua_settop(state, 0);

  CHECK(m_luaL_loadstring(state, "error('no', 0)") == c_LUA_OK());
  CHECK(call(state, 0, 0) == c_LUA_ERRRUN());
  CHECK(is(m_lua_tolstring(state, -1, &len), "no") && len == 2);
  CHECK(m_luaL_loadstring(state, "1 +") == c_LUA_ERRSYNTAX());

  // `none` for the name is standard input, so a file is one that isn't there.
  CHECK(m_luaL_loadfilex(state, "nothere.lua", NULL) == c_LUA_ERRFILE());
  close_LuaState(state);
}

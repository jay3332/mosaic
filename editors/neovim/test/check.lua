-- Run by neovim.test.mjs in a Neovim that has nothing but these files: nvim --clean -l check.lua <root of the repository>

local root = arg[1]
vim.opt.swapfile = false
vim.opt.more = false

local failures = {}
local function check(name, actual, expected)
  if not vim.deep_equal(actual, expected) then
    failures[#failures + 1] = ('%s: %s instead of %s'):format(name, vim.inspect(actual), vim.inspect(expected))
  end
end

local function captures(row, column)
  return vim
    .iter(vim.treesitter.get_captures_at_pos(0, row - 1, column - 1))
    :map(function(c)
      return c.lang == 'mosaic' and c.capture or c.lang
    end)
    :totable()
end

vim.cmd.edit(root .. '/examples/counter.mos')
check('file type', vim.bo.filetype, 'mosaic')
check('comments', vim.bo.commentstring, '// %s')
check('colors are on', vim.treesitter.highlighter.active[vim.api.nvim_get_current_buf()] ~= nil, true)
vim.treesitter.get_parser(0):parse(true)
check('a keyword', vim.list_contains(captures(3, 8), 'keyword.type'), true)
check('a component', captures(3, 18)[#captures(3, 18)], 'type')
check('documentation is Markdown', vim.list_contains(vim.tbl_keys(vim.treesitter.get_parser(0):children()), 'markdown'), true)

for _, name in ipairs({ 'highlights', 'folds', 'indents', 'injections', 'locals', 'textobjects' }) do
  local ok, query = pcall(vim.treesitter.query.get, 'mosaic', name)
  check(name .. '.scm', ok and query ~= nil or query, true)
end

check('a component folds', vim.treesitter.foldexpr(3), '>1')
vim.cmd('setlocal foldmethod=expr')
check('folds show', vim.wait(5000, function() return vim.fn.foldlevel(3) == 1 end, 10), true)

-- Files whose indentation is gone get it back, line by line.
for _, file in ipairs(vim.fn.globpath(root .. '/examples,' .. root .. '/std', '**/*.mos', false, true)) do
  vim.cmd.edit(file)
  local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  local text = table.concat(lines, '\n')
  -- Text and comments of several lines are left alone.
  if #lines < 1500 and not text:find('"""', 1, true) and not text:find('/*', 1, true) then
    vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.tbl_map(vim.trim, lines))
    vim.cmd('silent normal! gg=G')
    for i, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
      check(vim.fs.basename(file) .. ':' .. i, line, lines[i])
    end
    vim.bo.modified = false
  end
end

-- The language server.
vim.cmd.edit(root .. '/examples/counter.mos')
vim.api.nvim_win_set_cursor(0, { 5, 0 })
local ready = vim.wait(10000, function()
  local client = vim.lsp.get_clients({ bufnr = 0, name = 'mosaic' })[1]
  return client ~= nil and client.initialized == true
end)
check('the server runs', ready, true)
local opened
vim.ui.open = function(url)
  opened = url
end
vim.cmd.MosaicPreview()
vim.wait(5000, function()
  return opened ~= nil
end)
check('the preview', opened, 'http://127.0.0.1/counter.mos?line=4')

for _, failure in ipairs(failures) do
  io.stderr:write(failure, '\n')
end
os.exit(#failures == 0 and 0 or 1)

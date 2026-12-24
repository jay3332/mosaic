--- Indentation by brackets: a line is one step further in than the line with the bracket around it.

local M = {}

local OPEN = { ['('] = true, ['['] = true, ['{'] = true }
local CLOSE = { [')'] = true, [']'] = true, ['}'] = true }

--- The code of a line, without comments and with nothing between quotes.
--- @param line string
--- @return string
local function code(line)
  local out = {}
  local from = 1
  while true do
    local at = line:find('["\'/]', from)
    if not at then
      out[#out + 1] = line:sub(from)
      break
    end
    out[#out + 1] = line:sub(from, at - 1)
    local c, after = line:sub(at, at), line:sub(at + 1, at + 1)
    if c == '/' and after == '/' then
      break
    elseif c == '/' and after == '*' then
      local _, last = line:find('*/', at + 2, true)
      from = (last or #line) + 1
    elseif c == '/' then
      out[#out + 1] = c
      from = at + 1
    else
      out[#out + 1] = c .. c
      from = at + 1
      while from <= #line and line:sub(from, from) ~= c do
        from = from + (line:sub(from, from) == '\\' and 2 or 1)
      end
      from = from + 1
    end
  end
  return vim.trim(table.concat(out))
end

--- How many brackets a piece of code closes that were open before it, and leaves open after it.
--- @param text string
--- @return integer closed
--- @return integer opened
local function brackets(text)
  local closed, opened = 0, 0
  for c in text:gmatch('[%(%)%[%]{}]') do
    if OPEN[c] then
      opened = opened + 1
    elseif opened > 0 then
      opened = opened - 1
    else
      closed = closed + 1
    end
  end
  return closed, opened
end

--- Whether the code goes on in the next line.
--- @param text string
local function unfinished(text)
  return text:find('[=+*/|^&-]$') ~= nil
    -- Not the unit, as in `100%`.
    or text:find('[^%d]%%$') ~= nil
    or text:find('[=-]>$') ~= nil
    or text:find('??', -2, true) ~= nil
    or text:find(' [<>]$') ~= nil
end

--- Whether a line belongs to the one above: `.name()`, or an operator.
--- @param text string
--- @param above string
local function continues(text, above)
  if above == '' or above:find('[,({%[;]$') then
    return false
  end
  return text:find('^%.[%a_]') ~= nil or text:find('^[&|?][&|?]') ~= nil or text:find('^[+*/%%] ') ~= nil
end

--- Whether a line starts inside a comment or a string of several lines. Only the parser knows.
--- @param lnum integer
local function is_text(lnum)
  local ok, node = pcall(vim.treesitter.get_node, { pos = { lnum - 1, 0 }, ignore_injections = true })
  while ok and node do
    if node:type() == 'multiline_string' or node:type() == 'block_comment' then
      return node:start() < lnum - 1
    end
    node = node:parent()
  end
  return false
end

--- The last line with code before another.
--- @param lnum integer
--- @return integer lnum, or 0 if there is none
--- @return string code
local function previous(lnum)
  for i = lnum - 1, 1, -1 do
    local text = code(vim.fn.getline(i))
    if text ~= '' then
      return i, text
    end
  end
  return 0, ''
end

--- @param lnum integer
--- @return integer columns, or -1 to leave the line as it is
function M.of(lnum)
  if is_text(lnum) then
    return -1
  end
  local step = vim.fn.shiftwidth()
  local text = code(vim.fn.getline(lnum))
  local closes = CLOSE[text:sub(1, 1)]
  local first, first_text = previous(lnum)
  local further = not closes and (unfinished(first_text) or continues(text, first_text)) and step or 0

  -- Upwards to the innermost bracket that is still open, or to a line beside this one.
  local missing = 0
  local i, line = first, first_text
  while i > 0 do
    local closed, opened = brackets(line)
    if opened > missing then
      return vim.fn.indent(i) + (closes and 0 or step) + further
    end
    missing = missing - opened + closed
    local above, above_text = previous(i)
    if missing == 0 and not closes and not unfinished(above_text) and not continues(line, above_text) then
      return vim.fn.indent(i) + further
    end
    i, line = above, above_text
  end
  return 0
end

function M.expr()
  return M.of(vim.v.lnum)
end

return M

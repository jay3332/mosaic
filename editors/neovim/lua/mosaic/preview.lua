local M = {}

--- Asks the language server for a page that shows the file, and opens it.
function M.open()
  local client = vim.lsp.get_clients({ bufnr = 0, name = 'mosaic' })[1]
  if not client then
    vim.notify('The preview needs the mosaic language server, which is not running for this file.', vim.log.levels.WARN)
    return
  end
  local params = vim.lsp.util.make_position_params(0, client.offset_encoding)
  client:request('mosaic/preview', params, function(err, result)
    if err then
      vim.notify('mosaic could not make the preview: ' .. err.message, vim.log.levels.ERROR)
    elseif not result or result == vim.NIL then
      vim.notify('This file has no component to show.', vim.log.levels.INFO)
    else
      vim.ui.open(result.url)
    end
  end)
end

return M

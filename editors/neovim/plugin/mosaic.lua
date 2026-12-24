if vim.g.loaded_mosaic then
  return
end
vim.g.loaded_mosaic = true

vim.filetype.add({ extension = { mos = 'mosaic', mosaic = 'mosaic' } })

-- `vim.g.mosaic_lsp = false` in init.lua turns this off. Without the program there would be an error for every file.
if vim.g.mosaic_lsp ~= false and vim.lsp.enable and vim.fn.executable('mosaic') == 1 then
  vim.lsp.enable('mosaic')
end

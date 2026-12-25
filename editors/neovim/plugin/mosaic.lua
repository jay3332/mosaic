if vim.g.loaded_mosaic then
  return
end
vim.g.loaded_mosaic = true

vim.filetype.add({ extension = { mos = 'mosaic', mosaic = 'mosaic' } })

-- `vim.g.mosaic_lsp = false` in init.lua turns this off. Without the program there would be an error for every file.
if vim.g.mosaic_lsp ~= false and vim.lsp.enable and vim.fn.executable('mosaic') == 1 then
  vim.lsp.enable('mosaic')
end

-- What only the language server knows. Color schemes have no names for these, but for what is most like them.
for kind, group in pairs({ component = '@type', state = '@variable.member', token = '@constant', event = '@function' }) do
  vim.api.nvim_set_hl(0, ('@lsp.type.%s.mosaic'):format(kind), { link = group, default = true })
end

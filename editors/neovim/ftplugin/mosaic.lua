if vim.b.did_ftplugin then
  return
end
vim.b.did_ftplugin = true

vim.bo.commentstring = '// %s'
vim.bo.comments = 's1:/*,mb:*,ex:*/,:///,://!,://'
vim.bo.expandtab = true
vim.bo.shiftwidth = 2
vim.bo.softtabstop = 2
vim.bo.suffixesadd = '.mos,.mosaic'
-- Continue comments on Enter, but don't break code.
vim.opt_local.formatoptions:remove('t')
vim.opt_local.formatoptions:append('croql')

-- Does nothing until the parser is built: see editors/README.md.
-- Folds show with `:set foldmethod=expr`.
if pcall(vim.treesitter.start) then
  vim.opt_local.foldexpr = 'v:lua.vim.treesitter.foldexpr()'
end

vim.api.nvim_buf_create_user_command(0, 'MosaicPreview', function()
  require('mosaic.preview').open()
end, { desc = 'Show this file in the browser while it is edited' })

vim.b.undo_ftplugin = table.concat({
  'setlocal commentstring< comments< expandtab< shiftwidth< softtabstop< suffixesadd< formatoptions< foldexpr<',
  'silent! delcommand -buffer MosaicPreview',
  'lua pcall(vim.treesitter.stop)',
}, ' | ')

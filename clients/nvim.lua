-- Source once from init.lua. Re-sourcing replaces the autocommand.
local group = vim.api.nvim_create_augroup('Lang198x', {clear = true})
vim.api.nvim_create_autocmd({'BufReadPost','BufNewFile'}, {
  group = group, pattern = {'*.amos.txt', '*.asm', '*.ca65', '*.ab3'},
  callback = function(ev)
    vim.lsp.start({
      name = 'lang198x',
      cmd = {vim.env.LANG198X_LSP or 'lang198x-lsp'},
      root_dir = vim.fn.getcwd(),
      init_options = { associations = {
        ['.amos.txt'] = 'amos-pro-2.00-observed',
        ['.ab3'] = 'amiblitz-3.15.0',
        ['.ca65'] = vim.g.lang198x_ca65 or 'ca65:6502',
        ['.asm'] = vim.g.lang198x_z80 or 'pasmonext-0.1.3'
      }}
    }, {bufnr = ev.buf})
  end
})

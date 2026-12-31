require('builtin.surround').setup()

-- Under vscode-neovim, VSCode owns the UI, options and most keys.
if vim.g.vscode then return end

require("builtin.minimap").setup({
  width = 7,
  columns_per_dot = 8,
})

for _, mod in ipairs({ 'options', 'keymap', 'autocmds', 'statusline', 'neovide' }) do
  require('builtin.' .. mod)
end
vim.cmd.colorscheme('onedark')

require("builtin.surround").setup()

if vim.g.vscode == nil then
  require("builtin.better_gx")
  require("builtin.keymap")
  require("builtin.open_gui_expr")

  require("builtin.neovide")
  require("builtin.options")
  require("builtin.wsl")

  local gvimrc = vim.fn.expand("$HOME/dotfiles/dots/core/home/vim/gvimrc.vim")

  if vim.fn.filereadable(gvimrc) == 1 then
    vim.cmd.source(gvimrc)
  end
end

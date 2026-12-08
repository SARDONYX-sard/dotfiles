-- Set <space> as the leader key
-- See `:help mapleader`
--  NOTE: Must happen before plugins are required (otherwise wrong leader will be used)
vim.g.mapleader = ' '
vim.g.maplocalleader = ' '

-- [[ Basic Keymaps ]]

-- Keymaps for better default experience
-- See `:help vim.keymap.set()`
vim.keymap.set({ 'n', 'v' }, '<Space>', '<Nop>', { silent = true })
vim.keymap.set('n', 'Y', 'y$', { desc = 'Yanks without line breaks to increase convenience' })

-- swap ; and :
vim.keymap.set('n', ';', ':', { desc = 'command' })
vim.keymap.set('n', ':', ';', {})
vim.keymap.set('v', ';', ':', { desc = 'command' })
vim.keymap.set('v', ':', ';', {})

-- smooth j,k moving
vim.keymap.set('n', 'j', 'gj', { silent = true })
vim.keymap.set('n', 'gj', 'j', { silent = true })
vim.keymap.set('n', 'k', 'gk', { silent = true })
vim.keymap.set('n', 'gk', 'k', { silent = true })
vim.keymap.set('n', '$', 'g$', { silent = true })
vim.keymap.set('n', 'g$', '$', { silent = true })
vim.keymap.set('v', 'j', 'gj', { silent = true })
vim.keymap.set('v', 'gj', 'j', { silent = true })
vim.keymap.set('v', 'k', 'gk', { silent = true })
vim.keymap.set('v', 'gk', 'k', { silent = true })
vim.keymap.set('v', '$', 'g$', { silent = true })
vim.keymap.set('v', 'g$', '$', { silent = true })

--The same keymaps I`m setting up in VSCode Vim
vim.keymap.set('n', '<leader>q', ':q!<CR>', { silent = true, desc = 'Quit window(buffers)' })
vim.keymap.set('n', '<leader>w', ':w!<CR>', { silent = true, desc = 'Write file' })

local opts = { noremap = true, silent = true, desc = 'to Normal mode' }
for _, lhs in ipairs({ "jk", "kj", "jj" }) do
  vim.keymap.set("i", lhs, "<Esc>", opts)
end

-- Move current line to up/down `Alt+j/k` like VSCode
-- - Ref: https://vim.fandom.com/wiki/Moving_lines_up_or_down
vim.keymap.set('n', '<A-j>', ':m .+1<CR>==', { silent = true, desc = 'move line down' })
vim.keymap.set('n', '<A-k>', ':m .-2<CR>==', { silent = true, desc = 'move line up' })
vim.keymap.set('i', '<A-j>', '<Esc>:m .-2<CR>==', { silent = true, desc = 'move line down' })
vim.keymap.set('i', '<A-k>', '<Esc>:m .-2<CR>==', { silent = true, desc = 'move line up' })
vim.keymap.set('v', '<A-j>', ":m '>+1<CR>gv=gv", { silent = true, desc = 'move line down' })
vim.keymap.set('v', '<A-k>', ":m '<-2<CR>gv=gv", { silent = true, desc = 'move line up' })

-- Diagnostic keymaps
vim.keymap.set('n', '[d', vim.diagnostic.goto_prev, { desc = 'Go to previous diagnostic message' })
vim.keymap.set('n', ']d', vim.diagnostic.goto_next, { desc = 'Go to next diagnostic message' })
vim.keymap.set('n', '<leader>D', vim.diagnostic.open_float, { desc = 'Open [D]iagnostic current line' })
vim.keymap.set('n', '<leader>d', vim.diagnostic.setloclist, { desc = 'Open [d]iagnostics list' })

-- Highlight keymaps
--
-- quote string refferences
-- `:help :put`
-- See: https://stackoverflow.com/questions/24164365/vimscript-quotes-in-strings-when-used-as-expressions
vim.keymap.set('n', '<leader>h',
  ":execute(&hls && v:hlsearch ? 'noh|echo ''Highlight: Off'' ' : 'set hls|echo ''Highlight: On'' ')<CR>",
  { silent = true, desc = 'Toggle [h]ighlight' }
)

-- General buffer keymaps
--See: https://stackoverflow.com/questions/4545275/vim-close-all-buffers-but-this-one
vim.keymap.set('n', '<space>c', ':bdelete<CR>', { silent = true, desc = 'Buffer: [c]lose' })
vim.keymap.set('n', '<space>bl', ':%bd|e#|bd#<CR>', { silent = true, desc = 'Buffer: [l]ast only ' })

-- NOTE: Always load these keymaps first to make it easier to correct and edit plugin settings in case of errors.
vim.keymap.set('n', '<space>v', function()
  -- I'm clenching errors in pcall to prevent buff errors in `editorconfig.nvim`.
  pcall(vim.cmd.edit, debug.getinfo(1, 'S').short_src)
end, { desc = '[v]iew & edit init.lua' })

vim.keymap.set('n', '<space>V', function()
  local pwd = vim.fn.expand '%:p:h'

  if vim.fn.executable 'explorer.exe' == 1 and vim.fn.executable 'powershell.exe' == 1 then
    if vim.fn.has 'win32' == 1 then
      vim.fn.system('explorer.exe ' .. pwd)
      return
    else
      if vim.fn.has 'wsl' == 1 then
        pwd = vim.fn.system("bash -c 'wslpath -w " .. pwd .. "'")
      elseif vim.fn.has 'win32unix' == 1 then
        pwd = vim.fn.system("bash -c 'cygpath -w " .. pwd .. "'")
      end
      -- NOTE: Cannot jump to path location correctly without powershell.
      vim.fn.system("powershell.exe -c 'explorer.exe " .. pwd .. "'")
      return
    end
  elseif vim.fn.has 'linux' == 1 and vim.fn.executable 'xdg-open' == 1 then
    vim.fn.system('xdg-open ' .. pwd)
    return
  elseif vim.fn.has 'mac' == 1 and vim.fn.executable 'open' == 1 then
    vim.fn.system('open ' .. pwd)
    return
  end

  vim.notify(
    'Failed to open the directory(' .. pwd .. ') because there is no expected command',
    vim.log.levels.ERROR,
    { title = 'init.lua' }
  )
end, { desc = '[V]iew(Open) current dir with GUI' })

-- Kept in step with the keymaps in vim/vimrc.vim.
-- Leader must be set before plugins are required.
vim.g.mapleader = ' '
vim.g.maplocalleader = ' '

local function toggle_netrw()
  local netrw = vim.tbl_filter(function(buf)
    return vim.bo[buf].filetype == 'netrw'
  end, vim.api.nvim_list_bufs())
  if #netrw == 0 then
    -- Git root, else the file's directory (plain :Lexplore uses the cwd).
    local dir = vim.fs.root(0, '.git') or vim.fn.expand('%:p:h')
    vim.cmd('silent Lexplore ' .. vim.fn.fnameescape(vim.fs.normalize(dir)))
  end
  for _, buf in ipairs(netrw) do
    vim.api.nvim_buf_delete(buf, { force = true })
  end
end

-- Show the current file in the file manager: selected in Explorer on Windows,
-- otherwise just open its directory.
local function reveal()
  local file = vim.fn.expand('%:p')
  if vim.fn.has('win32') == 1 and file ~= '' then
    vim.system({ 'explorer.exe', '/select,' .. file })
  else
    vim.ui.open(vim.fn.expand('%:p:h'))
  end
end

local function toggle_highlight()
  local on = vim.v.hlsearch == 0
  vim.o.hlsearch = true
  vim.v.hlsearch = on and 1 or 0
  vim.notify('Highlight: ' .. (on and 'On' or 'Off'))
end

---@type [string|string[], string, string|function, string?][] modes, lhs, rhs, desc
local maps = {
  { { 'n', 'x' }, '<Space>', '<Nop>' },
  { 'n', 'Y', 'y$', 'Yank to end of line' },
  { 'n', '<leader>q', '<Cmd>quitall!<CR>', 'Quit all' },
  { 'n', '<leader>w', '<Cmd>write<CR>', 'Write file' },
  { 'n', '<leader>c', '<Cmd>bdelete<CR>', 'Buffer: [c]lose' },
  { 'n', '<leader>bl', '<Cmd>%bd|e#|bd#<CR>', 'Buffer: [l]ast only' },
  { 'n', '<S-h>', '<Cmd>bprevious<CR>', 'Buffer: previous' },
  { 'n', '<S-l>', '<Cmd>bnext<CR>', 'Buffer: next' },
  { 'n', '<leader>e', toggle_netrw, 'Toggle [e]xplorer (netrw)' },
  { 'n', '<leader>h', toggle_highlight, 'Toggle search [h]ighlight' },
  { 'n', '<leader>D', vim.diagnostic.open_float, 'Open [D]iagnostic of current line' },
  { 'n', '<leader>d', vim.diagnostic.setloclist, 'Open [d]iagnostics list' },
  { 'n', '<leader>v', function() vim.cmd.edit(vim.env.MYVIMRC) end, '[v]iew & edit init.lua' },
  { 'n', '<leader>rv', '<Cmd>source $MYVIMRC<CR>', '[r]eload init.lua' },
  { 'n', '<leader>V', reveal, '[V]iew current file in file manager' },
  -- Move current line up/down like VSCode. Ref: https://vim.fandom.com/wiki/Moving_lines_up_or_down
  { 'n', '<A-j>', ':m .+1<CR>==', 'Move line down' },
  { 'n', '<A-k>', ':m .-2<CR>==', 'Move line up' },
  { 'i', '<A-j>', '<Esc>:m .+1<CR>==gi', 'Move line down' },
  { 'i', '<A-k>', '<Esc>:m .-2<CR>==gi', 'Move line up' },
  { 'x', '<A-j>', ":m '>+1<CR>gv=gv", 'Move lines down' },
  { 'x', '<A-k>', ":m '<-2<CR>gv=gv", 'Move lines up' },
}
for _, lhs in ipairs({ 'jj', 'jk', 'kj' }) do
  table.insert(maps, { 'i', lhs, '<Esc>', 'Normal mode' })
end
-- Auto-close brackets and quotes (like VSCode).
for _, pair in ipairs({ '{}', '[]', '()', '""', "''" }) do
  table.insert(maps, { 'i', pair:sub(1, 1), pair .. '<Left>', 'Auto-close ' .. pair })
end

for _, m in ipairs(maps) do
  vim.keymap.set(m[1], m[2], m[3], { silent = true, desc = m[4] })
end

-- Swap each pair both ways: `;` opens the cmdline, j/k/$ move by display line.
for _, pair in ipairs({ { ';', ':' }, { 'j', 'gj' }, { 'k', 'gk' }, { '$', 'g$' } }) do
  vim.keymap.set({ 'n', 'x' }, pair[1], pair[2])
  vim.keymap.set({ 'n', 'x' }, pair[2], pair[1])
end

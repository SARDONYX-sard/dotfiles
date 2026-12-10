-- mode | buffer path | filetype │ encoding(EOL) │ line/total:col (%) size
-- Same layout as the statusline in vim/vimrc.vim; colors come from colors/onedark.lua.
local M = {}

---@type table<string, [string, string]> mode() -> label, highlight
local modes = {
  n = { 'NORMAL', 'StlNormal' }, i = { 'INSERT', 'StlInsert' }, R = { 'REPLACE', 'StlReplace' },
  v = { 'VISUAL', 'StlVisual' }, V = { 'V-LINE', 'StlVisual' }, ['\22'] = { 'V-BLOCK', 'StlVisual' },
  s = { 'SELECT', 'StlVisual' }, S = { 'S-LINE', 'StlVisual' }, ['\19'] = { 'S-BLOCK', 'StlVisual' },
  c = { 'COMMAND', 'StlCommand' }, t = { 'TERMINAL', 'StlTerminal' },
}
local eols = { dos = 'CRLF', unix = 'LF', mac = 'CR' }

local function size()
  local bytes = vim.fn.line2byte(vim.fn.line('$') + 1) - 1
  if bytes <= 0 then return '' end
  local i = 1
  while bytes >= 1024 and i < 4 do
    bytes, i = bytes / 1024, i + 1
  end
  return ('%.1f%s'):format(bytes, ({ 'B', 'KB', 'MB', 'GB' })[i])
end

function M.render()
  local mode = vim.fn.mode()
  local m = modes[mode] or { mode:upper(), 'StlNormal' }
  local enc = vim.bo.fileencoding ~= '' and vim.bo.fileencoding or vim.o.encoding
  return table.concat({
    ('%%#%s# %s '):format(m[2], m[1]),
    '%#StlFile# %n %<%F%m%r%h%w ',
    '%=',
    ('%%#StlInfo# %%Y │ %s(%s) │ %%l/%%L:%%v (%%p%%%%) %s '):format(enc, eols[vim.bo.fileformat], size()),
  })
end

vim.o.statusline = "%!v:lua.require'builtin.statusline'.render()"

return M

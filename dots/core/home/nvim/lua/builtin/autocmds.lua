local group = vim.api.nvim_create_augroup('builtin', {})

---@param event string|string[]
---@param opts table nvim_create_autocmd() options (group is filled in)
local function au(event, opts)
  opts.group = group
  vim.api.nvim_create_autocmd(event, opts)
end

au('CursorHold', { command = 'checktime', desc = 'Reload files changed outside' })

au('BufReadPost', {
  desc = 'Jump to the last edit position',
  callback = function(ev)
    local mark = vim.api.nvim_buf_get_mark(ev.buf, '"')
    if mark[1] > 1 and mark[1] <= vim.api.nvim_buf_line_count(ev.buf) and not vim.bo[ev.buf].filetype:find('commit') then
      pcall(vim.api.nvim_win_set_cursor, 0, mark)
    end
  end,
})

-- Without file args: reopen the last file, and follow each buffer's directory.
if vim.fn.argc() == 0 then
  au('VimEnter', { nested = true, command = 'silent! edit #<1' })
  au('BufReadPost', { command = "silent! execute 'cd' fnameescape(expand('%:p:h'))" })
end

-- Like VSCode editor.renderLineHighlightOnlyWhenFocus.
au({ 'WinEnter', 'BufWinEnter' }, { command = 'setlocal cursorline' })
au('WinLeave', { command = 'setlocal nocursorline' })

-- Like VSCode files.trimTrailingWhitespace / files.trimFinalNewlines
-- (files.insertFinalNewline is Vim's default 'fixeol').
au('BufWritePre', {
  desc = 'Trim trailing whitespace and final blank lines',
  callback = function()
    if vim.bo.binary or not vim.bo.modifiable then return end
    local view = vim.fn.winsaveview()
    vim.cmd([[keeppatterns %s/\s\+$//e | keeppatterns %s/\n\+\%$//e]])
    vim.fn.winrestview(view)
  end,
})

-- Binary edit (xxd) for `nvim -b` or these extensions.
au('BufReadPre', { pattern = { '*.bin', '*.exe', '*.hkt', '*.hkx' }, command = 'setlocal binary' })
au('BufReadPost', { command = "if &binary | execute 'silent %!xxd -g 1' | setlocal filetype=xxd | endif" })
au('BufWritePre', { command = "if &binary | execute '%!xxd -r' | endif" })
au('BufWritePost', { command = "if &binary | execute 'silent %!xxd -g 1' | setlocal nomodified | endif" })

-- WSL: also copy yanks to the Windows clipboard (avoids the `display ":0"` error).
-- Ref: https://github.com/Microsoft/WSL/issues/892
local clip = '/mnt/c/Windows/System32/clip.exe'
if vim.env.WSL_DISTRO_NAME and vim.fn.executable(clip) == 1 then
  au('TextYankPost', {
    callback = function()
      if vim.v.event.operator == 'y' then
        vim.fn.system(clip, vim.fn.getreg('0'))
      end
    end,
  })
end

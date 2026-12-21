-- Neovide (GUI): https://neovide.dev/configuration.html
if not vim.g.neovide then return end

-- Same fonts as VSCode editor.fontFamily; CodeNewRoman comes from tools.toml [install.fonts].
vim.o.guifont = 'Cascadia Code,CodeNewRoman Nerd Font Mono:h11'
-- Background opacity: renamed from `neovide_transparency` to `neovide_opacity` in 0.15
-- (the old name now warns). Old builds may lack `neovide_version`: treat them as old.
local version = vim.version.parse(vim.g.neovide_version or '', { strict = false })
local opacity_var = version and vim.version.ge(version, '0.15.0') and 'neovide_opacity' or 'neovide_transparency'
vim.g[opacity_var] = 0.6
vim.g.neovide_cursor_vfx_mode = 'railgun'
-- Cursor keeps its animation; scrolling jumps at once (default 0.3s).
vim.g.neovide_scroll_animation_length = 0

-- Neovide leaves IME preedit rendering to the client. Keep it out of the buffer.
local function setup_ime()
---@diagnostic disable-next-line: undefined-field
  local gui = _G.neovide
  if not (gui and gui.preedit_handler and gui.commit_handler) then return end

  local api = vim.api
  local ns = api.nvim_create_namespace('neovide_preedit')
  local buf, mark
  local function clear()
    if buf and api.nvim_buf_is_valid(buf) then api.nvim_buf_del_extmark(buf, ns, mark) end
    buf, mark = nil, nil
  end

  gui.preedit_handler = function(text)
    clear()
    -- IME updates arrive over RPC without a keypress to refresh the screen.
    -- Redraw after the callback, including when composition is cancelled.
    vim.schedule(function() vim.cmd.redraw() end)
    if text == '' or not api.nvim_get_mode().mode:match('^[iR]') then return end
    local pos = api.nvim_win_get_cursor(0)
    buf = api.nvim_get_current_buf()
    mark = api.nvim_buf_set_extmark(buf, ns, pos[1] - 1, pos[2], {
      virt_text = { { text, 'Underlined' } },
      virt_text_pos = 'inline',
    })
  end

  local commit = gui.commit_handler
  gui.commit_handler = function(...)
    clear()
    return commit(...)
  end
  api.nvim_create_autocmd({ 'InsertLeave', 'BufLeave', 'FocusLost' }, { callback = clear })
end

if vim.v.vim_did_enter == 1 then
  setup_ime()
else
  vim.api.nvim_create_autocmd('VimEnter', { once = true, callback = setup_ime })
end

-- Zoom: <C-=> / <C--> / <C-0> (reset)
for lhs, step in pairs({ ['<C-=>'] = 1.1, ['<C-->'] = 1 / 1.1, ['<C-0>'] = 0 }) do
  vim.keymap.set('n', lhs, function()
    vim.g.neovide_scale_factor = step == 0 and 1 or (vim.g.neovide_scale_factor or 1) * step
  end, { desc = 'Neovide zoom' })
end

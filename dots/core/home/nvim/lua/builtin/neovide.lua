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

-- Zoom: <C-=> / <C--> / <C-0> (reset)
for lhs, step in pairs({ ['<C-=>'] = 1.1, ['<C-->'] = 1 / 1.1, ['<C-0>'] = 0 }) do
  vim.keymap.set('n', lhs, function()
    vim.g.neovide_scale_factor = step == 0 and 1 or (vim.g.neovide_scale_factor or 1) * step
  end, { desc = 'Neovide zoom' })
end

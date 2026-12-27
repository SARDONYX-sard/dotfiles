-- Plugins (lazy.nvim). Surround is built in (lua/builtin/surround.lua).
local lazypath = vim.fn.stdpath('data') .. '/lazy/lazy.nvim'
if not vim.uv.fs_stat(lazypath) then
  vim.fn.system(
    { 'git', 'clone', '--filter=blob:none', '--branch=stable', 'https://github.com/folke/lazy.nvim.git', lazypath }
  )
end
vim.opt.rtp:prepend(lazypath)

-- -@type LazySpec
local spec = {
  {
    'monaqa/dial.nvim',
    keys = {
      { '<C-a>',  function() require('dial.map').manipulate('increment', 'normal') end },
      { '<C-x>',  function() require('dial.map').manipulate('decrement', 'normal') end },
      { 'g<C-a>', function() require('dial.map').manipulate('increment', 'gnormal') end },
      { 'g<C-x>', function() require('dial.map').manipulate('decrement', 'gnormal') end },
      { '<C-a>',  function() require('dial.map').manipulate('increment', 'visual') end,  mode = 'v' },
      { '<C-x>',  function() require('dial.map').manipulate('decrement', 'visual') end,  mode = 'v' },
      { 'g<C-a>', function() require('dial.map').manipulate('increment', 'gvisual') end, mode = 'v' },
      { 'g<C-x>', function() require('dial.map').manipulate('decrement', 'gvisual') end, mode = 'v' },
    },
    config = function()
      local augend = require('dial.augend')
      require('dial.config').augends:register_group({
        default = {
          augend.constant.alias.alpha,
          augend.constant.alias.Alpha,
          augend.constant.alias.bool,
          augend.date.alias['%Y/%m/%d'],
          augend.integer.alias.binary,
          augend.integer.alias.decimal,
          augend.integer.alias.hex,
          augend.semver.alias.semver,
        },
        typescript = {
          augend.integer.alias.decimal,
          augend.integer.alias.hex,
          augend.constant.new({ elements = { 'let', 'const' } }),
        },
        visual = {
          augend.integer.alias.decimal,
          augend.integer.alias.hex,
          augend.date.alias['%Y/%m/%d'],
          augend.constant.alias.alpha,
          augend.constant.alias.Alpha,
        },
      })
    end,
  },
  {
    -- Minimap that can be dragged with the mouse, as in VSCode (lua/minimap.lua).
    'Isrothy/neominimap.nvim',
    cond = vim.g.vscode == nil,
    lazy = false, -- loads itself when it is needed
    init = function()
      local width = 16 -- of 8 columns each: up to `colorcolumn`
      vim.g.neominimap = {
        x_multiplier = 4,
        y_multiplier = 1,                   -- lua/minimap.lua counts on it
        current_line_position = 'percent',  -- 'center' would set 'scrolloff', which scrolls it back
        click = { enabled = true },         -- the mouse sees it
        float = { minimap_width = width, window_border = 'none' },
      }
      -- It covers the end of long lines: keep the cursor out of there.
      vim.o.sidescrolloff = width + 2
    end,
    config = function() require('minimap').setup() end,
  },
  {
    -- Indent rainbow like the VSCode extension: background per indent level.
    -- Colors IndentRainbow1-4 come from colors/onedark.lua.
    'lukas-reineke/indent-blankline.nvim',
    main = 'ibl',
    cond = vim.g.vscode == nil,
    event = 'BufReadPost',
    opts = function()
      local hl = { 'IndentRainbow1', 'IndentRainbow2', 'IndentRainbow3', 'IndentRainbow4' }
      return {
        indent = { highlight = hl, char = '' },
        whitespace = { highlight = hl, remove_blankline_trail = false },
        scope = { enabled = false },
      }
    end,
  },
  {
    'folke/flash.nvim',
    event = 'VeryLazy',
    config = function()
      vim.api.nvim_set_hl(0, 'FlashLabel',
        { underline = true, bold = true, fg = 'Orange', bg = 'NONE', ctermfg = 'Red', ctermbg = 'NONE' })
      ---@diagnostic disable-next-line: undefined-field
      require('flash').setup({
        labels = 'asdfghjklqwertyuiopzxcvbnm',
        label = { uppercase = true, current = true, distance = true },
        modes = {
          search = { enabled = false },
          -- f/F/t/T/;/,
          char = { enabled = true, autohide = false, jump_labels = false, multi_line = true, label = { exclude = 'hjkliardc' } },
        },
      })
    end,
  },
  {
    'vscode-neovim/vscode-multi-cursor.nvim',
    cond = vim.g.vscode ~= nil,
    event = 'VeryLazy',
    config = function()
      local mc = require('vscode-multi-cursor')
      mc.setup({ default_mappings = true, no_selection = false })
      -- keybindings.json: { "key": "ctrl+d", "command": "vscode-neovim.send", "args": "<C-d>", "when": "editorFocus && neovim.init" }
      vim.keymap.set({ 'n', 'x', 'i' }, '<C-d>', mc.addSelectionToNextFindMatch)
    end,
  },
}

require('lazy').setup(spec, {
  change_detection = { enabled = false },
  rocks = { enabled = false },
})

if vim.g.vscode then
  local ok, vscode = pcall(require, 'vscode')
  if not ok then ok, vscode = pcall(require, 'vscode-neovim') end
  if ok then vim.notify = vscode.notify end
end

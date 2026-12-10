-- One Dark, matching the VSCode theme akamud.vscode-theme-onedark (themes/OneDark.json).
-- Alpha colors are pre-blended over the editor background.
-- The palette and the plain Vim groups mirror OneDark() in vim/vimrc.vim.

vim.cmd.highlight('clear')
if vim.g.syntax_on then vim.cmd.syntax('reset') end
vim.o.background = 'dark'
vim.g.colors_name = 'onedark'

local p = {
  fg = '#ABB2BF', bg = '#282C34', bg_dark = '#21252B', border = '#181A1F',
  wborder = '#3A3F4B', line = '#2C323C', hl = '#2C313A', sel = '#3E4451',
  gutter = '#636D83', ws = '#3B4048', thumb = '#3B414D', comment = '#5C6370',
  bright = '#D7DAE0', stl = '#9DA5B4', cursor = '#528BFF', search = '#324364',
  match = '#515C6A', add = '#203D49', del = '#53232A', inlay = '#636E83',
  -- indent-rainbow defaults (yellow/green/pink/cyan at 7% alpha)
  ir1 = '#373B35', ir2 = '#2E3B39', ir3 = '#373242', ir4 = '#2B3941',
  red = '#E06C75', red2 = '#BE5046', green = '#98C379', yellow = '#E5C07B',
  orange = '#D19A66', blue = '#61AFEF', purple = '#C678DD', cyan = '#56B6C2',
}

-- `Group fg bg [attrs [sp]]`; '-' = none, attrs comma-separated.
local specs = {
  -- Editor UI
  'Normal fg bg', 'NormalFloat fg bg_dark', 'FloatBorder wborder bg_dark', 'FloatTitle bright bg_dark',
  'Cursor bg cursor', 'CursorLine - line', 'CursorColumn - line', 'ColorColumn - line',
  'CursorLineNr fg -', 'LineNr gutter -', 'SignColumn - -', 'FoldColumn gutter -', 'Folded comment hl',
  'Visual - sel', 'Search - search', 'IncSearch - match', 'CurSearch - match', 'MatchParen - sel bold',
  'NonText ws -', 'Whitespace ws -', 'SpecialKey ws -', 'EndOfBuffer ws -', 'WinSeparator border -',
  'StatusLine stl bg_dark', 'StatusLineNC gutter bg_dark',
  'TabLine gutter bg_dark', 'TabLineFill - bg_dark', 'TabLineSel bright bg',
  'Pmenu fg bg_dark', 'PmenuSel bright hl', 'PmenuSbar - bg_dark', 'PmenuThumb - thumb',
  'WildMenu bright hl', 'Directory blue -', 'Title red - bold',
  'ErrorMsg red -', 'WarningMsg yellow -', 'ModeMsg fg -', 'MoreMsg green -', 'Question blue -',
  'Conceal comment -', 'QuickFixLine - hl',
  'DiffAdd - add', 'DiffDelete - del', 'DiffChange - line', 'DiffText - sel',
  'SpellBad - - undercurl red', 'SpellCap - - undercurl yellow',
  'SpellLocal - - undercurl cyan', 'SpellRare - - undercurl purple',
  -- Statusline (lua/builtin/statusline.lua)
  'StlNormal bg blue bold', 'StlInsert bg green bold', 'StlVisual bg purple bold',
  'StlReplace bg red bold', 'StlCommand bg yellow bold', 'StlTerminal bg cyan bold',
  'StlFile fg hl', 'StlInfo stl bg_dark',
  -- Indent rainbow (lua/plugins.lua: indent-blankline)
  'IndentRainbow1 - ir1', 'IndentRainbow2 - ir2', 'IndentRainbow3 - ir3', 'IndentRainbow4 - ir4',
  -- Diagnostics / LSP
  'DiagnosticError red -', 'DiagnosticWarn yellow -', 'DiagnosticInfo blue -',
  'DiagnosticHint cyan -', 'DiagnosticOk green -',
  'DiagnosticUnderlineError - - undercurl red', 'DiagnosticUnderlineWarn - - undercurl yellow',
  'DiagnosticUnderlineInfo - - undercurl blue', 'DiagnosticUnderlineHint - - undercurl cyan',
  'LspReferenceText - sel', 'LspReferenceRead - sel', 'LspReferenceWrite - sel', 'LspInlayHint inlay hl',

  -- Vim syntax groups
  'Comment comment - italic', 'Constant orange -', 'String green -', 'Identifier red -',
  'Function blue -', 'Statement purple -', 'PreProc purple -', 'Type yellow -',
  'StorageClass purple -', 'Structure purple -', 'Typedef purple -',
  'Special cyan -', 'Tag red -', 'Delimiter fg -', 'SpecialComment comment -',
  'Underlined - - underline', 'Error red -', 'Todo purple - bold',
  'Added green -', 'Changed purple -', 'Removed red -',

  -- Treesitter: colors of the TextMate scopes the theme assigns
  '@variable fg -', '@variable.builtin red -', '@variable.parameter fg -', '@variable.member red -',
  '@property red -', '@constant orange -', '@constant.builtin orange -', '@module fg -',
  '@string green -', '@string.escape cyan -', '@string.regexp cyan -',
  '@string.special.url cyan - underline', '@character green -', '@number orange -', '@boolean orange -',
  '@type yellow -', '@type.builtin cyan -', '@attribute orange -', '@constructor yellow -',
  '@function blue -', '@function.builtin cyan -', '@function.macro blue -',
  '@keyword purple -', '@operator purple -', '@punctuation.special red2 -',
  '@tag red -', '@tag.attribute orange -', '@tag.delimiter fg -',
  '@markup.heading red -', '@markup.strong orange - bold', '@markup.italic purple - italic',
  '@markup.strikethrough - - strikethrough', '@markup.link.label blue -',
  '@markup.link.url purple - underline', '@markup.raw green -', '@markup.quote comment - italic',
  '@markup.list red -', '@diff.plus green -', '@diff.minus red -', '@diff.delta purple -',
  -- Per-language overrides found in the theme
  '@type.rust cyan -', '@operator.javascript cyan -', '@operator.typescript cyan -', '@operator.tsx cyan -',
}

for _, spec in ipairs(specs) do
  local f = vim.split(spec, ' ', { trimempty = true }) -- name, fg, bg, attrs, sp
  local hl = { fg = p[f[2]], bg = p[f[3]], sp = p[f[5]] }
  for attr in (f[4] or ''):gmatch('[^,-]+') do
    hl[attr] = true
  end
  vim.api.nvim_set_hl(0, f[1], hl)
end

for from, to in pairs({
  Character = 'String', Number = 'Constant', Boolean = 'Constant', Float = 'Constant',
  Conditional = 'Statement', Repeat = 'Statement', Label = 'Statement',
  Operator = 'Statement', Keyword = 'Statement', Exception = 'Statement',
  Include = 'PreProc', Define = 'PreProc', Macro = 'PreProc', PreCondit = 'PreProc',
  SpecialChar = 'Special', Debug = 'Normal', CursorIM = 'Cursor', lCursor = 'Cursor',
}) do
  vim.api.nvim_set_hl(0, from, { link = to })
end

-- The theme does not enable semantic highlighting, so VSCode shows TextMate colors only.
-- Clear LSP semantic token groups to keep Treesitter colors the same way.
for _, group in ipairs(vim.fn.getcompletion('@lsp', 'highlight')) do
  vim.api.nvim_set_hl(0, group, {})
end

for i, color in ipairs({
  '#202329', '#BE5046', '#98C379', '#D19A66', '#61AFEF', '#C678DD', '#56B6C2', '#5C6370',
  '#3E4452', '#E06C75', '#98C379', '#E5C07B', '#61AFEF', '#C678DD', '#56B6C2', '#ABB2BF',
}) do
  vim.g['terminal_color_' .. (i - 1)] = color
end

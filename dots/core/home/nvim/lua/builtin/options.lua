-- [[ Setting options ]]
-- See `:help vim.o`

local options = {
  -- Editor behavior
  ambiwidth = "single",
  backspace = "indent,eol,start",
  breakat = [[\ \	;:,!?@*-+/]],
  breakindent = true,
  breakindentopt = "shift:2,min:20",
  clipboard = "unnamedplus",
  display = "lastline",
  equalalways = false,
  errorbells = false,
  history = 10000,
  modelines = 0, -- security: never run modelines
  hidden = true,
  jumpoptions = "stack,view",
  magic = true,
  mouse = "a",
  mousescroll = "ver:3,hor:6",
  redrawtime = 1500,
  shiftround = true,
  shortmess = "aoOTIcF",
  smoothscroll = true,
  startofline = false,
  swapfile = false,
  undofile = true, -- keep undo history after closing (stdpath('state')/undo)
  switchbuf = "usetab,uselast",
  whichwrap = "h,l,<,>,[,],~",

  -- Appearance
  background = "dark",
  concealcursor = "niv",
  conceallevel = 0,
  colorcolumn = "120", -- VSCode editor.rulers
  cursorcolumn = false,
  cursorline = true, -- focused window only (autocmds.lua)
  foldcolumn = "auto:3",
  foldenable = true,
  foldlevelstart = 99,
  foldmethod = "marker",
  helpheight = 12,
  laststatus = 3,
  linebreak = true,
  list = true,
  listchars = "extends:»,nbsp:%,precedes:«,space:·,tab:￫ ,trail:-",
  number = true,
  pumblend = 0,
  pumheight = 15,
  relativenumber = true,
  ruler = true,
  scrolloff = 5,
  showbreak = "↳  ",
  showcmd = true,
  showmatch = true,
  showmode = false,
  showtabline = 2,
  signcolumn = "yes",
  sidescrolloff = 5,
  splitkeep = "screen",
  title = false,
  virtualedit = "block",
  winblend = 0,
  winminwidth = 10,
  winwidth = 30,
  wrap = false,

  -- Completion
  complete = ".,w,b,k,kspell",
  completeopt = "fuzzy,menuone,noselect,popup",
  infercase = true,
  previewheight = 12,
  wildignore =
  ".git,.hg,.svn,*.pyc,*.o,*.out,*.jpg,*.jpeg,*.png,*.gif,*.zip,**/tmp/**,*.DS_Store,**/node_modules/**,**/bower_modules/**",
  wildignorecase = true,
  wildmenu = true,
  wildmode = "list:full",

  -- Search
  grepformat = "%f:%l:%c:%m",
  hlsearch = true,
  ignorecase = true,
  inccommand = "nosplit",
  incsearch = true,
  smartcase = true,
  wrapscan = true,

  -- Indent
  autoindent = true,
  expandtab = true,
  formatoptions = "1jcroql",
  shiftwidth = 4,
  smarttab = true,
  softtabstop = 4,
  synmaxcol = 2500,
  tabstop = 4,
  textwidth = 80,

  -- Split windows
  splitbelow = true,
  splitright = true,

  -- Command line
  cmdheight = 1,
  cmdwinheight = 5,

  -- Key timeout
  timeout = true,
  timeoutlen = 500,
  ttimeout = true,
  ttimeoutlen = 200,

  -- Line endings: new files LF; existing CRLF files are detected and kept.
  -- (Windows default is "dos,unix", which makes new buffers CRLF.)
  fileformats = "unix,dos",

  -- Miscellaneous
  diffopt = "filler,iwhite,internal,linematch:60,algorithm:patience",
  sessionoptions = "buffers,curdir,folds,help,tabpages,winpos,winsize",
  termguicolors = true,
  visualbell = false,
}

-- Apply options
for name, value in pairs(options) do
  vim.opt[name] = value
end

-- Netrw: https://medium.com/usevim/the-netrw-style-options-3ebe91d42456
for name, value in pairs({ altv = 1, banner = 0, browse_split = 3, liststyle = 3, winsize = 20 }) do
  vim.g['netrw_' .. name] = value
end

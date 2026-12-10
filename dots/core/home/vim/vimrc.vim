" Portable single-file Vim config (no plugins). Neovim does not read this: see nvim/.
" gvimrc.vim holds only GUI sizes and fonts.
set encoding=utf-8
scriptencoding utf-8

" Each section is one s:<name>() function below; the calls at the end of the file
" turn them on. Comment out a call to turn that section off.

" ------------------------------------------------------------------------------
function! s:options() abort
    set fileencoding=utf-8 fileformats=unix,dos,mac
    set autoread backspace=indent,eol,start belloff=all clipboard+=unnamed mouse=a
    set expandtab history=10000 modelines=0 shortmess-=S
    set nobackup noswapfile noundofile novisualbell
    set list listchars=extends:»,nbsp:%,precedes:«,space:·,tab:￫\ ,trail:-
    set number ruler showcmd wildmenu cursorline colorcolumn=120
    set guicursor=a:blinkon0
    for [k, v] in items({'altv': 1, 'banner': 0, 'browse_split': 3, 'liststyle': 3, 'winsize': 20})
        let g:netrw_{k} = v
    endfor
endfunction

" ------------------------------------------------------------------------------
" Keymaps: [modes, lhs, rhs]. Kept in step with nvim/lua/builtin/keymap.lua.
function! s:keymaps() abort
    let g:mapleader = ' '
    for m in [
                \ ['n',   '<Leader>q',  ':quitall!<CR>'],
                \ ['n',   '<Leader>w',  ':write<CR>'],
                \ ['n',   '<Leader>c',  ':bdelete<CR>'],
                \ ['n',   '<Leader>bl', ':%bd<Bar>e#<Bar>bd#<CR>'],
                \ ['n',   '<Leader>v',  ':edit $MYVIMRC<CR>'],
                \ ['n',   '<Leader>rv', ':source $MYVIMRC<CR>'],
                \ ['n',   '<Leader>V',  ':!start explorer /select,%:p<CR>'],
                \ ['n',   '<Leader>e',  ':call <SID>ToggleNetrw()<CR>'],
                \ ['n',   '<Leader>h',  ':if v:hlsearch<Bar>let v:hlsearch = 0<Bar>else<Bar>set hlsearch<Bar>let v:hlsearch = 1<Bar>endif<CR>'],
                \ ['n',   'gx',         ':call <SID>BetterGx()<CR>'],
                \ ['n',   'Y',          'y$'],
                \ ['n',   '<S-h>',      ':bprevious<CR>'],
                \ ['n',   '<S-l>',      ':bnext<CR>'],
                \ ['n',   '<A-j>',      ':m .+1<CR>=='],
                \ ['n',   '<A-k>',      ':m .-2<CR>=='],
                \ ['i',   '<A-j>',      '<Esc>:m .+1<CR>==gi'],
                \ ['i',   '<A-k>',      '<Esc>:m .-2<CR>==gi'],
                \ ['x',   '<A-j>',      ':m ''>+1<CR>gv=gv'],
                \ ['x',   '<A-k>',      ':m ''<-2<CR>gv=gv'],
                \ ['i',   'jj',         '<Esc>'],
                \ ['i',   'jk',         '<Esc>'],
                \ ['i',   'kj',         '<Esc>'],
                \ ['i',   '{',          '{}<Left>'],
                \ ['i',   '[',          '[]<Left>'],
                \ ['i',   '(',          '()<Left>'],
                \ ['i',   '"',          '""<Left>'],
                \ ['i',   '''',         '''''<Left>'],
                \ ]
        for mode in split(m[0], '\zs')
            execute mode . 'noremap <silent>' m[1] m[2]
        endfor
    endfor
    " Swap each pair both ways.
    for [lhs, rhs] in [[';', ':'], ['j', 'gj'], ['k', 'gk'], ['$', 'g$']]
        for mode in ['n', 'x']
            execute mode . 'noremap' lhs rhs
            execute mode . 'noremap' rhs lhs
        endfor
    endfor
endfunction

function! s:ToggleNetrw() abort
    let bufs = filter(range(1, bufnr('$')), {_, b -> getbufvar(b, '&filetype') ==# 'netrw'})
    if empty(bufs)
        silent Lexplore
    else
        for b in bufs | execute 'bwipeout' b | endfor
    endif
endfunction

" gx that also understands markdown/asciidoc/html links and works on WSL.
" Ref: https://gist.github.com/habamax/0a6c1d2013ea68adcf2a52024468752e
function! s:BetterGx() abort
    let wsl = exists('$WSLENV') && !has('win32')
    let opener = wsl ? 'cmd.exe /C start' : has('win32') ? 'start'
                \ : executable('xdg-open') ? 'xdg-open' : executable('open') ? 'open' : ''
    if empty(opener)
        echohl Error | echomsg "Can't find proper opener for an URL!" | echohl None
        return
    endif

    let rx = '\%(\%(http\|ftp\|irc\)s\?\|file\)://\S'
    let url = ''
    " [pair start, pair end, URL pattern] for: [text](url "t"), url[text], <a href="url">
    for [s, e, pat] in [
                \ ['\[.\{-}\](', ')\zs', '\[.\{-}\](\zs' . rx . '\{-}\ze\(\s\+.\{-}\)\?)'],
                \ [rx . '\+\[', '\]\zs', '\S\{-}\ze['],
                \ ['<a\s\+href=', '\%(</a>\|/>\)\zs', 'href=["'']\?\zs\S\{-}\ze["'']\?/\?>'],
                \ ]
        let view = winsaveview()
        if searchpair(s, '', e, 'cbW', '', line('.')) > 0
            let url = matchstr(getline('.')[col('.') - 1 :], pat)
        endif
        call winrestview(view)
        if !empty(url) | break | endif
    endfor
    if empty(url)
        let url = matchstr(expand('<cfile>'), rx . '\+')
    endif
    if empty(url) | return | endif

    if wsl | lcd /mnt/c | endif
    execute 'silent !' . opener '"' . escape(url, '#%!') . '"'
    if wsl | lcd - | endif
endfunction

" ------------------------------------------------------------------------------
" Statusline: mode | buffer path | filetype │ encoding(EOL) │ line/total:col (%) size
let s:modes = {
            \ 'n': ['NORMAL', 'StlNormal'], 'i': ['INSERT', 'StlInsert'], 'R': ['REPLACE', 'StlReplace'],
            \ 'v': ['VISUAL', 'StlVisual'], 'V': ['V-LINE', 'StlVisual'], "\<C-v>": ['V-BLOCK', 'StlVisual'],
            \ 's': ['SELECT', 'StlVisual'], 'S': ['S-LINE', 'StlVisual'], "\<C-s>": ['S-BLOCK', 'StlVisual'],
            \ 'c': ['COMMAND', 'StlCommand'], 't': ['TERMINAL', 'StlTerminal'],
            \ }

function! StlMode() abort
    let [name, hl] = get(s:modes, mode(), [toupper(mode()), 'StlNormal'])
    return printf('%%#%s# %s ', hl, name)
endfunction

function! StlEnc() abort
    let eol = get({'dos': 'CRLF', 'unix': 'LF', 'mac': 'CR'}, &fileformat, &fileformat)
    return printf('%s(%s)', empty(&fileencoding) ? &encoding : &fileencoding, eol)
endfunction

function! StlSize() abort
    let [size, i] = [line2byte(line('$') + 1) - 1, 0]
    if size <= 0 | return '' | endif
    while size >= 1024 && i < 3
        let [size, i] = [size / 1024.0, i + 1]
    endwhile
    return printf('%.1f%s', size, ['B', 'KB', 'MB', 'GB'][i])
endfunction

function! s:statusline() abort
    set laststatus=2 noshowmode
    let &statusline = '%{%StlMode()%}%#StlFile# %n %<%F%m%r%h%w %=%#StlInfo# %Y │ %{StlEnc()} │ %l/%L:%v (%p%%) %{StlSize()} '
endfunction

" ------------------------------------------------------------------------------
" Colorscheme: palette and mapping from the VSCode theme akamud.vscode-theme-onedark
" (themes/OneDark.json). Alpha colors are pre-blended over the editor background.
" Same palette as nvim/colors/onedark.lua.
function! OneDark() abort
    hi clear
    if exists('g:syntax_on') | syntax reset | endif
    set background=dark
    let g:colors_name = 'onedark'

    let p = {
                \ 'fg': '#ABB2BF', 'bg': '#282C34', 'bg_dark': '#21252B', 'border': '#181A1F',
                \ 'wborder': '#3A3F4B', 'line': '#2C323C', 'hl': '#2C313A', 'sel': '#3E4451',
                \ 'gutter': '#636D83', 'ws': '#3B4048', 'thumb': '#3B414D', 'comment': '#5C6370',
                \ 'bright': '#D7DAE0', 'stl': '#9DA5B4', 'cursor': '#528BFF', 'search': '#324364',
                \ 'match': '#515C6A', 'add': '#203D49', 'del': '#53232A',
                \ 'ir1': '#373B35', 'ir2': '#2E3B39', 'ir3': '#373242', 'ir4': '#2B3941',
                \ 'red': '#E06C75', 'red2': '#BE5046', 'green': '#98C379', 'yellow': '#E5C07B',
                \ 'orange': '#D19A66', 'blue': '#61AFEF', 'purple': '#C678DD', 'cyan': '#56B6C2',
                \ }
    " Editor background: transparent in terminals (Windows Terminal's opacity shows
    " through; its "One Dark" scheme uses the same #282C34); gvim needs a real color.
    let p.editor = has('gui_running') ? p.bg : 'NONE'
    " Group fg bg [attr [sp]]; '-' = none.
    for spec in [
                \ 'Normal fg editor', 'Cursor bg cursor', 'CursorLine - line', 'CursorColumn - line',
                \ 'ColorColumn - line', 'CursorLineNr fg -', 'LineNr gutter -', 'SignColumn - -',
                \ 'FoldColumn gutter -', 'Folded comment hl', 'Visual - sel', 'VisualNOS - sel',
                \ 'Search - search', 'IncSearch - match', 'CurSearch - match', 'MatchParen - sel bold',
                \ 'NonText ws -', 'SpecialKey ws -', 'EndOfBuffer ws -', 'VertSplit border -',
                \ 'StatusLine stl bg_dark', 'StatusLineNC gutter bg_dark',
                \ 'TabLine gutter bg_dark', 'TabLineFill - bg_dark', 'TabLineSel bright editor',
                \ 'Pmenu fg bg_dark', 'PmenuSel bright hl', 'PmenuSbar - bg_dark', 'PmenuThumb - thumb',
                \ 'WildMenu bright hl', 'Directory blue -', 'Title red - bold',
                \ 'ErrorMsg red -', 'WarningMsg yellow -', 'ModeMsg fg -', 'MoreMsg green -',
                \ 'Question blue -', 'Conceal comment -', 'QuickFixLine - hl',
                \ 'DiffAdd - add', 'DiffDelete - del', 'DiffChange - line', 'DiffText - sel',
                \ 'SpellBad - - undercurl red', 'SpellCap - - undercurl yellow',
                \ 'SpellLocal - - undercurl cyan', 'SpellRare - - undercurl purple',
                \ 'StlNormal bg blue bold', 'StlInsert bg green bold', 'StlVisual bg purple bold',
                \ 'StlReplace bg red bold', 'StlCommand bg yellow bold', 'StlTerminal bg cyan bold',
                \ 'StlFile fg hl', 'StlInfo stl bg_dark',
                \ 'IndentRainbow1 - ir1', 'IndentRainbow2 - ir2', 'IndentRainbow3 - ir3', 'IndentRainbow4 - ir4',
                \ 'Comment comment - italic', 'Constant orange -', 'String green -', 'Identifier red -',
                \ 'Function blue -', 'Statement purple -', 'PreProc purple -', 'Type yellow -',
                \ 'StorageClass purple -', 'Structure purple -', 'Typedef purple -',
                \ 'Special cyan -', 'Tag red -', 'Delimiter fg -', 'SpecialComment comment -',
                \ 'Underlined - - underline', 'Error red -', 'Todo purple - bold',
                \ 'Added green -', 'Changed purple -', 'Removed red -',
                \ ]
        let [name, fg, bg; rest] = split(spec)
        let attr = get(rest, 0, '-') ==# '-' ? 'NONE' : rest[0]
        execute 'hi' name 'guifg=' . get(p, fg, 'NONE') 'guibg=' . get(p, bg, 'NONE')
                    \ 'gui=' . attr 'cterm=' . attr 'guisp=' . get(p, get(rest, 1, '-'), 'NONE')
    endfor
    for [from, to] in items({
                \ 'Character': 'String', 'Number': 'Constant', 'Boolean': 'Constant', 'Float': 'Constant',
                \ 'Conditional': 'Statement', 'Repeat': 'Statement', 'Label': 'Statement',
                \ 'Operator': 'Statement', 'Keyword': 'Statement', 'Exception': 'Statement',
                \ 'Include': 'PreProc', 'Define': 'PreProc', 'Macro': 'PreProc', 'PreCondit': 'PreProc',
                \ 'SpecialChar': 'Special', 'Debug': 'Normal', 'Whitespace': 'NonText',
                \ 'TabLine': 'StatusLineNC', 'StatusLineTerm': 'StatusLine', 'StatusLineTermNC': 'StatusLineNC',
                \ 'CursorIM': 'Cursor', 'lCursor': 'Cursor',
                \ })
        execute 'hi! link' from to
    endfor
    let g:terminal_ansi_colors = [
                \ '#202329', '#BE5046', '#98C379', '#D19A66', '#61AFEF', '#C678DD', '#56B6C2', '#5C6370',
                \ '#3E4452', '#E06C75', '#98C379', '#E5C07B', '#61AFEF', '#C678DD', '#56B6C2', '#ABB2BF',
                \ ]
endfunction

" ------------------------------------------------------------------------------
" Syntax: Papyrus (TES5 scripts)
" Based on papyrus.vim by Sirtaj Singh Kang (public domain).
function! s:SynPapyrus() abort
    syntax clear
    syn case ignore
    syn keyword papyrusScript      ScriptName Extends
    syn keyword papyrusKeyword     Event EndEvent Function EndFunction State EndState Return
    syn keyword papyrusConditional If ElseIf Else EndIf
    syn keyword papyrusRepeat      While EndWhile
    syn keyword papyrusImport      Import
    syn keyword papyrusTodo        TODO FIXME XXX contained
    syn region  papyrusComment     start=/{/ end=/}/ contains=papyrusTodo
    syn match   papyrusComment     /;.*$/ contains=papyrusTodo
    syn keyword papyrusType        Bool Boolean Int Integer Float String
    syn keyword papyrusConstant    None Self Parent
    syn keyword papyrusBoolean     true false
    syn keyword papyrusStorage     Global Native Property EndProperty Auto AutoReadOnly
    syn keyword papyrusOperator    Length New As
    syn match   papyrusOperator    /[-+*/,=%.!<>]=\?\|&&\|||\|\[\s*\]\|(\s*)/
    syn match   papyrusNumber      /-\?\%(0x\x\+\|\d*\.\d\+\|\d\+\)/
    syn region  papyrusString      start=/"/ skip=/\\"/ end=/"/
    " Script object types: http://www.creationkit.com/Category:Script_Objects
    syn keyword papyrusScriptType  Action Activator ActiveMagicEffect Actor ActorBase Alias Ammo Apparatus
                \ Armor ArmorAddon AssociationType Book Cell Class ColorForm CombatStyle ConstructibleObject
                \ Container Debug Door EffectShader Enchantment EncounterZone Explosion Faction Flora Form
                \ FormList Furniture Game GlobalVariable Hazard HeadPart Idle ImageSpaceModifier ImpactDataSet
                \ Ingredient Input Key Keyword LeveledActor LeveledItem LeveledSpell Light Location
                \ LocationAlias LocationRefType MagicEffect Math Message MiscObject MusicType ObjectReference
                \ Outfit Package Perk Potion Projectile Quest Race ReferenceAlias Scene Scroll Shout SKSE
                \ SoulGem Sound SoundCategory Spell Static StringUtil TalkingActivator TextureSet Topic
                \ TopicInfo UI Utility VisualEffect VoiceType Weapon Weather WordOfPower WorldSpace
    for [from, to] in items({
                \ 'Script': 'Keyword', 'Keyword': 'Keyword', 'ScriptType': 'Type', 'Type': 'Type',
                \ 'Boolean': 'Boolean', 'Conditional': 'Conditional', 'Repeat': 'Repeat',
                \ 'Storage': 'StorageClass', 'Import': 'Include', 'Comment': 'Comment', 'Todo': 'Todo',
                \ 'Constant': 'Constant', 'Operator': 'Operator', 'Number': 'Number', 'String': 'String',
                \ })
        execute 'hi def link papyrus' . from to
    endfor
    let b:current_syntax = 'papyrus'
endfunction

" ------------------------------------------------------------------------------
" Syntax: generic log files
" Based on vim-log-highlighting, (C) 2018 MTDL9, MIT: https://github.com/MTDL9/vim-log-highlighting
function! s:SynLog() abort
    syntax clear
    " Operators
    syn match logOperator display '[;,\?\:\.\<=\>\~\/\@\!$\%&\+\-\|\^(){}\*#]'
    syn match logBrackets display '[\[\]]'
    syn match logEmptyLines display '-\{3,}\|\*\{3,}\|=\{3,}\|- - '
    " Constants
    syn match logNumber       '\<-\?\d\+\>'
    syn match logHexNumber    '\<0[xX]\x\+\>\|\<\d\x\+\>'
    syn match logBinaryNumber '\<0[bB][01]\+\>'
    syn match logFloatNumber  '\<\d.\d\+[eE]\?\>'
    syn keyword logBoolean    TRUE FALSE True False true false
    syn keyword logNull       NULL Null null
    syn region logString      start=/"/ end=/"/ end=/$/ skip=/\\./
    " Quoted strings, but no match on quotes like "don't", "plurals' elements"
    syn region logString      start=/'\(s \|t \| \w\)\@!/ end=/'/ end=/$/ end=/s / skip=/\\./
    " Dates and times: 2018-03-12T, 12/Mar/2018, 20180312, Fri Jan 09, 12:09:38.129Z +0700, UTC
    syn match logDate '\d\{2,4}[-\/]\(\d\{2}\|Jan\|Feb\|Mar\|Apr\|May\|Jun\|Jul\|Aug\|Sep\|Oct\|Nov\|Dec\)[-\/]\d\{2,4}T\?'
    syn match logDate '^20\d\{6}'
    syn keyword logDate Mon Tue Wed Thu Fri Sat Sun Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec nextgroup=logDateDay
    syn match logDateDay '\s\{1,2}\d\{1,2}' contained
    syn match logTime '\d\{2}:\d\{2}:\d\{2}\(\.\d\{2,6}\)\?\(\s\?[-+]\d\{2,4}\|Z\)\?\>' nextgroup=logTimeZone,logSysColumns skipwhite
    syn match logTimeZone '[A-Z]\{2,5}\>\( \d\{4}\)\?\|\d\{4} [A-Z]\{2,5}\>' contained
    " Entities
    syn match logUrl        'http[s]\?:\/\/[^\n|,; '"]\+'
    syn match logDomain     /\v(^|\s)(\w|-)+(\.(\w|-)+)+\s/
    syn match logUUID       '\w\{8}-\w\{4}-\w\{4}-\w\{4}-\w\{12}'
    syn match logMD5        '\<[a-z0-9]\{32}\>'
    syn match logIPV4       '\<\d\{1,3}\(\.\d\{1,3}\)\{3}\>'
    syn match logIPV6       '\<\x\{1,4}\(:\x\{1,4}\)\{7}\>'
    syn match logMacAddress '\<\x\{2}\(:\x\{2}\)\{5}'
    syn match logFilePath   '\<\w:\\[^\n|,; ()'"\]{}]\+'
    syn match logFilePath   '[^a-zA-Z0-9"']\@<=\/\w[^\n|,; ()'"\]{}]\+'
    " Syslog hostname, program and process number columns
    syn match logSysColumns '\w\(\w\|\.\|-\)\+ \(\w\|\.\|-\)\+\(\[\d\+\]\)\?:' contains=logOperator,logSysProcess contained
    syn match logSysProcess '\(\w\|\.\|-\)\+\(\[\d\+\]\)\?:' contains=logOperator,logNumber,logBrackets contained
    " XML tags (simplified to avoid false positives)
    syn match logXmlHeader    /<?\(\w\|-\)\+\(\s\+\w\+\(="[^"]*"\|='[^']*'\)\?\)*?>/ contains=logString,logXmlAttribute,logXmlNamespace
    syn match logXmlDoctype   /<!DOCTYPE[^>]*>/ contains=logString,logXmlAttribute,logXmlNamespace
    syn match logXmlTag       /<\/\?\(\(\w\|-\)\+:\)\?\(\w\|-\)\+\(\(\n\|\s\)\+\(\(\w\|-\)\+:\)\?\(\w\|-\)\+\(="[^"]*"\|='[^']*'\)\?\)*\s*\/\?>/ contains=logString,logXmlAttribute,logXmlNamespace
    syn match logXmlAttribute contained "\w\+=" contains=logOperator
    syn match logXmlAttribute contained "\(\n\|\s\)\(\(\w\|-\)\+:\)\?\(\w\|-\)\+\(=\)\?" contains=logXmlNamespace,logOperator
    syn match logXmlNamespace contained "\(\w\|-\)\+:" contains=logOperator
    syn region logXmlComment  start=/<!--/ end=/-->/
    syn match logXmlCData     /<!\[CDATA\[.*\]\]>/
    syn match logXmlEntity    /&#\?\w\+;/
    " Levels
    syn keyword logLevelEmergency EMERGENCY EMERG
    syn keyword logLevelAlert     ALERT
    syn keyword logLevelCritical  CRITICAL CRIT FATAL
    syn keyword logLevelError     ERROR ERR FAILURE SEVERE
    syn keyword logLevelWarning   WARNING WARN
    syn keyword logLevelNotice    NOTICE
    syn keyword logLevelInfo      INFO
    syn keyword logLevelDebug     DEBUG FINE
    syn keyword logLevelTrace     TRACE FINER FINEST

    for [to, froms] in items({
                \ 'Number': 'Number HexNumber BinaryNumber', 'Float': 'FloatNumber', 'Boolean': 'Boolean',
                \ 'Constant': 'Null', 'String': 'String XmlCData', 'Identifier': 'Date DateDay TimeZone XmlTag',
                \ 'Function': 'Time XmlHeader XmlDoctype', 'Underlined': 'Url',
                \ 'Label': 'Domain UUID MD5 IPV4 MacAddress', 'Conditional': 'FilePath SysColumns',
                \ 'Include': 'SysProcess XmlNamespace', 'Type': 'XmlAttribute', 'Special': 'XmlEntity',
                \ 'Comment': 'XmlComment Brackets EmptyLines LevelTrace', 'Operator': 'Operator',
                \ 'ErrorMsg': 'IPV6 LevelEmergency LevelAlert LevelCritical LevelError',
                \ 'WarningMsg': 'LevelWarning', 'Character': 'LevelNotice', 'Repeat': 'LevelInfo',
                \ 'Debug': 'LevelDebug',
                \ })
        for from in split(froms)
            execute 'hi def link log' . from to
        endfor
    endfor
    let b:current_syntax = 'log'
endfunction

" ------------------------------------------------------------------------------
" Syntax: highlighting plus the papyrus/log syntaxes above.
function! s:syntax() abort
    syntax enable
    augroup vimrc_syntax
        autocmd!
        autocmd BufRead,BufNewFile *.psc setlocal filetype=papyrus
        autocmd BufRead,BufNewFile *.log,*_log,*.LOG,*_LOG setlocal filetype=log
        autocmd Syntax papyrus call s:SynPapyrus()
        autocmd Syntax log call s:SynLog()
    augroup END
endfunction

" ------------------------------------------------------------------------------
function! s:autocmds() abort
    augroup vimrc
        autocmd!
        autocmd CursorHold * checktime
        " Jump to the last edit position when reopening a file.
        autocmd BufReadPost * if line("'\"") > 1 && line("'\"") <= line('$') && &filetype !~# 'commit'
                    \ | execute 'normal! g`"' | endif

        " Binary edit (xxd) for `vim -b` or these extensions.
        autocmd BufReadPre *.bin,*.exe,*.hkt,*.hkx setlocal binary
        autocmd BufReadPost * if &binary | execute 'silent %!xxd -g 1' | setlocal filetype=xxd | endif
        autocmd BufWritePre * if &binary | execute '%!xxd -r' | endif
        autocmd BufWritePost * if &binary | execute 'silent %!xxd -g 1' | setlocal nomodified | endif

        " Like VSCode: cursorline only in the focused window; trim trailing whitespace
        " and final blank lines on save ('fixeol' keeps one final newline).
        autocmd WinEnter,BufWinEnter * setlocal cursorline
        autocmd WinLeave * setlocal nocursorline
        autocmd BufWritePre * if !&binary && &modifiable | call s:TrimOnSave() | endif

        " Without file args: reopen the last file, and follow each buffer's directory.
        if argc() == 0
            autocmd VimEnter * nested silent! edit #<1
            autocmd BufReadPost * silent! execute 'cd' fnameescape(expand('%:p:h'))
        endif

        " WSL: also copy yanks to the Windows clipboard.
        " Ref: https://github.com/Microsoft/WSL/issues/892
        if exists('$WSL_DISTRO_NAME') && executable('/mnt/c/Windows/System32/clip.exe')
            autocmd TextYankPost * if v:event.operator ==# 'y'
                        \ | call system('/mnt/c/Windows/System32/clip.exe', @0) | endif
        endif
    augroup END
endfunction

" ------------------------------------------------------------------------------
function! s:TrimOnSave() abort
    let view = winsaveview()
    keeppatterns %s/\s\+$//e
    keeppatterns %s/\n\+\%$//e
    call winrestview(view)
endfunction

" Indent rainbow (like the VSCode extension indent-rainbow): each indent level
" gets the background IndentRainbow1-4 in turn. One window-local match per level.
function! s:IndentRainbowUpdate() abort
    for id in get(w:, 'indent_rainbow', [])
        silent! call matchdelete(id)
    endfor
    let w:indent_rainbow = []
    let unit = '\%(\t\| \{' . shiftwidth() . '}\)'
    for level in range(12)
        let pat = '^' . unit . '\{' . level . '}\zs' . unit
        call add(w:indent_rainbow, matchadd('IndentRainbow' . (level % 4 + 1), pat, -1))
    endfor
endfunction

function! s:indent_rainbow() abort
    " Fallback colors when s:colors() is off; OneDark() sets the real ones.
    for n in range(1, 4)
        execute 'hi def link IndentRainbow' . n 'CursorLine'
    endfor
    augroup vimrc_indent_rainbow
        autocmd!
        autocmd BufWinEnter,WinEnter * call s:IndentRainbowUpdate()
        autocmd OptionSet shiftwidth,tabstop call s:IndentRainbowUpdate()
    augroup END
    call s:IndentRainbowUpdate()
endfunction

" ------------------------------------------------------------------------------
function! s:colors() abort
    if has('termguicolors') && !has('gui_running')
        silent! set termguicolors " E954 where the console lacks 24-bit color
    endif
    call OneDark()
endfunction

" ------------------------------------------------------------------------------
" Sections: comment out a line to turn it off.
call s:options()
call s:keymaps()
call s:statusline()
call s:syntax()
call s:autocmds()
call s:indent_rainbow()
call s:colors()

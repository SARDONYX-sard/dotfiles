-- Standalone virtual Braille minimap for Neovim >= 0.10.
local M = {}
local api = vim.api
local bit = require('bit')
local states, parents = {}, {}
local ns = api.nvim_create_namespace('standalone_minimap')
local opts = { width = 10, columns_per_dot = 4, color = true, wheel = 3, min_width = 40 }
local drag, pending
local queued, scroll_pending, color_epoch = {}, false, 0
local interacting = false
local refresh

local function clamp(x, a, b) return math.max(a, math.min(x, b)) end
local function valid(w) return w and api.nvim_win_is_valid(w) end

local function close(w)
  local s = states[w]; if not s then return end
  states[w], parents[s.win] = nil, nil
  if valid(s.win) then api.nvim_win_close(s.win, true) end
  if api.nvim_buf_is_valid(s.buf) then api.nvim_buf_delete(s.buf, { force = true }) end
end

local function eligible(w)
  if not valid(w) or parents[w] or api.nvim_win_get_config(w).relative ~= '' then return false end
  local b = api.nvim_win_get_buf(w)
  return vim.bo[b].buftype == '' and api.nvim_win_get_width(w) >= opts.min_width
end

local function create(w)
  local b = api.nvim_create_buf(false, true)
  vim.bo[b].bufhidden = 'wipe'

  local m = api.nvim_open_win(b, false, {
    relative = 'win',
    win = w,
    row = 0,
    col = api.nvim_win_get_width(w) - opts.width,
    width = opts.width,
    height = api.nvim_win_get_height(w),
    style = 'minimal',
    -- Keep mouse hit-testing enabled; the mapping redirects focus to the source.
    focusable = true,
    zindex = 45
  })

  vim.wo[m].wrap = false
  vim.wo[m].winhighlight = 'Normal:MinimapNormal,NormalFloat:MinimapNormal'
  local s = { win = m, buf = b, cache = {} }; states[w], parents[m] = s, w
  return s
end

local braille = {}
for i = 0, 255 do braille[i] = vim.fn.nr2char(0x2800 + i) end

local dots = { { 1, 2, 4, 64 }, { 8, 16, 32, 128 } }

-- Bounded work: only read the source lines that contribute to the visible map.
local function render(w, s, first, h, b, n)
  local start = first * 4
  local lines = api.nvim_buf_get_lines(b, start, math.min(n, start + h * 4), false)
  local colors = {}
  local captures = {}

  if opts.color and not interacting then
    -- Reuse an existing highlighter; never start a parser for a large file.
    local active = vim.treesitter.highlighter.active[b]
    if active then
      local ok, parser = pcall(vim.treesitter.get_parser, b)
      if ok then
        pcall(function()
          parser:for_each_tree(function(tree, langtree)
            local q = vim.treesitter.query.get(langtree:lang(), 'highlights')
            if not q then return end
            for id, node in q:iter_captures(tree:root(), b, start, start + #lines) do
              local r, c, er, ec = node:range()
              for y = math.max(r, start), math.min(er, start + #lines - 1) do
                local a = y == r and c or 0
                local z = y == er and ec or #(lines[y - start + 1] or '')
                if z > a then
                  local t = captures[y - start + 1] or {}; captures[y - start + 1] = t
                  t[#t + 1] = { a, z, '@' .. q.captures[id] .. '.' .. langtree:lang() }
                end
              end
            end
          end)
        end)
      end
    end
  end

  local out = {}
  for y = 1, h do
    local cells, groups = {}, {}
    for x = 1, opts.width do cells[x] = 0 end

    for dy = 1, 4 do
      local i = (y - 1) * 4 + dy
      local line = lines[i] or ''
      -- Byte-based horizontal compression, intentionally bounded for long XML lines.
      local line_captures = captures[i] or {}
      for p = 1, math.min(#line, opts.width * 2 * opts.columns_per_dot) do
        local ch = line:byte(p)
        if ch ~= 32 and ch ~= 9 then
          local d = math.floor((p - 1) / opts.columns_per_dot)
          local x = math.floor(d / 2) + 1
          cells[x] = bit.bor(cells[x], dots[d % 2 + 1][dy])
          for _, c in ipairs(line_captures) do
            if p - 1 >= c[1] and p - 1 < c[2] then groups[x] = c[3] end
          end
        end
      end
    end

    local chars = {}
    for x = 1, opts.width do chars[x] = braille[cells[x]] end
    out[y] = table.concat(chars); colors[y] = groups
  end

  api.nvim_buf_set_lines(s.buf, 0, -1, false, out)
  api.nvim_buf_clear_namespace(s.buf, ns, 0, -1)
  for y, groups in ipairs(colors) do
    for x, group in pairs(groups) do
      api.nvim_buf_set_extmark(s.buf, ns, y - 1, (x - 1) * 3, { end_col = x * 3, hl_group = group, priority = 110 })
    end
  end
end

local function sync(w)
  if not eligible(w) then
    close(w); return
  end
  local s = states[w]
  if not s or not valid(s.win) then
    close(w); s = create(w)
  end
  local b = api.nvim_win_get_buf(w)
  local n, h = api.nvim_buf_line_count(b), api.nvim_win_get_height(w)
  local top, bottom = vim.fn.line('w0', w), vim.fn.line('w$', w)
  local rows = math.ceil(n / 4)
  local max_top = math.max(1, n - h + 1)
  local slider_height = math.min(h, rows, math.max(1, math.ceil(h / 4)))
  local track = math.max(0, math.min(h, rows) - slider_height)
  local ratio = clamp((top - 1) / math.max(1, max_top - 1), 0, 1)
  local slider = math.floor(ratio * track + 0.5)
  local first = clamp(math.floor((top - 1) / 4) - slider, 0, math.max(0, rows - h))
  local last = slider + slider_height - 1
  local tick = api.nvim_buf_get_changedtick(b)

  if s.h ~= h or s.width ~= api.nvim_win_get_width(w) then
    api.nvim_win_set_config(s.win,
      { relative = 'win', win = w, row = 0, col = api.nvim_win_get_width(w) - opts.width, width = opts.width, height = h })
  end
  if s.source ~= b or s.tick ~= tick or s.first ~= first or s.h ~= h or s.colored ~= (not interacting) then
    render(w, s, first, h, b, n)
    s.colored = not interacting
    s.redraw_needed = true
  end

  local changed = s.slider ~= slider or s.last ~= last or s.top ~= top or s.redraw_needed
  s.redraw_needed = false
  s.source, s.tick, s.first, s.h, s.width = b, tick, first, h, api.nvim_win_get_width(w)
  s.slider, s.last, s.top, s.max_top = slider, last, top, max_top
  s.track, s.slider_height = track, slider_height
  if changed then api.nvim__redraw({ win = s.win, valid = false }) end
end

refresh = function()
  if pending then return end
  pending = true
  vim.defer_fn(function()
    pending = false
    for _, w in ipairs(api.nvim_tabpage_list_wins(0)) do if not parents[w] then sync(w) end end
  end, 16)
end
local function scroll(w, top)
  if not valid(w) then return end
  api.nvim_win_call(w, function()
    local n = api.nvim_buf_line_count(0)
    local h = api.nvim_win_get_height(w)
    top = clamp(math.floor(top + 0.5), 1, math.max(1, n - h + 1))
    local v = vim.fn.winsaveview()
    local margin = math.min(vim.wo.scrolloff, math.floor((h - 1) / 2))
    v.topline, v.topfill, v.skipcol = top, 0, 0
    local lo = math.min(n, top == 1 and 1 or top + margin)
    local hi = math.max(lo, math.min(n, top + h - 1 - margin))
    v.lnum = clamp(v.lnum, lo, hi)
    -- Preserve the cursor column unless Neovim must clamp it.
    vim.fn.winrestview(v)
  end)
  refresh()
end

-- Keep only the newest target per window; never replay stale drag events.
local function request_scroll(w, target, focus)
  interacting = true
  color_epoch = color_epoch + 1
  local epoch = color_epoch
  vim.defer_fn(function()
    if epoch ~= color_epoch then return end
    interacting = false
    refresh()
  end, 120)

  local old = queued[w]
  queued[w] = { top = target, focus = focus or (old and old.focus) }
  if scroll_pending then return end
  scroll_pending = true
  vim.schedule(function()
    scroll_pending = false
    local batch = queued
    queued = {}
    for win, item in pairs(batch) do
      if valid(win) then
        if item.focus and api.nvim_get_current_win() ~= win then
          api.nvim_set_current_win(win)
        end
        scroll(win, item.top)
      end
    end
  end)
end

local function mouse(key)
  local p = vim.fn.getmousepos()
  local w = parents[p.winid]
  local row = p.winrow - 1

  -- Some UIs report the underlying source window instead of the float.
  if not w and states[p.winid] then
    local s = states[p.winid]
    if valid(s.win) then
      local pos = api.nvim_win_get_position(s.win)
      local r, c = p.screenrow - pos[1] - 1, p.screencol - pos[2] - 1
      if r >= 0 and r < api.nvim_win_get_height(s.win)
        and c >= 0 and c < api.nvim_win_get_width(s.win) then
        w, row = p.winid, r
      end
    end
  end
  if key == '<LeftRelease>' then
    local held = drag; drag = nil; return held ~= nil
  end
  if key == '<LeftDrag>' then
    if not drag then return false end
    local d = drag
    local position = clamp(d.position + p.screenrow - d.row, 0, d.track)
    local target = d.track > 0 and 1 + position * (d.max_top - 1) / d.track or d.top
    request_scroll(d.win, target, false)
    return true
  end

  if not w or not states[w] or not states[w].h then return false end
  local s = states[w]
  if key == '<LeftMouse>' or key == '<2-LeftMouse>'
    or key == '<3-LeftMouse>' or key == '<4-LeftMouse>' then
    local r = row
    local top = s.top
    local track = s.track
    local position = track * (top - 1) / math.max(1, s.max_top - 1)

    if r < s.slider or r > s.last then
      position = clamp(r - math.floor(s.slider_height / 2), 0, track)
      top = track > 0 and 1 + position * (s.max_top - 1) / track or top
    end

    drag = { win = w, row = p.screenrow, top = top, position = position,
      track = track, max_top = s.max_top }
    request_scroll(w, top, true)
  else
    local base = queued[w] and queued[w].top or vim.fn.line('w0', w)
    local target = base + (key == '<ScrollWheelUp>' and -opts.wheel or opts.wheel)
    request_scroll(w, clamp(target, 1, s.max_top), false)
  end
  return true
end

function M.setup(config)
  opts = vim.tbl_extend('force', opts, config or {})
  vim.opt.mouse = 'a'
  api.nvim_set_hl(0, 'MinimapNormal', { default = true, link = 'NormalFloat' })
  api.nvim_set_hl(0, 'MinimapSlider', { default = true, link = 'Visual' })
  api.nvim_set_decoration_provider(ns, {
    on_win = function(_, w, b)
      local s = states[parents[w]]; if not s then return false end
      for r = s.slider or 0, s.last or 0 do
        api.nvim_buf_set_extmark(b, ns, r, 0,
          { end_row = r + 1, hl_group = 'MinimapSlider', hl_eol = true, ephemeral = true, priority = 1, strict = false })
      end
      return false
    end
  })

  local g = api.nvim_create_augroup('StandaloneMinimap', { clear = true })
  api.nvim_create_autocmd({ 'WinScrolled', 'WinResized', 'BufWinEnter', 'TextChanged', 'TextChangedI', 'TabEnter' },
    { group = g, callback = refresh })
  api.nvim_create_autocmd('WinClosed', {
    group = g,
    callback = function(e)
      local w = tonumber(e.match); vim.schedule(function() if states[w] then close(w) end end)
    end
  })
  for _, key in ipairs({ '<LeftMouse>', '<2-LeftMouse>', '<3-LeftMouse>', '<4-LeftMouse>',
    '<LeftDrag>', '<LeftRelease>', '<ScrollWheelUp>', '<ScrollWheelDown>' }) do
    vim.keymap.set({ 'n', 'x', 'i' }, key, function() return mouse(key) and '' or key end,
      { expr = true, replace_keycodes = true, desc = 'Standalone minimap mouse' })
  end
  refresh()
end

return M

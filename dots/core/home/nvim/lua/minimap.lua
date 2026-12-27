-- Mouse for neominimap.nvim, as in VSCode. The plugin draws the minimap, but only knows clicks.
--
--   ┌ window ────────────┬ minimap ┐
--   │ 101  local a = 1   │ ⣿⣛⠶⠶⠒    │  click    centers that part, and holds the slider
--   │ 102  local b = 2   │▐⣿⣭⣛⡛▌   │  drag     moves the slider = the lines that are shown
--   │ 103  return a + b  │▐⣶⠶⠒ ▌   │  wheel    scrolls the window
--   └────────────────────┴─────────┘
--
-- "line": of the window, in which a closed fold is 1 line. "row": of the minimap, 4 lines each (one braille character).
-- A long minimap scrolls too, so that the slider is at its top (bottom) when the window is at its top (bottom).
local M = {}

local api = vim.api

-- Height of a braille character in dots; a dot is a line (`y_multiplier = 1`).
M.LINES_PER_ROW = 4

---@class Minimap.Size
---@field lines integer in the buffer
---@field height integer lines that the window shows
---@field rows integer of the whole minimap
---@field shown_rows integer that fit into its window

---@param size Minimap.Size
---@return integer top the last first line: the end of the buffer is at the bottom of the window
function M.max_top(size) return math.max(1, size.lines - size.height + 1) end

---@param size Minimap.Size
---@return integer rows
function M.slider_height(size)
  return math.max(1, math.min(math.ceil(size.height / M.LINES_PER_ROW), size.shown_rows))
end

-- Where the minimap and its slider are, if `top` is the first line of the window. All rows begin with 0.
---@param size Minimap.Size
---@param top integer
---@return integer first_row of the minimap that is shown
---@return integer slider_row the first of the slider, from the start of the minimap
function M.position(size, top)
  local max_top = M.max_top(size)
  local ratio = max_top > 1 and math.min(1, (top - 1) / (max_top - 1)) or 0
  local first_row = math.floor(ratio * math.max(0, size.rows - size.shown_rows) + 0.5)

  local last = first_row + math.min(size.rows, size.shown_rows) - M.slider_height(size)
  local slider_row = math.floor((top - 1) / M.LINES_PER_ROW)
  return first_row, math.max(first_row, math.min(slider_row, last))
end

-- The first line of the window after the slider was dragged.
---@param size Minimap.Size
---@param top integer when the button was pressed
---@param moved_rows integer since then, negative: up
---@return integer top
function M.dragged_top(size, top, moved_rows)
  local track = math.min(size.rows, size.shown_rows) - M.slider_height(size)
  if track <= 0 then return top end
  local max_top = M.max_top(size)
  local moved = moved_rows * (max_top - 1) / track
  return math.max(1, math.min(math.floor(top + moved + 0.5), max_top))
end

-- The first line of the window with `row` of the minimap in its center.
---@param size Minimap.Size
---@param row integer
---@return integer top
function M.centered_top(size, row)
  local line = row * M.LINES_PER_ROW + 1
  return math.max(1, math.min(line - math.floor(size.height / 2), M.max_top(size)))
end

---@param win integer
local function folds_of(win)
  return require('neominimap.map.fold').get_cached_folds(api.nvim_win_get_buf(win)) or {}
end

-- Line of the buffer -> line of the window.
local function to_shown(win, line) return (require('neominimap.map.fold').subtract_fold_lines(folds_of(win), line)) end

-- Line of the window -> line of the buffer.
local function to_buffer(win, line) return require('neominimap.map.fold').add_fold_lines(folds_of(win), line) end

---@param win integer
---@param map_win integer
---@return Minimap.Size size
---@return integer top
local function measure(win, map_win)
  local size = {
    lines = to_shown(win, api.nvim_buf_line_count(api.nvim_win_get_buf(win))),
    height = vim.fn.getwininfo(win)[1].height,
    rows = api.nvim_buf_line_count(api.nvim_win_get_buf(map_win)),
    shown_rows = api.nvim_win_get_height(map_win),
  }
  return size, to_shown(win, vim.fn.line('w0', win))
end

-- Rows of the slider of each minimap window: { first, end }, 0-based.
---@type table<integer, [integer, integer]>
local sliders = {}

-- Scrolls the minimap to where its window is, and moves the slider and the cursor line.
---@param win integer
---@param map_win integer
local function sync(win, map_win)
  if not (api.nvim_win_is_valid(win) and api.nvim_win_is_valid(map_win)) then return end

  local size, top = measure(win, map_win)
  local first_row, slider_row = M.position(size, top)
  sliders[map_win] = { slider_row, slider_row + M.slider_height(size) }

  local cursor_row = math.floor((to_shown(win, vim.fn.line('.', win)) - 1) / M.LINES_PER_ROW)
  -- The minimap would scroll to a cursor that it does not show.
  cursor_row = math.max(first_row, math.min(cursor_row, first_row + size.shown_rows - 1, size.rows - 1))
  api.nvim_win_call(map_win, function()
    vim.fn.winrestview({ topline = first_row + 1, lnum = cursor_row + 1, col = 0, leftcol = 0 })
  end)
  api.nvim__redraw({ win = map_win, valid = false })
end

---@param win integer
---@param top integer line of the window
local function scroll_to(win, top)
  local height = vim.fn.getwininfo(win)[1].height
  api.nvim_win_call(win, function()
    -- Vim keeps the cursor in the window, and `scrolloff` lines from its border.
    local margin = math.min(vim.wo.scrolloff, math.floor((height - 1) / 2))
    local first, last = to_buffer(win, top + margin), to_buffer(win, top + height - 1 - margin)
    local view = vim.fn.winsaveview()
    view.topline, view.topfill, view.skipcol = to_buffer(win, top), 0, 0
    view.lnum = math.min(math.max(view.lnum, top > 1 and first or 1), last, api.nvim_buf_line_count(0))
    vim.fn.winrestview(view)
  end)
end

---@class Minimap.Drag
---@field win integer
---@field map_win integer
---@field screen_row integer where the button was pressed
---@field top integer first line of the window then
---@type Minimap.Drag?
local drag

-- The window of the minimap under the mouse.
---@return integer? win
---@return vim.fn.getmousepos.ret.item mouse
local function under_mouse()
  local mouse = vim.fn.getmousepos()
  return require('neominimap.window.float.window_map').get_parent_winid(mouse.winid), mouse
end

---@return boolean handled
local function press()
  local win, mouse = under_mouse()
  drag = nil
  if not win then return false end

  local map_win = mouse.winid
  local size, top = measure(win, map_win)
  local first_row, slider_row = M.position(size, top)
  local row = math.min(first_row + mouse.winrow - 1, size.rows - 1)
  local is_on_slider = row >= slider_row and row < slider_row + M.slider_height(size)
  local new_top = is_on_slider and top or M.centered_top(size, row)

  drag = { win = win, map_win = map_win, screen_row = mouse.screenrow, top = new_top }
  -- (No window may be changed in a mapping with `expr`.)
  vim.schedule(function()
    api.nvim_set_current_win(win)
    if is_on_slider then return end
    scroll_to(win, new_top)
    sync(win, map_win)
  end)
  return true
end

---@return boolean handled
local function move()
  if not drag then return false end
  local held, moved_rows = drag, vim.fn.getmousepos().screenrow - drag.screen_row
  vim.schedule(function()
    if not (api.nvim_win_is_valid(held.win) and api.nvim_win_is_valid(held.map_win)) then return end
    scroll_to(held.win, M.dragged_top(measure(held.win, held.map_win), held.top, moved_rows))
    sync(held.win, held.map_win)
  end)
  return true
end

---@return boolean handled
local function release()
  local was_dragged = drag ~= nil
  drag = nil
  return was_dragged
end

---@param lines integer
---@return boolean handled
local function wheel(lines)
  local win, mouse = under_mouse()
  if not win then return false end
  vim.schedule(function()
    local size, top = measure(win, mouse.winid)
    scroll_to(win, math.max(1, math.min(top + lines, M.max_top(size))))
    sync(win, mouse.winid)
  end)
  return true
end

function M.setup()
  -- All updates of the view go through this one: it puts the cursor in the center, not the slider where the mouse is.
  ---@diagnostic disable-next-line: duplicate-set-field
  require('neominimap.window.util').sync_to_source = function(win, map_win)
    vim.schedule(function() sync(win, map_win) end)
  end

  -- By window: the minimaps of two windows with the same file are one buffer.
  api.nvim_set_hl(0, 'MinimapSlider', { default = true, link = 'Visual' })
  local ns = api.nvim_create_namespace('minimap_slider')
  api.nvim_set_decoration_provider(ns, {
    on_win = function(_, win) return sliders[win] ~= nil end,
    on_line = function(_, win, buf, row)
      local first, last = unpack(sliders[win])
      if row < first or row >= last then return end
      -- Below the colors of the code, which have no background.
      api.nvim_buf_set_extmark(buf, ns, row, 0, {
        end_row = row + 1, hl_group = 'MinimapSlider', hl_eol = true, ephemeral = true, priority = 1, strict = false,
      })
    end,
  })
  api.nvim_create_autocmd('WinClosed', {
    group = api.nvim_create_augroup('minimap_slider', {}),
    callback = function(ev) sliders[tonumber(ev.match)] = nil end,
  })

  local lines = tonumber(vim.o.mousescroll:match('ver:(%d+)')) or 3
  for key, action in pairs({
    ['<LeftMouse>'] = press,
    ['<2-LeftMouse>'] = press,
    ['<3-LeftMouse>'] = press,
    ['<4-LeftMouse>'] = press,
    ['<LeftDrag>'] = move,
    ['<LeftRelease>'] = release,
    ['<ScrollWheelUp>'] = function() return wheel(-lines) end,
    ['<ScrollWheelDown>'] = function() return wheel(lines) end,
  }) do
    vim.keymap.set({ 'n', 'x', 'i' }, key, function() return action() and '' or key end,
      { expr = true, desc = 'Minimap, or as usual elsewhere' })
  end
end

return M

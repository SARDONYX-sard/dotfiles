-- Run: nvim --headless -u NONE -l dots/core/home/nvim/tests/minimap_test.lua
local root = vim.fn.fnamemodify(debug.getinfo(1, 'S').source:sub(2), ':p:h:h')
vim.opt.rtp:prepend(root)
local minimap = require('builtin.minimap')

local failed = 0
local function case(name, got, expected)
  if vim.deep_equal(got, expected) then
    print('ok   ' .. name)
  else
    failed = failed + 1
    print(('FAIL %s\n  expected %s\n  got      %s'):format(name, vim.inspect(expected), vim.inspect(got)))
  end
end

-- 1000 lines: the minimap has 250 rows, more than the 40 of its window.
local long = { lines = 1000, height = 40, rows = 250, shown_rows = 40 }
-- 60 lines: the whole minimap is shown.
local short = { lines = 60, height = 40, rows = 15, shown_rows = 40 }
-- 10 lines: nothing to scroll.
local tiny = { lines = 10, height = 40, rows = 3, shown_rows = 40 }

local function position(size, top) return { minimap.position(size, top) } end
case('slider: 4 lines a row', minimap.slider_height(long), 10)
case('start', position(long, 1), { 0, 0 })
case('end: the slider is at the bottom', position(long, 961), { 210, 240 })
case('beyond the end, as <C-e> scrolls', position(long, 1000), { 210, 240 })
case('short: the minimap does not scroll', position(short, 21), { 0, 5 })
case('tiny', position(tiny, 1), { 0, 0 })

case('drag to the end', minimap.dragged_top(long, 1, 30), 961)
case('drag further', minimap.dragged_top(long, 1, 100), 961)
case('drag back above the start', minimap.dragged_top(long, 961, -50), 1)
case('drag halfway', minimap.dragged_top(long, 1, 15), 481)
case('hold still', minimap.dragged_top(long, 123, 0), 123)
case('drag with nothing to scroll', minimap.dragged_top(tiny, 1, 5), 1)

case('click centers', minimap.centered_top(long, 30), 101)
case('click at the start', minimap.centered_top(long, 0), 1)
case('click at the end', minimap.centered_top(long, 249), 961)

print(failed == 0 and 'ALL PASSED' or (failed .. ' FAILED'))
vim.cmd(failed == 0 and 'qa!' or 'cq!')

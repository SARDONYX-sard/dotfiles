-- keylua configuration. `keylua --types` updates the types beside it.

language("ja")

-- Virtual key codes. The names of the keys are those of a Japanese keyboard.
local COLON = "(186)"
local SEMICOLON = "(187)"
local MINUS = "(189)"
local AT = "(192)"
local BRACKET_LEFT = "(219)"
local YEN = "(220)"
local BRACKET_RIGHT = "(221)"
local CARET = "(222)"
local BACKSLASH = "(226)"
-- Hankaku/Zenkaku, which alternates between two codes.
local HANKAKU_ZENKAKU = { "(243)", "(244)" }

modifier("RShift", "U0")

-- JIS keyboard that types like a US one
map("Shift-2", AT) -- to @
map("Shift-6", CARET) -- to ^
map("Shift-7", "Shift-6") -- to &
map("Shift-8", "Shift-" .. COLON) -- to *
map("Shift-9", "Shift-8") -- ) to (
map("Shift-0", "Shift-9") -- to )
map("Shift-" .. MINUS, "Shift-" .. BACKSLASH) -- = to _
map(CARET, "Shift-" .. MINUS) -- ^ to =
map("Shift-" .. CARET, "Shift-" .. SEMICOLON) -- ~ to +

for _, key in ipairs(HANKAKU_ZENKAKU) do
  map(key, "Shift-" .. AT) -- to `
  map("Shift-" .. key, "Shift-" .. CARET) -- to ~
end

map(AT, BRACKET_LEFT) -- @ to [
map(BRACKET_LEFT, BRACKET_RIGHT) -- to ]
map("Shift-" .. AT, "Shift-" .. BRACKET_LEFT) -- to {
map("Shift-" .. BRACKET_LEFT, "Shift-" .. BRACKET_RIGHT) -- to }

map("Shift-" .. SEMICOLON, COLON) -- + to :
map(COLON, "Shift-7") -- : to '
map("Shift-" .. COLON, "Shift-2") -- to "

map(BRACKET_RIGHT, BACKSLASH) -- ] to \
map("Shift-" .. BRACKET_RIGHT, "Shift-" .. YEN) -- to |

-- Vim
map("LShift-Alt-H", "Left")
map("LShift-Alt-J", "Down")
map("LShift-Alt-K", "Up")
map("LShift-Alt-L", "Right")

map("LCtrl-H", "Back")
map("LCtrl-M", "Enter")
map("LCtrl-" .. AT, "Escape")

-- Windows
map("U0-C-A", move_window("left"))
map("U0-C-D", move_window("right"))
map("U0-C-W", move_window("up"))
map("U0-C-S", move_window("down"))

-- Mouse
map("U0-Left", move_mouse(-10, 0))
map("U0-Right", move_mouse(10, 0))
map("U0-Up", move_mouse(0, -10))
map("U0-Down", move_mouse(0, 10))
map("D-U0-Space", mouse_down("left"))
map("U-U0-Space", mouse_up("left"))

-- Macros
map("U0-0", macro("toggle"))
map("U0-1", macro("start"))
map("U0-2", macro("stop"))
map("U0-3", macro("play"))

-- Text
map("U0-S", text("scoop search "))
map("U0-A", text("update-all-libs"))
map("U0-D", text("…（´・ω・｀）"))
map("U0-F", text(" --help"))
map("U0-W", text("ほう…（´・ω・｀）?"))

-- Commands
local function powershell(command)
  return run({ "powershell.exe", "-NoProfile", "-Command", command, hidden = true })
end

map("U0-C", "Alt-F4")
map("U0-Period", "LCtrl-LShift-Escape") -- task manager
map("U0-Shift-T", run({ "sudo", "wt.exe" }))
map("U0-Slash", powershell("Clear-RecycleBin -Force"))
map("U0-Pause", run({ "shutdown", "-s" }))
map(
  "U0-ScrollLock",
  powershell(
    "Add-Type -Assembly System.Windows.Forms;"
      .. "[System.Windows.Forms.Application]::SetSuspendState('Suspend', $false, $false);"
  )
)

local T = {}
local calls = { emitted = {}, mods = {}, bindings = {}, pages = {}, ticks = {}, unload = {}, logs = {} }
T = calls
local function make_list(rows)
  local list = {}
  for _, r in pairs(rows) do if r.id then list[r.id] = r end end
  function list:set_value(id, v)
    local r = self[id]
    if not r then return end
    if r.kind == "choice" then r.index = if type(v) == "number" then v else 1 else r.value = v end
  end
  function list:value(id)
    local r = self[id]
    if not r then return nil end
    if r.kind == "choice" then return r.options[r.index], r.index end
    return r.value
  end
  return list
end
local UI = {}
UI.look = {}
function UI.info_box(o) return o end
function UI.header(label) return { kind = "header", label = label } end
function UI.action(label, fn, o) local r = o or {}; r.kind="action"; r.label=label; r.on_select=fn; return r end
function UI.toggle(label, value, fn, o) local r = o or {}; r.kind="toggle"; r.label=label; r.value=value==true; r.on_change=fn; return r end
function UI.slider(label, o, fn) local r = o or {}; r.kind="slider"; r.label=label; r.on_change=fn or r.on_change; return r end
function UI.choice(label, options, index, fn, o) local r = o or {}; r.kind="choice"; r.label=label; r.options=options; r.index=index or 1; r.on_change=fn; return r end
function UI.submenu(label, menu, o) local r = o or {}; r.kind="submenu"; r.label=label; r.menu=menu; return r end
function UI.page(o)
  local p = { tabs = {}, tab = 1, is_open = false, title = o.title, hints = o.hints, on_key = o.on_key }
  for _, t in ipairs(o.tabs) do
    table.insert(p.tabs, { name = t.name, list = make_list(t.rows), rows = t.rows })
  end
  function p:list() return self.tabs[self.tab].list end
  function p:open() self.is_open = true end
  function p:close() self.is_open = false end
  table.insert(calls.pages, p)
  return p
end
function UI.pause(o)
  local s = { rows = o.rows, is_open = false, footer = o.footer }
  function s:open() self.is_open = true end
  function s:close() self.is_open = false end
  return s
end
function UI.register(name, target, opts) calls.mods[name] = { target = target, opts = opts } end
function UI.open_with(target, opts) table.insert(calls.bindings, { target = target, opts = opts }) end
function UI.is_open(s) return s ~= nil and s.is_open == true end
function UI.confirm(title, body, fn) calls.confirm = { title = title, body = body, fn = fn } end
function UI.tick(dt) calls.tick_count = (calls.tick_count or 0) + 1 end
function UI.notify(msg) table.insert(calls.logs, msg) end
function require(name)
  assert(name == "ui_kit", name)
  return UI
end
local events = {}
vise = {
  log = function(s) table.insert(calls.logs, s) end,
  events = {
    on = function(name, fn) events[name] = fn end,
    emit = function(name, payload) table.insert(calls.emitted, { name = name, payload = payload }); return 1 end,
  },
  on_tick = function(fn) calls.tick = fn end,
  on_unload = function(fn) calls.unload = fn end,
}
fire = function(name, payload) local f = events[name]; if f then f(payload) end end

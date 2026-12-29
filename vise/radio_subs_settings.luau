--!strict
-- radio-subs <-> VISE UI kit settings page.
--
-- Install: scripts/radio_subs_settings.luau (and VISE's scripts/lib/ui_kit*.luau).
-- The bridge plugin (the same radio-subs.asi copied into VISE's plugins folder)
-- owns the INI writes; this script only draws the page and sends set/reset
-- requests over VISE's event bus. If VISE or the bridge is missing, the page
-- simply stays disabled: nothing is registered and no error is raised.
--
-- Entries:
--   * shared Mods page (F10 or LB + RB in VISE 0.7.x) -> "Subtítulos de radio"
--   * F6 (or LB + D-pad left) -> pause-look home with the entry to the page

local UI = require("ui_kit")

local EV_HELLO = "radio-subs:hello"
local EV_STATE = "radio-subs:state"
local EV_SET = "radio-subs:set"
local EV_SET_RESULT = "radio-subs:set-result"
local EV_RESET = "radio-subs:reset"
local EV_RESET_RESULT = "radio-subs:reset-result"

local NAME_VALUES = { "juego", "si", "no" }
local YIELD_VALUES = { "apartar", "ocultar", "nada" }
local LANG_VALUES = { "es", "en" }
local ANCHOR_VALUES = { "todos", "podcast", "policia", "ninguno" }

local PAD_KEY = "F6"
local PAD_BUTTONS = { "LB", "DPAD_LEFT" }
local RESET_KEY = "F" -- Pause page "extra" action (Y / F)

local state: any = nil
local enabled = false
local built = false
local page: any = nil
local home: any = nil
local hello_wait = 0
local hello_tries = 0

local function locale(lang: string)
    local es = lang == "es"
    return {
        title = if es then "Subtítulos de radio" else "Radio subtitles",
        desc = if es
            then "Ajustes de los subtítulos de los pódcast y de la policía en la radio."
            else "Settings for radio podcast and police subtitles.",
        pause_desc = if es then "Interruptores, selectores y deslizadores de radio-subs." else "Switches, selectors and sliders for radio-subs.",
        tab_subtitles = if es then "Subtítulos" else "Subtitles",
        tab_yield = if es then "Cuando hable el juego" else "When the game speaks",
        tab_look = if es then "Aspecto" else "Appearance",
        tab_system = if es then "Sistema" else "System",
        header_subtitles = if es then "Subtítulos" else "Subtitles",
        podcast = if es then "Subtítulos de pódcast" else "Podcast subtitles",
        podcast_desc = if es
            then "Muestra los subtítulos de los pódcast y las llamadas de oyentes de la radio."
            else "Shows subtitles for radio podcasts and listener calls.",
        police = if es then "Subtítulos de policía" else "Police subtitles",
        police_desc = if es
            then "Muestra los subtítulos de las comunicaciones de policía."
            else "Shows subtitles for police radio traffic.",
        speaker_name = if es then "Nombre del hablante" else "Speaker name",
        speaker_name_desc = if es
            then "Juego sigue la opción Subtítulos del juego; Sí o No la fuerza."
            else "Game follows the game's Subtitles option; On or Off overrides it.",
        opt_game = if es then "Juego" else "Game",
        opt_yes = if es then "Sí" else "On",
        opt_no = if es then "No" else "Off",
        anchor = if es then "Anclar al juego" else "Anchor to the game",
        anchor_desc = if es
            then "Todos: ambos usan el estilo del juego. Solo pódcast o Solo policía: ese canal se ancla y el otro es independiente. Ninguno: ambos independientes."
            else "All: both use the game's style. Podcast only or Police only: that channel follows the game and the other is independent. None: both independent.",
        opt_all = if es then "Todos" else "All",
        opt_podcast_only = if es then "Solo pódcast" else "Podcast only",
        opt_police_only = if es then "Solo policía" else "Police only",
        opt_none = if es then "Ninguno" else "None",
        follow_game = if es then "Seguir ajustes del juego" else "Follow game settings",
        follow_game_desc = if es
            then "Usa el tamaño, fondo y nombre del hablante del juego. Desactívalo para usar los valores propios."
            else "Uses the game's size, background and speaker name. Turn off to use the mod's own values.",
        header_yield = if es then "Si el juego muestra su subtítulo" else "While the game shows its subtitle",
        yield_podcast = if es then "Pódcast" else "Podcast",
        yield_police = if es then "Policía" else "Police",
        yield_desc = if es
            then "Apartarse: mover el bloque del mod si pisa la zona del subtítulo nativo. Ocultar: ocultar el del mod. Nada: no tenerlo en cuenta."
            else "Move aside: shift the mod's block if it covers the native subtitle zone. Hide: hide the mod's. Nothing: ignore the game's subtitle.",
        opt_move = if es then "Apartarse" else "Move aside",
        opt_hide = if es then "Ocultar" else "Hide",
        opt_nothing = if es then "Nada" else "Nothing",
        header_own = if es then "Ajustes propios por canal" else "Per-channel own settings",
        own_desc = if es
            then "Cada canal sin anclar usa su tamaño, fondo, contorno, sombra y posición propios."
            else "Each unanchored channel uses its own size, background, outline, shadow and position.",
        podcast_look = if es then "Aspecto del pódcast" else "Podcast appearance",
        police_look = if es then "Aspecto de la policía" else "Police appearance",
        podcast_size = if es then "Tamaño del pódcast (%)" else "Podcast size (%)",
        podcast_size_desc = if es then "Altura del texto del pódcast (0,5 a 10 %). Solo sin anclar." else "Podcast text height (0.5 to 10%). Only when unanchored.",
        podcast_opacity = if es then "Fondo del pódcast (0-255)" else "Podcast background (0-255)",
        podcast_opacity_desc = if es then "Alfa del fondo del pódcast. Solo sin anclar." else "Podcast background alpha. Only when unanchored.",
        podcast_outline = if es then "Contorno del pódcast" else "Podcast outline",
        podcast_outline_desc = if es then "Contorno del pódcast de 0 a 1. Solo sin anclar." else "Podcast outline from 0 to 1. Only when unanchored.",
        podcast_shadow = if es then "Sombra del pódcast" else "Podcast shadow",
        podcast_shadow_desc = if es then "Sombra del pódcast de 0 a 1. Solo sin anclar." else "Podcast shadow from 0 to 1. Only when unanchored.",
        podcast_reset_pos = if es then "Restablecer posición del pódcast" else "Reset podcast position",
        podcast_reset_pos_desc = if es then "Vuelve a la posición por defecto del pódcast." else "Returns podcast subtitles to the default position.",
        police_size = if es then "Tamaño de la policía (%)" else "Police size (%)",
        police_size_desc = if es then "Altura del texto de policía (0,5 a 10 %). Solo sin anclar." else "Police text height (0.5 to 10%). Only when unanchored.",
        police_opacity = if es then "Fondo de la policía (0-255)" else "Police background (0-255)",
        police_opacity_desc = if es then "Alfa del fondo de policía. Solo sin anclar." else "Police background alpha. Only when unanchored.",
        police_outline = if es then "Contorno de la policía" else "Police outline",
        police_outline_desc = if es then "Contorno de policía de 0 a 1. Solo sin anclar." else "Police outline from 0 to 1. Only when unanchored.",
        police_shadow = if es then "Sombra de la policía" else "Police shadow",
        police_shadow_desc = if es then "Sombra de policía de 0 a 1. Solo sin anclar." else "Police shadow from 0 to 1. Only when unanchored.",
        police_reset_pos = if es then "Restablecer posición de la policía" else "Reset police position",
        police_reset_pos_desc = if es then "Vuelve a la posición por defecto de la policía." else "Returns police subtitles to the default position.",
        header_look = if es then "Tamaño y fondo propios" else "Own size and background",
        look_desc = if es
            then "Valores base que heredan los canales sin ajuste propio."
            else "Base values inherited by channels without their own setting.",
        size = if es then "Tamaño del subtítulo (%)" else "Subtitle size (%)",
        size_desc = if es then "Altura del texto respecto a la altura de la ventana (0,5 a 10 %)." else "Text height relative to window height (0.5 to 10%).",
        opacity = if es then "Opacidad del fondo (0-255)" else "Background opacity (0-255)",
        opacity_desc = if es then "Alfa del fondo del bloque (0 = transparente, 255 = opaco)." else "Alpha of the block's background (0 = clear, 255 = solid).",
        minimum = if es then "Duración mínima (ms)" else "Minimum duration (ms)",
        minimum_desc = if es then "Tiempo mínimo en pantalla de una frase; no retrasa la siguiente." else "Minimum time a line stays up; it does not delay the next one.",
        outline = if es then "Contorno" else "Outline",
        outline_desc = if es then "Fuerza del contorno de 0 a 1." else "Outline strength from 0 to 1.",
        shadow = if es then "Sombra" else "Shadow",
        shadow_desc = if es then "Fuerza de la sombra de 0 a 1." else "Shadow strength from 0 to 1.",
        language = if es then "Idioma de los subtítulos" else "Subtitle language",
        language_desc = if es then "Idioma de los textos del mod (los archivos es.txt / en.txt)." else "Language of the mod's texts (es.txt / en.txt files).",
        lang_es = "Español",
        lang_en = "English",
        reset_pos = if es then "Restablecer posición" else "Reset position",
        reset_pos_desc = if es then "Vuelve a la posición inferior por defecto." else "Returns to the default bottom position.",
        about = if es then "Cómo se ajusta" else "How to adjust",
        about_desc = if es then "El menú del juego (tecla F4) permite mover el subtítulo con el ratón y ver una vista previa." else "The in-game menu (F4 key) lets you drag the subtitle with the mouse and preview it.",
        about_title = if es then "Subtítulos de radio" else "Radio subtitles",
        version = if es then "Versión" else "Version",
        restore = if es then "Restablecer ajustes" else "Restore defaults",
        restore_title = if es then "Restablecer ajustes" else "Restore defaults",
        restore_body = if es
            then "¿Devolver todas las opciones de radio-subs a sus valores por defecto?"
            else "Put every radio-subs setting back to its default?",
        reset_pos_result = if es then "Posición restablecida." else "Position reset.",
        saved_error = if es then "No se pudo guardar el ajuste." else "Could not save this setting.",
        bridge_missing = if es then "radio-subs: puente VISE no disponible; página de ajustes desactivada." else "radio-subs: VISE bridge not available; settings page disabled.",
        version_text = "radio-subs " .. "0.2.2-beta",
    }
end

local function index_of(list: { string }, value: any, fallback: number): number
    for i, item in ipairs(list) do
        if item == value then
            return i
        end
    end
    return fallback
end

local function number_or(value: any, fallback: number): number
    return if type(value) == "number" and value == value then value else fallback
end

local function emit_set(key: string, value: any)
    if not enabled then
        return
    end
    pcall(vise.events.emit, EV_SET, { key = key, value = value })
end

local function emit_reset()
    if not enabled then
        return
    end
    pcall(vise.events.emit, EV_RESET, {})
end

local function slider_text(key: string, value: number): string
    if
        key == "menu_tamano_pct"
        or key == "podcast_tamano"
        or key == "policia_tamano"
    then
        return string.format("%.1f", value)
    elseif
        key == "menu_fondo_alfa"
        or key == "podcast_fondo_alfa"
        or key == "policia_fondo_alfa"
        or key == "duracion_minima_ms"
    then
        return string.format("%d", math.floor(value + 0.5))
    end
    return string.format("%.2f", value)
end

local function anchor_of(v: any): string
    local a = if type(v) == "table" then v.anclar_juego else nil
    if a == true then
        return "todos"
    elseif a == false then
        return "ninguno"
    elseif type(a) == "string" then
        for _, x in ipairs(ANCHOR_VALUES) do
            if a == x then
                return a
            end
        end
    end
    return "todos"
end

local function podcast_anchored(a: string): boolean
    return a == "todos" or a == "podcast"
end

local function police_anchored(a: string): boolean
    return a == "todos" or a == "policia"
end

-- Rows owned by each channel's independent style, hidden while anchored.
local channel_rows: { podcast: { any }, police: { any } } = { podcast = {}, police = {} }

local function channel_header(label: string, id: string): any
    local r = UI.header(label)
    r.id = id
    return r
end

local function set_group_hidden(rows: { any }, hidden: boolean)
    for _, r in ipairs(rows) do
        r.hidden = hidden
    end
end

local function apply_anchor(p: any, a: string)
    set_group_hidden(channel_rows.podcast, podcast_anchored(a))
    set_group_hidden(channel_rows.police, police_anchored(a))
    -- Keep the kit's selection off a row that just became hidden.
    if built and page ~= nil and type(page.tabs) == "table" then
        for _, tab in ipairs(page.tabs) do
            local list = tab.list
            if list ~= nil and list.select ~= nil and list.selected ~= nil then
                local row = list.rows and list.rows[list.selected]
                if row ~= nil and row.hidden then
                    pcall(list.select, list, 1)
                end
            end
        end
    end
    return p
end

local function sync_values(p: any)
    if not built or page == nil or type(p.values) ~= "table" then
        return
    end
    local v = p.values
    local anchor = anchor_of(v)
    apply_anchor(p, anchor)
    for _, tab in ipairs(page.tabs) do
        local list = tab.list
        if list ~= nil then
            if type(v.subtitulos_podcast) == "boolean" then
                list:set_value("subtitulos_podcast", v.subtitulos_podcast)
            end
            if type(v.subtitulos_policia) == "boolean" then
                list:set_value("subtitulos_policia", v.subtitulos_policia)
            end
            list:set_value("anclar_juego", index_of(ANCHOR_VALUES, anchor, 1))
            list:set_value("nombre_hablante", index_of(NAME_VALUES, v.nombre_hablante, 1))
            list:set_value("ceder_nativos_podcast", index_of(YIELD_VALUES, v.ceder_nativos_podcast, 1))
            list:set_value("ceder_nativos_policia", index_of(YIELD_VALUES, v.ceder_nativos_policia, 1))
            list:set_value("idioma", index_of(LANG_VALUES, v.idioma, 1))
            list:set_value("menu_tamano_pct", number_or(v.menu_tamano_pct, 2.8))
            list:set_value("menu_fondo_alfa", number_or(v.menu_fondo_alfa, 0))
            list:set_value("duracion_minima_ms", number_or(v.duracion_minima_ms, 1200))
            list:set_value("contorno_pct", number_or(v.contorno_pct, 0.13))
            list:set_value("sombra_pct", number_or(v.sombra_pct, 0.1))
            list:set_value("podcast_tamano", number_or(v.podcast_tamano, 2.8))
            list:set_value("podcast_fondo_alfa", number_or(v.podcast_fondo_alfa, 0))
            list:set_value("podcast_contorno_pct", number_or(v.podcast_contorno_pct, 0.13))
            list:set_value("podcast_sombra_pct", number_or(v.podcast_sombra_pct, 0.1))
            list:set_value("policia_tamano", number_or(v.policia_tamano, 2.8))
            list:set_value("policia_fondo_alfa", number_or(v.policia_fondo_alfa, 0))
            list:set_value("policia_contorno_pct", number_or(v.policia_contorno_pct, 0.13))
            list:set_value("policia_sombra_pct", number_or(v.policia_sombra_pct, 0.1))
        end
    end
end

local function build(p: any)
    local L = locale(if type(p.lang) == "string" then p.lang else "en")
    local v = if type(p.values) == "table" then p.values else {}
    local size = number_or(v.menu_tamano_pct, 2.8)
    local opacity = number_or(v.menu_fondo_alfa, 0)
    local minimum = number_or(v.duracion_minima_ms, 1200)
    local outline = number_or(v.contorno_pct, 0.13)
    local shadow = number_or(v.sombra_pct, 0.1)
    local p_size = number_or(v.podcast_tamano, 2.8)
    local p_opacity = number_or(v.podcast_fondo_alfa, 0)
    local p_outline = number_or(v.podcast_contorno_pct, 0.13)
    local p_shadow = number_or(v.podcast_sombra_pct, 0.1)
    local l_size = number_or(v.policia_tamano, 2.8)
    local l_opacity = number_or(v.policia_fondo_alfa, 0)
    local l_outline = number_or(v.policia_contorno_pct, 0.13)
    local l_shadow = number_or(v.policia_sombra_pct, 0.1)
    channel_rows.podcast = {}
    channel_rows.police = {}
    local function own(group: { any }, row: any): any
        group[#group + 1] = row
        return row
    end
    local p_rows = channel_rows.podcast
    local l_rows = channel_rows.police
    local look_rows: { any } = {
        UI.header(L.header_look),
        UI.slider(L.size, { id = "menu_tamano_pct", min = 0.5, max = 10, step = 0.1,
            value = size, desc = L.size_desc }, function(x)
            emit_set("menu_tamano_pct", slider_text("menu_tamano_pct", x))
        end),
        UI.slider(L.opacity, { id = "menu_fondo_alfa", min = 0, max = 255, step = 5,
            value = opacity, desc = L.opacity_desc }, function(x)
            emit_set("menu_fondo_alfa", slider_text("menu_fondo_alfa", x))
        end),
        UI.slider(L.minimum, { id = "duracion_minima_ms", min = 0, max = 3000, step = 100,
            value = minimum, desc = L.minimum_desc }, function(x)
            emit_set("duracion_minima_ms", slider_text("duracion_minima_ms", x))
        end),
        UI.slider(L.outline, { id = "contorno_pct", min = 0, max = 1, step = 0.01,
            value = outline, desc = L.outline_desc }, function(x)
            emit_set("contorno_pct", slider_text("contorno_pct", x))
        end),
        UI.slider(L.shadow, { id = "sombra_pct", min = 0, max = 1, step = 0.01,
            value = shadow, desc = L.shadow_desc }, function(x)
            emit_set("sombra_pct", slider_text("sombra_pct", x))
        end),
        own(p_rows, channel_header(L.podcast_look, "podcast_look_header")),
        own(p_rows, UI.slider(L.podcast_size, { id = "podcast_tamano", min = 0.5, max = 10,
            step = 0.1, value = p_size, desc = L.podcast_size_desc }, function(x)
            emit_set("podcast_tamano", slider_text("podcast_tamano", x))
        end)),
        own(p_rows, UI.slider(L.podcast_opacity, { id = "podcast_fondo_alfa", min = 0, max = 255,
            step = 5, value = p_opacity, desc = L.podcast_opacity_desc }, function(x)
            emit_set("podcast_fondo_alfa", slider_text("podcast_fondo_alfa", x))
        end)),
        own(p_rows, UI.slider(L.podcast_outline, { id = "podcast_contorno_pct", min = 0, max = 1,
            step = 0.01, value = p_outline, desc = L.podcast_outline_desc }, function(x)
            emit_set("podcast_contorno_pct", slider_text("podcast_contorno_pct", x))
        end)),
        own(p_rows, UI.slider(L.podcast_shadow, { id = "podcast_sombra_pct", min = 0, max = 1,
            step = 0.01, value = p_shadow, desc = L.podcast_shadow_desc }, function(x)
            emit_set("podcast_sombra_pct", slider_text("podcast_sombra_pct", x))
        end)),
        own(p_rows, UI.action(L.podcast_reset_pos, function()
            emit_set("podcast_pos_x", "auto")
            emit_set("podcast_pos_y", "auto")
        end, { id = "podcast_reset_pos", desc = L.podcast_reset_pos_desc })),
        own(l_rows, channel_header(L.police_look, "policia_look_header")),
        own(l_rows, UI.slider(L.police_size, { id = "policia_tamano", min = 0.5, max = 10,
            step = 0.1, value = l_size, desc = L.police_size_desc }, function(x)
            emit_set("policia_tamano", slider_text("policia_tamano", x))
        end)),
        own(l_rows, UI.slider(L.police_opacity, { id = "policia_fondo_alfa", min = 0, max = 255,
            step = 5, value = l_opacity, desc = L.police_opacity_desc }, function(x)
            emit_set("policia_fondo_alfa", slider_text("policia_fondo_alfa", x))
        end)),
        own(l_rows, UI.slider(L.police_outline, { id = "policia_contorno_pct", min = 0, max = 1,
            step = 0.01, value = l_outline, desc = L.police_outline_desc }, function(x)
            emit_set("policia_contorno_pct", slider_text("policia_contorno_pct", x))
        end)),
        own(l_rows, UI.slider(L.police_shadow, { id = "policia_sombra_pct", min = 0, max = 1,
            step = 0.01, value = l_shadow, desc = L.police_shadow_desc }, function(x)
            emit_set("policia_sombra_pct", slider_text("policia_sombra_pct", x))
        end)),
        own(l_rows, UI.action(L.police_reset_pos, function()
            emit_set("policia_pos_x", "auto")
            emit_set("policia_pos_y", "auto")
        end, { id = "policia_reset_pos", desc = L.police_reset_pos_desc })),
    }

    page = UI.page({
        title = L.title,
        tabs = {
            { name = L.tab_subtitles, rows = {
                UI.header(L.header_subtitles),
                UI.toggle(L.podcast, v.subtitulos_podcast == true, function(on)
                    emit_set("subtitulos_podcast", on)
                end, { id = "subtitulos_podcast", desc = L.podcast_desc }),
                UI.toggle(L.police, v.subtitulos_policia == true, function(on)
                    emit_set("subtitulos_policia", on)
                end, { id = "subtitulos_policia", desc = L.police_desc }),
                UI.choice(L.speaker_name, { L.opt_game, L.opt_yes, L.opt_no },
                    index_of(NAME_VALUES, v.nombre_hablante, 1),
                    function(_, i)
                        emit_set("nombre_hablante", NAME_VALUES[i])
                    end,
                    { id = "nombre_hablante", desc = L.speaker_name_desc }),
                UI.choice(L.anchor, { L.opt_all, L.opt_podcast_only, L.opt_police_only, L.opt_none },
                    index_of(ANCHOR_VALUES, anchor_of(v), 1),
                    function(_, i)
                        emit_set("anclar_juego", ANCHOR_VALUES[i])
                    end,
                    { id = "anclar_juego", desc = L.anchor_desc }),
            } },
            { name = L.tab_yield, rows = {
                UI.header(L.header_yield),
                UI.choice(L.yield_podcast, { L.opt_move, L.opt_hide, L.opt_nothing },
                    index_of(YIELD_VALUES, v.ceder_nativos_podcast, 1),
                    function(_, i)
                        emit_set("ceder_nativos_podcast", YIELD_VALUES[i])
                    end,
                    { id = "ceder_nativos_podcast", desc = L.yield_desc }),
                UI.choice(L.yield_police, { L.opt_move, L.opt_hide, L.opt_nothing },
                    index_of(YIELD_VALUES, v.ceder_nativos_policia, 1),
                    function(_, i)
                        emit_set("ceder_nativos_policia", YIELD_VALUES[i])
                    end,
                    { id = "ceder_nativos_policia", desc = L.yield_desc }),
            } },
            { name = L.tab_look, rows = look_rows },
            { name = L.tab_system, rows = {
                UI.header(L.tab_system),
                UI.choice(L.language, { L.lang_es, L.lang_en },
                    index_of(LANG_VALUES, v.idioma, 1),
                    function(_, i)
                        emit_set("idioma", LANG_VALUES[i])
                    end,
                    { id = "idioma", desc = L.language_desc }),
                UI.action(L.reset_pos, function()
                    emit_set("menu_posicion", "auto")
                end, { desc = L.reset_pos_desc }),
                UI.action(L.about, nil, {
                    desc = L.about_desc,
                    detail = { body = L.about_desc },
                }),
                UI.action(L.version, nil, { locked = true, desc = L.version_text }),
            } },
        },
        hints = { { "extra", L.restore } },
        on_key = function(_, action, _)
            if action ~= "extra" then
                return
            end
            UI.confirm(L.restore_title, L.restore_body, function(yes)
                if yes then
                    emit_reset()
                end
            end)
        end,
    })

    UI.register(L.title, function()
        if enabled and page ~= nil then
            page:open()
        end
    end, { desc = L.desc })

    home = UI.pause({
        rows = {
            UI.submenu(L.title, page, { icon = "menu_settings", desc = L.pause_desc }),
        },
        footer = "radio-subs",
    })

    UI.open_with(function()
        if not enabled or home == nil or page == nil then
            return
        end
        if UI.is_open(page) then
            page:close()
        elseif UI.is_open(home) then
            home:close()
        else
            home:open()
        end
    end, { key = PAD_KEY, pad = PAD_BUTTONS })

    built = true
    enabled = true
end

local function on_state(p: any)
    if type(p) ~= "table" or p.ok ~= true or type(p.values) ~= "table" then
        return
    end
    state = p
    if type(p.menus) == "table" and p.menus.vise_kit == false then
        enabled = false
        if built then
            pcall(function()
                if page ~= nil and UI.is_open(page) then
                    page:close()
                end
                if home ~= nil and UI.is_open(home) then
                    home:close()
                end
            end)
        end
        return
    end
    if not built then
        build(p)
    end
    enabled = true
    sync_values(p)
end

local function on_failure(what: string)
    return function(p: any)
        if type(p) == "table" and p.ok == false then
            local L = locale(if state and type(state.lang) == "string" then state.lang else "en")
            vise.log("radio-subs: " .. what .. " falló: " .. tostring(p.error or "?"))
            pcall(UI.notify, L.saved_error)
        end
    end
end

vise.events.on(EV_STATE, on_state)
vise.events.on(EV_SET_RESULT, on_failure("guardar"))
vise.events.on(EV_RESET_RESULT, on_failure("restablecer"))

pcall(vise.events.emit, EV_HELLO, {})

vise.on_tick(function(dt: number)
    UI.tick(dt)
    -- Keep asking for the bridge state until the plugin answers (it may load
    -- after the script on some VISE versions). Silence after ~15 s.
    if state == nil and hello_tries < 20 then
        hello_wait -= dt
        if hello_wait <= 0 then
            hello_wait = 0.75
            hello_tries += 1
            pcall(vise.events.emit, EV_HELLO, {})
            if hello_tries >= 20 then
                local L = locale("en")
                vise.log(L.bridge_missing)
            end
        end
    end
end)

vise.on_unload(function(_reason: string)
    if page ~= nil then
        pcall(function()
            if UI.is_open(page) then
                page:close()
            end
        end)
    end
end)

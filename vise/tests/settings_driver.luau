-- test driver
local snap = {
  ok = true, version = 1, lang = "es",
  menus = { f4 = true, vise_kit = true, vise_apps = true },
  values = {
    idioma = "es", menu_tecla = "F4", menu_mando = true, anclar_juego = "todos",
    nombre_hablante = "juego", subtitulos_podcast = true, subtitulos_policia = false,
    ceder_nativos_podcast = "apartar", ceder_nativos_policia = "ocultar",
    duracion_minima_ms = 1200, menus = "f4,vise_kit,vise_apps",
    menu_tamano_pct = 3.4, menu_fondo_alfa = 72, menu_posicion = "auto",
    contorno_pct = 0.13, sombra_pct = 0.1,
    podcast_tamano = 3.0, podcast_fondo_alfa = 90, podcast_pos_x = "auto",
    podcast_pos_y = "auto", podcast_contorno_pct = 0.1, podcast_sombra_pct = 0.05,
    policia_tamano = 6.0, policia_fondo_alfa = 180, policia_pos_x = "auto",
    policia_pos_y = "auto", policia_contorno_pct = 0.2, policia_sombra_pct = 0.3,
  },
}
fire("radio-subs:state", snap)
assert(T.mods["Subtítulos de radio"], "mod registered")
assert(#T.pages == 1, "page built")
local page = T.pages[1]
assert(#page.tabs == 4, "4 tabs")
assert(T.bindings[1].opts.key == "F6", "pause key")
assert(#T.emitted >= 1 and T.emitted[1].name == "radio-subs:hello", "hello at start")
-- toggle callback sends set
local list = page.tabs[1].list
list.subtitulos_podcast.on_change(false)
assert(T.emitted[#T.emitted].name == "radio-subs:set")
assert(T.emitted[#T.emitted].payload.key == "subtitulos_podcast")
assert(T.emitted[#T.emitted].payload.value == false)
-- choice callback sends canonical value
list.nombre_hablante.on_change("No", 3)
assert(T.emitted[#T.emitted].payload.value == "no")
-- anchor selector: 4 positions, emits canonical string
assert(list.anclar_juego.kind == "choice", "anchor is a selector")
assert(#list.anclar_juego.options == 4, "4 anchor options")
assert(list.anclar_juego.index == 1, "default Todos")
list.anclar_juego.on_change("Solo pódcast", 2)
assert(T.emitted[#T.emitted].payload.key == "anclar_juego")
assert(T.emitted[#T.emitted].payload.value == "podcast")
local ylist = page.tabs[2].list
ylist.ceder_nativos_podcast.on_change("Nada", 3)
assert(T.emitted[#T.emitted].payload.key == "ceder_nativos_podcast")
assert(T.emitted[#T.emitted].payload.value == "nada")
-- sliders formatting (legacy and per channel)
local look = page.tabs[3].list
look.menu_tamano_pct.on_change(4.5)
assert(T.emitted[#T.emitted].payload.value == "4.5")
look.menu_fondo_alfa.on_change(200)
assert(T.emitted[#T.emitted].payload.value == "200")
look.duracion_minima_ms.on_change(1500)
assert(T.emitted[#T.emitted].payload.value == "1500")
look.contorno_pct.on_change(0.25)
assert(T.emitted[#T.emitted].payload.value == "0.25")
look.podcast_tamano.on_change(4.5)
assert(T.emitted[#T.emitted].payload.key == "podcast_tamano")
assert(T.emitted[#T.emitted].payload.value == "4.5")
look.podcast_fondo_alfa.on_change(150)
assert(T.emitted[#T.emitted].payload.value == "150")
look.podcast_contorno_pct.on_change(0.25)
assert(T.emitted[#T.emitted].payload.value == "0.25")
look.policia_tamano.on_change(7.0)
assert(T.emitted[#T.emitted].payload.key == "policia_tamano")
assert(T.emitted[#T.emitted].payload.value == "7.0")
look.policia_sombra_pct.on_change(0.4)
assert(T.emitted[#T.emitted].payload.value == "0.40")
-- per-channel rows hidden while their channel is anchored (Todos at start)
assert(look.podcast_tamano.hidden == true and look.policia_tamano.hidden == true,
  "own rows hidden while both anchored")
assert(look.podcast_reset_pos.hidden == true and look.policia_reset_pos.hidden == true)
local slist = page.tabs[4].list
slist.idioma.on_change("English", 2)
assert(T.emitted[#T.emitted].payload.value == "en")
-- state sync updates all tabs and per-channel visibility
snap.values.subtitulos_podcast = false
snap.values.menu_fondo_alfa = 150
snap.values.idioma = "en"
snap.values.anclar_juego = "podcast"
fire("radio-subs:state", snap)
assert(list.subtitulos_podcast.value == false, "sync toggle")
assert(look.menu_fondo_alfa.value == 150, "sync slider")
assert(look.podcast_tamano.value == 3.0, "sync podcast slider")
assert(look.policia_tamano.value == 6.0, "sync police slider")
assert(look.podcast_contorno_pct.value == 0.1 and look.policia_sombra_pct.value == 0.3)
assert(slist.idioma.index == 2, "sync choice")
assert(list.anclar_juego.index == 2, "sync anchor selector")
assert(look.podcast_tamano.hidden == true and look.policia_tamano.hidden == false,
  "podcast anchored: only police own rows visible")
snap.values.anclar_juego = "ninguno"
fire("radio-subs:state", snap)
assert(look.podcast_tamano.hidden == false and look.policia_tamano.hidden == false)
assert(list.anclar_juego.index == 4)
-- legacy boolean still maps: true -> Todos, false -> Ninguno
snap.values.anclar_juego = true
fire("radio-subs:state", snap)
assert(list.anclar_juego.index == 1 and look.podcast_tamano.hidden == true)
snap.values.anclar_juego = false
fire("radio-subs:state", snap)
assert(list.anclar_juego.index == 4 and look.podcast_tamano.hidden == false)
snap.values.anclar_juego = "todos"
-- per-channel reset position emits auto for that channel only
look.podcast_reset_pos.on_select()
assert(T.emitted[#T.emitted].payload.key == "podcast_pos_y"
  and T.emitted[#T.emitted].payload.value == "auto")
assert(T.emitted[#T.emitted - 1].payload.key == "podcast_pos_x"
  and T.emitted[#T.emitted - 1].payload.value == "auto")
look.policia_reset_pos.on_select()
assert(T.emitted[#T.emitted].payload.key == "policia_pos_y")
assert(T.emitted[#T.emitted - 1].payload.key == "policia_pos_x")
fire("radio-subs:state", snap)
assert(page.tabs[2].list.ceder_nativos_podcast.index == 1, "yield index")
-- reset hotkey opens confirm and emits reset
page.on_key(page, "extra", nil)
assert(T.confirm, "confirm shown")
T.confirm.fn(true)
assert(T.emitted[#T.emitted].name == "radio-subs:reset")
-- menus.vise_kit=false closes and disables registration target
page:open()
fire("radio-subs:state", { ok = true, lang = "es", menus = { f4 = true, vise_kit = false, vise_apps = true }, values = snap.values })
assert(not page.is_open, "page closed when disabled")
T.mods["Subtítulos de radio"].target()
assert(not page.is_open, "disabled target stays closed")
-- re-enable
fire("radio-subs:state", snap)
T.mods["Subtítulos de radio"].target()
assert(page.is_open, "re-enabled target opens")
-- pause binding toggles home
T.bindings[1].target()
assert(T.pages[1] ~= nil)
-- tick path (hello retries not needed since state received)
T.tick(0.016)
-- wrong/broken state ignored
fire("radio-subs:state", { ok = false })
assert(#T.pages == 1)
-- failure notification
fire("radio-subs:set-result", { ok = false, error = "invalid_value" })
assert(#T.logs >= 1)
-- unload closes page
T.unload("removed")
assert(not page.is_open)
print("LUAU_HARNESS_OK")

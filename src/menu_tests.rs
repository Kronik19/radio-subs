use super::*;

#[test]
fn menu_edits_persist_and_reload_without_replacing_legacy_style() {
    let Some(scratch) = std::env::var_os("TMPDIR").or_else(|| std::env::var_os("TEMP")) else {
        return;
    };
    let dir = PathBuf::from(scratch).join(format!("radio-subs-menu-test-{}", std::process::id()));
    struct Clean(PathBuf);
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    std::fs::create_dir(&dir).unwrap();
    let _clean = Clean(dir.clone());
    let store = Store { dir: dir.clone() };
    let config = dir.join("config.ini");
    let style = dir.join("estilo.ini");
    std::fs::write(&config, "idioma=es\r\nceder_nativos=0\r\n").unwrap();
    std::fs::write(&style, "; preservar\nfuente=propia.ttf\n").unwrap();
    let mut settings = Settings {
        english: true,
        anchor: Anchor::Ninguno,
        yield_podcast: YieldMode::Nothing,
        yield_police: YieldMode::Nothing,
        podcast: ChannelStyle {
            size: Some(3.6),
            opacity: Some(123),
            position: Some([0.25, 0.75]),
            position_set: true,
            ..Default::default()
        },
        ..Default::default()
    };
    for row in [
        Row::Language,
        Row::Anchor,
        Row::PodcastSize,
        Row::PodcastOpacity,
        Row::PodcastMove,
    ] {
        store.save(settings, row).unwrap();
    }
    let config = read_ini(&config).unwrap();
    let disk = read_ini(&style).unwrap();
    assert_eq!(Settings::read(&config, &disk), settings);
    assert!(config.contains("ceder_nativos=0\r\n"));
    assert!(disk.contains("; preservar\nfuente=propia.ttf\n"));
    settings.podcast.position = None;
    settings.podcast.position_set = true;
    store.save(settings, Row::PodcastReset).unwrap();
    assert_eq!(
        Settings::read(&config, &read_ini(&style).unwrap()),
        settings
    );
}

#[test]
fn legacy_ini_reproduces_game_defaults() {
    let settings = Settings::read(
        "\u{feff}; antiguo\r\nidioma=en\r\nceder_nativos=0\r\n",
        "tamano=Large\ncaja=1",
    );
    assert!(settings.english && settings.podcasts && settings.police && settings.anchor == Anchor::Todos);
    assert_eq!(settings.key, 0x73);
    assert_eq!(settings.menu_language, MenuLanguage::Auto);
    assert_eq!(settings.appearance(1, 2, 4.2, 72, [110, 235]), (2.8, 235));
    assert_eq!(settings.appearance(0, 255, 4.2, 72, [110, 235]), (4.2, 72));
    assert_eq!(settings.names, None);
    assert_eq!(settings.minimum, DEFAULT_MINIMUM);
    assert!(settings.colors.iter().all(Option::is_none));
}

#[test]
fn edits_preserve_bom_comments_crlf_and_unrelated_keys() {
    let original = "\u{feff}; test\r\n[radio]\r\nidioma = es\r\nceder_nativos=0\r\notro=ok\r\n";
    let edited = upsert(original, "idioma", "en");
    assert_eq!(edited, original.replace("idioma = es", "idioma=en"));
    assert_eq!(
        upsert(&edited, "subtitulos_podcast", "0"),
        format!("{edited}subtitulos_podcast=0\r\n")
    );
}

#[test]
fn custom_style_round_trips_and_ignores_game_appearance() {
    let config = "anclar_juego=0\nnombre_hablante=0\nmenu_tecla=F8\nsubtitulos_policia=0\n";
    let style =
        "menu_tamano_pct=3.6\nmenu_fondo_alfa=125\nmenu_posicion=0.25,0.75\ncolor_sienna=#12ABEE\n";
    let settings = Settings::read(config, style);
    assert_eq!(settings.appearance(1, 2, 4.2, 0, [110, 235]), (3.6, 125));
    assert_eq!(settings.position, Some([0.25, 0.75]));
    // Old per-role colour keys are ignored without breaking the read.
    assert!(!settings.manual_colors);
    assert_eq!(settings.colors[3], None);
    assert_eq!(settings.names, Some(false));
    assert_eq!(settings.key, 0x77);
    assert!(!settings.police);
    // Hidden opt-in still restores the old per-role colours.
    let manual = Settings::read(
        &format!("{config}colores_manuales=1\n"),
        &format!("{style}color_locutor=#010203\n"),
    );
    assert!(manual.manual_colors);
    assert_eq!(manual.colors[0], Some([1, 2, 3]));
    assert_eq!(manual.colors[3], Some([0x12, 0xAB, 0xEE]));
    let invalid = Settings::read("menu_tecla=Escape", "menu_posicion=NaN,0\ncolor_sienna=ééé");
    assert_eq!(invalid.position, None);
    assert_eq!(invalid.key, 0x73);
    assert_eq!(invalid.colors[3], None);
}

#[test]
fn position_scales_and_edges_keep_the_entire_caption_visible() {
    let position = fraction([640, 360], [1280, 720]);
    assert_eq!(position, [0.5; 2]);
    assert_eq!(
        place(Some(position), [2560, 1440], [480, 120], 90),
        [1040, 660]
    );
    assert_eq!(
        place(
            Some(fraction([-1, 1500], [2560, 1440])),
            [2560, 1440],
            [480, 120],
            90
        ),
        [0, 1320]
    );
    assert_eq!(place(None, [2560, 1440], [480, 120], 90), [1040, 1230]);
}

#[test]
fn navigation_wraps_skips_anchored_sliders_and_returns_from_move() {
    let mut nav = Nav::default();
    nav.step(-1, Anchor::Todos);
    assert_eq!(nav.row, Row::Close);
    nav.step(1, Anchor::Todos);
    assert_eq!(nav.row, Row::Anchor);
    nav.step(1, Anchor::Todos);
    assert_eq!(nav.row, Row::Names);
    nav.step(-1, Anchor::Todos);
    assert_eq!(nav.row, Row::Anchor);
    // Own rows are skipped while the channel is anchored.
    nav.row = Row::YieldPolice;
    nav.step(1, Anchor::Todos);
    assert_eq!(nav.row, Row::MenuLanguage);
    nav.row = Row::YieldPolice;
    nav.step(1, Anchor::Ninguno);
    assert_eq!(nav.row, Row::PoliceSize);
    nav.row = Row::PodcastMove;
    assert!(!nav.activate());
    assert!(nav.moving);
    assert!(!nav.back());
    assert!(!nav.moving);
    assert!(nav.back());
}

#[test]
fn default_menu_key_is_f4_and_legacy_f3_migrates() {
    assert_eq!(Settings::default().key, 0x73);
    assert_eq!(Settings::read("", "").key, 0x73);
    for old in [
        "menu_tecla=F3\n",
        "menu_tecla=f3\r\n",
        "menu_tecla = F3\r\n",
        "; menu_tecla=F3\nmenu_tecla=F3\n",
    ] {
        assert_eq!(Settings::read(old, "").key, 0x73, "{old:?}");
    }
    // Other keys, including the current default, are respected.
    assert_eq!(Settings::read("menu_tecla=F1\n", "").key, 0x70);
    assert_eq!(Settings::read("menu_tecla=F4\n", "").key, 0x73);
    assert_eq!(Settings::read("menu_tecla=F8\n", "").key, 0x77);
    assert_eq!(Settings::read("menu_tecla=F12\n", "").key, 0x7b);
    assert_eq!(Settings::read("menu_tecla=F13\n", "").key, 0x73);
    assert_eq!(
        Settings::read("; menu_tecla=F3\nmenu_tecla=F8\n", "").key,
        0x77,
        "commented examples must not win over the real key"
    );
}

#[test]
fn store_migrates_f3_with_backup_and_leaves_custom_keys_alone() {
    let Some(scratch) = std::env::var_os("TMPDIR").or_else(|| std::env::var_os("TEMP")) else {
        return;
    };
    let root = PathBuf::from(scratch).join(format!("radio-subs-key-migration-{}", std::process::id()));
    struct Clean(PathBuf);
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _clean = Clean(root.clone());

    let legacy = root.join("legacy");
    std::fs::create_dir_all(&legacy).unwrap();
    let original = "\u{feff}; ajustes\r\nmenu_tecla=F3\r\ndiario=1\r\nidioma=es\r\n";
    std::fs::write(legacy.join("config.ini"), original).unwrap();
    let (_store, settings) = Store::open(legacy.clone());
    assert_eq!(settings.key, 0x73);
    assert_eq!(
        std::fs::read_to_string(legacy.join("config.ini")).unwrap(),
        original.replace("menu_tecla=F3", "menu_tecla=F4")
    );
    assert_eq!(
        std::fs::read_to_string(legacy.join("config.ini.antes-f4")).unwrap(),
        original,
        "backup keeps the untouched legacy file"
    );

    let custom = root.join("custom");
    std::fs::create_dir_all(&custom).unwrap();
    let content = "; mio\r\nmenu_tecla=F8\r\n";
    std::fs::write(custom.join("config.ini"), content).unwrap();
    let (_store, settings) = Store::open(custom.clone());
    assert_eq!(settings.key, 0x77);
    assert_eq!(
        std::fs::read_to_string(custom.join("config.ini")).unwrap(),
        content
    );
    assert!(!custom.join("config.ini.antes-f4").exists());
}

#[test]
fn menu_language_auto_es_en_and_windows_fallback() {
    assert_eq!(Settings::read("", "").menu_language, MenuLanguage::Auto);
    // Auto follows the detected UI language: Spanish UI -> ES, any other -> EN.
    assert!(MenuLanguage::Auto.english(true));
    assert!(!MenuLanguage::Auto.english(false));
    assert!(!MenuLanguage::Spanish.english(true));
    assert!(MenuLanguage::English.english(false));
    assert!(langid_menu_english(0x0409)); // English (US)
    assert!(!langid_menu_english(0x0c0a)); // Spanish (Spain)
    assert!(langid_menu_english(0x0407)); // German falls back to English
    assert!(!langid_menu_english(0x080a)); // Spanish (Mexico)

    let en_menu = Settings::read("menu_idioma=en\nidioma=es\n", "");
    assert_eq!(en_menu.menu_language, MenuLanguage::English);
    assert!(!en_menu.english, "subtitle language stays independent");
    let es_menu = Settings::read("menu_idioma=es\nidioma=en\n", "");
    assert_eq!(es_menu.menu_language, MenuLanguage::Spanish);
    assert!(es_menu.english);
    let auto = Settings::read("menu_idioma=auto\nidioma=en\n", "");
    assert_eq!(auto.menu_language, MenuLanguage::Auto);
    assert!(auto.english);
    let invalid = Settings::read("menu_idioma=klingon\n", "");
    assert_eq!(invalid.menu_language, MenuLanguage::Auto);

    assert_eq!(MenuLanguage::Auto.cycle(1), MenuLanguage::Spanish);
    assert_eq!(MenuLanguage::Spanish.cycle(1), MenuLanguage::English);
    assert_eq!(MenuLanguage::English.cycle(1), MenuLanguage::Auto);
    assert_eq!(MenuLanguage::Auto.cycle(-1), MenuLanguage::English);
    let mut settings = Settings {
        menu_language: MenuLanguage::English,
        ..Default::default()
    };
    assert_eq!(
        settings.encoded(Row::MenuLanguage),
        Some((false, "menu_idioma", "en".into()))
    );
    settings.menu_language = MenuLanguage::Auto;
    assert_eq!(
        settings.encoded(Row::MenuLanguage),
        Some((false, "menu_idioma", "auto".into()))
    );
}

#[test]
fn yield_options_parse_defaults_legacy_and_specific_keys() {
    let defaults = Settings::read("", "");
    assert_eq!(defaults.yield_podcast, YieldMode::Move);
    assert_eq!(defaults.yield_police, YieldMode::Move);
    let legacy_off = Settings::read("ceder_nativos=0\n", "");
    assert_eq!(legacy_off.yield_podcast, YieldMode::Nothing);
    assert_eq!(legacy_off.yield_police, YieldMode::Nothing);
    let legacy_on = Settings::read("ceder_nativos=1\n", "");
    assert_eq!(legacy_on.yield_podcast, YieldMode::Hide);
    assert_eq!(legacy_on.yield_police, YieldMode::Hide);
    let podcast_only = Settings::read("ceder_nativos_podcast=0\n", "");
    assert_eq!(podcast_only.yield_podcast, YieldMode::Nothing);
    assert_eq!(podcast_only.yield_police, YieldMode::Move);
    let police_only = Settings::read("ceder_nativos_policia=0\n", "");
    assert_eq!(police_only.yield_podcast, YieldMode::Move);
    assert_eq!(police_only.yield_police, YieldMode::Nothing);
    let spaced = Settings::read("ceder_nativos_podcast=Apartar\nceder_nativos_policia=1\n", "");
    assert_eq!(spaced.yield_podcast, YieldMode::Move);
    assert_eq!(spaced.yield_police, YieldMode::Hide);
    // Specific keys win over the legacy key regardless of file order.
    for config in [
        "ceder_nativos_podcast=0\nceder_nativos=1\nceder_nativos_policia=0\n",
        "ceder_nativos=1\nceder_nativos_policia=0\nceder_nativos_podcast=0\n",
    ] {
        let mixed = Settings::read(config, "");
        assert_eq!(mixed.yield_podcast, YieldMode::Nothing, "{config}");
        assert_eq!(mixed.yield_police, YieldMode::Nothing, "{config}");
    }
    let reenabled = Settings::read("ceder_nativos=0\nceder_nativos_podcast=1\n", "");
    assert_eq!(reenabled.yield_podcast, YieldMode::Hide);
    assert_eq!(reenabled.yield_police, YieldMode::Nothing);
    let aside = Settings::read("ceder_nativos=1\nceder_nativos_podcast=apartar\n", "");
    assert_eq!(aside.yield_podcast, YieldMode::Move);
    assert_eq!(aside.yield_police, YieldMode::Hide);
    let invalid = Settings::read("ceder_nativos=quizá\nceder_nativos_podcast=nope\n", "");
    assert_eq!(invalid.yield_podcast, YieldMode::Move);
    assert_eq!(invalid.yield_police, YieldMode::Move);
    assert_eq!(YieldMode::Move.cycle(1), YieldMode::Hide);
    assert_eq!(YieldMode::Hide.cycle(1), YieldMode::Nothing);
    assert_eq!(YieldMode::Nothing.cycle(1), YieldMode::Move);
    assert_eq!(YieldMode::Move.cycle(-1), YieldMode::Nothing);
}

#[test]
fn yield_options_save_roundtrip_and_override_legacy() {
    let Some(scratch) = std::env::var_os("TMPDIR").or_else(|| std::env::var_os("TEMP")) else {
        return;
    };
    let dir = PathBuf::from(scratch).join(format!("radio-subs-yield-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.ini");
    std::fs::write(&config, "idioma=es\r\nceder_nativos=0\r\n").unwrap();
    let store = Store { dir: dir.clone() };
    let mut settings = Settings::read(&read_ini(&config).unwrap(), "");
    assert_eq!(settings.yield_podcast, YieldMode::Nothing);
    assert_eq!(settings.yield_police, YieldMode::Nothing);
    settings.yield_podcast = YieldMode::Hide;
    settings.yield_police = YieldMode::Nothing;
    store.save(settings, Row::YieldPodcast).unwrap();
    store.save(settings, Row::YieldPolice).unwrap();
    let saved = read_ini(&config).unwrap();
    assert!(saved.contains("ceder_nativos_podcast=1\r\n"), "{saved}");
    assert!(saved.contains("ceder_nativos_policia=0\r\n"), "{saved}");
    // The legacy line is preserved and the new keys still take precedence.
    assert!(saved.contains("ceder_nativos=0\r\n"));
    let reloaded = Settings::read(&saved, "");
    assert_eq!(reloaded.yield_podcast, YieldMode::Hide);
    assert_eq!(reloaded.yield_police, YieldMode::Nothing);
    settings.yield_podcast = YieldMode::Move;
    settings.yield_police = YieldMode::Hide;
    store.save(settings, Row::YieldPodcast).unwrap();
    store.save(settings, Row::YieldPolice).unwrap();
    let saved = read_ini(&config).unwrap();
    assert!(saved.contains("ceder_nativos_podcast=apartar\r\n"), "{saved}");
    assert!(saved.contains("ceder_nativos_policia=1\r\n"), "{saved}");
    let reloaded = Settings::read(&saved, "");
    assert_eq!(reloaded.yield_podcast, YieldMode::Move);
    assert_eq!(reloaded.yield_police, YieldMode::Hide);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn anchor_migrates_legacy_booleans_and_encodes_all_modes() {
    assert_eq!(Settings::read("", "").anchor, Anchor::Todos);
    for legacy in ["anclar_juego=1\n", "anclar_juego=si\n", "anclar_juego=true\n"] {
        assert_eq!(Settings::read(legacy, "").anchor, Anchor::Todos, "{legacy}");
    }
    for legacy in ["anclar_juego=0\n", "anclar_juego=no\n", "anclar_juego=false\n"] {
        assert_eq!(Settings::read(legacy, "").anchor, Anchor::Ninguno, "{legacy}");
    }
    for (text, mode) in [
        ("anclar_juego=todos\n", Anchor::Todos),
        ("anclar_juego=podcast\n", Anchor::Podcast),
        ("anclar_juego=policia\n", Anchor::Policia),
        ("anclar_juego=ninguno\n", Anchor::Ninguno),
    ] {
        assert_eq!(Settings::read(text, "").anchor, mode, "{text}");
    }
    assert_eq!(Settings::read("anclar_juego=algo\n", "").anchor, Anchor::Todos);
    assert!(Anchor::Todos.podcast_anchored() && Anchor::Todos.police_anchored());
    assert!(Anchor::Podcast.podcast_anchored() && !Anchor::Podcast.police_anchored());
    assert!(!Anchor::Policia.podcast_anchored() && Anchor::Policia.police_anchored());
    assert!(!Anchor::Ninguno.podcast_anchored() && !Anchor::Ninguno.police_anchored());
    for mode in [Anchor::Todos, Anchor::Podcast, Anchor::Policia, Anchor::Ninguno] {
        assert_eq!(Anchor::parse(mode.encoded()), Some(mode));
    }
}

#[test]
fn channel_styles_override_legacy_values_and_inherit_when_missing() {
    let legacy_style = "menu_tamano_pct=4.5\nmenu_fondo_alfa=180\ncontorno_pct=0.2\nsombra_pct=0.3\nmenu_posicion=0.5,0.8\n";
    let base = Settings::read("anclar_juego=ninguno\n", legacy_style);
    // Missing channel keys inherit the legacy manual values.
    for channel in [Channel::Podcast, Channel::Police] {
        assert_eq!(
            base.appearance_for(channel, 1, 0, 2.8, 0, [110, 235]),
            (4.5, 180)
        );
        assert_eq!(base.channel_outline(channel), Some(0.2));
        assert_eq!(base.channel_shadow(channel), Some(0.3));
        assert_eq!(base.channel_position(channel), Some([0.5, 0.8]));
    }
    // Channel keys override only their own channel.
    let specific = Settings::read(
        "anclar_juego=ninguno\n",
        "menu_tamano_pct=4.5\nmenu_fondo_alfa=180\ncontorno_pct=0.2\nsombra_pct=0.3\nmenu_posicion=0.5,0.8\npodcast_tamano=3.0\npodcast_fondo_alfa=90\npodcast_contorno_pct=0.1\npodcast_sombra_pct=0.05\npodcast_pos_x=0.25\npodcast_pos_y=0.2\npolicia_tamano=6.0\npolicia_pos_x=auto\npolicia_pos_y=auto\n",
    );
    assert_eq!(
        specific.appearance_for(Channel::Podcast, 1, 0, 2.8, 0, [110, 235]),
        (3.0, 90)
    );
    assert_eq!(specific.channel_outline(Channel::Podcast), Some(0.1));
    assert_eq!(specific.channel_shadow(Channel::Podcast), Some(0.05));
    assert_eq!(specific.channel_position(Channel::Podcast), Some([0.25, 0.2]));
    assert_eq!(
        specific.appearance_for(Channel::Police, 1, 0, 2.8, 0, [110, 235]),
        (6.0, 180)
    );
    assert_eq!(specific.channel_outline(Channel::Police), Some(0.2));
    assert_eq!(specific.channel_shadow(Channel::Police), Some(0.3));
    assert_eq!(specific.channel_position(Channel::Police), None, "auto resets only this channel");
    // Anchored channels use the game's style even if manual keys exist.
    let anchored = Settings::read(
        "anclar_juego=todos\n",
        "podcast_tamano=9.0\npolicia_tamano=8.0\n",
    );
    assert_eq!(
        anchored.appearance_for(Channel::Podcast, 1, 2, 4.2, 72, [110, 235]),
        (2.8, 235)
    );
    assert_eq!(
        anchored.appearance_for(Channel::Police, 3, 1, 4.2, 72, [110, 235]),
        (4.2, 110)
    );
    assert_eq!(anchored.preview_channel(), Channel::Podcast);
    assert_eq!(base.preview_channel(), Channel::Podcast);
    assert_eq!(
        Settings::read("anclar_juego=podcast\n", "").preview_channel(),
        Channel::Police
    );
}

#[test]
fn held_chord_toggles_once_until_complete_release() {
    let mut chord = Chord::default();
    assert!(!chord.sample(true, false, 0));
    assert!(!chord.sample(true, false, 599));
    assert!(chord.sample(true, false, 600));
    assert!(!chord.sample(true, false, 1900));
    assert!(!chord.sample(false, false, 2000));
    assert!(!chord.sample(true, false, 2200));
    assert!(!chord.sample(false, true, 2250));
    assert!(!chord.sample(true, false, 2300));
    assert!(chord.sample(true, false, 2900));
}

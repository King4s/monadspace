//! OS locale detection & built-in multi-language translations (i18n).
//!
//! Reads `LC_ALL`, `LC_MESSAGES`, `LANGUAGE`, `LANG` (standard POSIX/Linux/KDE env)
//! and supports: English (en), Danish (da), German (de), Swedish (sv),
//! Norwegian (nb/nn/no), French (fr), Spanish (es), Dutch (nl), Polish (pl).

use std::collections::BTreeMap;
use std::env;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Da,
    De,
    Sv,
    No,
    Fr,
    Es,
    Nl,
    Pl,
}

impl Lang {
    pub fn detect() -> Self {
        let is_real_locale = |s: &String| {
            let t = s.trim();
            !t.is_empty() && !t.eq_ignore_ascii_case("c") && !t.eq_ignore_ascii_case("posix") && !t.to_lowercase().starts_with("c.")
        };
        let raw = env::var("MONADSPACE_LANG")
            .ok()
            .filter(is_real_locale)
            .or_else(|| env::var("LC_ALL").ok().filter(is_real_locale))
            .or_else(|| env::var("LC_MESSAGES").ok().filter(is_real_locale))
            .or_else(|| {
                env::var("LANGUAGE")
                    .ok()
                    .and_then(|s| s.split(':').next().map(str::to_string))
                    .filter(is_real_locale)
            })
            .or_else(|| env::var("LANG").ok().filter(is_real_locale))
            .unwrap_or_else(|| "en".to_string());

        Self::from_locale(&raw)
    }

    pub fn from_locale(locale: &str) -> Self {
        let prefix = locale
            .trim()
            .to_lowercase()
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or("en")
            .to_string();

        match prefix.as_str() {
            "da" => Lang::Da,
            "de" => Lang::De,
            "sv" => Lang::Sv,
            "nb" | "nn" | "no" => Lang::No,
            "fr" => Lang::Fr,
            "es" => Lang::Es,
            "nl" => Lang::Nl,
            "pl" => Lang::Pl,
            _ => Lang::En,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Da => "da",
            Lang::De => "de",
            Lang::Sv => "sv",
            Lang::No => "nb",
            Lang::Fr => "fr",
            Lang::Es => "es",
            Lang::Nl => "nl",
            Lang::Pl => "pl",
        }
    }
}

pub fn tr(lang: Lang, key: &str) -> &'static str {
    match (lang, key) {
        // --- Danish ---
        (Lang::Da, "app_title") => "MonadSpace",
        (Lang::Da, "settings_title") => "MonadSpace — Opsætning",
        (Lang::Da, "jump_title") => "MonadSpace Hurtig-skifter",
        (Lang::Da, "screen") => "Skærm",
        (Lang::Da, "left") => "Venstre",
        (Lang::Da, "right") => "Højre",
        (Lang::Da, "workspace") => "Workspace",
        (Lang::Da, "workspaces") => "Workspaces",
        (Lang::Da, "windows") => "Vinduer",
        (Lang::Da, "swap_screens") => "Byt skærme",
        (Lang::Da, "cycle_layout") => "Skift layout",
        (Lang::Da, "scratchpad") => "Scratchpad",
        (Lang::Da, "snapshot") => "Gem opskrift",
        (Lang::Da, "quick_switcher") => "Hurtig-skifter",
        (Lang::Da, "settings") => "Opsætning",
        (Lang::Da, "save_apply") => "Gem & anvend",
        (Lang::Da, "close") => "Luk",
        (Lang::Da, "restore_all") => "Gendan alle vinduer",
        (Lang::Da, "reapply_rules") => "Genanvend regler",
        (Lang::Da, "tab_general") => "Workspaces & Skærme",
        (Lang::Da, "tab_autolaunch") => "Auto-opstart",
        (Lang::Da, "tab_rules") => "Auto-flyt regler",
        (Lang::Da, "tab_windows") => "Live vinduer",
        (Lang::Da, "num_workspaces") => "Antal workspaces",
        (Lang::Da, "workspace_model") => "Workspace-model",
        (Lang::Da, "model_global") => "Xmonad global (greedyView)",
        (Lang::Da, "model_per_screen") => "Uafhængige pr. skærm",
        (Lang::Da, "screen_mode") => "Skærmtilstand",
        (Lang::Da, "desktop_backend") => "Desktop-backend",
        (Lang::Da, "ui_style") => "Visuel stil",
        (Lang::Da, "auto_tile") => "Automatisk xmonad-tiling",
        (Lang::Da, "hide_taskbar") => "Skjul inaktive workspaces i Taskbar & Alt+Tab",
        (Lang::Da, "show_osd") => "Vis OSD-notifikation ved skift",
        (Lang::Da, "visible") => "SYNLIG",
        (Lang::Da, "hidden") => "skjult",
        (Lang::Da, "user_minimized") => "BRUGER-MIN",
        (Lang::Da, "add") => "Tilføj",
        (Lang::Da, "remove") => "Fjern",
        (Lang::Da, "move") => "Flyt",
        (Lang::Da, "make_rule") => "Opret regel",
        (Lang::Da, "refresh") => "Opdatér",
        (Lang::Da, "search_placeholder") => "Søg efter vindue eller workspace...",
        (Lang::Da, "no_windows") => "Ingen åbne vinduer",
        (Lang::Da, "saved_ok") => "Konfiguration gemt og anvendt!",
        (Lang::Da, "snapshot_ok") => "Workspace-opskrift gemt!",
        (Lang::Da, "profile") => "Skærmprofil",
        (Lang::Da, "apply_profile") => "Anvend profil",
        (Lang::Da, "osd_swapped") => "Byttede skærme",
        (Lang::Da, "osd_restored") => "Gendannede alle vinduer",
        (Lang::Da, "osd_scratchpad_show") => "Scratchpad: vist",
        (Lang::Da, "osd_scratchpad_hide") => "Scratchpad: skjult",
        (Lang::Da, "osd_scratchpad_start") => "Starter Scratchpad...",
        (Lang::Da, "osd_layout") => "Layout",
        (Lang::Da, "osd_focus") => "Fokus",

        // --- German ---
        (Lang::De, "app_title") => "MonadSpace",
        (Lang::De, "settings_title") => "MonadSpace — Einstellungen",
        (Lang::De, "jump_title") => "MonadSpace Schnellwechsel",
        (Lang::De, "screen") => "Bildschirm",
        (Lang::De, "left") => "Links",
        (Lang::De, "right") => "Rechts",
        (Lang::De, "workspace") => "Arbeitsfläche",
        (Lang::De, "workspaces") => "Arbeitsflächen",
        (Lang::De, "windows") => "Fenster",
        (Lang::De, "swap_screens") => "Bildschirme tauschen",
        (Lang::De, "cycle_layout") => "Layout wechseln",
        (Lang::De, "scratchpad") => "Scratchpad",
        (Lang::De, "snapshot") => "Rezept speichern",
        (Lang::De, "quick_switcher") => "Schnellwechsel",
        (Lang::De, "settings") => "Einstellungen",
        (Lang::De, "save_apply") => "Speichern & anwenden",
        (Lang::De, "close") => "Schließen",
        (Lang::De, "restore_all") => "Alle Fenster wiederherstellen",
        (Lang::De, "reapply_rules") => "Regeln anwenden",
        (Lang::De, "tab_general") => "Arbeitsflächen & Bildschirme",
        (Lang::De, "tab_autolaunch") => "Autostart",
        (Lang::De, "tab_rules") => "Fensterregeln",
        (Lang::De, "tab_windows") => "Offene Fenster",
        (Lang::De, "num_workspaces") => "Anzahl Arbeitsflächen",
        (Lang::De, "workspace_model") => "Arbeitsflächen-Modell",
        (Lang::De, "model_global") => "Xmonad global (greedyView)",
        (Lang::De, "model_per_screen") => "Unabhängig pro Bildschirm",
        (Lang::De, "screen_mode") => "Bildschirmmodus",
        (Lang::De, "desktop_backend") => "Desktop-Backend",
        (Lang::De, "ui_style") => "Darstellungsstil",
        (Lang::De, "auto_tile") => "Automatisches Xmonad-Tiling",
        (Lang::De, "hide_taskbar") => "Inaktive aus Fensterleiste & Alt+Tab ausblenden",
        (Lang::De, "show_osd") => "OSD-Benachrichtigung anzeigen",
        (Lang::De, "visible") => "SICHTBAR",
        (Lang::De, "hidden") => "versteckt",
        (Lang::De, "user_minimized") => "MINIMIERT",
        (Lang::De, "add") => "Hinzufügen",
        (Lang::De, "remove") => "Entfernen",
        (Lang::De, "move") => "Verschieben",
        (Lang::De, "make_rule") => "Regel erstellen",
        (Lang::De, "refresh") => "Aktualisieren",
        (Lang::De, "search_placeholder") => "Fenster oder Arbeitsfläche suchen...",
        (Lang::De, "no_windows") => "Keine offenen Fenster",
        (Lang::De, "saved_ok") => "Konfiguration gespeichert!",
        (Lang::De, "snapshot_ok") => "Arbeitsflächen-Rezept gespeichert!",
        (Lang::De, "profile") => "Bildschirmprofil",
        (Lang::De, "apply_profile") => "Profil anwenden",
        (Lang::De, "osd_swapped") => "Bildschirme getauscht",
        (Lang::De, "osd_restored") => "Alle Fenster wiederhergestellt",
        (Lang::De, "osd_scratchpad_show") => "Scratchpad: sichtbar",
        (Lang::De, "osd_scratchpad_hide") => "Scratchpad: verborgen",
        (Lang::De, "osd_scratchpad_start") => "Starte Scratchpad...",
        (Lang::De, "osd_layout") => "Layout",
        (Lang::De, "osd_focus") => "Fokus",

        // --- Swedish ---
        (Lang::Sv, "screen") => "Skärm",
        (Lang::Sv, "left") => "Vänster",
        (Lang::Sv, "right") => "Höger",
        (Lang::Sv, "windows") => "Fönster",
        (Lang::Sv, "swap_screens") => "Byt skärmar",
        (Lang::Sv, "cycle_layout") => "Byt layout",
        (Lang::Sv, "snapshot") => "Spara recept",
        (Lang::Sv, "settings") => "Inställningar",
        (Lang::Sv, "save_apply") => "Spara & tillämpa",
        (Lang::Sv, "close") => "Stäng",
        (Lang::Sv, "restore_all") => "Återställ alla fönster",
        (Lang::Sv, "tab_general") => "Arbetsytor & Skärmar",
        (Lang::Sv, "tab_autolaunch") => "Autostart",
        (Lang::Sv, "tab_rules") => "Fönsterregler",
        (Lang::Sv, "tab_windows") => "Öppna fönster",
        (Lang::Sv, "search_placeholder") => "Sök fönster eller arbetsyta...",
        (Lang::Sv, "no_windows") => "Inga öppna fönster",
        (Lang::Sv, "osd_swapped") => "Bytte skärmar",
        (Lang::Sv, "osd_restored") => "Återställde alla fönster",

        // --- Norwegian ---
        (Lang::No, "screen") => "Skjerm",
        (Lang::No, "left") => "Venstre",
        (Lang::No, "right") => "Høyre",
        (Lang::No, "windows") => "Vinduer",
        (Lang::No, "swap_screens") => "Bytt skjermer",
        (Lang::No, "cycle_layout") => "Bytt layout",
        (Lang::No, "snapshot") => "Lagre oppskrift",
        (Lang::No, "settings") => "Innstillinger",
        (Lang::No, "save_apply") => "Lagre & bruk",
        (Lang::No, "close") => "Lukk",
        (Lang::No, "restore_all") => "Gjenopprett alle vinduer",
        (Lang::No, "search_placeholder") => "Søk etter vindu eller arbeidsområde...",
        (Lang::No, "no_windows") => "Ingen åpne vinduer",
        (Lang::No, "osd_swapped") => "Byttet skjermer",

        // --- French ---
        (Lang::Fr, "screen") => "Écran",
        (Lang::Fr, "left") => "Gauche",
        (Lang::Fr, "right") => "Droite",
        (Lang::Fr, "workspace") => "Espace",
        (Lang::Fr, "workspaces") => "Espaces de travail",
        (Lang::Fr, "windows") => "Fenêtres",
        (Lang::Fr, "swap_screens") => "Permuter écrans",
        (Lang::Fr, "cycle_layout") => "Changer disposition",
        (Lang::Fr, "snapshot") => "Sauver recette",
        (Lang::Fr, "settings") => "Paramètres",
        (Lang::Fr, "save_apply") => "Enregistrer & appliquer",
        (Lang::Fr, "close") => "Fermer",
        (Lang::Fr, "restore_all") => "Tout restaurer",
        (Lang::Fr, "search_placeholder") => "Rechercher fenêtre ou espace...",
        (Lang::Fr, "no_windows") => "Aucune fenêtre ouverte",
        (Lang::Fr, "osd_swapped") => "Écrans permutés",

        // --- Spanish ---
        (Lang::Es, "screen") => "Pantalla",
        (Lang::Es, "left") => "Izquierda",
        (Lang::Es, "right") => "Derecha",
        (Lang::Es, "workspace") => "Espacio",
        (Lang::Es, "workspaces") => "Espacios de trabajo",
        (Lang::Es, "windows") => "Ventanas",
        (Lang::Es, "swap_screens") => "Intercambiar pantallas",
        (Lang::Es, "cycle_layout") => "Cambiar diseño",
        (Lang::Es, "snapshot") => "Guardar receta",
        (Lang::Es, "settings") => "Configuración",
        (Lang::Es, "save_apply") => "Guardar y aplicar",
        (Lang::Es, "close") => "Cerrar",
        (Lang::Es, "restore_all") => "Restaurar ventanas",
        (Lang::Es, "search_placeholder") => "Buscar ventana o espacio...",
        (Lang::Es, "no_windows") => "No hay ventanas abiertas",

        // --- Dutch ---
        (Lang::Nl, "screen") => "Scherm",
        (Lang::Nl, "left") => "Links",
        (Lang::Nl, "right") => "Rechts",
        (Lang::Nl, "windows") => "Vensters",
        (Lang::Nl, "swap_screens") => "Schermen wisselen",
        (Lang::Nl, "cycle_layout") => "Indeling wisselen",
        (Lang::Nl, "settings") => "Instellingen",
        (Lang::Nl, "save_apply") => "Opslaan & toepassen",
        (Lang::Nl, "close") => "Sluiten",
        (Lang::Nl, "search_placeholder") => "Zoek venster of werkblad...",

        // --- Polish ---
        (Lang::Pl, "screen") => "Ekran",
        (Lang::Pl, "left") => "Lewy",
        (Lang::Pl, "right") => "Prawy",
        (Lang::Pl, "workspace") => "Pulpit",
        (Lang::Pl, "workspaces") => "Pulpity",
        (Lang::Pl, "windows") => "Okna",
        (Lang::Pl, "swap_screens") => "Zamień ekrany",
        (Lang::Pl, "cycle_layout") => "Zmień układ",
        (Lang::Pl, "snapshot") => "Zapisz przepis",
        (Lang::Pl, "quick_switcher") => "Szybkie przełączanie",
        (Lang::Pl, "settings") => "Ustawienia",
        (Lang::Pl, "save_apply") => "Zapisz i zastosuj",
        (Lang::Pl, "close") => "Zamknij",
        (Lang::Pl, "restore_all") => "Przywróć wszystkie okna",
        (Lang::Pl, "tab_general") => "Pulpity i Ekrany",
        (Lang::Pl, "tab_autolaunch") => "Autostart",
        (Lang::Pl, "tab_rules") => "Reguły okien",
        (Lang::Pl, "tab_windows") => "Otwarte okna",
        (Lang::Pl, "search_placeholder") => "Szukaj okna lub pulpitu...",
        (Lang::Pl, "no_windows") => "Brak otwartych okien",
        (Lang::Pl, "saved_ok") => "Konfiguracja zapisana!",
        (Lang::Pl, "osd_swapped") => "Zamieniono ekrany",
        (Lang::Pl, "osd_restored") => "Przywrócono wszystkie okna",

        // --- English (default / universal fallback) ---
        (_, "app_title") => "MonadSpace",
        (_, "settings_title") => "MonadSpace — Settings",
        (_, "jump_title") => "MonadSpace Quick-Switcher",
        (_, "screen") => "Screen",
        (_, "left") => "Left",
        (_, "right") => "Right",
        (_, "workspace") => "Workspace",
        (_, "workspaces") => "Workspaces",
        (_, "windows") => "Windows",
        (_, "swap_screens") => "Swap screens",
        (_, "cycle_layout") => "Cycle layout",
        (_, "scratchpad") => "Scratchpad",
        (_, "snapshot") => "Save recipe",
        (_, "quick_switcher") => "Quick-Switcher",
        (_, "settings") => "Settings",
        (_, "save_apply") => "Save & Apply",
        (_, "close") => "Close",
        (_, "restore_all") => "Restore all windows",
        (_, "reapply_rules") => "Reapply rules",
        (_, "tab_general") => "Workspaces & Screens",
        (_, "tab_autolaunch") => "Auto-Launch",
        (_, "tab_rules") => "Auto-Move Rules",
        (_, "tab_windows") => "Live Windows",
        (_, "num_workspaces") => "Number of workspaces",
        (_, "workspace_model") => "Workspace model",
        (_, "model_global") => "Xmonad global (greedyView)",
        (_, "model_per_screen") => "Independent per screen",
        (_, "screen_mode") => "Screen mode",
        (_, "desktop_backend") => "Desktop backend",
        (_, "ui_style") => "Visual style",
        (_, "auto_tile") => "Automatic xmonad tiling",
        (_, "hide_taskbar") => "Hide inactive workspaces from Taskbar & Alt+Tab",
        (_, "show_osd") => "Show OSD notification on switch",
        (_, "visible") => "VISIBLE",
        (_, "hidden") => "hidden",
        (_, "user_minimized") => "USER-MIN",
        (_, "add") => "Add",
        (_, "remove") => "Remove",
        (_, "move") => "Move",
        (_, "make_rule") => "Create rule",
        (_, "refresh") => "Refresh",
        (_, "search_placeholder") => "Search window or workspace...",
        (_, "no_windows") => "No open windows",
        (_, "saved_ok") => "Configuration saved and applied!",
        (_, "snapshot_ok") => "Workspace recipe saved!",
        (_, "profile") => "Screen profile",
        (_, "apply_profile") => "Apply profile",
        (_, "osd_swapped") => "Swapped screens",
        (_, "osd_restored") => "Restored all windows",
        (_, "osd_scratchpad_show") => "Scratchpad: shown",
        (_, "osd_scratchpad_hide") => "Scratchpad: hidden",
        (_, "osd_scratchpad_start") => "Starting Scratchpad...",
        (_, "osd_layout") => "Layout",
        (_, "osd_focus") => "Focus",
        _ => "",
    }
}

pub const ALL_KEYS: &[&str] = &[
    "app_title",
    "settings_title",
    "jump_title",
    "screen",
    "left",
    "right",
    "workspace",
    "workspaces",
    "windows",
    "swap_screens",
    "cycle_layout",
    "scratchpad",
    "snapshot",
    "quick_switcher",
    "settings",
    "save_apply",
    "close",
    "restore_all",
    "reapply_rules",
    "tab_general",
    "tab_autolaunch",
    "tab_rules",
    "tab_windows",
    "num_workspaces",
    "workspace_model",
    "model_global",
    "model_per_screen",
    "screen_mode",
    "desktop_backend",
    "ui_style",
    "auto_tile",
    "hide_taskbar",
    "show_osd",
    "visible",
    "hidden",
    "user_minimized",
    "add",
    "remove",
    "move",
    "make_rule",
    "refresh",
    "search_placeholder",
    "no_windows",
    "saved_ok",
    "snapshot_ok",
    "profile",
    "apply_profile",
    "osd_swapped",
    "osd_restored",
    "osd_scratchpad_show",
    "osd_scratchpad_hide",
    "osd_scratchpad_start",
    "osd_layout",
    "osd_focus",
];

pub fn strings_map(lang: Lang) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("lang".to_string(), lang.code().to_string());
    for &k in ALL_KEYS {
        map.insert(k.to_string(), tr(lang, k).to_string());
    }
    map
}

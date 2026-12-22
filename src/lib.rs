use std::cell::RefCell;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gtk4::gdk;
use gtk4::glib;
use gtk4::CssProvider;

const BUILTIN_DARK: &str = include_str!("../themes/dark.css");
const BUILTIN_LIGHT: &str = include_str!("../themes/light.css");

pub fn config_dir() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".config")
        })
        .join("slickos")
}

pub fn read_theme_name() -> String {
    let raw = fs::read_to_string(config_dir().join("theme")).unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "dark".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn is_light(name: &str) -> bool {
    name == "light" || name.ends_with("-light")
}

pub fn resolve_theme_file(name: &str) -> Option<PathBuf> {
    let user_file = config_dir().join("themes").join(format!("{name}.css"));
    if user_file.is_file() {
        return Some(user_file);
    }
    let sys_file = PathBuf::from("/usr/share/slickos/themes").join(format!("{name}.css"));
    if sys_file.is_file() {
        return Some(sys_file);
    }
    None
}

pub fn load_theme_css(name: &str) -> String {
    if let Some(path) = resolve_theme_file(name) {
        if let Ok(txt) = fs::read_to_string(&path) {
            return txt;
        }
    }
    if is_light(name) {
        BUILTIN_LIGHT.to_string()
    } else {
        BUILTIN_DARK.to_string()
    }
}

pub fn list_available_themes() -> Vec<String> {
    let mut names = BTreeSet::new();
    names.insert("dark".to_string());
    names.insert("light".to_string());
    for dir in [
        PathBuf::from("/usr/share/slickos/themes"),
        config_dir().join("themes"),
    ] {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("css") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        names.insert(stem.to_string());
                    }
                }
            }
        }
    }
    names.into_iter().collect()
}

fn theme_signature(name: &str) -> (String, Option<SystemTime>) {
    let mtime = resolve_theme_file(name)
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok());
    (name.to_string(), mtime)
}

pub fn apply_css(provider: &CssProvider, app_css: &str) -> String {
    let name = read_theme_name();
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(!is_light(&name));
    }
    let base = load_theme_css(&name);
    let combined = if app_css.is_empty() {
        base
    } else {
        format!("{base}\n{app_css}")
    };
    provider.load_from_string(&combined);
    name
}

pub fn apply_css_variants(provider: &CssProvider, dark_css: &str, light_css: &str) -> String {
    let name = read_theme_name();
    let app_css = if is_light(&name) { light_css } else { dark_css };
    apply_css(provider, app_css)
}

/// Installs the active SlickOS theme + `app_css` onto the default display and
/// automatically live-reloads when `~/.config/slickos/theme` or the theme CSS changes.
pub fn install_and_watch(app_css: &'static str) -> Rc<RefCell<String>> {
    install_and_watch_with(app_css, app_css, |_| {})
}

/// Same as `install_and_watch`, but supports separate dark/light app CSS fallbacks
/// and invokes `on_change(&theme_name)` whenever the active theme changes.
pub fn install_and_watch_with<F: Fn(&str) + 'static>(
    dark_css: &'static str,
    light_css: &'static str,
    on_change: F,
) -> Rc<RefCell<String>> {
    let provider = CssProvider::new();
    let initial = apply_css_variants(&provider, dark_css, light_css);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let current = Rc::new(RefCell::new(initial.clone()));
    let last_sig = RefCell::new(theme_signature(&initial));
    let cur_c = Rc::clone(&current);

    glib::timeout_add_seconds_local(1, move || {
        let name = read_theme_name();
        let sig = theme_signature(&name);
        if *last_sig.borrow() != sig {
            *last_sig.borrow_mut() = sig;
            let applied = apply_css_variants(&provider, dark_css, light_css);
            on_change(&applied);
            *cur_c.borrow_mut() = applied;
        }
        glib::ControlFlow::Continue
    });

    current
}

pub const INDEX_HTML: &str = include_str!("../web/index.html");
pub const STYLES_CSS: &str = include_str!("../web/styles.css");
pub const FAVICON_SVG: &str = include_str!("../assets/icons/kinoform.svg");

pub fn js_asset(name: &str) -> Option<&'static str> {
    match name {
        "icons.js" => Some(include_str!("../web/js/icons.js")),
        "api.js" => Some(include_str!("../web/js/api.js")),
        "engine.js" => Some(include_str!("../web/js/engine.js")),
        "timeline.js" => Some(include_str!("../web/js/timeline.js")),
        "inspector.js" => Some(include_str!("../web/js/inspector.js")),
        "panels.js" => Some(include_str!("../web/js/panels.js")),
        "app.js" => Some(include_str!("../web/js/app.js")),
        _ => None,
    }
}

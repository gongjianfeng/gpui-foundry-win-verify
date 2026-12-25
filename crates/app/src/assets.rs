//! Embedded application assets.
//!
//! [`AppAssets`] serves this app's `theme.json` and `icon.svg` and delegates
//! every other path to gpui-kit's bundled component icons. Register it on the
//! application with `.with_assets(AppAssets)` before opening a window.

use std::borrow::Cow;

use gpui_kit::{AssetSource, SharedString};

/// Path of the bundled theme file.
pub const THEME_ASSET: &str = "theme.json";
/// Path of the bundled application icon.
pub const ICON_ASSET: &str = "icon.svg";

const THEME_JSON: &[u8] = include_bytes!("../assets/theme.json");
const ICON_SVG: &[u8] = include_bytes!("../assets/icon.svg");

/// Asset source combining the app's own assets with gpui-kit's icon bundle.
#[derive(Debug, Clone, Copy, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        match path {
            THEME_ASSET => Ok(Some(Cow::Borrowed(THEME_JSON))),
            ICON_ASSET => Ok(Some(Cow::Borrowed(ICON_SVG))),
            _ => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut entries: Vec<SharedString> = [THEME_ASSET, ICON_ASSET]
            .into_iter()
            .filter(|name| name.starts_with(path))
            .map(Into::into)
            .collect();
        entries.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(entries)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn app_assets_are_served() {
        let theme = AppAssets.load(THEME_ASSET).unwrap().unwrap();
        assert!(std::str::from_utf8(&theme).unwrap().contains("\"light\""));
        let icon = AppAssets.load(ICON_ASSET).unwrap().unwrap();
        assert!(std::str::from_utf8(&icon).unwrap().contains("<svg"));
    }

    #[test]
    fn lists_app_assets_and_delegates_icons() {
        let entries = AppAssets.list("").unwrap();
        assert!(entries.iter().any(|name| name == THEME_ASSET));
        assert!(entries.iter().any(|name| name == ICON_ASSET));
        assert!(entries.len() > 2, "gpui-kit icons stay reachable");
        let theme_only = AppAssets.list("theme").unwrap();
        assert_eq!(theme_only, vec![SharedString::from(THEME_ASSET)]);
    }
}

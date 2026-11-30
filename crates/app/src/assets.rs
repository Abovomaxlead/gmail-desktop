//! The app's gpui asset source: the embedded SVG icons (`icon_data.rs`) first, then the stock
//! gpui-kit asset bundle for anything gpui-component widgets load themselves.

use std::borrow::Cow;

use anyhow::Result;
use gpui_kit::{AssetSource, SharedString};

use crate::icon_data;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, svg)) = icon_data::ALL.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(svg.as_bytes())));
        }
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out: Vec<SharedString> = icon_data::ALL
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect();
        out.extend(gpui_kit::assets::AllAssets.list(path)?);
        Ok(out)
    }
}

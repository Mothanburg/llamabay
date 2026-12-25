//! Bundled SVG icon asset source combining GPUI Kit component defaults with every Lucide icon
//! referenced directly by LlamaBay.

use std::borrow::Cow;

#[cfg(test)]
use gpui_kit::assets::IconName;
use gpui_kit::{AssetSource, Result, SharedString};

gpui_kit::assets::icon_assets!(
    LlamaBayExtraIcons,
    [
        ChevronDown,
        ChevronRight,
        Copy,
        Cpu,
        Ellipsis,
        ExternalLink,
        FolderOpen,
        Globe,
        Info,
        Languages,
        Lock,
        Moon,
        PanelBottom,
        Pencil,
        Play,
        RefreshCw,
        RotateCcw,
        Save,
        Settings,
        SlidersHorizontal,
        Sparkles,
        Square,
        Sun,
        Terminal,
        TriangleAlert,
        Wrench,
        X,
    ]
);

/// Combined asset source serving LlamaBay's explicitly bundled Lucide icons alongside
/// `gpui_kit::assets::Assets` for built-in component chrome (chevrons, checkmarks, etc.).
#[derive(Clone, Copy, Debug, Default)]
pub struct LlamaBayAssets;

impl AssetSource for LlamaBayAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = LlamaBayExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(LlamaBayExtraIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
pub const REQUIRED_ICONS: &[IconName] = &[
    IconName::ChevronDown,
    IconName::ChevronRight,
    IconName::Copy,
    IconName::Cpu,
    IconName::Ellipsis,
    IconName::ExternalLink,
    IconName::FolderOpen,
    IconName::Globe,
    IconName::Info,
    IconName::Languages,
    IconName::Lock,
    IconName::Moon,
    IconName::PanelBottom,
    IconName::Pencil,
    IconName::Play,
    IconName::RefreshCw,
    IconName::RotateCcw,
    IconName::Save,
    IconName::Settings,
    IconName::SlidersHorizontal,
    IconName::Sparkles,
    IconName::Square,
    IconName::Sun,
    IconName::Terminal,
    IconName::TriangleAlert,
    IconName::Wrench,
    IconName::X,
];

#[cfg(test)]
mod tests {
    use gpui_kit::AssetSource as _;

    use super::{LlamaBayAssets, REQUIRED_ICONS};

    #[test]
    fn all_required_icons_load_non_empty_svg() {
        for &icon in REQUIRED_ICONS {
            let path = icon.path();
            let loaded = LlamaBayAssets
                .load(path.as_ref())
                .unwrap_or_else(|e| panic!("failed to load icon {path}: {e}"));
            let bytes = loaded.unwrap_or_else(|| panic!("missing icon asset: {path}"));
            assert!(!bytes.is_empty(), "empty icon asset: {path}");
        }
    }
}

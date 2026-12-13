//! Decisions the Tauri shell only carries out.

/// The native backdrop the window gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowEffect {
    Mica,
    Acrylic,
}

/// First Windows 10 build with acrylic (1809) and first Windows 11 build.
const ACRYLIC_BUILD: u32 = 17763;
const MICA_BUILD: u32 = 22000;

/// Picks the effect from the output of
/// `reg query "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion" /v CurrentBuildNumber`:
/// mica on Windows 11, acrylic on Windows 10, none on anything older or when
/// the build number cannot be read.
pub fn window_effect_for(reg_output: &str) -> Option<WindowEffect> {
    let build: u32 = reg_output.split_whitespace().last()?.parse().ok()?;
    match build {
        MICA_BUILD.. => Some(WindowEffect::Mica),
        ACRYLIC_BUILD.. => Some(WindowEffect::Acrylic),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_11_gets_mica() {
        let output = "    CurrentBuildNumber    REG_SZ    22631\r\n";
        assert_eq!(window_effect_for(output), Some(WindowEffect::Mica));
        assert_eq!(window_effect_for("REG_SZ 22000"), Some(WindowEffect::Mica));
    }

    #[test]
    fn windows_10_gets_acrylic() {
        let output = "    CurrentBuildNumber    REG_SZ    19045\r\n";
        assert_eq!(window_effect_for(output), Some(WindowEffect::Acrylic));
        assert_eq!(
            window_effect_for("REG_SZ 17763"),
            Some(WindowEffect::Acrylic)
        );
    }

    #[test]
    fn older_or_unreadable_builds_get_no_effect() {
        assert_eq!(window_effect_for("REG_SZ 17134"), None);
        assert_eq!(window_effect_for("REG_SZ 0"), None);
        assert_eq!(window_effect_for("ERROR: not found"), None);
        assert_eq!(window_effect_for(""), None);
    }
}

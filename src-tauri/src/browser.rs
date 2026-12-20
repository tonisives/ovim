//! AppleScript targets for Edit Popup and Click Mode.

#[derive(Debug, Clone, Copy)]
pub enum BrowserType {
    Safari,
    Chrome,
    Edge,
    Brave,
    Arc,
}

impl BrowserType {
    pub fn from_bundle_id(bundle_id: &str) -> Option<Self> {
        match bundle_id {
            "com.apple.Safari" => Some(Self::Safari),
            "com.google.Chrome" => Some(Self::Chrome),
            "com.microsoft.edgemac" => Some(Self::Edge),
            "com.brave.Browser" => Some(Self::Brave),
            "company.thebrowser.Browser" => Some(Self::Arc),
            _ => None,
        }
    }

    pub fn app_name(self) -> &'static str {
        match self {
            Self::Safari => "Safari",
            Self::Chrome => "Google Chrome",
            Self::Edge => "Microsoft Edge",
            Self::Brave => "Brave Browser",
            Self::Arc => "Arc",
        }
    }

    pub fn is_chromium(self) -> bool {
        match self {
            Self::Chrome | Self::Edge | Self::Brave | Self::Arc => true,
            Self::Safari => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_targets_and_scripting_support() {
        for (bundle_id, app_name, is_chromium) in [
            ("com.apple.Safari", "Safari", false),
            ("com.google.Chrome", "Google Chrome", true),
            ("com.microsoft.edgemac", "Microsoft Edge", true),
            ("com.brave.Browser", "Brave Browser", true),
            ("company.thebrowser.Browser", "Arc", true),
        ] {
            let browser = BrowserType::from_bundle_id(bundle_id).unwrap();
            assert_eq!(browser.app_name(), app_name, "{bundle_id}");
            assert_eq!(browser.is_chromium(), is_chromium, "{bundle_id}");
        }
        assert!(BrowserType::from_bundle_id("org.mozilla.firefox").is_none());
        assert!(BrowserType::from_bundle_id("com.apple.TextEdit").is_none());
    }
}

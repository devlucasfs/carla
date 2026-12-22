use crate::commands::build::{Build, BuildPattern};

pub fn get(b: &Build) -> (String, String) {
    if let Build::Pattern(BuildPattern { arch, os }) = b {
        return ( arch.clone(), os.clone() )
    }

    (std::env::consts::ARCH.into(), os_name(std::env::consts::OS).into())
}

/// Morgana's name of an os: macOS is `darwin` (its kernel, as in constexpr.lua), not Rust's `macos`.
pub fn os_name(os: &str) -> &str {
    match os {
        "macos" => "darwin",
        other => other,
    }
}

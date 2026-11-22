use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    MacOs,
    Linux,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    Aarch64,
    X86_64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Platform {
    pub os: Os,
    pub arch: Arch,
}

impl Platform {
    pub fn current() -> Result<Self> {
        let os = match std::env::consts::OS {
            "macos" => Os::MacOs,
            "linux" => Os::Linux,
            "windows" => Os::Windows,
            other => return Err(Error::UnsupportedPlatform(format!("OS '{other}'"))),
        };

        let arch = match std::env::consts::ARCH {
            "aarch64" => Arch::Aarch64,
            "x86_64" => Arch::X86_64,
            other => return Err(Error::UnsupportedPlatform(format!("arch '{other}'"))),
        };

        Ok(Self { os, arch })
    }

    pub fn is_macos(self) -> bool {
        self.os == Os::MacOs
    }

    pub fn is_windows(self) -> bool {
        self.os == Os::Windows
    }

    pub fn exe_suffix(self) -> &'static str {
        if self.is_windows() { ".exe" } else { "" }
    }

    /// LLVM-style target triple (used by Python standalone & PostgreSQL binaries).
    pub fn target_triple(self) -> Result<&'static str> {
        match (self.os, self.arch) {
            (Os::MacOs, Arch::Aarch64) => Ok("aarch64-apple-darwin"),
            (Os::MacOs, Arch::X86_64) => Ok("x86_64-apple-darwin"),
            (Os::Linux, Arch::Aarch64) => Ok("aarch64-unknown-linux-gnu"),
            (Os::Linux, Arch::X86_64) => Ok("x86_64-unknown-linux-gnu"),
            (Os::Windows, Arch::X86_64) => Ok("x86_64-pc-windows-msvc"),
            _ => Err(Error::UnsupportedPlatform(self.to_string())),
        }
    }

    /// Node.js distribution platform tuple (`darwin-arm64`, `darwin-x64`, etc.).
    pub fn node_platform(self) -> Result<(&'static str, &'static str)> {
        match (self.os, self.arch) {
            (Os::MacOs, Arch::Aarch64) => Ok(("darwin-arm64", "osx-arm64-tar")),
            (Os::MacOs, Arch::X86_64) => Ok(("darwin-x64", "osx-x64-tar")),
            (Os::Linux, Arch::Aarch64) => Ok(("linux-arm64", "linux-arm64")),
            (Os::Linux, Arch::X86_64) => Ok(("linux-x64", "linux-x64")),
            (Os::Windows, Arch::Aarch64) => Ok(("win-arm64", "win-arm64-zip")),
            (Os::Windows, Arch::X86_64) => Ok(("win-x64", "win-x64-zip")),
        }
    }

    /// static-php-cli naming (`macos-aarch64`, `macos-x86_64`, `linux-aarch64`, ...).
    pub fn php_platform(self) -> Result<&'static str> {
        match (self.os, self.arch) {
            (Os::MacOs, Arch::Aarch64) => Ok("macos-aarch64"),
            (Os::MacOs, Arch::X86_64) => Ok("macos-x86_64"),
            (Os::Linux, Arch::Aarch64) => Ok("linux-aarch64"),
            (Os::Linux, Arch::X86_64) => Ok("linux-x86_64"),
            _ => Err(Error::UnsupportedPlatform(format!("PHP on {self}"))),
        }
    }

    /// pnpm GitHub release platform tokens: `(tar_gz_token, legacy_raw_token)`.
    pub fn pnpm_platform(self) -> Result<(&'static str, &'static str)> {
        match (self.os, self.arch) {
            (Os::MacOs, Arch::Aarch64) => Ok(("darwin-arm64.tar.gz", "macos-arm64")),
            (Os::MacOs, Arch::X86_64) => Ok(("darwin-x64.tar.gz", "macos-x64")),
            (Os::Linux, Arch::Aarch64) => Ok(("linux-arm64.tar.gz", "linux-arm64")),
            (Os::Linux, Arch::X86_64) => Ok(("linux-x64.tar.gz", "linux-x64")),
            (Os::Windows, Arch::X86_64) => Ok(("win-x64.zip", "win-x64.exe")),
            _ => Err(Error::UnsupportedPlatform(format!("pnpm on {self}"))),
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let os = match self.os {
            Os::MacOs => "macOS",
            Os::Linux => "Linux",
            Os::Windows => "Windows",
        };
        let arch = match self.arch {
            Arch::Aarch64 => "arm64",
            Arch::X86_64 => "x86_64",
        };
        write!(f, "{os} ({arch})")
    }
}

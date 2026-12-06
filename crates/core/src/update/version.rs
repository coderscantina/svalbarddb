use std::fmt;
use std::str::FromStr;

/// A calver `svalbard` version such as `2026.12.0`, as in the workspace version, the
/// catalog's `minimum_client` and the release manifest. Compares as three numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// The version of this build.
    pub fn running() -> Self {
        env!("CARGO_PKG_VERSION")
            .parse()
            .expect("the workspace version is a calver version")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a version like 2026.12.0")]
pub struct VersionError(pub String);

impl FromStr for Version {
    type Err = VersionError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let error = || VersionError(text.to_owned());
        let mut parts = text.trim().split('.').map(|part| {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(error());
            }
            part.parse::<u32>().map_err(|_| error())
        });
        let mut next = || parts.next().ok_or_else(error)?;
        let version = Version(next()?, next()?, next()?);
        match parts.next() {
            None => Ok(version),
            Some(_) => Err(error()),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        let parse = |text: &str| text.parse::<Version>();
        assert!(parse("2026.12.0").unwrap() < parse("2026.12.1").unwrap());
        assert!(parse("2026.9.5").unwrap() < parse("2026.10.0").unwrap());
        assert_eq!(parse("2026.12.0").unwrap().to_string(), "2026.12.0");
        for bad in [
            "",
            "2026.12",
            "2026.12.0.1",
            "2026.x.0",
            "v2026.12.0",
            "2026..0",
        ] {
            assert!(parse(bad).is_err(), "{bad} should not parse");
        }
        assert_eq!(Version::running().to_string(), env!("CARGO_PKG_VERSION"));
    }
}

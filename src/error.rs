use serde::{ser::Serializer, Serialize};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Tauri(#[from] tauri::Error),
    /// An error from the shared core `as-wallpaper`.
    #[error(transparent)]
    Core(#[from] as_wallpaper::Error),
    #[error("window with label \"{0}\" not found")]
    WindowNotFound(String),
    #[error("monitor \"{0}\" not found")]
    MonitorNotFound(String),
    #[error("wallpaper image operation failed: {0}")]
    WallpaperImage(String),
    #[error("\"{feature}\" is not supported on this platform: {reason}")]
    Unsupported {
        feature: &'static str,
        reason: &'static str,
    },
    #[error("failed to run on main thread")]
    MainThread,
}

impl Serialize for Error {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.to_string().as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_to_message_string() {
        let error = Error::WindowNotFound("main".to_string());
        let json = serde_json::to_string(&error).unwrap();
        assert_eq!(json, r#""window with label \"main\" not found""#);
    }

    #[test]
    fn unsupported_message_names_feature_and_reason() {
        let error = Error::Unsupported {
            feature: "visibility",
            reason: "this platform is not supported yet",
        };
        assert_eq!(
            error.to_string(),
            "\"visibility\" is not supported on this platform: this platform is not supported yet"
        );
    }

    #[test]
    fn core_errors_keep_their_message() {
        let error = Error::from(as_wallpaper::Error::NotAttached);
        assert_eq!(error.to_string(), "the window is not attached");
    }
}

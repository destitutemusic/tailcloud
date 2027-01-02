//! Opening a downloaded Client file with another app.
//!
//! Android cannot hand a plain cache path to `ACTION_VIEW`: the file has to be
//! exposed through the app's `FileProvider` as a `content://` URI with a read
//! grant and a MIME type. The pure planning and error-mapping seam lives here
//! so it is compiled and tested on every target; the Android shell supplies
//! the platform opener.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::taildrive::TaildriveError;

/// Command error code when the file downloaded but could not be opened.
pub const OPEN_FAILED_CODE: &str = "open_failed";

/// Default MIME type for unknown extensions.
pub const DEFAULT_MIME_TYPE: &str = "application/octet-stream";

/// Payload sent to the Android `FileOpenPlugin` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidOpenRequest {
    pub path: String,
    pub mime_type: String,
}

impl AndroidOpenRequest {
    pub fn for_file(path: &Path, name: &str) -> Self {
        Self {
            path: path.to_string_lossy().into_owned(),
            mime_type: android_mime_type(name).to_string(),
        }
    }
}

/// MIME type for a downloaded file name, from its extension.
pub fn android_mime_type(file_name: &str) -> &'static str {
    let extension = Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("mp3") => "audio/mpeg",
        Some("m4a") => "audio/mp4",
        Some("aac") => "audio/aac",
        Some("wav") => "audio/wav",
        Some("ogg" | "oga") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("mp4") => "video/mp4",
        Some("m4v") => "video/x-m4v",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("avi") => "video/x-msvideo",
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("heic") => "image/heic",
        Some("svg") => "image/svg+xml",
        Some("txt") => "text/plain",
        Some("md") => "text/markdown",
        Some("csv") => "text/csv",
        Some("json") => "application/json",
        Some("html" | "htm") => "text/html",
        Some("xml") => "application/xml",
        Some("zip") => "application/zip",
        Some("gz") => "application/gzip",
        Some("tar") => "application/x-tar",
        Some("doc") => "application/msword",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xls") => "application/vnd.ms-excel",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("ppt") => "application/vnd.ms-powerpoint",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => DEFAULT_MIME_TYPE,
    }
}

/// Platform opener seam for a downloaded Android file.
pub trait AndroidFileOpener {
    fn open(&self, request: &AndroidOpenRequest) -> Result<(), String>;
}

/// Failure from finishing a download and opening the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadedFileError {
    Download { code: &'static str, message: String },
    OpenFailed(String),
}

impl DownloadedFileError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Download { code, .. } => code,
            Self::OpenFailed(_) => OPEN_FAILED_CODE,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Download { message, .. } => message,
            Self::OpenFailed(message) => message,
        }
    }
}

impl fmt::Display for DownloadedFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for DownloadedFileError {}

/// Existing command error code for a Taildrive failure.
pub fn taildrive_error_code(err: &TaildriveError) -> &'static str {
    match err {
        TaildriveError::AccessDenied => "access_denied",
        TaildriveError::NotFound(_) => "not_found",
        TaildriveError::Unreachable(_) => "unreachable",
        TaildriveError::InvalidResponse(_) => "invalid_response",
        TaildriveError::InvalidName(_) => "invalid_name",
        TaildriveError::Conflict(_) => "conflict",
        TaildriveError::Io(_) => "io_error",
    }
}

/// Wraps the download step and, when it succeeded and the cached file exists,
/// opens it with the Android opener. Download failures keep their existing
/// Taildrive/IO error codes; only an opener failure becomes `open_failed`.
pub fn open_downloaded_file(
    download: Result<PathBuf, TaildriveError>,
    name: &str,
    opener: &dyn AndroidFileOpener,
) -> Result<(), DownloadedFileError> {
    let destination = download.map_err(|err| DownloadedFileError::Download {
        code: taildrive_error_code(&err),
        message: err.to_string(),
    })?;
    if !destination.is_file() {
        return Err(DownloadedFileError::Download {
            code: "io_error",
            message: format!("The downloaded file is missing: {}", destination.display()),
        });
    }
    let request = AndroidOpenRequest::for_file(&destination, name);
    opener
        .open(&request)
        .map_err(DownloadedFileError::OpenFailed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeOpener {
        requests: RefCell<Vec<AndroidOpenRequest>>,
        failure: Option<String>,
    }

    impl FakeOpener {
        fn ok() -> Self {
            Self {
                requests: RefCell::new(Vec::new()),
                failure: None,
            }
        }

        fn failing(message: &str) -> Self {
            Self {
                requests: RefCell::new(Vec::new()),
                failure: Some(message.to_string()),
            }
        }
    }

    impl AndroidFileOpener for FakeOpener {
        fn open(&self, request: &AndroidOpenRequest) -> Result<(), String> {
            self.requests.borrow_mut().push(request.clone());
            match &self.failure {
                Some(message) => Err(message.clone()),
                None => Ok(()),
            }
        }
    }

    fn temp_file(name: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, b"downloaded").unwrap();
        (dir, path)
    }

    #[test]
    fn android_mime_type_maps_common_names_and_falls_back() {
        assert_eq!(android_mime_type("song.mp3"), "audio/mpeg");
        assert_eq!(android_mime_type("clip.MP4"), "video/mp4");
        assert_eq!(android_mime_type("report.pdf"), "application/pdf");
        assert_eq!(android_mime_type("photo.JPG"), "image/jpeg");
        assert_eq!(android_mime_type("notes.md"), "text/markdown");
        assert_eq!(android_mime_type("data.json"), "application/json");
        assert_eq!(android_mime_type("archive.tar.gz"), "application/gzip");
        assert_eq!(android_mime_type("README"), DEFAULT_MIME_TYPE);
        assert_eq!(android_mime_type("file.unknown"), DEFAULT_MIME_TYPE);
    }

    #[test]
    fn open_downloaded_file_captures_android_request() {
        let (_dir, path) = temp_file("track.mp3");
        let opener = FakeOpener::ok();
        open_downloaded_file(Ok(path.clone()), "track.mp3", &opener).unwrap();
        let requests = opener.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].path, path.to_string_lossy());
        assert_eq!(requests[0].mime_type, "audio/mpeg");
    }

    #[test]
    fn open_failure_is_open_failed_while_download_failure_keeps_taildrive_code() {
        let (_dir, path) = temp_file("report.pdf");
        let opener = FakeOpener::failing("No app can open this file.");
        let error = open_downloaded_file(Ok(path), "report.pdf", &opener).unwrap_err();
        assert_eq!(error.code(), OPEN_FAILED_CODE);
        assert_eq!(error.code(), "open_failed");
        assert_eq!(error.message(), "No app can open this file.");

        let opener_ok = FakeOpener::ok();
        let download_error = open_downloaded_file(
            Err(TaildriveError::Io(std::io::Error::other("disk full"))),
            "report.pdf",
            &opener_ok,
        )
        .unwrap_err();
        assert_eq!(download_error.code(), "io_error");
        assert!(opener_ok.requests.borrow().is_empty());

        let denied =
            open_downloaded_file(Err(TaildriveError::AccessDenied), "report.pdf", &opener_ok)
                .unwrap_err();
        assert_eq!(denied.code(), "access_denied");
    }

    #[test]
    fn missing_downloaded_file_is_reported_before_open() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("gone.mp3");
        let opener = FakeOpener::ok();
        let error = open_downloaded_file(Ok(missing), "gone.mp3", &opener).unwrap_err();
        assert_eq!(error.code(), "io_error");
        assert!(opener.requests.borrow().is_empty());
    }
}

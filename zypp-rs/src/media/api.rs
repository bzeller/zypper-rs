use async_trait::async_trait;
use std::path::PathBuf;
use std::sync::Arc;
use url::Url;

use crate::error::ZyppError;
use crate::media::spec::{MediaSpec, FileSpec};

/// Represents an interaction with the user (e.g. prompt for CD insert)
#[async_trait]
pub trait UserCallbacks: Send + Sync {
    /// Request the user to change the medium (e.g. insert DVD 2)
    /// Returns:
    /// - true: User said "OK" / Retry
    /// - false: User said "Cancel" / Abort
    async fn request_media_change(&self, label: &str, required_medianr: u16) -> bool;
    
    /// Report download/copy progress
    async fn report_progress(&self, file: &str, percent: u8);
}

/// Represents an active, ready-to-use medium.
/// This handle should be dropped as soon as the operation is finished to free up resources (RAII).
#[async_trait]
pub trait MediaAccess: Send + Sync {
    /// Provides access to a file on the medium.
    /// 
    /// If the file is local (DVD/HDD), returns the path.
    /// If the file is remote (HTTP/FTP), downloads it to a temp location and returns that path.
    async fn provide(&self, path: &PathBuf, spec: &FileSpec) -> Result<PathBuf, ZyppError>;
    
    /// Returns the ID/Label of this medium
    fn media_id(&self) -> u32;
}

/// The Backend Factory. knows how to "open" or "attach" a medium.
#[async_trait]
pub trait MediaBackend: Send + Sync {
    /// Returns the list of schemes this backend supports (e.g. "http", "https", "cd", "dvd")
    fn schemes(&self) -> Vec<String>;

    /// "Attaches" the medium.
    /// 
    /// For HTTP: verify connectivity.
    /// For DVD: verify disk is in drive, mount if needed.
    /// 
    /// Returns a handle to the medium (MediaAccess) which holds the resource lock.
    async fn open(
        &self, 
        urls: Vec<Url>, 
        spec: MediaSpec, 
        callbacks: Arc<dyn UserCallbacks>
    ) -> Result<Box<dyn MediaAccess>, ZyppError>;
}

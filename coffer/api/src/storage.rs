//! Storage trait over `object_store`: local filesystem (default), S3 (feature `s3`), in-memory (tests).
//!
//! Keys are relative to the source root, `/`-separated. Folder keys end in `/` in the database; in storage
//! a folder exists when an object lives under its prefix (Coffer writes a hidden `.keep` marker for
//! folders it creates so empty folders survive a scan).

use std::path::PathBuf;
use std::sync::Arc;

use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use futures_util::{StreamExt, TryStreamExt};
use object_store::path::Path;
use object_store::{ObjectStore, PutPayload};

use crate::error::{ApiError, ApiResult};
use crate::types::SourceKind;

pub const FOLDER_MARKER: &str = ".keep";
pub const RENAME_OBJECT_CAP: usize = 1000;

#[derive(Debug, Clone)]
pub struct ObjectInfo {
    pub key: String,
    pub size: u64,
    pub etag: Option<String>,
    pub modified: DateTime<Utc>,
}

pub type ByteStream = BoxStream<'static, Result<Bytes, object_store::Error>>;

pub trait Storage: Send + Sync {
    fn kind(&self) -> SourceKind;
    /// Every object in the source, sorted by key (byte order).
    fn list(&self) -> BoxFuture<'_, ApiResult<Vec<ObjectInfo>>>;
    fn head<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ApiResult<ObjectInfo>>;
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ApiResult<(ObjectInfo, ByteStream)>>;
    fn get_bytes<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ApiResult<Bytes>>;
    fn put<'a>(&'a self, key: &'a str, data: Bytes) -> BoxFuture<'a, ApiResult<ObjectInfo>>;
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ApiResult<()>>;
    /// Creates a folder (directory or prefix marker). `prefix` is a folder key ending in `/`.
    fn create_folder<'a>(&'a self, prefix: &'a str) -> BoxFuture<'a, ApiResult<()>>;
    /// Renames a file key, or a folder prefix (both ending in `/`) with everything under it.
    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> BoxFuture<'a, ApiResult<()>>;
    /// True when a rename keeps object etags (atomic local rename); otherwise callers re-read them.
    fn rename_keeps_etags(&self) -> bool;
}

/// Validates a storage key and converts it to an object_store path. Rejects absolute paths, `.`/`..`
/// segments, empty segments, backslashes and control characters, so traversal outside the root is impossible.
pub fn safe_path(key: &str) -> ApiResult<Path> {
    let trimmed = key.strip_suffix('/').unwrap_or(key);
    if trimmed.is_empty() {
        return Err(ApiError::validation("Empty storage key."));
    }
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.chars().any(|c| c == '\\' || c.is_control()) {
            return Err(ApiError::validation("Invalid storage key."));
        }
    }
    Path::parse(trimmed).map_err(|_| ApiError::validation("Invalid storage key."))
}

pub struct ObjectStoreBackend {
    store: Arc<dyn ObjectStore>,
    kind: SourceKind,
    /// Set for local sources: folder renames use one atomic directory rename.
    local_root: Option<PathBuf>,
}

impl ObjectStoreBackend {
    pub fn local(root: &str) -> ApiResult<Self> {
        std::fs::create_dir_all(root)?;
        let canon = std::fs::canonicalize(root)?;
        let fs = object_store::local::LocalFileSystem::new_with_prefix(&canon)
            .map_err(|e| ApiError::Internal(format!("local storage: {e}")))?;
        Ok(ObjectStoreBackend { store: Arc::new(fs), kind: SourceKind::Local, local_root: Some(canon) })
    }

    pub fn in_memory() -> Self {
        ObjectStoreBackend { store: Arc::new(object_store::memory::InMemory::new()), kind: SourceKind::Local, local_root: None }
    }

    #[cfg(feature = "s3")]
    pub fn s3(root: &str) -> ApiResult<Self> {
        let rest = root.strip_prefix("s3://").ok_or_else(|| ApiError::Internal("s3 root must start with s3://".into()))?;
        let (bucket, prefix) = rest.split_once('/').unwrap_or((rest, ""));
        let s3 = object_store::aws::AmazonS3Builder::from_env()
            .with_bucket_name(bucket)
            .build()
            .map_err(|e| ApiError::Internal(format!("s3: {e}")))?;
        let store: Arc<dyn ObjectStore> = if prefix.trim_matches('/').is_empty() {
            Arc::new(s3)
        } else {
            Arc::new(object_store::prefix::PrefixStore::new(s3, prefix.trim_matches('/')))
        };
        Ok(ObjectStoreBackend { store, kind: SourceKind::S3, local_root: None })
    }

    fn info(meta: &object_store::ObjectMeta) -> ObjectInfo {
        ObjectInfo { key: meta.location.to_string(), size: meta.size, etag: meta.e_tag.clone(), modified: meta.last_modified }
    }
}

/// Opens the storage backend for a configured source.
pub fn open(kind: SourceKind, root: &str) -> ApiResult<Arc<dyn Storage>> {
    match kind {
        SourceKind::Local => Ok(Arc::new(ObjectStoreBackend::local(root)?)),
        #[cfg(feature = "s3")]
        SourceKind::S3 => Ok(Arc::new(ObjectStoreBackend::s3(root)?)),
        #[cfg(not(feature = "s3"))]
        SourceKind::S3 => Err(ApiError::Internal("this build has no S3 support; rebuild with --features s3".into())),
    }
}

impl Storage for ObjectStoreBackend {
    fn kind(&self) -> SourceKind {
        self.kind
    }

    fn rename_keeps_etags(&self) -> bool {
        self.local_root.is_some()
    }

    fn list(&self) -> BoxFuture<'_, ApiResult<Vec<ObjectInfo>>> {
        Box::pin(async move {
            let mut out: Vec<ObjectInfo> = self.store.list(None).map_ok(|m| Self::info(&m)).try_collect().await?;
            out.sort_by(|a, b| a.key.as_bytes().cmp(b.key.as_bytes()));
            Ok(out)
        })
    }

    fn head<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ApiResult<ObjectInfo>> {
        Box::pin(async move {
            let p = safe_path(key)?;
            Ok(Self::info(&self.store.head(&p).await?))
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ApiResult<(ObjectInfo, ByteStream)>> {
        Box::pin(async move {
            let p = safe_path(key)?;
            let res = self.store.get(&p).await?;
            let info = Self::info(&res.meta);
            Ok((info, res.into_stream().boxed()))
        })
    }

    fn get_bytes<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ApiResult<Bytes>> {
        Box::pin(async move {
            let p = safe_path(key)?;
            Ok(self.store.get(&p).await?.bytes().await?)
        })
    }

    fn put<'a>(&'a self, key: &'a str, data: Bytes) -> BoxFuture<'a, ApiResult<ObjectInfo>> {
        Box::pin(async move {
            let p = safe_path(key)?;
            self.store.put(&p, PutPayload::from_bytes(data)).await?;
            Ok(Self::info(&self.store.head(&p).await?))
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, ApiResult<()>> {
        Box::pin(async move {
            let p = safe_path(key)?;
            match self.store.delete(&p).await {
                Ok(()) | Err(object_store::Error::NotFound { .. }) => Ok(()),
                Err(e) => Err(e.into()),
            }
        })
    }

    fn create_folder<'a>(&'a self, prefix: &'a str) -> BoxFuture<'a, ApiResult<()>> {
        Box::pin(async move {
            let marker = format!("{}/{FOLDER_MARKER}", prefix.trim_end_matches('/'));
            let p = safe_path(&marker)?;
            self.store.put(&p, PutPayload::from_static(b"")).await?;
            Ok(())
        })
    }

    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> BoxFuture<'a, ApiResult<()>> {
        Box::pin(async move {
            let (pf, pt) = (safe_path(from)?, safe_path(to)?);
            let is_folder = from.ends_with('/');
            if !is_folder {
                self.store.rename_if_not_exists(&pf, &pt).await.map_err(|e| match e {
                    object_store::Error::AlreadyExists { .. } => ApiError::NameTaken("An object with that name already exists in storage.".into()),
                    other => other.into(),
                })?;
                return Ok(());
            }
            if let Some(root) = &self.local_root {
                // Validated segments only, joined under the canonical root: one atomic directory rename.
                let src = root.join(pf.as_ref());
                let dst = root.join(pt.as_ref());
                if tokio::fs::try_exists(&dst).await? {
                    return Err(ApiError::NameTaken("A folder with that name already exists in storage.".into()));
                }
                if tokio::fs::try_exists(&src).await? {
                    tokio::fs::rename(&src, &dst).await?;
                }
                return Ok(());
            }
            let objects: Vec<object_store::ObjectMeta> = self.store.list(Some(&pf)).try_collect().await?;
            if objects.len() > RENAME_OBJECT_CAP {
                return Err(ApiError::RenameTooLarge);
            }
            let from_prefix = pf.to_string();
            let to_prefix = pt.to_string();
            for m in &objects {
                let rel = m.location.as_ref().strip_prefix(from_prefix.as_str()).unwrap_or_default();
                let dst = Path::parse(format!("{to_prefix}{rel}")).map_err(|_| ApiError::validation("Invalid storage key."))?;
                self.store.copy(&m.location, &dst).await?;
            }
            for m in &objects {
                self.store.delete(&m.location).await?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal() {
        for bad in ["../etc/passwd", "a/../../b", "/abs", "a//b", "a/./b", "a\\b", "", "/"] {
            assert!(safe_path(bad).is_err(), "{bad}");
        }
        assert!(safe_path("Finance/Close/q3.csv").is_ok());
        assert!(safe_path("Finance/Close/").is_ok());
    }

    #[tokio::test]
    async fn local_roundtrip_and_folder_rename() {
        let dir = std::env::temp_dir().join(format!("coffer-st-{}", uuid::Uuid::new_v4()));
        let st = ObjectStoreBackend::local(dir.to_str().unwrap()).unwrap();
        st.put("A/x.txt", Bytes::from_static(b"hi")).await.unwrap();
        st.create_folder("A/Empty/").await.unwrap();
        st.rename("A/", "B/").await.unwrap();
        let keys: Vec<String> = st.list().await.unwrap().into_iter().map(|o| o.key).collect();
        assert_eq!(keys, vec!["B/Empty/.keep".to_string(), "B/x.txt".to_string()]);
        assert_eq!(&st.get_bytes("B/x.txt").await.unwrap()[..], b"hi");
        std::fs::remove_dir_all(dir).ok();
    }
}

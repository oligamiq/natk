//! Explicit workspace-local module registry. No dependency scripts, scanning,
//! network requests or reads outside the selected workspace.
use lsp_types::Uri;
use natk_analysis::{STANDARD_MODULES, SourceModule};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use url::Url;

const LIMIT: u64 = 4 * 1024 * 1024;
pub struct Workspace {
    root: Option<PathBuf>,
    entries: BTreeMap<String, Module>,
}
struct Module {
    uri: Uri,
    path: PathBuf,
    disk: Option<Arc<str>>,
}
#[derive(Clone, Default)]
pub struct Sources {
    modules: BTreeMap<String, (Uri, Arc<str>)>,
}

fn uri_path(uri: &Uri) -> Option<PathBuf> {
    Url::parse(uri.as_str()).ok()?.to_file_path().ok()
}
fn local_read(root: &Path, path: &Path) -> Option<Arc<str>> {
    let canonical = fs::canonicalize(path).ok()?;
    if !canonical.starts_with(root) {
        return None;
    }
    let m = fs::metadata(&canonical).ok()?;
    if !m.is_file() || m.len() > LIMIT {
        return None;
    }
    // Read a bounded file; don't follow a user-configured symlink outside root.
    use std::io::Read;
    let mut text = String::new();
    fs::File::open(canonical)
        .ok()?
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= LIMIT).then(|| Arc::from(text))
}
impl Workspace {
    pub fn new(root: Option<&Uri>, options: Option<Value>) -> Self {
        let root = root
            .and_then(uri_path)
            .and_then(|p| fs::canonicalize(p).ok())
            .filter(|p| p.is_dir());
        let mut entries = BTreeMap::new();
        if let (Some(root), Some(options)) = (&root, options)
            && let Some(modules) = options.get("modules").and_then(Value::as_object)
        {
            for (module, value) in modules {
                if STANDARD_MODULES.iter().any(|m| m.path == module)
                    || module.split("::").any(str::is_empty)
                {
                    continue;
                }
                let Some(relative) = value.as_str().map(Path::new) else {
                    continue;
                };
                // Explicit relative files only. No symlink escape, traversal or absolute files.
                if relative.is_absolute()
                    || relative.components().any(|c| {
                        matches!(
                            c,
                            std::path::Component::ParentDir
                                | std::path::Component::Prefix(_)
                                | std::path::Component::RootDir
                        )
                    })
                {
                    continue;
                }
                let path = root.join(relative);
                if path.extension().and_then(|s| s.to_str()) != Some("nk") {
                    continue;
                }
                let Ok(url) = Url::from_file_path(&path) else {
                    continue;
                };
                let Ok(uri) = url.as_str().parse() else {
                    continue;
                };
                let disk = local_read(root, &path);
                // Reject an existing outside-root symlink, even if opened by the client.
                if fs::canonicalize(&path)
                    .ok()
                    .is_some_and(|p| !p.starts_with(root))
                {
                    continue;
                }
                entries.insert(module.clone(), Module { uri, path, disk });
            }
        }
        Self { root, entries }
    }
    pub fn contains(&self, uri: &Uri) -> bool {
        self.entries.values().any(|m| &m.uri == uri)
    }
    pub fn reload(&mut self, uri: &Uri) -> bool {
        let Some(root) = &self.root else { return false };
        let mut changed = false;
        for m in self.entries.values_mut().filter(|m| &m.uri == uri) {
            m.disk = local_read(root, &m.path);
            changed = true;
        }
        changed
    }
    pub fn sources(&self, open: impl Fn(&Uri) -> Option<Arc<str>>) -> Sources {
        Sources {
            modules: self
                .entries
                .iter()
                .filter_map(|(name, m)| {
                    let source = open(&m.uri).or_else(|| m.disk.clone())?;
                    Some((name.clone(), (m.uri.clone(), source)))
                })
                .collect(),
        }
    }
}
impl Sources {
    pub fn registry(&self) -> Vec<SourceModule<'_>> {
        STANDARD_MODULES
            .iter()
            .copied()
            .chain(
                self.modules
                    .iter()
                    .map(|(path, (_, source))| SourceModule { path, source }),
            )
            .collect()
    }
    pub fn get(&self, module: &str) -> Option<(&Uri, &str)> {
        let (uri, text) = self.modules.get(module)?;
        Some((uri, text))
    }
}

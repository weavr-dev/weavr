//! The copies of what agents published (`session-19`): what is kept, for how long, and the page with
//! which one is looked at in a browser. Which tool said so, and when, is told from outside.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use weavr_adapter::Published;
use weavr_client::{ArtifactSettings, ArtifactView};

use crate::paths::StatePaths;

/// One file has at most this (K-2).
const LARGEST: u64 = 25 << 20;
/// So many entries are listed, also those without a copy.
const MOST: usize = 2000;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// The page for a browser, beside the copy.
const SHUT_IN: &str = "weavr-view.html";

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Kept {
    #[serde(default)]
    settings: ArtifactSettings,
    /// The newest last.
    #[serde(default)]
    items: Vec<Item>,
    /// How many went by themselves, for time or room.
    #[serde(default)]
    gone: u32,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Item {
    id: String,
    title: String,
    tool: String,
    name: String,
    alias: String,
    at_ms: i64,
    #[serde(default)]
    url: Option<String>,
    /// The name of what is opened, where there is a copy.
    #[serde(default)]
    main: Option<String>,
    #[serde(default)]
    bytes: u64,
    #[serde(default)]
    pinned: bool,
    /// Where the files were, until its person decided whether they are copied (S-1).
    #[serde(default)]
    waits: Vec<(String, PathBuf)>,
}

/// Who published something, and when.
#[derive(Debug, Clone)]
pub(crate) struct From<'a> {
    pub tool: &'a str,
    pub name: &'a str,
    pub alias: &'a str,
    pub at_ms: i64,
}

pub(crate) struct Artifacts {
    file: PathBuf,
    folder: PathBuf,
    kept: Kept,
}

impl Artifacts {
    /// A list that cannot be read is put aside; the copies stay where they are.
    pub fn load(paths: &StatePaths) -> Artifacts {
        let file = paths.root.join("artifacts.json");
        let kept = crate::files::read_or_put_aside(&file);
        Artifacts {
            file,
            folder: paths.root.join("artifacts"),
            kept: kept.ok().flatten().unwrap_or_default(),
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let text = serde_json::to_vec_pretty(&self.kept).map_err(std::io::Error::other)?;
        crate::files::write(&self.file, &text)
    }

    pub fn settings(&self) -> &ArtifactSettings {
        &self.kept.settings
    }

    /// The newest first.
    pub fn views(&self) -> Vec<ArtifactView> {
        let items = self.kept.items.iter().rev().map(|item| {
            let folder = self.folder.join(&item.id);
            let main = item.main.as_ref().map(|name| folder.join(name));
            let page = folder.join(SHUT_IN);
            ArtifactView {
                id: item.id.clone(),
                title: item.title.clone(),
                tool: item.tool.clone(),
                name: item.name.clone(),
                alias: item.alias.clone(),
                at_ms: item.at_ms,
                url: item.url.clone(),
                page: main.as_ref().filter(|_| page.is_file()).map(|_| page),
                file: main,
                bytes: item.bytes,
                pinned: item.pinned,
            }
        });
        items.collect()
    }

    pub fn gone(&self) -> u32 {
        self.kept.gone
    }

    /// K-1 to K-3. `id` is a new name.
    pub fn add(&mut self, id: String, new: Published, from: &From<'_>) -> std::io::Result<()> {
        let settings = &self.kept.settings;
        if settings.on == Some(false) || settings.off.iter().any(|tool| tool == from.tool) {
            return Ok(());
        }
        let decided = settings.on.is_some();
        let mut item = Item {
            id,
            title: new.title,
            tool: from.tool.to_owned(),
            name: from.name.to_owned(),
            alias: from.alias.to_owned(),
            at_ms: from.at_ms,
            url: new.url,
            main: None,
            bytes: 0,
            pinned: false,
            waits: new.files,
        };
        if decided {
            self.copy(&mut item);
        }
        self.kept.items.push(item);
        self.limit(from.at_ms);
        self.save()
    }

    /// Takes over what its person chose (3.3). A yes copies what is still there.
    pub fn set(&mut self, settings: ArtifactSettings, now_ms: i64) -> std::io::Result<()> {
        let before = self.kept.clone();
        self.kept.settings = settings;
        let mut items = std::mem::take(&mut self.kept.items);
        for item in items.iter_mut().filter(|item| !item.waits.is_empty()) {
            match self.kept.settings.on {
                Some(true) => self.copy(item),
                Some(false) => item.waits.clear(),
                None => {}
            }
        }
        self.kept.items = items;
        self.limit(now_ms);
        self.save()
            .inspect_err(|_| self.kept.settings = before.settings)
    }

    pub fn pin(&mut self, id: &str, on: bool) -> std::io::Result<bool> {
        let Some(item) = self.kept.items.iter_mut().find(|item| item.id == id) else {
            return Ok(false);
        };
        item.pinned = on;
        self.save().map(|()| true)
    }

    /// One, or all of them: then also those with a pin, for its person said so.
    pub fn delete(&mut self, id: Option<&str>) -> std::io::Result<bool> {
        let (go, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut self.kept.items)
            .into_iter()
            .partition(|item| id.is_none_or(|id| item.id == id));
        self.kept.items = stay;
        go.iter().for_each(|item| self.remove(item));
        if id.is_none() {
            self.kept.gone = 0;
        }
        self.save().map(|()| !go.is_empty())
    }

    fn remove(&self, item: &Item) {
        // Only a folder that was made here.
        if is_id(&item.id) {
            let _ = std::fs::remove_dir_all(self.folder.join(&item.id));
        }
    }

    /// Keeps to the time and the room (D-1, D-2).
    pub fn limit(&mut self, now_ms: i64) -> bool {
        let settings = self.kept.settings.clone();
        let oldest = settings.days.map(|days| now_ms - i64::from(days) * DAY_MS);
        let most = settings.most_mb.map(|mb| u64::from(mb) << 20);
        let mut room: u64 = self.kept.items.iter().map(|item| item.bytes).sum();
        let mut many = self.kept.items.len();
        let (mut go, mut stay) = (Vec::new(), Vec::new());
        for item in std::mem::take(&mut self.kept.items) {
            let old = oldest.is_some_and(|oldest| item.at_ms < oldest);
            let full = item.bytes > 0 && most.is_some_and(|most| room > most);
            if !item.pinned && (old || full || many > MOST) {
                room -= item.bytes;
                many -= 1;
                go.push(item);
            } else {
                stay.push(item);
            }
        }
        self.kept.items = stay;
        go.iter().for_each(|item| self.remove(item));
        let copies = go.iter().filter(|item| item.main.is_some()).count();
        self.kept.gone = self
            .kept
            .gone
            .saturating_add(u32::try_from(copies).unwrap_or(0));
        !go.is_empty()
    }

    /// [`Artifacts::limit`] at a time of its own, when nothing new came.
    pub fn look(&mut self, now_ms: i64) {
        if self.limit(now_ms) && self.save().is_err() {
            tracing::warn!("the list of artifacts could not be saved");
        }
    }

    /// Copies what waits, as far as it may be copied (K-2). The first file is what is opened; without
    /// it there is no copy.
    fn copy(&self, item: &mut Item) {
        let folder = self.folder.join(&item.id);
        let mut names = BTreeSet::new();
        for (at, (name, from)) in std::mem::take(&mut item.waits).into_iter().enumerate() {
            let to = inside(&folder, &name).filter(|_| names.insert(name.to_lowercase()));
            let copied = to.and_then(|to| copy_file(&from, &to));
            match copied {
                Some(bytes) => {
                    item.bytes += bytes;
                    if at == 0 {
                        item.main = Some(name);
                    }
                }
                None if at == 0 => return,
                None => {}
            }
        }
        let main = item.main.as_ref().map(|name| folder.join(name));
        let page = main.filter(|main| ends_with(main, &["html", "htm"]));
        if let Some(text) = page.and_then(|page| std::fs::read(page).ok()) {
            let page = shut_in(&item.title, &String::from_utf8_lossy(&text));
            if let Err(e) = std::fs::write(folder.join(SHUT_IN), page) {
                tracing::warn!(kind = ?e.kind(), "the page for a browser could not be written");
            }
        }
    }
}

fn is_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn ends_with(file: &Path, ends: &[&str]) -> bool {
    let end = file.extension().and_then(|end| end.to_str());
    end.is_some_and(|end| ends.iter().any(|one| end.eq_ignore_ascii_case(one)))
}

/// Where a file with this name goes; `None` for one that leads out of the folder.
fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    let plain = |c: char| !c.is_control() && !"<>:\"|?*\\".contains(c);
    let path = Path::new(name);
    let parts = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let fits = !name.is_empty() && name.len() <= 200 && name.chars().all(plain);
    (parts && fits && !name.eq_ignore_ascii_case(SHUT_IN)).then(|| folder.join(path))
}

/// A regular file of this computer, by its whole path. A link may lead to what was never published.
fn copy_file(from: &Path, to: &Path) -> Option<u64> {
    let away = from
        .to_str()
        .is_none_or(|p| p.starts_with("\\\\") || p.starts_with("//"));
    if !from.is_absolute() || away {
        return None;
    }
    let about = std::fs::symlink_metadata(from).ok()?;
    if !about.is_file() || about.len() > LARGEST {
        return None;
    }
    std::fs::create_dir_all(to.parent()?).ok()?;
    std::fs::copy(from, to).ok()
}

/// The page in a frame that is a stranger to everything else: no other file, no other page and no
/// address to speak to. The rules of the outer page hold in the frame as well (L-2).
fn shut_in(title: &str, page: &str) -> String {
    let attribute = |text: &str| {
        let text = text.replace('&', "&amp;").replace('"', "&quot;");
        text.replace('<', "&lt;").replace('>', "&gt;")
    };
    format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         script-src 'unsafe-inline' 'unsafe-eval' https: blob:; style-src 'unsafe-inline' https:; \
         img-src https: data: blob:; font-src https: data:; media-src https: data: blob:; \
         connect-src 'none'; form-action 'none'; base-uri 'none'\">\n\
         <meta name=\"referrer\" content=\"no-referrer\">\n\
         <title>{}</title>\n\
         <style>html,body{{margin:0;height:100%}}iframe{{border:0;width:100%;height:100%;display:block}}</style>\n\
         <iframe sandbox=\"allow-scripts\" referrerpolicy=\"no-referrer\" srcdoc=\"{}\"></iframe>\n",
        attribute(title),
        attribute(page)
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    struct Place {
        home: tempfile::TempDir,
        artifacts: Artifacts,
        count: u32,
    }

    impl Place {
        fn new(on: Option<bool>) -> Place {
            let home = tempfile::tempdir().unwrap();
            let mut artifacts = Artifacts::load(&StatePaths::at(home.path()));
            let settings = ArtifactSettings {
                on,
                ..ArtifactSettings::default()
            };
            artifacts.set(settings, 0).unwrap();
            Place {
                home,
                artifacts,
                count: 0,
            }
        }

        fn write(&self, name: &str, text: &[u8]) -> PathBuf {
            let file = self.home.path().join(name);
            std::fs::write(&file, text).unwrap();
            file
        }

        fn publish(&mut self, title: &str, files: Vec<(&str, PathBuf)>, at_ms: i64) {
            self.count += 1;
            let files = files
                .into_iter()
                .map(|(name, path)| (name.to_owned(), path));
            let new = Published {
                title: title.into(),
                url: Some("https://claude.ai/a".into()),
                files: files.collect(),
            };
            let from = From {
                tool: "tool",
                name: "Tool",
                alias: "api",
                at_ms,
            };
            self.artifacts
                .add(format!("{:032x}", self.count), new, &from)
                .unwrap();
        }

        fn titles(&self) -> Vec<String> {
            self.artifacts
                .views()
                .into_iter()
                .map(|v| v.title)
                .collect()
        }
    }

    /// AC-4.
    #[test]
    fn its_person_decides_whether_copies_are_kept() {
        let mut place = Place::new(None);
        let report = place.write("rapor.md", "# Satış".as_bytes());
        let lost = place.write("kayıp.md", b"x");
        place.publish("Rapor", vec![("rapor.md", report)], 1);
        place.publish("Kayıp", vec![("kayıp.md", lost.clone())], 2);
        assert!(
            place.artifacts.views().iter().all(|v| v.file.is_none()),
            "nobody was asked yet"
        );
        std::fs::remove_file(lost).unwrap();
        let yes = ArtifactSettings {
            on: Some(true),
            ..ArtifactSettings::default()
        };
        place.artifacts.set(yes.clone(), 3).unwrap();
        let views = place.artifacts.views();
        assert_eq!(views[0].file, None, "it was gone before the yes");
        let copy = views[1].file.clone().unwrap();
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "# Satış");

        let off = ArtifactSettings {
            off: vec!["tool".into()],
            ..yes.clone()
        };
        place.artifacts.set(off, 3).unwrap();
        let file = place.write("b.md", b"b");
        place.publish("Kapalı araç", vec![("b.md", file.clone())], 4);
        place
            .artifacts
            .set(
                ArtifactSettings {
                    on: Some(false),
                    ..yes
                },
                4,
            )
            .unwrap();
        place.publish("Kapalı", vec![("b.md", file)], 5);
        assert_eq!(place.titles(), ["Kayıp", "Rapor"]);
        assert!(
            place.artifacts.views()[1].file.is_some(),
            "off deletes nothing (D-3)"
        );
    }

    /// AC-2.
    #[test]
    fn only_plain_files_of_this_computer_are_copied() {
        let mut place = Place::new(Some(true));
        let file = place.write("a.html", b"<p>a");
        let folder = place.home.path().to_owned();
        for (name, path) in [
            ("a.html", folder),
            ("a.html", "a.html".into()),
            ("a.html", "\\\\server\\share\\a.html".into()),
            ("a.html", "//server/share/a.html".into()),
            ("../a.html", file.clone()),
            ("C:\\a.html", file.clone()),
            (SHUT_IN, file.clone()),
        ] {
            place.publish("x", vec![(name, path.clone())], 1);
            assert_eq!(place.artifacts.views()[0].file, None, "{name} {path:?}");
        }
        let large = std::fs::File::create(place.home.path().join("large.bin")).unwrap();
        large.set_len(LARGEST + 1).unwrap();
        place.publish("x", vec![("a.bin", place.home.path().join("large.bin"))], 1);
        assert_eq!(place.artifacts.views()[0].file, None, "too large");
        place.publish("x", vec![("a.html", file.clone()), ("css/a.css", file)], 1);
        let view = place.artifacts.views().remove(0);
        assert_eq!(view.bytes, 8);
        assert!(view.page.unwrap().is_file());
    }

    /// AC-3.
    #[test]
    fn time_and_room_are_kept_to_and_a_pin_holds() {
        let mut place = Place::new(Some(true));
        let megabyte = place.write("m.txt", &vec![b'a'; 1 << 20]);
        for (at, title) in ["bir", "iki", "üç", "dört"].into_iter().enumerate() {
            place.publish(title, vec![("m.txt", megabyte.clone())], at as i64 * DAY_MS);
        }
        let first = place.artifacts.views().last().unwrap().id.clone();
        assert!(place.artifacts.pin(&first, true).unwrap());
        let set = |place: &mut Place, days, most_mb, now| {
            let settings = ArtifactSettings {
                on: Some(true),
                days,
                most_mb,
                off: Vec::new(),
            };
            place.artifacts.set(settings, now).unwrap();
        };
        set(&mut place, None, Some(3), 3 * DAY_MS);
        assert_eq!(
            place.titles(),
            ["dört", "üç", "bir"],
            "the oldest without a pin"
        );
        set(&mut place, Some(7), None, 9 * DAY_MS + 1);
        assert_eq!(place.titles(), ["dört", "bir"]);
        assert_eq!(place.artifacts.gone(), 2);
        let folders = std::fs::read_dir(place.home.path().join("artifacts")).unwrap();
        assert_eq!(folders.count(), 2);
        // Written down, and read again.
        let again = Artifacts::load(&StatePaths::at(place.home.path()));
        assert_eq!(again.kept, place.artifacts.kept);
        assert!(
            place.artifacts.delete(Some(&first)).unwrap(),
            "its person may"
        );
        assert!(!place.artifacts.delete(Some(&first)).unwrap());
        assert!(place.artifacts.delete(None).unwrap() && place.titles().is_empty());
        assert!(megabyte.exists(), "never what was published (D-4)");
    }

    /// AC-5.
    #[test]
    fn a_page_cannot_leave_its_frame() {
        let page = "<script>a && b</script>\"></iframe><script>evil()</script>";
        let whole = shut_in("A \"<b>\"", page);
        assert_eq!(whole.matches("<script").count(), 0, "{whole}");
        assert_eq!(whole.matches("</iframe>").count(), 1);
        assert!(
            whole.contains("sandbox=\"allow-scripts\"") && whole.contains("connect-src 'none'")
        );
        assert!(whole.contains("&lt;script&gt;a &amp;&amp; b&lt;/script&gt;&quot;&gt;"));
    }
}

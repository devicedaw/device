//! Browser › Devices: the rows of its Instruments, Effects, MIDI and Modulators tabs (spec 049).
//!
//! Without a search the rows are a tree: the built-in effects in their category folders, each
//! device opening into its presets, then the chains and the plugins. A search and the Liked
//! filter list what they find flat, with the place it was found in at the right.

use std::collections::HashSet;

use dstudio_core::builtin::{self, DeviceDef, synth_v2};
use dstudio_core::{PluginFormat, PluginKind, PluginRef};
use dstudio_engine::PluginInfo;

use super::chain_presets::ChainLib;
use crate::TreeRow;
use crate::devices::{Catalog, Item, ScanState, TreeEntry};

pub const INSTRUMENTS: usize = 0;
pub const EFFECTS: usize = 1;
pub const MIDI: usize = 2;
pub const MODULATORS: usize = 3;

/// (tab, what its count and search field call one, and several).
const NOUNS: [(&str, &str); 4] =
    [("instrument", "instruments"), ("effect", "effects"), ("MIDI effect", "MIDI effects"), ("modulator", "modulators")];

const FORMATS: [(PluginFormat, &str, &str); 3] =
    [(PluginFormat::AudioUnit, "au", "Audio Units"), (PluginFormat::Vst3, "vst3", "VST3"), (PluginFormat::Clap, "clap", "CLAP")];

/// `TreeRow::icon`.
const FOLDER: i32 = 0;
const KEYS: i32 = 1;
const EFFECT: i32 = 2;
const PRESET: i32 = 3;
const CHAIN: i32 = 4;

/// What the tree is asked for.
pub struct Query<'a> {
    pub tab: usize,
    pub search: &'a str,
    /// Only what the user liked.
    pub liked_only: bool,
    /// Keys of the open folders and devices.
    pub expanded: &'a HashSet<String>,
    /// Keys of the liked rows.
    pub liked: &'a [String],
}

#[derive(Default)]
pub struct Tree {
    pub entries: Vec<TreeEntry>,
    pub rows: Vec<TreeRow>,
    /// "43 effects", above the rows.
    pub count: String,
    /// Shown in place of the rows: a line and a hint.
    pub empty: (String, String),
}

/// Something the browser can add, wherever it is listed.
struct Found {
    item: Item,
    key: String,
    label: String,
    icon: i32,
    /// Where it is, for a flat list.
    place: String,
    /// Another word a search finds it by (category, vendor).
    also: String,
}

fn noun(tab: usize, n: usize) -> &'static str {
    let (one, many) = NOUNS[tab.min(MODULATORS)];
    if n == 1 { one } else { many }
}

/// "Search effects".
pub fn search_hint(tab: usize) -> String {
    format!("Search {}", noun(tab, 2))
}

/// The built-in devices of a tab.
fn devices(tab: usize) -> impl Iterator<Item = &'static DeviceDef> {
    builtin::all().iter().copied().filter(move |d| {
        builtin::listed(d)
            && match tab {
                INSTRUMENTS => d.kind == PluginKind::Instrument,
                EFFECTS => d.kind == PluginKind::Effect && !d.is_note_effect() && !d.is_modulator(),
                MIDI => d.is_note_effect(),
                _ => d.is_modulator(),
            }
    })
}

fn is_synth(d: &DeviceDef) -> bool {
    d.id == synth_v2::SYNTH_V2.id
}

/// The key of a device's row, by which its heart is kept.
pub(super) fn liked_key(p: &PluginRef) -> Option<String> {
    if p.format == PluginFormat::Builtin {
        return Some(format!("b/{}", p.id));
    }
    FORMATS.iter().find(|f| f.0 == p.format).map(|(_, key, _)| format!("p/{key}/{}", p.id))
}

fn device(d: &'static DeviceDef) -> Found {
    Found {
        item: if is_synth(d) { Item::BuiltinSynth(None) } else { Item::Builtin(d) },
        key: format!("b/{}", d.id),
        label: d.name.to_string(),
        icon: if d.kind == PluginKind::Instrument { KEYS } else { EFFECT },
        place: d.category.to_string(),
        also: d.category.to_string(),
    }
}

/// Preset `i` of `d`; `folder` names the Synth's sound category it is in.
fn preset(d: &'static DeviceDef, i: usize, folder: Option<&str>) -> Found {
    let name = d.factory[i].name;
    let (item, place) = match folder {
        Some(f) => (Item::BuiltinSynth(Some(i as u16)), format!("{} · {f}", d.name)),
        None => (Item::Preset(d, i as u16), d.name.to_string()),
    };
    Found { item, key: format!("b/{}/{name}", d.id), label: name.to_string(), icon: PRESET, place, also: String::new() }
}

/// The Synth's sounds by category: (category, indexes into its factory list).
fn sounds() -> impl Iterator<Item = (&'static str, Vec<usize>)> {
    let list = synth_v2::SYNTH_V2.factory;
    synth_v2::CATEGORIES
        .iter()
        .map(move |(cat, names)| (*cat, names.iter().filter_map(|n| list.iter().position(|f| f.name == *n)).collect()))
}

fn presets(d: &'static DeviceDef) -> Vec<Found> {
    if is_synth(d) {
        return sounds().flat_map(|(cat, list)| list.into_iter().map(move |i| preset(d, i, Some(cat)))).collect();
    }
    (0..d.factory.len()).map(|i| preset(d, i, None)).collect()
}

fn chains(lib: &ChainLib, folder: &str) -> Vec<Found> {
    let found = |r: super::chain_presets::ChainRef| Found {
        key: format!("c/{folder}/{}", r.name),
        label: r.name.clone(),
        icon: CHAIN,
        place: format!("Chains · {folder}"),
        also: folder.to_string(),
        item: Item::Chain(r),
    };
    lib.in_folder(folder).into_iter().map(found).collect()
}

fn vendor(p: &PluginInfo) -> &str {
    if p.plugin.vendor.is_empty() { "Unknown vendor" } else { &p.plugin.vendor }
}

fn plugin(p: &PluginInfo, key: &str, format: &str) -> Found {
    Found {
        item: Item::Plugin(p.plugin.clone()),
        key: format!("p/{key}/{}", p.plugin.id),
        label: p.plugin.name.clone(),
        icon: if p.plugin.kind == PluginKind::Instrument { KEYS } else { EFFECT },
        place: format!("{format} · {}", vendor(p)),
        also: vendor(p).to_string(),
    }
}

/// Plugins of a tab, for the two tabs that list them.
fn plugins(cat: &Catalog, tab: usize) -> Vec<&PluginInfo> {
    match tab {
        INSTRUMENTS => cat.of_kind(PluginKind::Instrument),
        EFFECTS => cat.of_kind(PluginKind::Effect),
        _ => Vec::new(),
    }
}

struct Builder<'a> {
    q: &'a Query<'a>,
    out: Tree,
}

impl Builder<'_> {
    fn push(&mut self, entry: TreeEntry, row: TreeRow) {
        self.out.entries.push(entry);
        self.out.rows.push(row);
    }

    /// A folder row; true when it is open.
    fn folder(&mut self, depth: i32, key: String, label: &str, full: bool) -> bool {
        let open = full && self.q.expanded.contains(&key);
        let expander = if !full {
            0
        } else if open {
            2
        } else {
            1
        };
        let row = TreeRow { depth, label: label.into(), icon: FOLDER, expander, ..Default::default() };
        self.push(TreeEntry { key, item: None, folder: true }, row);
        open
    }

    /// A row that can be added; true when it opens into more rows and is open.
    fn leaf(&mut self, depth: i32, f: Found, opens: bool, flat: bool) -> bool {
        let open = opens && self.q.expanded.contains(&f.key);
        let row = TreeRow {
            depth,
            label: f.label.into(),
            place: if flat { f.place.into() } else { Default::default() },
            icon: f.icon,
            expander: if !opens {
                0
            } else if open {
                2
            } else {
                1
            },
            leaf: true,
            liked: self.q.liked.contains(&f.key),
            ..Default::default()
        };
        self.push(TreeEntry { key: f.key, item: Some(f.item), folder: opens }, row);
        open
    }

    fn device(&mut self, depth: i32, d: &'static DeviceDef) {
        if !self.leaf(depth, device(d), !d.factory.is_empty(), false) {
            return;
        }
        if !is_synth(d) {
            for p in presets(d) {
                self.leaf(depth + 1, p, false, false);
            }
            return;
        }
        for (cat, list) in sounds() {
            if self.folder(depth + 1, format!("b/{}/{cat}/", d.id), cat, true) {
                for i in list {
                    self.leaf(depth + 2, preset(d, i, Some(cat)), false, false);
                }
            }
        }
    }

    fn tree(&mut self, cat: &Catalog, lib: &ChainLib) {
        let tab = self.q.tab;
        if tab == EFFECTS {
            for name in builtin::EFFECT_CATEGORIES {
                if self.folder(0, format!("cat/{name}"), name, true) {
                    let mut list: Vec<_> = devices(tab).filter(|d| d.category == name).collect();
                    list.sort_by_key(|d| d.name);
                    for d in list {
                        self.device(1, d);
                    }
                }
            }
            if self.folder(0, "c".into(), "Chains", true) {
                for f in lib.folders() {
                    if self.folder(1, format!("c/{f}"), f, true) {
                        for c in chains(lib, f) {
                            self.leaf(2, c, false, false);
                        }
                    }
                }
            }
        } else {
            // The Synth first, then the rest in their own order.
            let mut list: Vec<_> = devices(tab).collect();
            list.sort_by_key(|d| !is_synth(d));
            for d in list {
                self.device(0, d);
            }
        }
        if tab > EFFECTS {
            return;
        }
        let all = plugins(cat, tab);
        if !self.folder(0, "p".into(), "Plugins", true) {
            return;
        }
        for (format, key, label) in FORMATS {
            let mut list: Vec<_> = all.iter().filter(|p| p.plugin.format == format).collect();
            list.sort_by_key(|p| vendor(p).to_lowercase());
            if !self.folder(1, format!("p/{key}"), label, !list.is_empty()) {
                continue;
            }
            for vendors in list.chunk_by(|a, b| vendor(a) == vendor(b)) {
                let name = vendor(vendors[0]);
                if self.folder(2, format!("p/{key}//{name}"), name, true) {
                    for p in vendors {
                        self.leaf(3, plugin(p, key, label), false, false);
                    }
                }
            }
        }
    }

    /// Everything the search and the Liked filter find: devices and plugins, then presets and chains.
    fn flat(&mut self, cat: &Catalog, lib: &ChainLib) {
        let tab = self.q.tab;
        let words = self.q.search.trim().to_lowercase();
        let mut all: Vec<Found> = devices(tab).map(device).collect();
        for (format, key, label) in FORMATS {
            all.extend(plugins(cat, tab).into_iter().filter(|p| p.plugin.format == format).map(|p| plugin(p, key, label)));
        }
        all.extend(devices(tab).flat_map(presets));
        if tab == EFFECTS {
            all.extend(lib.folders().into_iter().flat_map(|f| chains(lib, f)));
        }
        for f in all {
            let fits = words.is_empty() || f.label.to_lowercase().contains(&words) || f.also.to_lowercase().contains(&words);
            if fits && (!self.q.liked_only || self.q.liked.contains(&f.key)) {
                self.leaf(0, f, false, true);
            }
        }
    }
}

/// The rows of a tab.
pub fn build(cat: &Catalog, lib: &ChainLib, q: &Query) -> Tree {
    let search = q.search.trim();
    let mut b = Builder { q, out: Tree::default() };
    let n = if search.is_empty() && !q.liked_only {
        b.tree(cat, lib);
        devices(q.tab).count() + plugins(cat, q.tab).len()
    } else {
        b.flat(cat, lib);
        b.out.rows.len()
    };
    let liked = if q.liked_only { "liked " } else { "" };
    b.out.count = format!("{n} {liked}{}", noun(q.tab, n));
    if matches!(cat.state, ScanState::Scanning) && q.tab <= EFFECTS {
        b.out.count.push_str(", scanning plugins…");
    }
    if b.out.rows.is_empty() {
        b.out.empty = if search.is_empty() {
            (format!("No liked {}", noun(q.tab, 2)), "Click the heart on a row to like it.".into())
        } else {
            (format!("No {liked}{} match “{search}”", noun(q.tab, 2)), String::new())
        };
    }
    b.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::tests::catalog;

    fn tree(tab: usize, search: &str, open: &[&str], liked: Option<&[&str]>) -> Tree {
        let expanded = open.iter().map(|s| s.to_string()).collect();
        let list: Vec<String> = liked.unwrap_or_default().iter().map(|s| s.to_string()).collect();
        let q = Query { tab, search, liked_only: liked.is_some(), expanded: &expanded, liked: &list };
        build(&catalog(), &ChainLib::default(), &q)
    }

    fn labels(t: &Tree) -> Vec<(i32, &str)> {
        t.rows.iter().map(|r| (r.depth, r.label.as_str())).collect()
    }

    #[test]
    fn effects_stand_in_their_categories_then_chains_and_plugins() {
        let t = tree(EFFECTS, "", &["cat/Pitch", "b/pitch-shifter", "p", "p/au", "p/au//Acme"], None);
        let l = labels(&t);
        let folders: Vec<_> = l.iter().filter(|(d, _)| *d == 0).map(|(_, n)| *n).collect();
        assert_eq!(folders, [&builtin::EFFECT_CATEGORIES[..], &["Chains", "Plugins"]].concat());
        let pitch = l.iter().position(|r| r.1 == "Pitch").unwrap();
        assert_eq!(l[pitch + 1..pitch + 3], [(1, "Pitch Corrector"), (1, "Pitch Shifter")]);
        assert!(matches!(&t.entries[pitch + 3].item, Some(Item::Preset(d, 0)) if d.id == "pitch-shifter"));
        let units = l.iter().position(|r| r.1 == "Audio Units").unwrap();
        assert_eq!(l[units..], [(1, "Audio Units"), (2, "Acme"), (3, "Crusher"), (2, "Apple"), (1, "VST3"), (1, "CLAP")]);
        assert_eq!(t.rows.last().unwrap().expander, 0, "a format without plugins has nothing to open");
    }

    #[test]
    fn a_search_lists_flat_with_the_place() {
        let t = tree(EFFECTS, "lowp", &[], None);
        assert_eq!((labels(&t), t.rows[0].place.as_str()), (vec![(0, "AULowpass")], "Audio Units · Apple"));
        // The vendor, a sound and a chain are found by name too.
        assert_eq!(labels(&tree(EFFECTS, "acme", &[], None)), [(0, "Crusher")]);
        let sound = tree(INSTRUMENTS, "analog kick", &[], None);
        assert_eq!((sound.rows[0].place.as_str(), sound.count.as_str()), ("Synth · Drums", "1 instrument"));
        assert!(matches!(sound.entries[0].item, Some(Item::BuiltinSynth(Some(_)))));
        assert!(tree(EFFECTS, "bus glue", &[], None).entries.iter().any(|e| matches!(&e.item, Some(Item::Chain(_)))));
        assert_eq!(tree(EFFECTS, "nothing-matches", &[], None).empty.0, "No effects match “nothing-matches”");
    }

    #[test]
    fn liked_rows_are_listed_by_themselves() {
        let t = tree(EFFECTS, "", &[], Some(&["b/echo", "b/synth"]));
        assert_eq!((labels(&t), t.count.as_str()), (vec![(0, "Echo")], "1 liked effect"));
        assert!(t.rows[0].liked);
        assert_eq!(tree(MIDI, "", &[], Some(&["b/echo"])).empty.0, "No liked MIDI effects");
    }

    #[test]
    fn the_synth_opens_into_its_sounds() {
        let id = synth_v2::SYNTH_V2.id;
        let t = tree(INSTRUMENTS, "", &[&format!("b/{id}"), &format!("b/{id}/Bass/")], None);
        let l = labels(&t);
        assert_eq!(l[..2], [(0, "Synth"), (1, "Bass")]);
        assert!(matches!(t.entries[2].item, Some(Item::BuiltinSynth(Some(_)))));
        assert!(l.contains(&(0, "Sampler")) && l.contains(&(0, "Plugins")));
    }
}

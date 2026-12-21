use super::*;
use schema_rs::model::{Palette, PaletteGroup};

#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub enum Source {
    #[default]
    All,
    Favorites,
    Recent,
    Suggested,
    Project(String),
}
impl Source {
    pub(super) fn label(&self) -> (&str, &'static str) {
        match self {
            Self::All => ("All Blocks", "blocks"),
            Self::Favorites => ("Favorites", "bookmark"),
            Self::Recent => ("Recent", "rotate-ccw"),
            Self::Suggested => ("Suggested", "spark"),
            Self::Project(name) => (name, "layers"),
        }
    }
}
impl Filter {
    fn group<'a>(&self, doc: &'a Doc) -> Option<(usize, &'a PaletteGroup)> {
        let Source::Project(name) = &self.source else {
            return None;
        };
        doc.groups()
            .iter()
            .enumerate()
            .find(|(_, g)| &g.name == name)
    }
    pub(super) fn sync(&mut self, doc: &Doc, local: &personal::Personal, t: Option<&Target>) {
        self.order = match &self.source {
            Source::All => vec![],
            Source::Favorites => local.favorites.clone(),
            Source::Recent | Source::Suggested => {
                local.ordered(doc, t, self.source == Source::Suggested)
            }
            Source::Project(_) => match self.group(doc) {
                Some((_, group)) => group.blocks.clone(),
                None => {
                    self.source = Source::All;
                    vec![]
                }
            },
        };
    }
    pub fn empty(&self) -> &str {
        if self.query.trim().is_empty() && self.category.is_empty() && self.tag.is_empty() {
            match self.source {
                Source::Favorites => return "Bookmark Blocks to save them here",
                Source::Recent | Source::Suggested => return "Insert Blocks to build this list",
                Source::Project(_) if self.order.is_empty() => {
                    return "Use … on a Block to add it here";
                }
                Source::Project(_) => return "No available Blocks in this group",
                _ => (),
            }
        }
        "No matching Blocks"
    }
}
impl Doc {
    pub(crate) fn palette(&self) -> Option<&Palette> {
        self.source.as_ref()?.palette.as_ref()
    }
    fn groups(&self) -> &[PaletteGroup] {
        self.palette().map_or(&[], |p| p.groups.as_slice())
    }
}

fn row(action: &str, label: impl Into<String>) -> (String, String) {
    (format!("shelf:{action}"), label.into())
}
fn moves(rows: &mut Vec<(String, String)>, kind: &str, key: &str, i: usize, len: usize) {
    if i > 0 {
        rows.push(row(&format!("{kind}up:{key}"), "Move earlier"))
    }
    if i + 1 < len {
        rows.push(row(&format!("{kind}down:{key}"), "Move later"))
    }
}
fn shift<T>(items: &mut [T], i: usize, action: &str) -> Result<(), String> {
    let j = if action.ends_with("up") {
        i.saturating_sub(1)
    } else {
        i + 1
    };
    if j >= items.len() {
        return Err("Already last".into());
    }
    items.swap(i, j);
    Ok(())
}
impl Studio {
    pub fn refresh_sources(&mut self) {
        if self.browser.filter.source != Source::All {
            self.refresh_library()
        }
        if let Some(p) = &mut self.picker
            && p.filter.source != Source::All
        {
            p.filter
                .sync(&self.doc, &self.browser.personal, Some(&p.target));
            p.filter();
        }
    }
    pub fn reset_block_context(&mut self) {
        self.browser.personal.forget_links();
        self.refresh_sources()
    }
    fn switch_source(&mut self, source: Source) {
        if let Some(p) = &mut self.picker {
            p.filter.source = source;
            p.filter
                .sync(&self.doc, &self.browser.personal, Some(&p.target));
            p.filter()
        } else {
            self.browser.filter.source = source;
            self.refresh_library()
        }
    }
    fn source_list(&mut self) {
        let mut rows = vec![
            row("all", "All Blocks"),
            row("favorites", "Favorites"),
            row("recent", "Recent"),
            row("suggest", "Suggested"),
        ];
        let groups = self.doc.groups();
        if groups.len() > 4 {
            rows.push(row("groups:0", "Project palettes…"))
        } else {
            for (i, g) in groups.iter().enumerate() {
                rows.push(row(
                    &format!("open:{i}"),
                    format!("{}  ·  {}", g.name, g.blocks.len()),
                ))
            }
        }
        if self.picker.is_none() {
            if self.browser.filter.group(&self.doc).is_some() {
                rows.push(row("manage", "Edit this group…"))
            }
            rows.push(row("new", "New project group…"));
            if !self.browser.personal.history.is_empty() {
                rows.push(row("forget", "Clear local history…"))
            }
        }
        self.menu(rows)
    }
    fn group_list(&mut self, page: usize, block: &str) {
        let groups = self.doc.groups();
        let mut rows = vec![];
        let nav = |n| format!("groups:{n}:{block}");
        if page > 0 {
            rows.push(row(&nav(page - 1), "Previous groups"))
        }
        for (i, g) in groups.iter().enumerate().skip(page * 6).take(6) {
            let action = if block.is_empty() {
                format!("open:{i}")
            } else {
                format!("include:{i}:{block}")
            };
            let prefix = if g.blocks.iter().any(|x| x == block) {
                "✓  "
            } else {
                ""
            };
            rows.push(row(
                &action,
                format!("{prefix}{}  ·  {}", g.name, g.blocks.len()),
            ))
        }
        if (page + 1) * 6 < groups.len() {
            rows.push(row(&nav(page + 1), "More groups…"))
        }
        if !block.is_empty() {
            rows.push(row(&format!("new:{block}"), "New project group…"))
        }
        self.menu(rows)
    }
    fn block_actions(&mut self, key: &str) {
        let mut rows = vec![];
        let fav = &self.browser.personal.favorites;
        let known = index().iter().any(|b| b.key == key);
        if known {
            rows.push(row(
                &format!("star:{key}"),
                if self.favorite(key) {
                    "Remove favorite"
                } else {
                    "Add favorite"
                },
            ));
            if self.browser.filter.source == Source::Favorites
                && let Some(i) = fav.iter().position(|b| b == key)
            {
                moves(&mut rows, "fav", key, i, fav.len())
            }
        }
        if let Some((_, g)) = self.browser.filter.group(&self.doc)
            && let Some(i) = g.blocks.iter().position(|k| k == key)
        {
            moves(&mut rows, "block", key, i, g.blocks.len());
            rows.push(row(&format!("exclude:{key}"), "Remove from group"))
        }
        rows.push(row(&format!("groups:0:{key}"), "Add to project group…"));
        if known {
            if select_block::modes(key).is_some(){
                rows.push((format!("presets:{key}"),"Insert by Mode…".into()));
            }
            rows.push((format!("guide:{key}"), "Block help".into()))
        }
        self.menu(rows)
    }
    fn active_group(&self) -> Result<(usize, &PaletteGroup), String> {
        self.browser
            .filter
            .group(&self.doc)
            .ok_or("Choose a project group".into())
    }
    fn save_palette(&mut self, p: Palette) -> Result<(), String> {
        let mut next = self.doc.clone();
        let mut a = next
            .authored()?
            .authoring
            .unwrap_or(serde_json::from_value(json!({"version":1})).map_err(|e| e.to_string())?);
        a.palette = (!p.groups.is_empty()).then_some(p);
        next.project.authoring = Some(a);
        self.commit(next, "Project palette updated")
    }
    pub fn name_group(&mut self, x: &str, name: &str) -> Result<(), String> {
        let name = name.trim().to_owned();
        let mut palette = self.doc.palette().cloned().unwrap_or_default();
        if x == "rename" {
            let (i, _) = self.active_group()?;
            palette.groups[i].name = name.clone();
        } else {
            let blocks = x
                .strip_prefix("new:")
                .filter(|k| !k.is_empty())
                .into_iter()
                .map(str::to_owned)
                .collect();
            palette.groups.push(PaletteGroup {
                name: name.clone(),
                blocks,
            })
        }
        self.save_palette(palette)?;
        self.switch_source(Source::Project(name));
        Ok(())
    }
    pub fn shelf_action(&mut self, x: &str) -> Result<(), String> {
        let (op, key) = x.split_once(':').unwrap_or((x, ""));
        let number = |k: &str| k.parse::<usize>().map_err(|_| "Choose a group");
        match op {
            "list" => self.source_list(),
            "all" => self.switch_source(Source::All),
            "favorites" => self.switch_source(Source::Favorites),
            "recent" => self.switch_source(Source::Recent),
            "suggest" => self.switch_source(Source::Suggested),
            "open" => self.switch_source(Source::Project(
                self.doc
                    .groups()
                    .get(number(key)?)
                    .ok_or("Group unavailable")?
                    .name
                    .clone(),
            )),
            "more" => self.block_actions(key),
            "forget" => self.menu(vec![
                row("clear", "Clear recent & suggested"),
                row("list", "Cancel"),
            ]),
            "star" | "favup" | "favdown" | "clear" => {
                let fav = &mut self.browser.personal.favorites;
                if op == "clear" {
                    self.browser.personal.history.clear()
                } else if let Some(i) = fav.iter().position(|k| k == key) {
                    if op == "star" {
                        fav.remove(i);
                    } else {
                        shift(fav, i, op)?
                    }
                } else if op == "star" && index().iter().any(|b| b.key == key) {
                    fav.push(key.into())
                }
                if op == "clear" || self.browser.filter.source == Source::Favorites {
                    self.refresh_library()
                }
                if let Some(p) = &mut self.picker
                    && p.filter.source == Source::Favorites
                {
                    p.filter
                        .sync(&self.doc, &self.browser.personal, Some(&p.target));
                    p.filter();
                }
                self.browser.personal.save()?
            }
            "groups" => {
                let (page, block) = key.split_once(':').unwrap_or((key, ""));
                self.group_list(number(page)?, block)
            }
            "new" => self.begin(
                &format!("shelf:new:{key}"),
                "New project group",
                String::new(),
            ),
            "rename" => self.begin(
                "shelf:rename",
                "Rename project group",
                self.active_group()?.1.name.clone(),
            ),
            "manage" => {
                let (i, g) = self.active_group()?;
                let mut rows = vec![row("rename", "Rename group…")];
                moves(&mut rows, "group", "", i, self.doc.groups().len());
                let missing = g
                    .blocks
                    .iter()
                    .filter(|k| !index().iter().any(|b| b.key == *k))
                    .count();
                if missing > 0 {
                    rows.push(row("missing:0", format!("Unavailable Blocks · {missing}")))
                }
                rows.push(row("delete", "Remove group…"));
                self.menu(rows)
            }
            "missing" => {
                let page = number(key)?;
                let mut rows = vec![];
                let missing: Vec<_> = self
                    .active_group()?
                    .1
                    .blocks
                    .iter()
                    .filter(|k| !index().iter().any(|b| b.key == *k))
                    .collect();
                if page > 0 {
                    rows.push(row(&format!("missing:{}", page - 1), "Previous"))
                }
                for k in missing.iter().skip(page * 6).take(6) {
                    rows.push(row(&format!("more:{k}"), k.to_string()))
                }
                if (page + 1) * 6 < missing.len() {
                    rows.push(row(&format!("missing:{}", page + 1), "Next"))
                }
                self.menu(rows)
            }
            "delete" => self.menu(vec![
                row("confirm", format!("Remove {}", self.active_group()?.1.name)),
                row("manage", "Cancel"),
            ]),
            "include" => {
                let (i, k) = key.split_once(':').ok_or("Choose a Block")?;
                let mut palette = self.doc.palette().cloned().ok_or("Choose a group")?;
                let g = palette
                    .groups
                    .get_mut(number(i)?)
                    .ok_or("Group unavailable")?;
                if g.blocks.iter().any(|x| x == k) {
                    return Err("Already in this group".into());
                }
                g.blocks.push(k.into());
                self.save_palette(palette)?
            }
            "confirm" | "groupup" | "groupdown" | "exclude" | "blockup" | "blockdown" => {
                let (i, g) = self.active_group()?;
                let mut palette = self.doc.palette().cloned().unwrap();
                match op {
                    "confirm" => {
                        palette.groups.remove(i);
                    }
                    "groupup" | "groupdown" => shift(&mut palette.groups, i, op)?,
                    _ => {
                        let at = g
                            .blocks
                            .iter()
                            .position(|k| k == key)
                            .ok_or("Block unavailable")?;
                        let items = &mut palette.groups[i].blocks;
                        if op == "exclude" {
                            items.remove(at);
                        } else {
                            shift(items, at, op)?
                        }
                    }
                }
                self.save_palette(palette)?
            }
            _ => return Err("Unknown Block action".into()),
        }
        Ok(())
    }
}

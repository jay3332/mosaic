//! The icon and the list of languages, with the tables through which Android finds them.

use super::xml::{Element, Proto, Texts, Value};
use crate::icon::Icon;
use crate::{App, Error};

/// A configuration for which there is a version of a resource.
#[derive(Clone, Copy, Default)]
struct Config {
    density: u16,
    /// The first version of Android that takes it.
    since: u16,
}

enum Content {
    File { path: String, is_png: bool },
    Color(u32),
}

struct Entry {
    name: &'static str,
    values: Vec<(Config, Content)>,
}

/// All resources of an app.
pub(super) struct Resources {
    types: Vec<(&'static str, Vec<Entry>)>,
    pub pictures: Vec<(String, Vec<u8>)>,
    pub documents: Vec<(String, Element)>,
    pub icon: Option<Value>,
    pub languages: Option<Value>,
}

/// Pixels for each unit, as names and numbers.
const DENSITIES: [(&str, u16); 5] = [
    ("mdpi", 160),
    ("hdpi", 240),
    ("xhdpi", 320),
    ("xxhdpi", 480),
    ("xxxhdpi", 640),
];

impl Resources {
    pub fn new(app: &App) -> Result<Resources, Error> {
        let mut out = Resources {
            types: Vec::new(),
            pictures: Vec::new(),
            documents: Vec::new(),
            icon: None,
            languages: None,
        };
        if let Some(icon) = Icon::new(app)? {
            let [r, g, b] = icon.background()?.map(u32::from);
            let color = 0xff00_0000 | r << 16 | g << 8 | b;
            let color = vec![(Config::default(), Content::Color(color))];
            let entry = |name, values| Entry { name, values };
            let background = out.add("color", vec![entry("icon_background", color)]);
            let (mut whole, mut front) = (Vec::new(), Vec::new());
            for (name, density) in DENSITIES {
                let config = Config { density, since: 0 };
                let size = |units: u32| units * u32::from(density) / 160;
                let mut add = |file: &str, png: Vec<u8>, to: &mut Vec<_>| {
                    let path = format!("res/mipmap-{name}-v4/{file}.png");
                    let is_png = true;
                    to.push((
                        config,
                        Content::File {
                            path: path.clone(),
                            is_png,
                        },
                    ));
                    out.pictures.push((path, png));
                };
                add("icon", icon.png(size(48))?, &mut whole);
                // From Android 8, launchers give icons their shape, and need a picture that is larger than what they show.
                add("icon_front", icon.foreground_png(size(108))?, &mut front);
            }
            let path = "res/mipmap-anydpi-v26/icon.xml".to_owned();
            let any = Config {
                density: 0xfffe,
                since: 26,
            };
            let is_png = false;
            whole.push((
                any,
                Content::File {
                    path: path.clone(),
                    is_png,
                },
            ));
            let first = out.add(
                "mipmap",
                vec![entry("icon", whole), entry("icon_front", front)],
            );
            let layer = |name, number| Element::new(name).with("drawable", Value::Resource(number));
            let layers = Element::new("adaptive-icon")
                .child(layer("background", background))
                .child(layer("foreground", first + 1));
            out.documents.push((path, layers));
            out.icon = Some(Value::Resource(first));
        }
        if app.languages.len() > 1 {
            let path = "res/xml/languages.xml".to_owned();
            let mut list = Element::new("locale-config");
            for language in &app.languages {
                list.push(Element::new("locale").with("name", language.as_str()));
            }
            out.documents.push((path.clone(), list));
            let content = Content::File {
                path,
                is_png: false,
            };
            let values = vec![(Config::default(), content)];
            let name = "languages";
            let number = out.add("xml", vec![Entry { name, values }]);
            out.languages = Some(Value::Resource(number));
        }
        Ok(out)
    }

    /// Adds a type, and gives the number of its first entry.
    fn add(&mut self, name: &'static str, entries: Vec<Entry>) -> u32 {
        self.types.push((name, entries));
        0x7f00_0000 | (self.types.len() as u32) << 16
    }

    /// `resources.arsc`, or nothing when there are none.
    pub fn table(&self, package: &str) -> Option<Vec<u8>> {
        if self.types.is_empty() {
            return None;
        }
        let mut values = Texts::default();
        let mut types = Texts::default();
        let mut names = Texts::default();
        let mut body = Vec::new();
        for (number, (name, entries)) in (1u32..).zip(&self.types) {
            types.all.push((*name).to_owned());
            let has_density = |c: &Config| c.density != 0;
            // First, for each entry, in what its versions differ.
            let mut configs: Vec<Config> = Vec::new();
            let mut spec = vec![number, entries.len() as u32];
            for entry in entries {
                let mut flags = 0;
                for (config, _) in &entry.values {
                    flags |= if has_density(config) { 0x100 } else { 0 };
                    flags |= if config.since > 0 { 0x400 } else { 0 };
                    let is_same =
                        |c: &Config| (c.density, c.since) == (config.density, config.since);
                    if !configs.iter().any(is_same) {
                        configs.push(*config);
                    }
                }
                spec.push(flags);
            }
            piece(&mut body, 0x0202, 16, &spec);
            for config in configs {
                let mut starts = Vec::new();
                let mut data = Vec::new();
                for entry in entries {
                    let is_same = |v: &&(Config, Content)| {
                        (v.0.density, v.0.since) == (config.density, config.since)
                    };
                    let Some((_, content)) = entry.values.iter().find(is_same) else {
                        starts.push(u32::MAX);
                        continue;
                    };
                    starts.push(data.len() as u32);
                    let (kind, value) = match content {
                        Content::File { path, .. } => (3, values.number(path)),
                        Content::Color(color) => (0x1c, *color),
                    };
                    for v in [8, names.number(entry.name), 8 | kind << 24, value] {
                        data.extend(v.to_le_bytes());
                    }
                }
                const HEAD: u32 = 20 + 64;
                let mut words = vec![number, starts.len() as u32, HEAD + 4 * starts.len() as u32];
                let mut fields = [0u32; 16];
                fields[0] = 64;
                fields[3] = u32::from(config.density) << 16;
                // Android 1.6 was the first that knew densities, and the tools always say so.
                let since = if config.since == 0 && has_density(&config) {
                    4
                } else {
                    config.since
                };
                fields[6] = since.into();
                words.extend(fields);
                words.extend(starts);
                words.extend(data.as_chunks().0.iter().map(|w| u32::from_le_bytes(*w)));
                piece(&mut body, 0x0201, HEAD as u16, &words);
            }
        }
        const HEAD: u32 = 288;
        let (types, names) = (types.pool(false), names.pool(true));
        let mut out = Vec::new();
        out.extend([0x00, 0x02]);
        out.extend((HEAD as u16).to_le_bytes());
        let size = HEAD as usize + types.len() + names.len() + body.len();
        out.extend((size as u32).to_le_bytes());
        out.extend(0x7fu32.to_le_bytes());
        let mut name: Vec<u8> = package
            .encode_utf16()
            .take(127)
            .flat_map(u16::to_le_bytes)
            .collect();
        name.resize(256, 0);
        out.extend(name);
        for v in [HEAD, 0, HEAD + types.len() as u32, 0, 0] {
            out.extend(v.to_le_bytes());
        }
        out.extend(types);
        out.extend(names);
        out.extend(body);
        let values = values.pool(true);
        let mut all = vec![2, 0, 12, 0];
        all.extend(((12 + values.len() + out.len()) as u32).to_le_bytes());
        all.extend(1u32.to_le_bytes());
        all.extend(values);
        all.extend(out);
        Some(all)
    }

    /// The same for an `.aab`.
    pub fn proto(&self, package: &str) -> Option<Vec<u8>> {
        if self.types.is_empty() {
            return None;
        }
        let number = |v: u32| Proto::default().int(1, v);
        let mut all = Proto::default().message(1, number(0x7f)).text(2, package);
        for (i, (name, entries)) in (1u32..).zip(&self.types) {
            let mut one = Proto::default().message(1, number(i)).text(2, name);
            for (i, entry) in (0u32..).zip(entries) {
                let mut item = Proto::default().message(1, number(i)).text(2, entry.name);
                for (config, content) in &entry.values {
                    let mut fields = Proto::default();
                    if config.density != 0 {
                        fields = fields.int(18, config.density.into());
                    }
                    if config.since != 0 {
                        fields = fields.int(24, config.since.into());
                    }
                    let content = match content {
                        Content::File { path, is_png } => {
                            let kind = if *is_png { 1 } else { 3 };
                            Proto::default().message(5, Proto::default().text(1, path).int(2, kind))
                        }
                        Content::Color(color) => {
                            Proto::default().message(7, Proto::default().int(9, *color))
                        }
                    };
                    let value = Proto::default().message(4, content);
                    item = item.message(6, Proto::default().message(1, fields).message(2, value));
                }
                one = one.message(3, item);
            }
            all = all.message(3, one);
        }
        Some(Proto::default().message(2, all).0)
    }
}

/// A piece of the table, whose head is longer than that of most.
fn piece(out: &mut Vec<u8>, kind: u16, head: u16, words: &[u32]) {
    out.extend(kind.to_le_bytes());
    out.extend(head.to_le_bytes());
    out.extend((words.len() as u32 * 4 + 8).to_le_bytes());
    words.iter().for_each(|w| out.extend(w.to_le_bytes()));
}

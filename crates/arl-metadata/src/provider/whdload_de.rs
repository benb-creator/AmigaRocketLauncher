//! whdload.de: the page of a WHDLoad install, for its ids, the memory its slaves need and the
//! keys and cheats of its readme.

use std::time::SystemTime;

use arl_model::{
    ControlDevice, ControlLine, Credit, Format, KnownId, Language, Link, MetadataRecord,
    PartialDate, ProviderId, SettingKey, SettingValue, Text, Year,
};
use arl_net::{HttpError, Request, WorkContext};

use crate::index::Reference;
use crate::provider::wikidata::{encode, timestamp};
use crate::{Clues, KnownGame, Provider, ProviderError};

/// The install pages of whdload.de.
pub struct WhdloadDe;

impl WhdloadDe {
    pub const ID: &'static str = "whdload-de";
    const PAGES: &'static str = "https://whdload.de/games/";

    /// The install of the copy: a WHDLoad name of the game that is one of the copy's slaves, else
    /// one that is a demo exactly when the copy is (Wikidata names the demo install now and then),
    /// else the copy's first slave.
    fn install(known: Option<&KnownGame>, clues: &Clues) -> Option<String> {
        let slaves: Vec<&str> = clues
            .slaves
            .iter()
            .map(|slave| Reference::slave_name(slave))
            .collect();
        let names: Vec<&str> = known
            .iter()
            .flat_map(|known| &known.ids)
            .filter_map(|id| id.0.strip_prefix("whdload:"))
            .collect();
        let demo = |name: &&str| name.to_ascii_lowercase().ends_with("demo");
        names
            .iter()
            .find(|name| slaves.iter().any(|slave| slave.eq_ignore_ascii_case(name)))
            .or_else(|| names.iter().find(|name| demo(name) == clues.name.demo))
            .or(names.first())
            .or(slaves.first())
            .filter(|name| !name.is_empty() && !name.contains(['/', '\\', '.']))
            .map(|name| name.to_string())
    }
}

impl Provider for WhdloadDe {
    fn id(&self) -> ProviderId {
        ProviderId(WhdloadDe::ID.into())
    }

    /// The pages state no licence; texts are kept with the page's address.
    fn credit(&self) -> Credit {
        Credit {
            provider: self.id(),
            name: "WHDLoad (whdload.de)".to_string(),
            licence: None,
            address: Some("https://whdload.de/".to_string()),
        }
    }

    /// One request for the page of the copy's install; only for WHDLoad copies.
    fn record(
        &self,
        known: Option<&KnownGame>,
        clues: &Clues,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        if clues.format != Format::Whdload {
            return Ok(None);
        }
        let Some(install) = WhdloadDe::install(known, clues) else {
            return Ok(None);
        };
        let address = format!("{}{}.html", WhdloadDe::PAGES, encode(&install));
        ctx.checkpoint()?;
        let response = match ctx.http().get(&Request::new(address.as_str())) {
            Err(HttpError::Status(404)) => return Ok(None),
            response => response?,
        };
        let page = Page::parse(&String::from_utf8_lossy(&response.body));
        if page.title.is_none() {
            return Err(ProviderError::Format(format!("{address}: no install page")));
        }
        Ok(Some(page.record(&install, address, clues)))
    }
}

/// What an install page says.
#[derive(Debug, Default, PartialEq)]
struct Page {
    /// "Turrican II: The Final Fight", from the heading.
    title: Option<String>,
    /// "Factor 5/Rainbow Arts".
    companies: Option<String>,
    /// The year after "©" in the readme.
    year: Option<Year>,
    /// Hall of Light and Lemon Amiga ids.
    ids: Vec<KnownId>,
    /// The text of the readme.
    readme: String,
    slaves: Vec<Slave>,
}

/// A slave of the install and the chip memory it needs.
#[derive(Debug, PartialEq)]
struct Slave {
    /// "Turrican2CDTV", without ".Slave".
    name: String,
    chip_kib: Option<u32>,
}

impl Page {
    /// Reads the parts of the HTML page the record needs; what is missing stays empty.
    fn parse(html: &str) -> Page {
        let lower = html.to_ascii_lowercase();
        let between = |start: &str, end: &str| -> Option<&str> {
            let from = lower.find(start)? + start.len();
            let to = from + lower[from..].find(end)?;
            Some(&html[from..to])
        };
        let (title, companies) = match between("<h3>", "</h3>").map(Page::text) {
            Some(heading) => match heading
                .strip_suffix(')')
                .and_then(|rest| rest.rsplit_once(" ("))
            {
                Some((title, companies)) => (Some(title.to_string()), Some(companies.to_string())),
                None => (Some(heading), None),
            },
            None => (None, None),
        };
        let readme = between("<pre>", "</pre>")
            .map(Page::text)
            .unwrap_or_default();
        let year = readme.split('©').skip(1).find_map(|after| {
            let digits: String = after
                .chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(char::is_ascii_digit)
                .collect();
            digits
                .parse::<u16>()
                .ok()
                .filter(|year| digits.len() == 4 && (1970..=2030).contains(year))
                .map(Year)
        });
        let mut ids = Vec::new();
        for (label, site) in [(">hall of light<", "hol"), (">lemon amiga<", "lemon")] {
            let Some(row) = lower.find(label).map(|at| at + label.len()) else {
                continue;
            };
            let end = row + lower[row..].find("</tr>").unwrap_or(lower.len() - row);
            let text = Page::text(&html[row..end]);
            for number in text.split(|c: char| !c.is_ascii_digit()) {
                if !number.is_empty() && number.len() <= 9 {
                    ids.push(KnownId(format!("{site}:{number}").into()));
                }
            }
        }
        // One `<b>` per slave in its table; `lower` has the offsets of `html`.
        let table = lower.find("slave information").unwrap_or(lower.len());
        let starts: Vec<usize> = lower[table..]
            .match_indices("<b>")
            .map(|(at, tag)| table + at + tag.len())
            .collect();
        let slaves = starts
            .iter()
            .enumerate()
            .filter_map(|(n, &start)| {
                let end = starts
                    .get(n + 1)
                    .map_or(lower.len(), |next| next - "<b>".len());
                Slave::parse(&lower[start..end], &html[start..end])
            })
            .collect();
        Page {
            title,
            companies,
            year,
            ids,
            readme,
            slaves,
        }
    }

    /// Text of HTML: tags removed, character references replaced.
    fn text(html: &str) -> String {
        let mut text = String::with_capacity(html.len());
        let mut rest = html;
        while let Some(at) = rest.find(['<', '&']) {
            text.push_str(&rest[..at]);
            rest = &rest[at..];
            if rest.starts_with('<') {
                rest = rest.find('>').map_or("", |end| &rest[end + 1..]);
                continue;
            }
            let reference = rest
                .find(';')
                .filter(|&end| end <= 8)
                .map(|end| &rest[1..end]);
            let character = reference.and_then(|reference| match reference {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "nbsp" => Some(' '),
                "copy" => Some('©'),
                _ => char::from_u32(reference.strip_prefix('#')?.parse().ok()?),
            });
            match (character, reference) {
                (Some(character), Some(reference)) => {
                    text.push(character);
                    rest = &rest[reference.len() + 2..];
                }
                _ => {
                    text.push('&');
                    rest = &rest[1..];
                }
            }
        }
        text.push_str(rest);
        text.trim().to_string()
    }

    /// The items of the readme's lists ("- press F10 to quit"), each on one line.
    fn items(text: &str) -> Vec<String> {
        let mut items: Vec<String> = Vec::new();
        let mut open = false;
        for line in text.lines() {
            let line = line.trim();
            if let Some(item) = line.strip_prefix("- ") {
                items.push(item.trim().to_string());
                open = true;
            } else if line.is_empty() || line.ends_with(':') || line.chars().all(|c| c == '-') {
                open = false;
            } else if open && let Some(last) = items.last_mut() {
                last.push(' ');
                last.push_str(line);
            }
        }
        items
    }

    /// The items of the "Features" list, the quit key left out: ARL sets its own.
    fn features(&self) -> Vec<String> {
        let start = self.readme.lines().position(|line| {
            let line = line.trim().trim_end_matches(':');
            line.eq_ignore_ascii_case("features")
        });
        let Some(start) = start else {
            return Vec::new();
        };
        // The list ends at the first empty line after its items.
        let lines: Vec<&str> = self.readme.lines().skip(start + 1).collect();
        let first = lines
            .iter()
            .position(|line| line.trim().starts_with("- "))
            .unwrap_or(lines.len());
        let end = lines[first..]
            .iter()
            .position(|line| line.trim().is_empty())
            .map_or(lines.len(), |end| first + end);
        Page::items(&lines[first..end].join("\n"))
            .into_iter()
            .filter(|item| !item.to_ascii_lowercase().contains("quit"))
            .collect()
    }

    /// Keys in the readme's lists: "press P to pause", "HELP skips to next level". Quitting is
    /// left out: ARL sets its own quit key.
    fn controls(&self) -> Vec<ControlLine> {
        const NAMED: [&str; 8] = [
            "HELP",
            "DEL",
            "ESC",
            "TAB",
            "SPACE",
            "RETURN",
            "ENTER",
            "BACKSPACE",
        ];
        let named = |word: &str| {
            NAMED.contains(&word)
                || word
                    .strip_prefix('F')
                    .and_then(|n| n.parse::<u8>().ok())
                    .is_some_and(|n| (1..=10).contains(&n))
        };
        let key = |word: &str| {
            named(&word.to_ascii_uppercase())
                || word.len() == 1 && word.bytes().all(|b| b.is_ascii_alphanumeric())
        };
        let action = |text: &str| {
            let end = text.find(['.', ',', ';', '(']).unwrap_or(text.len());
            Some(text[..end].trim().to_string())
                .filter(|action| !action.is_empty() && action.len() <= 60)
        };
        let mut controls: Vec<ControlLine> = Vec::new();
        for item in Page::items(&self.readme) {
            let words: Vec<&str> = item.split_whitespace().collect();
            let mut found = Vec::new();
            // "press <key> [or <key>] to <action>"
            for (at, word) in words.iter().enumerate() {
                if !word.eq_ignore_ascii_case("press") {
                    continue;
                }
                let mut keys = Vec::new();
                let mut next = at + 1;
                while let Some(word) = words.get(next).filter(|word| key(word)) {
                    keys.push(word.to_ascii_uppercase());
                    next += 1;
                    if words.get(next) != Some(&"or") {
                        break;
                    }
                    next += 1;
                }
                if !keys.is_empty() && words.get(next) == Some(&"to") {
                    let text = words[next + 1..].join(" ");
                    if let Some(action) = action(&text) {
                        found.extend(keys.into_iter().map(|key| (key, action.clone())));
                    }
                }
            }
            // "<KEY> skips to next level": a named key as written, then a word in lower case.
            if let [first, second, ..] = words.as_slice()
                && named(first)
                && second.starts_with(|c: char| c.is_ascii_lowercase())
                && let Some(action) = action(&words[1..].join(" "))
            {
                found.push((first.to_string(), action));
            }
            for (input, action) in found {
                let lower = action.to_ascii_lowercase();
                let quits = lower.starts_with("quit") || lower.starts_with("exit");
                if !quits && !controls.iter().any(|control| control.input == input) {
                    controls.push(ControlLine {
                        device: ControlDevice::Keyboard,
                        input,
                        action,
                    });
                }
            }
        }
        controls
    }

    fn record(&self, install: &str, address: String, clues: &Clues) -> MetadataRecord {
        let mut record = MetadataRecord::new(
            ProviderId(WhdloadDe::ID.into()),
            timestamp(SystemTime::now()),
        );
        record.title = self.title.clone();
        record.date = self.year.map(|year| PartialDate {
            year,
            month: None,
            day: None,
        });
        // "Factor 5/Rainbow Arts" names developer and publisher in no fixed order.
        record.publisher = self
            .companies
            .clone()
            .filter(|companies| !companies.contains('/'));
        record.ids = self.ids.clone();
        record
            .ids
            .push(KnownId(format!("whdload:{install}").into()));
        let features = self.features();
        if !features.is_empty() {
            let lines: Vec<String> = features.iter().map(|item| format!("- {item}")).collect();
            record.instructions = Some(Text {
                language: Language::parse("en"),
                text: lines.join("\n"),
                licence: None,
                address: Some(address.clone()),
            });
        }
        record.controls = self.controls();
        // The copy's slave, else the install's main one; chip memory beyond 512 KiB is a need a
        // smaller machine cannot meet. Less is no reason to change the machine.
        let slave = clues
            .slaves
            .iter()
            .map(|slave| Reference::slave_name(slave))
            .chain([install])
            .find_map(|name| {
                self.slaves
                    .iter()
                    .find(|slave| slave.name.eq_ignore_ascii_case(name))
            });
        let chip = slave
            .and_then(|slave| slave.chip_kib)
            .filter(|&kib| kib > 512);
        if let Some(kib) = chip {
            let size = if kib > 1024 { 2048 } else { 1024 };
            record
                .settings
                .push((SettingKey::ChipMemory, SettingValue::Kilobytes(size)));
        }
        record.links.push(Link {
            name: "whdload.de".to_string(),
            address,
        });
        record
    }
}

impl Slave {
    /// The part of the slave table after a `<b>`: "Turrican2.Slave</b> - … required Chip Memory
    /// </td><td>512 KiB ($80000)"; `lower` is the same text in lower case.
    fn parse(lower: &str, html: &str) -> Option<Slave> {
        let end = lower.find("</b>")?;
        let name = Page::text(&html[..end]);
        let at = name
            .len()
            .checked_sub(6)
            .filter(|&at| name.is_char_boundary(at))?;
        if !name[at..].eq_ignore_ascii_case(".slave") {
            return None;
        }
        const CHIP: &str = "required chip memory</td><td>";
        let chip_kib = lower.find(CHIP).and_then(|at| {
            let value = &lower[at + CHIP.len()..];
            let digits: String = value.chars().take_while(char::is_ascii_digit).collect();
            digits
                .parse()
                .ok()
                .filter(|_| value[digits.len()..].trim_start().starts_with("kib"))
        });
        Some(Slave {
            name: name[..at].to_string(),
            chip_kib,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use arl_formats::FileName;
    use arl_model::Hashes;
    use arl_testkit::StickTree;

    use super::*;
    use crate::index::tests::{Context, fixtures};

    fn pages() -> PathBuf {
        fixtures().join("http/whdload.de")
    }

    fn id(text: &str) -> KnownId {
        KnownId(text.into())
    }

    fn clues(file: &str, slaves: &[&str]) -> Clues {
        Clues {
            name: FileName::parse(file).name,
            format: Format::Whdload,
            slaves: slaves.iter().map(|slave| slave.to_string()).collect(),
            hashes: vec![Hashes::default()],
            embedded_ids: Vec::new(),
        }
    }

    fn known(ids: &[&str]) -> KnownGame {
        KnownGame {
            id: id(ids[0]),
            ids: ids.iter().map(|text| id(text)).collect(),
            title: String::new(),
            year: None,
            publisher: None,
        }
    }

    #[test]
    fn the_install_page_gives_ids_texts_and_keys() {
        let ctx = Context::new(&pages());
        let record = WhdloadDe
            .record(
                Some(&known(&["hol:1535", "whdload:Turrican2"])),
                &clues("Turrican2_v2.3_0029.lha", &["Turrican2.Slave"]),
                &ctx,
            )
            .unwrap()
            .unwrap();
        assert_eq!(record.provider, ProviderId("whdload-de".into()));
        assert_eq!(
            record.title.as_deref(),
            Some("Turrican II: The Final Fight")
        );
        assert_eq!(record.date.unwrap().year, Year(1991));
        // Two companies in no fixed order are no publisher.
        assert_eq!(record.publisher, None);
        assert_eq!(
            record.ids,
            ["hol:1535", "hol:1536", "lemon:1081", "whdload:Turrican2"].map(id)
        );
        let instructions = record.instructions.unwrap();
        assert!(instructions.text.contains(
            "- cheat: press SPACE in the titles for the music menu, then press 1, 4, 2, ESC, ESC."
        ));
        assert!(instructions.text.contains("Custom1=1 to skip it always"));
        assert!(!instructions.text.contains("F10"));
        assert!(!instructions.text.contains("adf image"));
        assert_eq!(
            instructions.address.as_deref(),
            Some("https://whdload.de/games/Turrican2.html")
        );
        assert_eq!(
            record.links[0].address,
            "https://whdload.de/games/Turrican2.html"
        );
        // The slaves need 512 KiB of chip memory: no setting.
        assert!(record.settings.is_empty());
        // "press F10 to quit" is left out, a key of the level select is not.
        assert_eq!(
            record.controls,
            [ControlLine {
                device: ControlDevice::Keyboard,
                input: "TAB".to_string(),
                action: "start the game at the beginning of that world".to_string(),
            }]
        );
    }

    #[test]
    fn the_install_is_that_of_the_copy() {
        let names = |ids: &[&str], file: &str, slaves: &[&str]| {
            WhdloadDe::install(Some(&known(ids)), &clues(file, slaves))
        };
        // Wikidata gives the demo install of the game.
        let ids = ["hol:1535", "whdload:Turrican2Demo", "whdload:Turrican2"];
        assert_eq!(
            names(&ids, "Turrican2.lha", &[]).as_deref(),
            Some("Turrican2")
        );
        assert_eq!(
            names(&ids, "Turrican2Demo.lha", &["Turrican2Demo.slave"]).as_deref(),
            Some("Turrican2Demo")
        );
        assert_eq!(
            names(&ids, "Turrican2 (Demo).lha", &[]).as_deref(),
            Some("Turrican2Demo")
        );
        // Without a known game the copy's slave names it.
        assert_eq!(
            WhdloadDe::install(None, &clues("Agony.lha", &["Agony/Agony.slave"])).as_deref(),
            Some("Agony")
        );
        assert_eq!(WhdloadDe::install(None, &clues("Agony.lha", &[])), None);
        assert_eq!(names(&["whdload:../x"], "x.lha", &[]), None);
    }

    #[test]
    fn other_copies_and_missing_pages_have_no_record() {
        let folder = StickTree::new();
        folder.add_file(
            "answers.txt",
            b"https://whdload.de/games/Missing.html !404\nhttps://whdload.de/games/Busy.html !503\nhttps://whdload.de/games/Other.html other.html\n",
        );
        folder.add_file("other.html", b"<html><body>Not found</body></html>");
        let ctx = Context::new(folder.root());
        let record = |slave: &str| WhdloadDe.record(None, &clues("x.lha", &[slave]), &ctx);
        assert_eq!(record("Missing.slave"), Ok(None));
        assert!(matches!(
            record("Busy.slave"),
            Err(ProviderError::Http(HttpError::Busy { status: 503, .. }))
        ));
        assert!(matches!(
            record("Other.slave"),
            Err(ProviderError::Format(_))
        ));
        let mut floppy = clues("Turrican2.adf", &[]);
        floppy.format = Format::Floppy;
        assert_eq!(
            WhdloadDe.record(Some(&known(&["whdload:Turrican2"])), &floppy, &ctx),
            Ok(None)
        );
    }

    #[test]
    fn memory_needs_and_keys_are_read() {
        // Parts of the pages of The Lost Vikings, Agony and Chaos Engine.
        let page = Page::parse(concat!(
            "<h3>The Lost Vikings (Interplay)</h3>\n",
            "<tr><td align=right>Hall Of Light</td><td><A HREF=\"http://hol.abime.net/925\">925</A></td></tr>\n",
            "<pre> This install applies to \"The Lost Vikings\" &copy; 1992-93 Interplay.\n\n",
            " FEATURES\n --------\n - Quit Option (F10 is default key)\n - press P or SPACE to pause the game\n",
            " - trainer: press\n   T to toggle infinite energy\n\n",
            " version 1.0 (2002) done by JOTD:\n - HELP skips to next level\n - ESC quits the game\n - F1 Toggles music\n</pre>\n",
            "<tr><th colspan=2>WHDLoad Slave information</th></tr>\n",
            "<tr><td colspan=2 align=center><b>LostVikings.slave</b> - 3640 bytes</td></tr>\n",
            "<tr><td valign=top align=right>required Chip Memory</td><td>1024 KiB ($100000)</td></tr>\n",
            "<tr><td colspan=2 align=center><b>LostVikingsCD32.Slave</b> - 3640 bytes</td></tr>\n",
            "<tr><td valign=top align=right>required Chip Memory</td><td>2044 KiB ($1ff000)</td></tr>\n",
        ));
        assert_eq!(page.title.as_deref(), Some("The Lost Vikings"));
        assert_eq!(page.companies.as_deref(), Some("Interplay"));
        assert_eq!(page.year, Some(Year(1992)));
        assert_eq!(page.ids, [id("hol:925")]);
        assert_eq!(
            page.slaves,
            [
                Slave {
                    name: "LostVikings".to_string(),
                    chip_kib: Some(1024)
                },
                Slave {
                    name: "LostVikingsCD32".to_string(),
                    chip_kib: Some(2044)
                },
            ]
        );
        assert_eq!(
            page.features(),
            [
                "press P or SPACE to pause the game",
                "trainer: press T to toggle infinite energy"
            ]
        );
        let controls: Vec<(String, String)> = page
            .controls()
            .into_iter()
            .map(|control| (control.input, control.action))
            .collect();
        assert_eq!(
            controls,
            [
                ("P", "pause the game"),
                ("SPACE", "pause the game"),
                ("T", "toggle infinite energy"),
                ("HELP", "skips to next level"),
            ]
            .map(|(input, action)| (input.to_string(), action.to_string()))
        );

        let record = |slaves: &[&str]| {
            page.record(
                "LostVikings",
                "https://x".to_string(),
                &clues("x.lha", slaves),
            )
        };
        assert_eq!(record(&[]).publisher.as_deref(), Some("Interplay"));
        assert_eq!(
            record(&[]).settings,
            [(SettingKey::ChipMemory, SettingValue::Kilobytes(1024))]
        );
        assert_eq!(
            record(&["LostVikingsCD32.Slave"]).settings,
            [(SettingKey::ChipMemory, SettingValue::Kilobytes(2048))]
        );
        assert!(
            record(&["Other.slave"])
                .settings
                .contains(&(SettingKey::ChipMemory, SettingValue::Kilobytes(1024)))
        );

        assert_eq!(
            Page::text("a &amp; b &lt;c&gt; &#169; &bogus; &"),
            "a & b <c> © &bogus; &"
        );
        assert_eq!(Page::parse("<html>nothing</html>"), Page::default());
    }
}

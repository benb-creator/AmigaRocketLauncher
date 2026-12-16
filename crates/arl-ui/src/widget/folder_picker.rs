//! Asking for folders: the system's folder dialog where the display has one (`Ui::choose_folders`),
//! else `PathEntry`, a line to type a path in.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use arl_media::text::Fit;

use crate::anim::{Animation, Target};
use crate::screen::{Hint, Overlay, Scrim, Transition, canvas_width};
use crate::text::Label;
use crate::texts::{Texts, Word};
use crate::widget::button::{add_plate, set_area, set_position};
use crate::{Action, DisplayError, NodeId, NodeKind, Ui, theme};

/// The answer of a question for folders, until its owner takes it.
type Answer = Arc<Mutex<Option<Result<Vec<PathBuf>, DisplayError>>>>;

/// One question for folders at a time. The owner asks, and takes the answer after each update:
/// the chosen folders, or the path entry to open when there is no folder dialog.
#[derive(Default)]
pub struct FolderPicker {
    answer: Answer,
    /// The title of the path entry.
    title: String,
}

impl FolderPicker {
    /// Opens the system's folder dialog at `start`; several folders with `many`.
    pub fn ask(&mut self, ui: &mut Ui, title: &str, start: Option<&Path>, many: bool) {
        self.title = title.to_string();
        let answer = self.answer.clone();
        ui.choose_folders(start, many, move |chosen| {
            *answer.lock().unwrap_or_else(PoisonError::into_inner) = Some(chosen);
        });
    }

    /// The folders once chosen (none when cancelled). Without a folder dialog, the path entry to
    /// open; it answers in turn.
    pub fn take(&self, texts: &Texts) -> Option<Result<Vec<PathBuf>, PathEntry>> {
        let answer = self
            .answer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        Some(answer.map_err(|error| {
            log::info!("no folder dialog ({error}): the path is typed");
            PathEntry::new(texts, &self.title, self.answer.clone())
        }))
    }
}

/// A card with a line to type a folder's path in, with the physical keyboard; Accept adds the
/// folder if it is there.
pub struct PathEntry {
    title: String,
    /// What is typed; "~" stands for the home folder.
    path: String,
    answer: Answer,
    nodes: Option<Nodes>,
    words: (&'static str, &'static str),
}

struct Nodes {
    root: NodeId,
    title: Label,
    line: Label,
    note: Label,
}

impl PathEntry {
    const WIDTH: f32 = 1200.0;
    const PADDING: f32 = 48.0;
    const HEIGHT: f32 = 320.0;

    fn new(texts: &Texts, title: &str, answer: Answer) -> PathEntry {
        PathEntry {
            title: title.to_string(),
            path: "~/".into(),
            answer,
            nodes: None,
            words: (texts.get(Word::AddFolder), texts.get(Word::Cancel)),
        }
    }

    /// The typed path as a folder, with "~" for the home folder.
    fn folder(&self) -> PathBuf {
        let home = std::env::home_dir().unwrap_or_default();
        match self.path.strip_prefix('~') {
            Some(rest) => home.join(rest.trim_start_matches(['/', '\\'])),
            None => PathBuf::from(&self.path),
        }
    }

    /// Shows the path with a caret, and the note or why the path is no folder.
    fn show(&mut self, ui: &mut Ui, missing: bool) {
        let Some(nodes) = &mut self.nodes else {
            return;
        };
        nodes.line.set_text(ui, &format!("{}|", self.path), None);
        let texts = ui.texts();
        let (note, colour) = match missing {
            true => (texts.fill(Word::FolderMissing, &[&self.path]), theme::ERROR),
            false => (texts.get(Word::TypeFolder).to_string(), theme::TEXT_DIM),
        };
        nodes.note.set_text(ui, &note, None);
        nodes.note.set_colour(ui.scene(), colour);
    }

    fn answer(&self, folders: Vec<PathBuf>) -> Transition {
        *self.answer.lock().unwrap_or_else(PoisonError::into_inner) = Some(Ok(folders));
        Transition::Close
    }
}

impl Overlay for PathEntry {
    fn root(&self) -> NodeId {
        self.nodes
            .as_ref()
            .map_or_else(NodeId::default, |nodes| nodes.root)
    }

    fn enter(&mut self, ui: &mut Ui) {
        ui.input().set_text_entry(true);
        let scene = ui.scene();
        let left = (canvas_width(scene) - Self::WIDTH) / 2.0;
        let top = (theme::HEIGHT - Self::HEIGHT) / 2.0;
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        set_area(scene, root, [left, top, Self::WIDTH, Self::HEIGHT]);
        let area = [0.0, 0.0, Self::WIDTH, Self::HEIGHT];
        add_plate(scene, root, theme::SURFACE, area, theme::RADIUS_DIALOG);
        let inner = Self::WIDTH - 2.0 * Self::PADDING;
        let field = [Self::PADDING, 120.0, inner, 64.0];
        add_plate(scene, root, theme::BG, field, theme::RADIUS_BUTTON);
        let fit = |lines| Fit {
            width: inner - 48.0,
            lines,
            ..Fit::default()
        };
        let mut title = Label::new(scene, root, theme::HEADING, fit(1));
        let line = Label::new(scene, root, theme::BODY, fit(1));
        let note = Label::new(scene, root, theme::META, fit(2));
        set_position(scene, title.root(), Self::PADDING, Self::PADDING);
        set_position(scene, line.root(), Self::PADDING + 24.0, 132.0);
        set_position(scene, note.root(), Self::PADDING, 216.0);
        title.set_text(ui, &self.title, None);
        self.nodes = Some(Nodes {
            root,
            title,
            line,
            note,
        });
        self.show(ui, false);
        let scene = ui.scene();
        scene.node(root).opacity = 0.0;
        ui.animator()
            .animate(root, Target::Opacity(1.0), Animation::DialogIn);
    }

    fn leave(&mut self, ui: &mut Ui) {
        ui.input().set_text_entry(false);
        let root = self.root();
        ui.animator()
            .animate(root, Target::Opacity(0.0), Animation::DialogClose);
    }

    fn update(&mut self, ui: &mut Ui) {
        if let Some(nodes) = &mut self.nodes {
            nodes.title.update(ui);
            nodes.line.update(ui);
            nodes.note.update(ui);
        }
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        match action {
            Action::Text(letter) => {
                self.path.push(*letter);
                self.show(ui, false);
            }
            Action::Delete => {
                self.path.pop();
                self.show(ui, false);
            }
            Action::Accept => {
                let folder = self.folder();
                if folder.is_dir() {
                    return self.answer(vec![folder]);
                }
                self.show(ui, true);
            }
            Action::Back => return self.answer(Vec::new()),
            Action::Quit | Action::Help => return Transition::Pass,
            _ => {}
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let (add, cancel) = self.words;
        vec![
            Hint {
                action: Action::Accept,
                label: add,
            },
            Hint {
                action: Action::Back,
                label: cancel,
            },
        ]
    }

    fn scrim(&self) -> Scrim {
        Scrim::Dialog
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::settings::tests::Bench;

    #[test]
    fn without_a_folder_dialog_the_path_is_typed() {
        let mut bench = Bench::new("folder-picker");
        let mut picker = FolderPicker::default();
        picker.ask(&mut bench.ui, "Where are your Amiga games?", None, true);
        let texts = Texts::new(bench.ui.texts().language());
        let Some(Err(mut entry)) = picker.take(&texts) else {
            panic!("the headless display has no folder dialog");
        };
        entry.enter(&mut bench.ui);
        let folder = bench.home().join("my games");
        std::fs::create_dir_all(&folder).unwrap();
        while entry.path.pop().is_some() {}
        for letter in format!("{}x", folder.display()).chars() {
            entry.act(&Action::Text(letter), &mut bench.ui);
        }
        assert!(matches!(
            entry.act(&Action::Accept, &mut bench.ui),
            Transition::Stay
        ));
        let note = entry.nodes.as_ref().unwrap().note.text().to_string();
        assert!(note.contains("no folder"), "{note}");
        entry.act(&Action::Delete, &mut bench.ui);
        assert!(matches!(
            entry.act(&Action::Accept, &mut bench.ui),
            Transition::Close
        ));
        entry.leave(&mut bench.ui);
        assert!(matches!(picker.take(&texts), Some(Ok(folders)) if folders == [folder]));
    }
}

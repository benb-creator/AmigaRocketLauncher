//! `arl-snapshots <folder>`: refreshes the data snapshots the packages ship, `amigavision-titles.csv` and
//! `wikidata-amiga.json`, in the folder (`assets/db` before a release). Each is the file the program's own refresh
//! saves, so a package starts with the data a refresh gives.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use arl_metadata::{AmigaVision, Provider, Wikidata};
use arl_net::{Cancelled, Http, UreqHttp, WorkContext};

struct Work {
    http: UreqHttp,
    folder: PathBuf,
}

impl WorkContext for Work {
    fn http(&self) -> &dyn Http {
        &self.http
    }

    fn checkpoint(&self) -> Result<(), Cancelled> {
        Ok(())
    }

    fn cache_folder(&self) -> &Path {
        &self.folder
    }
}

fn main() -> ExitCode {
    let Some(folder) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: arl-snapshots <folder>");
        return ExitCode::from(2);
    };
    // No snapshot to start from: a refresh replaces the data anyway.
    let none = Path::new("");
    let amigavision = AmigaVision::open(none, folder.join(AmigaVision::FILE));
    let wikidata = Wikidata::open(none, folder.join(Wikidata::FILE));
    let work = Work {
        http: UreqHttp::new(),
        folder,
    };
    let results = [
        (
            "AmigaVision",
            amigavision
                .refresh(&work)
                .map(|()| amigavision.references().len()),
        ),
        (
            "Wikidata",
            wikidata
                .refresh(&work)
                .map(|()| wikidata.references().len()),
        ),
    ];
    let mut code = ExitCode::SUCCESS;
    for (name, result) in results {
        match result {
            Ok(count) => println!("{name}: {count} entries"),
            Err(error) => {
                eprintln!("{name}: {error}");
                code = ExitCode::FAILURE;
            }
        }
    }
    code
}

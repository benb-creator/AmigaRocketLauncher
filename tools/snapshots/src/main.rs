//! `arl-snapshots <folder> [name …]`: refreshes the data snapshots the packages ship in the folder
//! (`assets/db` before a release): `amigavision-titles.csv`, `wikidata-amiga.json` and
//! `wikipedia-amiga.json.gz`, or only those named (`amigavision`, `wikidata`, `wikipedia`). Each is
//! the file the program's own refresh saves, so a package starts with the data a refresh gives.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use arl_metadata::{AmigaVision, Provider, Wikidata, Wikipedia};
use arl_model::Language;
use arl_net::{Cancelled, Http, RateLimited, SystemClock, UreqHttp, WorkContext};

struct Work {
    http: RateLimited<UreqHttp>,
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
    const NAMES: [&str; 3] = ["amigavision", "wikidata", "wikipedia"];
    let mut arguments = std::env::args().skip(1);
    let Some(folder) = arguments.next().map(PathBuf::from) else {
        eprintln!("usage: arl-snapshots <folder> [{}]…", NAMES.join("|"));
        return ExitCode::from(2);
    };
    let names: Vec<String> = arguments.collect();
    if let Some(name) = names.iter().find(|name| !NAMES.contains(&name.as_str())) {
        eprintln!("{name}: not one of {}", NAMES.join(", "));
        return ExitCode::from(2);
    }
    // No snapshot to start from: a refresh replaces the data anyway. Wikipedia asks for the
    // articles of the Wikidata in the folder, refreshed first.
    let none = Path::new("");
    let amigavision = AmigaVision::open(none, folder.join(AmigaVision::FILE));
    let wikidata = Arc::new(Wikidata::open(none, folder.join(Wikidata::FILE)));
    let wikipedia = Wikipedia::open(
        wikidata.clone(),
        Language(*b"en"),
        none,
        folder.join(Wikipedia::FILE),
    );
    // One request a second per host, as the program asks.
    let http = RateLimited::new(
        UreqHttp::new(),
        Arc::new(SystemClock::new()),
        |host, wait| {
            if wait > Duration::from_secs(1) {
                eprintln!("{host} asks to wait {} s", wait.as_secs());
            }
        },
    );
    let work = Work { http, folder };
    let snapshots: [(&str, &dyn Provider, &dyn Fn() -> String); 3] = [
        ("amigavision", &amigavision, &|| {
            format!("{} entries", amigavision.references().len())
        }),
        ("wikidata", &*wikidata, &|| {
            format!("{} entries", wikidata.references().len())
        }),
        ("wikipedia", &wikipedia, &|| {
            format!("{} games with a lead", wikipedia.described())
        }),
    ];
    let mut code = ExitCode::SUCCESS;
    for (name, provider, count) in snapshots {
        if !names.is_empty() && !names.iter().any(|wanted| wanted == name) {
            continue;
        }
        match provider.refresh(&work) {
            Ok(()) => println!("{name}: {}", count()),
            Err(error) => {
                eprintln!("{name}: {error}");
                code = ExitCode::FAILURE;
            }
        }
    }
    code
}

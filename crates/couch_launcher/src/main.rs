//! Couch Bonbon launcher — implemented in Phase 3 (see docs/SPEC.md §3.3).
//! For now it only reports the runtime contract and the directories it will use.

fn main() {
    println!("Couch Bonbon launcher (placeholder) — contract {}", couch_contract::CONTRACT_VERSION);
    match couch_contract::CouchPaths::discover() {
        Ok(p) => {
            println!("config:   {}", p.config_dir.display());
            println!("packages: {}", p.packages_dir().display());
            println!("saves:    {}", p.saves_root().display());
        }
        Err(e) => eprintln!("could not resolve directories: {e}"),
    }
}

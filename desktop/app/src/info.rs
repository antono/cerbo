//! `cerbo-gtk --info`: where Cerbo keeps things and which vaults it knows.
//! It writes nothing.

use cerbo_core::CerboContext;
use cerbo_core::context::CoreContext;
use cerbo_core::vault;
use std::path::Path;

/// `~` for the home folder.
fn short(path: &Path) -> String {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty());
    match home.and_then(|home| path.strip_prefix(home).map(Path::to_path_buf).ok()) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

/// Print it; answers the exit code.
pub fn show() -> i32 {
    let ctx: CerboContext = match CoreContext::new() {
        Ok(ctx) => ctx.into(),
        Err(e) => {
            eprintln!("Error: {e}");
            return 1;
        }
    };
    println!("Config:  {}", short(&ctx.config_dir));
    println!("Cache:   {}\n", short(&ctx.cache_dir));
    match vault::vault_list(&ctx) {
        Ok(list) if list.vaults.is_empty() => println!("No vaults registered"),
        Ok(list) => {
            println!("Vaults: {} registered", list.vaults.len());
            for v in &list.vaults {
                let pages = vault::vault_page_count(&ctx, &v.id).map(|n| format!(" - {n} pages")).unwrap_or_default();
                println!("├── {} ({}){pages}", v.name, short(&v.path));
            }
        }
        Err(e) => {
            eprintln!("Error loading vaults: {e}");
            return 1;
        }
    }
    0
}

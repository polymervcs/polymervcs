use std::{fs::File, io::BufReader, path::PathBuf, sync::Arc};

use reqwest_cookie_store::{CookieStore, CookieStoreMutex};

use crate::localconfig::root_dir;

fn cookies_path() -> PathBuf {
    root_dir().join("cookies.json")
 }

pub fn cookie_store() -> Arc<CookieStoreMutex> {
    let cookie_store = {
    if let Ok(file) = File::open(cookies_path())
        .map(BufReader::new) {
            CookieStore::load_json(file).unwrap()
        } else {
            CookieStore::new(None)
        }
    };
    Arc::new(CookieStoreMutex::new(cookie_store))
}
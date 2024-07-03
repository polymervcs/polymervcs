use std::{fs::File, io::{BufReader, BufWriter}, path::PathBuf, sync::Arc};

use reqwest_cookie_store::{CookieStore, CookieStoreMutex};

use crate::localconfig::root_dir;

fn cookies_path() -> PathBuf {
    root_dir().join("cookies.json")
 }

pub fn cookie_store() -> Arc<CookieStoreMutex> {
    let cookie_store = {
        if let Ok(file) = File::open(cookies_path()).map(BufReader::new) {
            CookieStore::load_json(file).unwrap()
        } else {
            let store = CookieStore::new(None);
            save_cookies(&store);
            store
        }
    };
    Arc::new(CookieStoreMutex::new(cookie_store))
}

pub fn save_cookies(cookie_store: &CookieStore) {
    let mut writer = File::create(cookies_path()).map(BufWriter::new).unwrap();
    cookie_store.save_json(&mut writer).unwrap();
}
use std::{fs::{self, File}, io::{BufReader, BufWriter}, path::{Path, PathBuf}, sync::Arc};

use reqwest_cookie_store::{CookieStore, CookieStoreMutex};

use crate::localconfig::root_dir;

fn cookies_path() -> PathBuf {
    root_dir().join("cookies.json")
 }

pub fn cookie_store() -> Arc<CookieStoreMutex> {
    if !Path::exists(&cookies_path()) {
        fs::create_dir_all(cookies_path().parent().unwrap()).unwrap();
        save_cookies(&CookieStore::new(None));
    }
    
    let reader = File::open(cookies_path()).map(BufReader::new).unwrap();
    let store = CookieStore::load_json(reader).unwrap();
    Arc::new(CookieStoreMutex::new(store))
}

pub fn save_cookies(cookie_store: &CookieStore) {
    let file = File::create(cookies_path()).unwrap();
    let mut writer = BufWriter::new(file);
    cookie_store.save_json(&mut writer).unwrap();
}